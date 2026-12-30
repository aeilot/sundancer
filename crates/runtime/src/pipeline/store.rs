//! Only the controller writes progress. Cancellation and supervisor IDs live
//! outside the checkpoint, so a late checkpoint cannot erase either of them.
use super::*;
use crate::{Artifact, harness, ledger::private_dir};
use anyhow::Context;
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior::Immediate, params};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs::{File, OpenOptions},
    io::Read,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::Duration,
};

pub struct Pipelines {
    db: Connection,
    root: PathBuf,
}

impl Pipelines {
    pub fn open(home: &Path) -> Result<Self> {
        let root = home.canonicalize()?.join("runtime").join("pipelines");
        private_dir(&root)?;
        let db = Connection::open_with_flags(
            root.join("index.db"),
            OpenFlags::default() | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS pipelines (
            id TEXT PRIMARY KEY, mission TEXT NOT NULL, created_ms INTEGER NOT NULL,
            updated_ms INTEGER NOT NULL, summary TEXT NOT NULL, checkpoint TEXT NOT NULL,
            job TEXT, cancel INTEGER NOT NULL DEFAULT 0
        ) STRICT;",
        )?;
        Ok(Self { root, db })
    }

    pub(crate) fn db(&self) -> &Connection {
        &self.db
    }

    fn lock_file(&self, id: &str, kind: &str) -> Result<File> {
        ensure!(valid_id(id), "invalid pipeline ID");
        Ok(OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(self.root.join(format!("{kind}-{id}.lock")))?)
    }

    pub fn launch_guard(&self, id: &str) -> Result<File> {
        let lock = self.lock_file(id, "launch")?;
        lock.lock()?;
        Ok(lock)
    }

    pub(super) fn controller(&self, id: &str) -> Result<File> {
        crate::controller_lease::claim(self.lock_file(id, "probe")?, self.lock_file(id, "drive")?)
            .context("pipeline already has a controller")
    }

    pub fn running(&self, id: &str) -> Result<bool> {
        Ok(crate::controller_lease::active(
            self.lock_file(id, "probe")?,
            self.lock_file(id, "drive")?,
        )?)
    }

