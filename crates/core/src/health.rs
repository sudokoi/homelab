//! Controller-owned diagnostics, bounded health history, and alert transitions.
use std::{path::PathBuf, time::Duration};

use anyhow::{Result, ensure};
use homelab_model::*;
use rusqlite::{Connection, OptionalExtension, params};

use crate::{
    history,
    ssh::{AccessError, Credentials, HostTrust},
};

fn issue(
    code: &str,
    severity: Severity,
    title: &str,
    detail: String,
    actions: &[&str],
) -> Diagnostic {
    Diagnostic {
        code: code.into(),
        severity,
        title: title.into(),
        detail,
        actions: actions.iter().map(|s| (*s).into()).collect(),
    }
}

fn percent(available: u64, total: u64) -> Option<f64> {
    (total > 0 && available <= total).then(|| available as f64 * 100.0 / total as f64)
}

pub fn sample(
    profile: &Profile,
    report: &Inspection,
    verification: Option<&Verification>,
) -> HealthSample {
    let mut sample = HealthSample {
        observed_at: report.observed_at,
        connected: true,
        cpu_percent: report.cpu_percent,
        temperature_c: report.temperature_c,
        memory_free_percent: report
            .memory
            .as_ref()
            .and_then(|m| percent(m.available_bytes, m.total_bytes)),
        disk_free_percent: report
            .disk
            .as_ref()
            .and_then(|d| percent(d.available_bytes, d.total_bytes)),
        diagnostics: vec![],
        evaluated: vec!["connection".into(), "compatibility".into()],
    };
    if !report.compatible {
        sample.diagnostics.push(issue(
            "compatibility",
            Severity::Critical,
            "Unsupported Pi OS",
            "Provisioning requires Raspberry Pi OS Lite based on Debian 13, ARM64.".into(),
            &[
                "Check the reported model, architecture, and pi-gen image record.",
                "Use a supported OS before reviewing remote changes.",
            ],
        ));
    }
    let thresholds = &profile.monitoring;
    for (code, value, threshold, below, title, actions) in [
        (
            "temperature",
            sample.temperature_c,
            thresholds.temperature_c as f64,
            false,
            "High temperature",
            [
                "Check cooling and airflow.",
                "Inspect processes with sustained CPU use.",
            ],
        ),
        (
            "disk",
            sample.disk_free_percent,
            thresholds.disk_free_percent as f64,
            true,
            "Low disk space",
            [
                "Inspect disk usage on the Pi.",
                "Remove only files whose purpose you understand.",
            ],
        ),
        (
            "memory",
            sample.memory_free_percent,
            thresholds.memory_free_percent as f64,
            true,
            "Low available memory",
            [
                "Inspect memory use by running processes.",
                "Check whether an application is repeatedly restarting.",
            ],
        ),
    ] {
        if let Some(value) = value {
            sample.evaluated.push(code.into());
            if if below {
                value < threshold
            } else {
                value >= threshold
            } {
                sample.diagnostics.push(issue(
                    code,
                    Severity::Warning,
                    title,
                    format!("Observed {value:.1}; configured threshold {threshold:.1}."),
                    &actions,
                ));
            }
        }
    }
    if let Some(throttled) = report.throttled {
        sample.evaluated.push("throttling".into());
        if throttled & 0xf != 0 {
            sample.diagnostics.push(issue(
                "throttling",
                Severity::Critical,
                "Current throttling or undervoltage",
                format!("Current hardware flags: 0x{:x}.", throttled & 0xf),
                &[
                    "Check the power supply and cable.",
                    "Check cooling before increasing workload.",
                ],
            ));
        }
    }
    let ts = &report.services.tailscale;
    sample.evaluated.extend([
        "tailscale".into(),
        "tailscale_auth".into(),
        "forwarding".into(),
        "caddy".into(),
        "caddy_adoption".into(),
    ]);
    if profile.tailscale.enabled {
        if ts.service.active != Some(true) || ts.service.enabled != Some(true) {
            sample.diagnostics.push(issue(
                "tailscale",
                Severity::Critical,
                "Tailscale service needs attention",
                "The expected active service and boot startup were not both observed.".into(),
                &[
                    "Inspect tailscaled service status through LAN SSH.",
                    "Review a fresh change plan before changing the service.",
                ],
            ));
        } else if ts.backend.as_deref() != Some("Running") {
            sample.diagnostics.push(issue(
                "tailscale_auth",
                Severity::Warning,
                "Tailscale is not connected",
                "The daemon is active but its backend is not Running.".into(),
                &[
                    "Inspect the Tailscale sign-in status.",
                    "Complete sign-in and review route approvals in the Tailscale admin console.",
                ],
            ));
        }
        if (!profile.tailscale.advertise_routes.is_empty() || profile.tailscale.advertise_exit_node)
            && (report.services.ipv4_forwarding != Some(true)
                || report.services.ipv6_forwarding != Some(true)
                || report.services.persistent_forwarding != Some(true))
        {
            sample.diagnostics.push(issue(
                "forwarding",
                Severity::Warning,
                "Forwarding needs attention",
                "The desired routing configuration requires active and persistent forwarding."
                    .into(),
                &[
                    "Review the forwarding steps in a fresh plan.",
                    "Test routing from another network after approval.",
                ],
            ));
        }
        if let Some(approved) = &ts.approved_routes {
            sample.evaluated.push("route_approval".into());
            if profile
                .tailscale
                .advertise_routes
                .iter()
                .any(|route| !approved.contains(route))
            {
                sample.diagnostics.push(issue("route_approval", Severity::Warning, "Subnet approval needs review",
                    "Not all desired subnets appear in the reported primary routes. This is not a connectivity test.".into(),
                    &["Check route approval and primary-router selection in the Tailscale admin console.", "Test subnet access from another network."]));
            }
        }
        if let Some(expiry) = ts
            .key_expiry
            .as_ref()
            .and_then(|value| {
                time::OffsetDateTime::parse(value, &time::format_description::well_known::Rfc3339)
                    .ok()
            })
            .and_then(|value| u64::try_from(value.unix_timestamp()).ok())
        {
            sample.evaluated.push("tailscale_expiry".into());
            if expiry <= report.observed_at + 14 * 86400 {
                sample.diagnostics.push(issue(
                    "tailscale_expiry",
                    Severity::Warning,
                    "Tailscale key expiry is near",
                    format!("Reported expiry: Unix {expiry}."),
                    &[
                        "Review this device's key expiry in the Tailscale admin console.",
                        "Reauthenticate before access expires if required.",
                    ],
                ));
            }
        }
    }
    if let Some(config) = &profile.caddy {
        let service = &report.services.caddy.service;
        let correct = if config.enabled {
            service.active == Some(true) && service.enabled == Some(true)
        } else {
            !service.installed || (service.active == Some(false) && service.enabled == Some(false))
        };
        if !correct {
            sample.diagnostics.push(issue(
                "caddy",
                Severity::Critical,
                "Caddy service state differs",
                "The service or boot startup does not match the saved settings.".into(),
                &[
                    "Inspect the Caddy service journal.",
                    "Check Tailscale address availability before reviewing a new plan.",
                ],
            ));
        }
        if config.enabled && report.services.caddy.conflict.is_some() {
            sample.diagnostics.push(issue("caddy_adoption", Severity::Warning, "Caddy adoption needs review",
                "The current Caddy configuration or service state is outside the supported adoption model.".into(),
                &["Compare the Caddyfile with the supported route types.", "Keep unsupported directives unmanaged instead of replacing them blindly."]));
        }
    }
    if let Some(verification) = verification {
        for check in &verification.checks {
            let code = format!("check:{}:{}", check.category, check.target);
            if !matches!(check.status, CheckStatus::Unavailable) {
                sample.evaluated.push(code.clone());
            }
            let near_expiry = check.expires_at.is_some_and(|at| {
                at <= report.observed_at + u64::from(thresholds.certificate_days) * 86400
            });
            if matches!(check.status, CheckStatus::Failed | CheckStatus::Pending) || near_expiry {
                let actions: &[&str] = match check.category.as_str() {
                    "dns" => &[
                        "Check the DNS-only record against the Pi's Tailscale address.",
                        "Disable Cloudflare proxying for this service record.",
                    ],
                    "certificate" => &[
                        "Inspect Caddy renewal errors without exposing the credential file.",
                        "Check Cloudflare DNS Edit and Zone Read permissions for the selected zone.",
                    ],
                    "listeners" | "lan_isolation" => &[
                        "Inspect port ownership on the Pi.",
                        "Review bindings before changing firewall or service settings.",
                    ],
                    "upstream" => &[
                        "Check the upstream application's service and port on the Pi.",
                        "For HTTPS upstreams, check hostname and certificate trust.",
                    ],
                    "static_response" => &[
                        "Compare the saved response with the currently active Caddyfile.",
                        "Review a fresh plan before replacing the response.",
                    ],
                    _ => &[
                        "Check Tailscale connectivity and service status.",
                        "Run service verification again after resolving its prerequisites.",
                    ],
                };
                sample.diagnostics.push(issue(
                    &code,
                    Severity::Warning,
                    if near_expiry {
                        "Certificate renewal needs attention"
                    } else {
                        "Service check needs attention"
                    },
                    format!("{} · {}", check.category, check.target),
                    actions,
                ));
            }
        }
    }
    sample
}

