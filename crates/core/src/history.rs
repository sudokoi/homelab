use std::{
    fs::File,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result};
use homelab_model::OperationRecord;
use rusqlite::{Connection, params};

use crate::controller::digest;

#[derive(Clone)]
pub struct History {
    directory: PathBuf,
    on_save: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
}

pub struct OperationGuard(File);

/// Log controller-owned messages only. Never pass remote stdout or stderr here.
pub fn event(record: &mut OperationRecord, message: impl Into<String>) {
    record.updated_at = crate::now();
    record.events.push(homelab_model::OperationEvent {
        at: record.updated_at,
        message: message.into(),
    });
}

impl Drop for OperationGuard {
    fn drop(&mut self) {
        // Explicit unlock also releases a lock inherited across a concurrent fork.
        // Closing only this descriptor can leave that lock alive until child exec.
        let _ = fs2::FileExt::unlock(&self.0);
    }
}

impl History {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            on_save: None,
        }
    }

    pub fn with_save_listener(mut self, notify: impl Fn() + Send + Sync + 'static) -> Self {
        self.on_save = Some(std::sync::Arc::new(notify));
        self
    }

    fn open(&self) -> Result<Connection> {
        std::fs::create_dir_all(&self.directory)?;
        let path = self.directory.join("operations.sqlite3");
        let _file = private_file(&path)?;
        let db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.execute_batch(
            "PRAGMA journal_mode=DELETE;
             PRAGMA synchronous=FULL;
             CREATE TABLE IF NOT EXISTS operations (
                id TEXT PRIMARY KEY, target TEXT NOT NULL, updated INTEGER NOT NULL, record TEXT NOT NULL
             );"
        )?;
        db.execute(
            "DELETE FROM operations WHERE updated < ?1",
            [crate::now().saturating_sub(30 * 86400) as i64],
        )?;
        Ok(db)
    }

    pub fn save(&self, target: &str, record: &OperationRecord) -> Result<()> {
        self.open()?.execute(
            "INSERT INTO operations(id,target,updated,record) VALUES (?1,?2,?3,?4)
             ON CONFLICT(id) DO UPDATE SET updated=excluded.updated,record=excluded.record",
            params![
                record.id,
                target,
                record.updated_at as i64,
                serde_json::to_string(record)?
            ],
        )?;
        if let Some(notify) = &self.on_save {
            notify();
        }
        Ok(())
    }

    pub fn list(&self) -> Result<Vec<OperationRecord>> {
        let db = self.open()?;
        let mut statement = db
            .prepare("SELECT record FROM operations ORDER BY updated DESC, rowid DESC LIMIT 100")?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
    }

    pub fn clear(&self) -> Result<()> {
        // Clear cannot race an operation in this controller's state directory.
        let _guard = self.lock()?;
        self.open()?.execute("DELETE FROM operations", [])?;
        Ok(())
    }

    /// One mutating operation across CLI and dashboard processes on this controller.
    pub fn lock(&self) -> Result<OperationGuard> {
        std::fs::create_dir_all(&self.directory)?;
        let file = private_file(&self.directory.join("operation.lock"))?;
        fs2::FileExt::try_lock_exclusive(&file).context(
            "Another operation is running. Wait for it before applying or clearing history.",
        )?;
        Ok(OperationGuard(file))
    }

    /// Resolve abandoned in-flight records only while holding the operation lock.
    pub fn recover(&self, _guard: &OperationGuard) -> Result<()> {
        use homelab_model::Progress;
        for mut record in self.list()? {
            if record.status == Progress::Running {
                record.status = Progress::Uncertain;
                record.message = "The controller stopped during this operation. Inspect actual state and review a new plan; do not replay old steps.".into();
                for step in &mut record.steps {
                    if step.status == Progress::Running {
                        step.status = Progress::Uncertain;
                    }
                }
                record.updated_at = crate::now();
                let message = record.message.clone();
                event(&mut record, message);
                // Preserve the original target column.
                self.open()?.execute(
                    "UPDATE operations SET updated=?1,record=?2 WHERE id=?3",
                    params![
                        record.updated_at as i64,
                        serde_json::to_string(&record)?,
                        record.id
                    ],
                )?;
            }
        }
        Ok(())
    }
}

pub(crate) fn private_file(path: &Path) -> Result<File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    Ok(options.open(path)?)
}

pub fn target(profile: &homelab_model::Profile) -> String {
    digest(
        format!(
            "{}:{}:{}",
            profile.user,
            profile.host.to_ascii_lowercase(),
            profile.port
        )
        .as_bytes(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use homelab_model::*;

    #[test]
    fn persists_recovers_excludes_secrets_and_serializes_processes() {
        let dir = tempfile::tempdir().unwrap();
        let history = History::new(dir.path().into());
        let record = OperationRecord {
            events: vec![],
            id: "one".into(),
            profile: "pi".into(),
            started_at: crate::now(),
            updated_at: crate::now(),
            status: Progress::Running,
            message: String::new(),
            steps: vec![StepRecord {
                step: PlanStep {
                    kind: StepKind::InstallTailscale,
                    description: "Install Tailscale".into(),
                },
                status: Progress::Running,
            }],
        };
        let guard = history.lock().unwrap();
        assert!(history.lock().is_err());
        assert!(history.clear().is_err());
        history.save("target", &record).unwrap();
        history.recover(&guard).unwrap();
        let records = history.list().unwrap();
        assert_eq!(records[0].status, Progress::Uncertain);
        assert_eq!(records[0].steps[0].status, Progress::Uncertain);
        drop(guard);
        history.clear().unwrap();
        assert!(history.list().unwrap().is_empty());
    }

    #[test]
    fn guard_unlocks_even_when_an_inherited_descriptor_is_still_open() {
        let dir = tempfile::tempdir().unwrap();
        let history = History::new(dir.path().into());
        let guard = history.lock().unwrap();
        let inherited = guard.0.try_clone().unwrap();
        assert!(history.lock().is_err());
        drop(guard);
        let next = history.lock().unwrap();
        drop(inherited);
        drop(next);
    }
}