    /// Repeating a start is recovery. Even an already completed graph cannot
    /// be replaced with another plan under the same ID.
    pub fn create(&mut self, dev: &Device, spec: Spec) -> Result<Pipeline> {
        spec.validate(dev)?;
        let tx = self.db.transaction_with_behavior(Immediate)?;
        let value: Option<String> = tx
            .query_row(
                "SELECT checkpoint FROM pipelines WHERE id=?1",
                [&spec.id],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(value) = value {
            let existing: Pipeline = serde_json::from_str(&value)?;
            ensure!(
                existing.spec == spec,
                "pipeline ID already belongs to a different plan"
            );
            return Ok(existing);
        }
        let p = Pipeline::new(spec);
        tx.execute(
            "INSERT INTO pipelines(id,mission,created_ms,updated_ms,summary,checkpoint)
            VALUES(?1,?2,?3,?3,?4,?5)",
            params![
                p.spec.id,
                p.spec.mission,
                p.created_ms,
                summary(&p).to_string(),
                serde_json::to_string(&p)?
            ],
        )?;
        tx.commit()?;
        Ok(p)
    }

    pub(super) fn checkpoint(&self, p: &mut Pipeline) -> Result<()> {
        p.updated_ms = now_ms();
        p.state = p.aggregate();
        let n = self.db.execute(
            "UPDATE pipelines SET updated_ms=?1, summary=?2, checkpoint=?3 WHERE id=?4",
            params![
                p.updated_ms,
                summary(p).to_string(),
                serde_json::to_string(p)?,
                p.spec.id
            ],
        )?;
        ensure!(n == 1, "unknown pipeline");
        Ok(())
    }

    pub fn get(&self, id: &str) -> Result<Pipeline> {
        self.lookup(id)?.context("unknown pipeline")
    }

    /// Only an explicit resume may reopen a refused input transfer. Leave
    /// successful parents, unknown outcomes and all unrelated failures alone.
    /// The caller holds the launch lock. The driver polls the saved ID before
    /// it can submit the exact same request again.
    pub fn resume_inputs(&self, id: &str) -> Result<Pipeline> {
        let _lease = self.controller(id)?;
        let mut p = self.get(id)?;
        if p.state != Phase::NeedsReview || self.cancelling(id)? {
            return Ok(p);
        }
        let mut reopened = BTreeSet::new();
        for s in schedule::ordered(&p.spec) {
            let pending = s.needs.iter().any(|n| reopened.contains(n))
                && s.needs
                    .iter()
                    .all(|n| reopened.contains(n) || p.stages[n].state == Phase::Succeeded);
            let progress = p.stages.get_mut(&s.id).context("missing saved stage")?;
            if progress.state == Phase::NeedsReview
                && let Some(a) = progress.attempts.last_mut()
                && a.state == "input_blocked"
                && !a.bound_inputs.is_empty()
                && a.receipt.is_none()
            {
                progress.state = Phase::Running;
                progress.reason = "rechecking the original input binding".into();
                a.state = "dispatching".into();
                reopened.insert(s.id.clone());
            } else if pending && progress.state == Phase::Skipped {
                progress.state = Phase::Pending;
                progress.reason = "waiting for dependencies".into();
                reopened.insert(s.id.clone());
            }
        }
        if !reopened.is_empty() {
            self.checkpoint(&mut p)?;
        }
        Ok(p)
    }

    pub fn lookup(&self, id: &str) -> Result<Option<Pipeline>> {
        let checkpoint: Option<String> = self
            .db
            .query_row("SELECT checkpoint FROM pipelines WHERE id=?1", [id], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(checkpoint
            .as_deref()
            .map(serde_json::from_str)
            .transpose()?)
    }

    pub fn job(&self, id: &str) -> Result<Option<String>> {
        Ok(self
            .db
            .query_row("SELECT job FROM pipelines WHERE id=?1", [id], |r| r.get(0))?)
    }

    pub fn set_job(&self, id: &str, job: &str) -> Result<()> {
        self.db
            .execute("UPDATE pipelines SET job=?1 WHERE id=?2", params![job, id])?;
        Ok(())
    }

    pub fn cancel(&self, id: &str) -> Result<()> {
        ensure!(!self.get(id)?.state.terminal(), "pipeline already ended");
        self.db
            .execute("UPDATE pipelines SET cancel=1 WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn cancelling(&self, id: &str) -> Result<bool> {
        Ok(self
            .db
            .query_row("SELECT cancel FROM pipelines WHERE id=?1", [id], |r| {
                r.get(0)
            })?)
    }

    pub fn list(&self, mission: Option<&str>, limit: usize) -> Result<Vec<Value>> {
        let mut stmt = self.db.prepare(
            "SELECT summary FROM pipelines WHERE ?1 IS NULL OR mission=?1
            ORDER BY updated_ms DESC, id LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![mission, limit], |r| r.get::<_, String>(0))?;
        rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
    }

    /// Project just the terminal state; don't deserialize all stage outputs
    /// on each UI refresh.
    pub fn finished(&self) -> Result<Vec<(String, String, String)>> {
        let mut stmt = self.db.prepare(
            "SELECT mission,id,json_extract(summary,'$.state') AS state FROM pipelines
             WHERE state IN ('succeeded','failed','cancelled','needs_review','skipped')
             ORDER BY updated_ms DESC,id LIMIT 64",
        )?;
        Ok(stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub(super) fn output_dir(&self, attempt: &str) -> Result<PathBuf> {
        ensure!(valid_id(attempt), "invalid attempt");
        let path = self.root.join(attempt);
        private_dir(&path)?;
        Ok(path)
    }

    pub(super) fn read(&self, attempt: &str, item: &Artifact) -> Result<Vec<u8>> {
        ensure!(
            valid_name(&item.name) && item.size <= harness::INLINE_LIMIT,
            "invalid name or output larger than 128 KiB"
        );
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(self.output_dir(attempt)?.join(&item.name))?;
        ensure!(file.metadata()?.is_file(), "not a regular output");
        let mut bytes = Vec::new();
        file.take(item.size + 1).read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 == item.size
                && format!("{:x}", Sha256::digest(&bytes)) == item.digest,
            "artifact digest mismatch"
        );
        Ok(bytes)
    }

    fn output(&self, id: &str, stage: &str, name: &str) -> Result<(Attempt, Artifact)> {
        let p = self.get(id)?;
        let progress = p.stages.get(stage).context("unknown stage")?;
        ensure!(
            progress.state == Phase::Succeeded,
            "stage did not complete successfully"
        );
        let a = progress.attempts.last().context("no attempt")?;
        let receipt = a.receipt.as_ref().context("no receipt")?;
        let item = crate::client::artifacts(receipt)?
            .into_iter()
            .find(|item| item.name == name)
            .context("not a collected pipeline output")?;
        Ok((a.clone(), item))
    }

    /// Recheck a saved output against the successful attempt without
    /// copying it or applying the inline display limit.
    pub fn verify_output(&self, id: &str, stage: &str, name: &str) -> Result<Artifact> {
        let (a, item) = self.output(id, stage, name)?;
        ensure!(
            a.receipt.as_ref().is_some_and(|r| r["verified"] == true),
            "unverified receipt"
        );
        crate::inputs::verify(&self.output_dir(&a.id)?.join(&item.name), &item)?;
        Ok(item)
    }

    /// Export an already collected result, even when the original worker
    /// is offline. Never publish a partial copy or replace an existing file.
    pub fn export(&self, id: &str, stage: &str, name: &str, into: &Path) -> Result<Value> {
        self.export_checked(id, stage, name, None, into)
    }

    /// Refuse a selection whose receipt changed after the preview.
    pub fn export_checked(
        &self,
        id: &str,
        stage: &str,
        name: &str,
        digest: Option<&str>,
        into: &Path,
    ) -> Result<Value> {
        let (a, item) = self.output(id, stage, name)?;
        ensure!(
            digest.is_none_or(|expected| expected == item.digest),
            "file no longer matches the selected receipt"
        );
        let source = self.output_dir(&a.id)?.join(&item.name);
        let path = crate::client::export_verified(&source, &item, into)?;
        Ok(json!({"pipeline":id,"stage":stage,"device":a.target.device,
            "path":path,"size":item.size,"digest":item.digest,"verified":true}))
    }

    pub fn artifact(&self, id: &str, stage: &str, name: &str) -> Result<Value> {
        let (a, item) = self.output(id, stage, name)?;
        let data = self.read(&a.id, &item)?;
        let mut value = harness::inline(&a.target.device, &item, &data);
        value["pipeline"] = json!(id);
        value["stage"] = json!(stage);
        value["name"] = json!(name);
        Ok(value)
    }
}

fn summary(p: &Pipeline) -> Value {
    let completed = p
        .stages
        .values()
        .filter(|s| s.state == Phase::Succeeded)
        .count();
    let mut tasks = Vec::new();
    let mut outputs = Vec::new();
    for (stage, progress) in &p.stages {
        for attempt in progress
            .attempts
            .iter()
            .filter(|a| a.target.agent.is_none())
        {
            tasks.push(json!({
                "stage": stage,
                "id": attempt.id,
                "device": attempt.target.device,
            }));
        }
        if progress.state != Phase::Succeeded {
            continue;
        }
        let Some(receipt) = progress.attempts.last().and_then(|a| a.receipt.as_ref()) else {
            continue;
        };
        for f in receipt["artifacts"].as_array().into_iter().flatten() {
            outputs.push(json!({
                "stage": stage, "name": f["name"], "digest": f["digest"], "size": f["size"]
            }));
        }
    }
    json!({"kind":"pipeline","id":p.spec.id,"mission":p.spec.mission,"created_ms":p.created_ms,
        "updated_ms":p.updated_ms,"state":p.state,"completed":completed,"stages":p.stages.len(),
        "tasks":tasks, "artifacts":outputs})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::Barrier, thread};

    #[test]
    fn status_probes_never_impersonate_or_block_a_controller() -> Result<()> {
        let home = tempfile::tempdir()?;
        let db = Pipelines::open(home.path())?;
        let readers = (0..4)
            .map(|_| Pipelines::open(home.path()))
            .collect::<Result<Vec<_>>>()?;
        let start = Barrier::new(readers.len() + 1);
        thread::scope(|scope| {
            for reader in readers {
                let start = &start;
                scope.spawn(move || {
                    start.wait();
                    let mut false_positives = 0;
                    for _ in 0..256 {
                        false_positives += usize::from(reader.running("idle").unwrap());
                        let _ = reader.running("busy").unwrap();
                    }
                    assert_eq!(false_positives, 0);
                });
            }
            start.wait();
            for _ in 0..128 {
                let lease = db.controller("busy").unwrap();
                assert!(db.running("busy").unwrap());
                assert!(db.controller("busy").is_err());
                drop(lease);
            }
        });
        assert!(!db.running("busy")?);
        Ok(())
    }
}
