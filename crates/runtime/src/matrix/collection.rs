//! Recover an interrupted result transfer without entering the submission path.
use super::*;
use sha2::{Digest, Sha256};

#[derive(Debug)]
pub(super) struct Download;

impl std::fmt::Display for Download {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("fetch output")
    }
}

impl Runs {
    /// A successful attempt can enter collection once. Later lookups must
    /// describe the same outputs and program, even after a process restart.
    /// A legacy run has no saved manifest until its first verified lookup.
    pub(super) fn pin_collection(&self, run: &str, row: &Row, status: &Value) -> Result<bool> {
        let Ok(mut files) = client::artifacts(status) else {
            return Ok(false);
        };
        files.sort_by(|a, b| a.name.cmp(&b.name));
        let program = &status["program"];
        let identity = (
            &files,
            &program["digest"],
            &program["snapshot"],
            &program["backend"],
            &status["inputs"],
        );
        let digest = format!("{:x}", Sha256::digest(serde_json::to_vec(&identity)?));
        let tx = self.db.unchecked_transaction()?;
        tx.execute(
            "INSERT OR IGNORE INTO run_collections (run,attempt,digest) VALUES (?1,?2,?3)",
            params![run, row.attempt, digest],
        )?;
        let matches = tx.query_row(
            "SELECT digest=?3 FROM run_collections WHERE run=?1 AND attempt=?2",
            params![run, row.attempt, digest],
            |r| r.get::<_, bool>(0),
        )?;
        if matches {
            self.set_attempt(
                run,
                &row.attempt,
                "collecting",
                status["exit_code"].as_i64(),
            )?;
        }
        tx.commit()?;
        Ok(matches)
    }

    /// Explicit resume is the only way to reopen a blocked transfer. Never
    /// convert a failed, rejected or unknown attempt into a new submission.
    pub fn retry_collections(&mut self, run: &str) -> Result<usize> {
        let tx = self
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let count=tx.execute("UPDATE run_tasks AS t SET state='active',reason='retrying result collection'
             WHERE t.run=?1 AND t.state='blocked'
             AND EXISTS (SELECT 1 FROM run_attempts a WHERE a.run=t.run AND a.task=t.task
                 AND a.state='collection_failed' AND a.exit_code=0 AND a.ordinal=(
                    SELECT max(last.ordinal) FROM run_attempts last WHERE last.run=t.run AND last.task=t.task))
             AND NOT EXISTS (SELECT 1 FROM run_receipts r WHERE r.run=t.run AND r.task=t.task)",[run])?;
        let attempts=tx.execute("UPDATE run_attempts AS a SET state='collecting',updated_ms=?2
             WHERE a.run=?1 AND a.state='collection_failed' AND a.exit_code=0
             AND a.ordinal=(SELECT max(last.ordinal) FROM run_attempts last WHERE last.run=a.run AND last.task=a.task)
             AND EXISTS (SELECT 1 FROM run_tasks t WHERE t.run=a.run AND t.task=a.task AND t.state='active')",
             params![run,now_ms()])?;
        ensure!(count == attempts, "inconsistent collection state");
        tx.commit()?;
        Ok(count)
    }
}