pub fn unavailable(error: Option<&anyhow::Error>) -> HealthSample {
    let action = match error.and_then(|error| error.downcast_ref::<AccessError>()) {
        Some(AccessError::UnknownHost { .. } | AccessError::ChangedHost { .. }) => {
            "Inspect manually and verify the SSH fingerprint through a trusted connection."
        }
        Some(AccessError::Authentication | AccessError::KeyPassphrase) => {
            "Configure a usable saved SSH key or SSH agent. Monitoring cannot prompt for credentials."
        }
        _ => "Check controller connectivity, the profile address, and SSH access.",
    };
    HealthSample {
        observed_at: crate::now(),
        connected: false,
        cpu_percent: None,
        temperature_c: None,
        memory_free_percent: None,
        disk_free_percent: None,
        evaluated: vec!["connection".into()],
        diagnostics: vec![issue(
            "connection",
            Severity::Critical,
            "Pi inspection unavailable",
            "The controller could not complete an SSH inspection. Previous measurements are stale."
                .into(),
            &[action],
        )],
    }
}

pub async fn collect(
    profile: &Profile,
    credentials: &Credentials,
    trust: HostTrust,
) -> Result<HealthSample> {
    let report = crate::inspect::inspect(profile, credentials, trust.clone()).await?;
    from_report(profile, &report, credentials, trust).await
}

