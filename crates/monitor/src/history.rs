use std::{collections::BTreeMap, path::Path};

use anyhow::{Result, ensure};
use rusqlite::{Connection, params};
use serde::Serialize;

use crate::collect::{Capacity, Sample};

const DAY: u64 = 86400;
const TIERS: [(u64, u64); 4] = [(10, 3600), (60, DAY), (300, 7 * DAY), (1800, 30 * DAY)];

#[derive(Default)]
pub struct Batch {
    points: BTreeMap<(u64, u64, usize), Stats>,
    alerts: BTreeMap<String, u64>,
}

struct Stats {
    min: f64,
    max: f64,
    sum: f64,
    count: u64,
}

impl Batch {
    pub fn add(&mut self, sample: &Sample) {
        self.record(
            sample.observed_at,
            [
                sample.cpu_percent,
                sample.memory.used(),
                sample.disk.and_then(Capacity::used),
                sample.temperature_c,
            ],
        );
        for alert in &sample.alerts {
            self.alerts.insert(alert.clone(), sample.observed_at);
        }
    }

    fn record(&mut self, at: u64, metrics: [Option<f64>; 4]) {
        for (index, value) in metrics.into_iter().enumerate() {
            let Some(v) = value else { continue };
            for (step, _) in TIERS {
                let s = self
                    .points
                    .entry((step, at / step * step, index))
                    .or_insert(Stats {
                        min: v,
                        max: v,
                        sum: 0.,
                        count: 0,
                    });
                s.min = s.min.min(v);
                s.max = s.max.max(v);
                s.sum += v;
                s.count += 1;
            }
        }
    }
}

#[derive(Serialize)]
pub struct Point {
    at: i64,
    metric: i64,
    min: f64,
    max: f64,
    avg: f64,
}

#[derive(Serialize)]
pub struct History {
    step: u64,
    points: Vec<Point>,
    alerts: Vec<(i64, String)>,
}

pub struct Store {
    db: Connection,
    retention: u64,
    pages: i64,
}

impl Store {
    pub fn open(path: &Path, days: u64, mb: u64) -> Result<Self> {
        ensure!(
            (1..=30).contains(&days) && (8..=100).contains(&mb),
            "Invalid storage limits"
        );
        let db = Connection::open(path)?;
        db.execute_batch(
            "PRAGMA journal_mode=DELETE;
            CREATE TABLE IF NOT EXISTS points(
              step INTEGER, at INTEGER, metric INTEGER, low REAL, high REAL, total REAL, n INTEGER,
              PRIMARY KEY(step,at,metric)) WITHOUT ROWID;
            CREATE TABLE IF NOT EXISTS alerts(
              at INTEGER, message TEXT, PRIMARY KEY(at,message)) WITHOUT ROWID;",
        )?;
        let size: i64 = db.pragma_query_value(None, "page_size", |r| r.get(0))?;
        let pages = mb as i64 * 1024 * 1024 / size;
        db.pragma_update(None, "max_page_count", pages)?;
        Ok(Self {
            db,
            retention: days * DAY,
            pages,
        })
    }

    pub fn flush(&mut self, batch: Batch, now: u64) -> Result<()> {
        let tx = self.db.transaction()?;
        for (step, limit) in TIERS {
            tx.execute(
                "DELETE FROM points WHERE step=? AND at<?",
                params![
                    step as i64,
                    now.saturating_sub(self.retention.min(limit)) as i64
                ],
            )?;
        }
        tx.execute(
            "DELETE FROM alerts WHERE at<?",
            [now.saturating_sub(self.retention) as i64],
        )?;
        let used: i64 = tx.query_row(
            "SELECT page_count-freelist_count FROM pragma_page_count, pragma_freelist_count",
            [],
            |r| r.get(0),
        )?;
        if used >= self.pages * 9 / 10 {
            tx.execute_batch(
                "DELETE FROM points WHERE at IN (SELECT at FROM points ORDER BY at LIMIT 1000);
                DELETE FROM alerts WHERE at IN (SELECT at FROM alerts ORDER BY at LIMIT 1000);",
            )?;
        }
        {
            let mut insert = tx.prepare(
                "INSERT INTO points VALUES(?,?,?,?,?,?,?)
                ON CONFLICT(step,at,metric) DO UPDATE SET low=min(low,excluded.low),
                high=max(high,excluded.high),total=total+excluded.total,n=n+excluded.n",
            )?;
            for ((step, at, metric), s) in batch.points {
                insert.execute(params![
                    step as i64,
                    at as i64,
                    metric as i64,
                    s.min,
                    s.max,
                    s.sum,
                    s.count as i64
                ])?;
            }
        }
        for (message, at) in batch.alerts {
            tx.execute(
                "INSERT OR IGNORE INTO alerts VALUES (?,?)",
                params![at as i64, message],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn list(&self, hours: u64, now: u64) -> Result<History> {
        let (step, window) = match hours {
            1 => TIERS[0],
            24 => TIERS[1],
            168 => TIERS[2],
            720 => TIERS[3],
            _ => anyhow::bail!("Unknown range"),
        };
        let start = now.saturating_sub(window.min(self.retention));
        let mut q = self.db.prepare("SELECT at,metric,low,high,total/n FROM points WHERE step=? AND at BETWEEN ? AND ? ORDER BY at")?;
        let points = q
            .query_map(params![step as i64, start as i64, now as i64], |r| {
                Ok(Point {
                    at: r.get(0)?,
                    metric: r.get(1)?,
                    min: r.get(2)?,
                    max: r.get(3)?,
                    avg: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut q = self.db.prepare(
            "SELECT at,message FROM alerts WHERE at BETWEEN ? AND ? ORDER BY at DESC LIMIT 100",
        )?;
        let alerts = q
            .query_map([start as i64, now as i64], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(History {
            step,
            points,
            alerts,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rolls_up_batches_without_losing_peaks_or_treating_gaps_as_zero() {
        let mut store = Store::open(Path::new(":memory:"), 30, 8).unwrap();
        let at = 100 * DAY;
        for (offset, value) in [(0, 0.), (10, 90.), (60, 30.)] {
            let mut batch = Batch::default();
            batch.record(at + offset, [Some(value), None, None, None]);
            store.flush(batch, at + offset).unwrap();
        }
        assert_eq!(store.list(1, at + 60).unwrap().points.len(), 3);
        let points = store.list(168, at + 60).unwrap().points;
        assert_eq!(points.len(), 1);
        assert_eq!(
            (points[0].min, points[0].avg, points[0].max),
            (0., 40., 90.)
        );
        store.flush(Batch::default(), at + 31 * DAY).unwrap();
        let count: i64 = store
            .db
            .query_row("SELECT count(*) FROM points", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }
}
