//! Small read-only projections for interactive pickers. Never deserialize a
//! delivery, load script source, reconcile a job or upgrade a database here.
//! These are suggestions only. Callers must still check the submitted ID.
use crate::{read_only, valid_id, valid_name};
use rusqlite::{Params, params};
use std::{path::Path, time::Duration};
use sundancer_beacon::{Device, now_ms};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Index {
    Deliveries,
    Runs,
    Workflows,
    Drafts,
    Jobs,
    Chats,
    Revocable,
    LocalPrograms,
    Pipelines { active_only: bool },
    Artifacts(String),
}

const LEDGER: &str = "runtime/runtime.db";
const RUNS: &str = "runtime/runs.db";
const PIPELINES: &str = "runtime/pipelines/index.db";

/// Each row is a value and a short context (mission, state or stage).
/// An absent store is empty. A busy or incompatible store is unavailable.
fn rows(
    home: &Path,
    store: &'static str,
    sql: &'static str,
    params: impl Params,
) -> Option<Vec<(String, String)>> {
    read_only::read(home, store, Duration::ZERO, |db| {
        db.prepare(sql)?
            .query_map(params, |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
    })
}

impl Index {
    pub fn entries(&self, dev: &Device) -> Option<Vec<(String, String)>> {
        let home = dev.home();
        let mut result = match self {
            Self::Deliveries => rows(home, LEDGER,
                "SELECT id,json_extract(delivery,'$.offer.mission') FROM review_outbox
                 WHERE expires_ms>?1 ORDER BY rowid DESC LIMIT 64", [now_ms()]),
            Self::Runs => rows(home, RUNS,
                "SELECT id,json_extract(spec,'$.mission') FROM runs
                 ORDER BY rowid DESC LIMIT 64", []),
            Self::Workflows => rows(home, RUNS,
                "SELECT name,json_extract(spec,'$.mission') FROM workflows
                 ORDER BY rowid DESC LIMIT 64", []),
            Self::Drafts => rows(home, RUNS,
                "SELECT run,agent FROM analyses WHERE id GLOB 'draft-*' AND status='completed'
                 ORDER BY rowid DESC LIMIT 32", []),
            Self::Jobs => rows(home, "state.db",
                "SELECT id,state FROM jobs ORDER BY rowid DESC LIMIT 32", []),
            Self::Chats => rows(home,"runtime/conversations/index.db",
                "SELECT DISTINCT mission,'' FROM turns ORDER BY rowid DESC LIMIT 64", []),
            Self::Revocable => rows(home, LEDGER,
                "SELECT id,mission FROM grants WHERE revoked_ms IS NULL AND expires_ms>?1
                 ORDER BY rowid DESC LIMIT 64", [now_ms()]),
            Self::LocalPrograms => rows(home, LEDGER,
                "SELECT id,mission FROM grants g WHERE peer=?1 AND revoked_ms IS NULL AND expires_ms>?2
                 AND (max_runs IS NULL OR max_runs > (SELECT count(*) FROM attempts WHERE grant_id=g.id))
                 ORDER BY rowid DESC LIMIT 64", params![dev.id().to_string(), now_ms()]),
            Self::Pipelines {active_only} => rows(home, PIPELINES,
                "SELECT id,mission FROM pipelines
                 WHERE NOT ?1 OR json_extract(summary,'$.state') IN ('pending','waiting','running')
                 ORDER BY updated_ms DESC,id LIMIT 64", [active_only]),
            Self::Artifacts(id) => rows(home, PIPELINES,
                "SELECT json_extract(a.value,'$.name'),json_extract(a.value,'$.stage')
                 FROM pipelines p, json_each(p.summary,'$.artifacts') a
                 WHERE p.id=?1 LIMIT 256", [id]),
        }?;
        result.retain(|(key, label)| {
            let valid = match self {
                Self::Drafts => crate::draft::resolve(home, key).is_ok(),
                Self::Artifacts(_) => valid_name(key) && !key.contains("sd1."),
                Self::Deliveries => key
                    .strip_prefix("p-")
                    .is_some_and(|s| s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit())),
                _ => valid_id(key),
            };
            valid && (label.is_empty() || valid_id(label))
        });
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Result;
    use rusqlite::Connection;
    use std::os::unix::fs::symlink;

    #[test]
    fn typing_never_creates_upgrades_reconciles_or_follows_links() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dev = Device::open(&tmp.path().join("dev"))?;
        let home = dev.home();
        assert_eq!(Index::Deliveries.entries(&dev), Some(vec![]));
        assert!(!home.join(LEDGER).exists());
        std::fs::create_dir_all(home.join("runtime"))?;
        let file = home.join(LEDGER);
        let db = Connection::open(&file)?;
        db.execute_batch(
            "CREATE TABLE review_outbox(id TEXT, delivery TEXT, expires_ms INTEGER);
            PRAGMA user_version=10;",
        )?;
        let row = |id: &str, mission: &str, expires: i64| {
            db.execute(
                "INSERT INTO review_outbox VALUES(?1,?2,?3)",
                params![
                    id,
                    serde_json::json!({"offer":{"mission":mission, "source":"private"}})
                        .to_string(),
                    expires
                ],
            )
        };
        row("p-0000000000000001", "expired", 0)?;
        row("p-0000000000000002", "ok", i64::MAX)?;
        row("p-0000000000000003", "invalid\ntext", i64::MAX)?;
        row("p-0000000000000004 extra", "other", i64::MAX)?;
        assert_eq!(
            Index::Deliveries.entries(&dev),
            Some(vec![("p-0000000000000002".into(), "ok".into())])
        );
        assert_eq!(
            db.pragma_query_value(None, "user_version", |r| r.get::<_, i32>(0))?,
            10
        );
        assert!(!home.join("runtime/scripts").exists());
        db.execute_batch("BEGIN EXCLUSIVE")?;
        assert!(Index::Deliveries.entries(&dev).is_none());
        db.execute_batch("ROLLBACK")?;
        assert_eq!(Index::Jobs.entries(&dev), Some(vec![]));
        assert!(!home.join("state.db").exists());
        symlink(&file, home.join("state.db"))?;
        assert!(Index::Jobs.entries(&dev).is_none());
        Ok(())
    }

    #[test]
    fn active_pipeline_and_artifact_choices_are_bound_to_the_selected_id() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dev = Device::open(&tmp.path().join("dev"))?;
        let _ = crate::pipeline::Pipelines::open(dev.home())?;
        let db = Connection::open(dev.home().join(PIPELINES))?;
        for (id, status) in [("p1", "running"), ("p2", "succeeded")] {
            let summary = serde_json::json!({"state":status,"artifacts":[
                {"stage":"build","name":format!("{id}.csv")},{"stage":"bad","name":"../hidden"}]});
            db.execute(
                "INSERT INTO pipelines(id,mission,created_ms,updated_ms,summary,checkpoint)
                        VALUES(?1,'lab',0,0,?2,'{}')",
                params![id, summary.to_string()],
            )?;
        }
        assert_eq!(
            Index::Pipelines { active_only: true }.entries(&dev),
            Some(vec![("p1".into(), "lab".into())])
        );
        assert_eq!(
            Index::Artifacts("p2".into()).entries(&dev),
            Some(vec![("p2.csv".into(), "build".into())])
        );
        Ok(())
    }
}