pub async fn from_report(
    profile: &Profile,
    report: &Inspection,
    credentials: &Credentials,
    trust: HostTrust,
) -> Result<HealthSample> {
    let verification = if profile.caddy.is_some() {
        Some(
            tokio::time::timeout(
                Duration::from_secs(120),
                crate::verify::from_report(profile, report, credentials, trust),
            )
            .await,
        )
    } else {
        None
    };
    let (verification, failed) = match verification {
        Some(Ok(Ok(value))) => (Some(value), false),
        Some(_) => (None, true),
        None => (None, false),
    };
    let mut value = sample(profile, report, verification.as_ref());
    value.evaluated.push("verification".into());
    if failed {
        value.diagnostics.push(issue(
            "verification",
            Severity::Warning,
            "Service verification unavailable",
            "Hardware inspection succeeded, but extended service checks did not complete.".into(),
            &[
                "Check SSH and controller network access.",
                "Run service checks again. Existing service alerts remain open until checked.",
            ],
        ));
    }
    Ok(value)
}

#[derive(Clone)]
pub struct HealthStore {
    directory: PathBuf,
}

impl HealthStore {
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    fn open(&self) -> Result<Connection> {
        std::fs::create_dir_all(&self.directory)?;
        let path = self.directory.join("health.sqlite3");
        let _file = history::private_file(&path)?;
        let db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.execute_batch("PRAGMA journal_mode=DELETE;
            CREATE TABLE IF NOT EXISTS samples(target TEXT NOT NULL, bucket INTEGER NOT NULL, record TEXT NOT NULL, PRIMARY KEY(target,bucket));
            CREATE TABLE IF NOT EXISTS alerts(id TEXT PRIMARY KEY, target TEXT NOT NULL, code TEXT NOT NULL, updated INTEGER NOT NULL, resolved INTEGER, record TEXT NOT NULL);
            CREATE UNIQUE INDEX IF NOT EXISTS active_alert ON alerts(target,code) WHERE resolved IS NULL;")?;
        let cutoff = i64::try_from(crate::now().saturating_sub(30 * 86400))?;
        db.execute("DELETE FROM samples WHERE bucket < ?1", [cutoff / 60])?;
        db.execute("DELETE FROM alerts WHERE updated < ?1", [cutoff])?;
        Ok(db)
    }

    pub fn record(&self, profile: &Profile, sample: &HealthSample) -> Result<()> {
        let target = history::target(profile);
        let observed_at = i64::try_from(sample.observed_at)?;
        let mut db = self.open()?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let latest: Option<String> = tx
            .query_row(
                "SELECT record FROM samples WHERE target=?1 ORDER BY bucket DESC LIMIT 1",
                [&target],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(latest) = latest {
            let latest: HealthSample = serde_json::from_str(&latest)?;
            // A slow inspection from another controller process must not undo newer alert state.
            if latest.observed_at > sample.observed_at {
                return Ok(());
            }
        }
        tx.execute(
            "INSERT INTO samples(target,bucket,record) VALUES (?1,?2,?3)
            ON CONFLICT(target,bucket) DO UPDATE SET record=excluded.record",
            params![target, observed_at / 60, serde_json::to_string(sample)?],
        )?;
        let existing = {
            let mut query =
                tx.prepare("SELECT record FROM alerts WHERE target=?1 AND resolved IS NULL")?;
            query
                .query_map([&target], |row| row.get::<_, String>(0))?
                .map(|row| Ok(serde_json::from_str::<HealthAlert>(&row?)?))
                .collect::<Result<Vec<_>>>()?
        };
        for mut alert in existing.iter().cloned() {
            if sample.evaluated.contains(&alert.diagnostic.code)
                && !sample
                    .diagnostics
                    .iter()
                    .any(|d| d.code == alert.diagnostic.code)
            {
                alert.resolved_at = Some(sample.observed_at);
                tx.execute(
                    "UPDATE alerts SET resolved=?1,updated=?1,record=?2 WHERE id=?3",
                    params![observed_at, serde_json::to_string(&alert)?, alert.id],
                )?;
            }
        }
        for diagnostic in &sample.diagnostics {
            let mut alert = existing
                .iter()
                .find(|a| a.diagnostic.code == diagnostic.code)
                .cloned()
                .unwrap_or_else(|| HealthAlert {
                    id: uuid::Uuid::new_v4().simple().to_string(),
                    first_seen: sample.observed_at,
                    last_seen: sample.observed_at,
                    resolved_at: None,
                    diagnostic: diagnostic.clone(),
                });
            alert.last_seen = sample.observed_at;
            alert.diagnostic = diagnostic.clone();
            tx.execute("INSERT INTO alerts(id,target,code,updated,resolved,record) VALUES (?1,?2,?3,?4,NULL,?5)
                ON CONFLICT(id) DO UPDATE SET updated=excluded.updated,record=excluded.record",
                params![alert.id, target, diagnostic.code, observed_at, serde_json::to_string(&alert)?])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn list(&self, profile: &Profile, days: u16) -> Result<HealthHistory> {
        ensure!(
            (1..=30).contains(&days),
            "History range must be between 1 and 30 days."
        );
        let target = history::target(profile);
        let db = self.open()?;
        let mut query = db.prepare("SELECT record FROM samples WHERE target=?1 AND bucket IN
            (SELECT MAX(bucket) FROM samples WHERE target=?1 AND bucket>=?2 GROUP BY bucket/?3) ORDER BY bucket")?;
        let samples = query
            .query_map(
                params![
                    target,
                    i64::try_from(crate::now().saturating_sub(u64::from(days) * 86400) / 60)?,
                    i64::from(days) * 6
                ],
                |row| row.get::<_, String>(0),
            )?
            .map(|r| Ok(serde_json::from_str(&r?)?))
            .collect::<Result<Vec<_>>>()?;
        let mut query = db.prepare("SELECT record FROM alerts WHERE target=?1 ORDER BY resolved IS NOT NULL,updated DESC LIMIT 200")?;
        let alerts = query
            .query_map([target], |row| row.get::<_, String>(0))?
            .map(|r| Ok(serde_json::from_str(&r?)?))
            .collect::<Result<Vec<_>>>()?;
        Ok(HealthHistory { samples, alerts })
    }

    pub fn clear(&self, profile: &Profile) -> Result<()> {
        let target = history::target(profile);
        let mut db = self.open()?;
        let tx = db.transaction()?;
        tx.execute("DELETE FROM samples WHERE target=?1", [&target])?;
        tx.execute("DELETE FROM alerts WHERE target=?1", [&target])?;
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alerts_deduplicate_resolve_recur_and_keep_unknown_conditions_open() {
        let directory = tempfile::tempdir().unwrap();
        let store = HealthStore::new(directory.path().into());
        let snapshot = crate::plan::tests::snapshot();
        let profile = snapshot.profile.effective;
        let mut value = unavailable(None);
        value.evaluated.push("temperature".into());
        value.diagnostics.push(issue(
            "temperature",
            Severity::Warning,
            "Hot",
            String::new(),
            &[],
        ));
        store.record(&profile, &value).unwrap();
        store.record(&profile, &value).unwrap();
        let first = store.list(&profile, 1).unwrap();
        assert_eq!(first.alerts.len(), 2);
        assert_eq!(first.samples.len(), 1);
        value.diagnostics.clear();
        value.evaluated = vec!["connection".into()];
        store.record(&profile, &value).unwrap();
        let history = store.list(&profile, 1).unwrap();
        assert!(
            history
                .alerts
                .iter()
                .find(|a| a.diagnostic.code == "connection")
                .unwrap()
                .resolved_at
                .is_some()
        );
        assert!(
            history
                .alerts
                .iter()
                .find(|a| a.diagnostic.code == "temperature")
                .unwrap()
                .resolved_at
                .is_none()
        );
        store.record(&profile, &unavailable(None)).unwrap();
        assert_eq!(store.list(&profile, 1).unwrap().alerts.len(), 3);
        let mut other = profile.clone();
        other.host = "replacement.invalid".into();
        assert!(store.list(&other, 1).unwrap().alerts.is_empty());
        store.clear(&other).unwrap();
        assert_eq!(store.list(&profile, 1).unwrap().alerts.len(), 3);
        store.clear(&profile).unwrap();
        assert!(store.list(&profile, 1).unwrap().samples.is_empty());
    }

    #[test]
    fn diagnostics_preserve_unknown_metrics_and_report_current_not_historical_throttling() {
        let mut snapshot = crate::plan::tests::snapshot();
        snapshot.report.throttled = Some(0x50000);
        snapshot.report.temperature_c = None;
        let value = sample(&snapshot.profile.effective, &snapshot.report, None);
        assert!(!value.evaluated.contains(&"temperature".into()));
        assert!(!value.diagnostics.iter().any(|d| d.code == "throttling"));
        snapshot.report.throttled = Some(1);
        snapshot.report.temperature_c = Some(85.0);
        let value = sample(&snapshot.profile.effective, &snapshot.report, None);
        assert!(value.diagnostics.iter().any(|d| d.code == "temperature"));
        assert!(value.diagnostics.iter().any(|d| d.code == "throttling"));
    }

    #[test]
    fn stale_samples_do_not_resolve_newer_alerts_and_retention_is_bounded() {
        let directory = tempfile::tempdir().unwrap();
        let store = HealthStore::new(directory.path().into());
        let profile = crate::plan::tests::snapshot().profile.effective;
        let mut old = unavailable(None);
        old.observed_at = crate::now() - 31 * 86400;
        store.record(&profile, &old).unwrap();
        assert!(store.list(&profile, 30).unwrap().samples.is_empty());
        assert!(store.list(&profile, 30).unwrap().alerts.is_empty());
        let current = unavailable(None);
        store.record(&profile, &current).unwrap();
        old.observed_at = current.observed_at - 10;
        old.diagnostics.clear();
        store.record(&profile, &old).unwrap();
        let history = store.list(&profile, 1).unwrap();
        assert!(history.alerts[0].resolved_at.is_none());
        assert_eq!(history.samples[0].observed_at, current.observed_at);
    }

    #[test]
    fn certificate_expiry_and_unavailable_checks_have_distinct_alert_semantics() {
        let snapshot = crate::plan::tests::snapshot();
        let mut verification = Verification {
            observed_at: crate::now(),
            checks: vec![HealthCheck {
                category: "certificate".into(),
                target: "app.example.test".into(),
                status: CheckStatus::Passed,
                detail: String::new(),
                expires_at: Some(crate::now() + 86400),
            }],
        };
        let code = "check:certificate:app.example.test";
        let value = sample(
            &snapshot.profile.effective,
            &snapshot.report,
            Some(&verification),
        );
        assert!(value.diagnostics.iter().any(|d| d.code == code));
        verification.checks[0].expires_at = None;
        verification.checks[0].status = CheckStatus::Unavailable;
        let value = sample(
            &snapshot.profile.effective,
            &snapshot.report,
            Some(&verification),
        );
        assert!(!value.evaluated.iter().any(|c| c == code));
    }
}
