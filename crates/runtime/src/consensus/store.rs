//! Durable Raft state for one Mission group in a single SQLite file.
//!
//! The log, vote and applied business state share one database, so applying
//! a command and recording how far the log was applied happen in one
//! transaction. A restart therefore never applies a committed entry twice.
use super::{Applied, Assignment, Cfg, Command};
use anyhow::{Context as _, Result, ensure};
use futures_util::{Stream, StreamExt};
use openraft::{
    EntryPayload, LogState, OptionalSend, RaftLogReader, RaftSnapshotBuilder,
    storage::{EntryResponder, IOFlushed, RaftLogStorage, RaftStateMachine},
    type_config::alias::{
        EntryOf, LogIdOf, SnapshotMetaOf, SnapshotOf, StoredMembershipOf, VoteOf,
    },
};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior::Immediate, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fmt::Debug,
    fs::{self, OpenOptions},
    io,
    ops::{Bound, RangeBounds},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
CREATE TABLE IF NOT EXISTS log(idx INTEGER PRIMARY KEY, entry TEXT NOT NULL) STRICT;
-- Replicated: committed assignments of this Mission.
CREATE TABLE IF NOT EXISTS assignments(
    attempt TEXT PRIMARY KEY,
    task TEXT NOT NULL,
    device TEXT NOT NULL,
    grant_id TEXT NOT NULL,
    args TEXT NOT NULL,
    priority INTEGER NOT NULL,
    by_peer TEXT NOT NULL,
    log_index INTEGER NOT NULL
) STRICT;
-- Local only: what this device did with an assignment addressed to it.
CREATE TABLE IF NOT EXISTS dispatched(
    attempt TEXT PRIMARY KEY,
    outcome TEXT NOT NULL,
    at_ms INTEGER NOT NULL
) STRICT;
";

fn ioe(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

#[derive(Clone)]
pub struct Store {
    db: Arc<Mutex<Connection>>,
    mission: String,
}

#[derive(Serialize, Deserialize)]
struct Image {
    assignments: Vec<Assignment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    cluster_jobs: Vec<crate::cluster::Job>,
}

impl Store {
    pub fn open(path: &Path, mission: &str) -> Result<Self> {
        if !path.try_exists()? {
            OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW)
                .open(path)?;
        }
        ensure!(
            fs::symlink_metadata(path)?.is_file(),
            "invalid mission database"
        );
        let mut db = Connection::open_with_flags(
            path,
            OpenFlags::default() | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        db.busy_timeout(Duration::from_secs(5))?;
        let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        ensure!(
            (0..=2).contains(&version),
            "unsupported mission database version {version}"
        );
        // Raft assumes a completed write survives power loss.
        db.pragma_update(None, "synchronous", "FULL")?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        let tx = db.transaction_with_behavior(Immediate)?;
        match tx.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))? {
            0 => {
                tx.execute_batch(SCHEMA).context("mission schema")?;
                tx.execute_batch(
                    "ALTER TABLE assignments ADD COLUMN queue_run TEXT;
                 ALTER TABLE assignments ADD COLUMN queue_slots INTEGER;
                 PRAGMA user_version=1;",
                )?;
            }
            1 | 2 => {}
            version => anyhow::bail!("unsupported mission database version {version}"),
        }
        tx.execute_batch(crate::cluster::store::SCHEMA)?;
        let unrelated: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM cluster_jobs WHERE mission<>?1)",
            [mission],
            |r| r.get(0),
        )?;
        ensure!(
            !unrelated,
            "mission database contains unrelated cluster jobs"
        );
        tx.commit()?;
        Ok(Self {
            db: Arc::new(Mutex::new(db)),
            mission: mission.to_owned(),
        })
    }

    pub(crate) fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn get<T: DeserializeOwned>(db: &Connection, key: &str) -> io::Result<Option<T>> {
        let text: Option<String> = db
            .query_row("SELECT value FROM meta WHERE key=?1", [key], |r| r.get(0))
            .optional()
            .map_err(ioe)?;
        text.map(|t| serde_json::from_str(&t).map_err(ioe))
            .transpose()
    }

    fn put<T: Serialize>(db: &Connection, key: &str, value: &T) -> io::Result<()> {
        db.execute(
            "INSERT OR REPLACE INTO meta VALUES(?1,?2)",
            params![key, serde_json::to_string(value).map_err(ioe)?],
        )
        .map_err(ioe)?;
        Ok(())
    }

    /// Committed assignments, oldest first.
    pub fn assignment(&self, attempt: &str) -> Result<Option<Assignment>> {
        Ok(self
            .db()
            .query_row(
                "SELECT * FROM assignments WHERE attempt=?1",
                [attempt],
                Assignment::from_row,
            )
            .optional()?)
    }

    pub fn assignments(&self) -> Result<Vec<Assignment>> {
        let db = self.db();
        let mut stmt = db.prepare(
            "SELECT * FROM assignments
             ORDER BY log_index",
        )?;
        let rows = stmt.query_map([], Assignment::from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Assignments addressed to `device` that this device has not acted on.
    pub fn undispatched(&self, device: &str) -> Result<Vec<Assignment>> {
        let db = self.db();
        let mut stmt = db.prepare(
            "SELECT * FROM assignments
             WHERE device=?1 AND attempt NOT IN (SELECT attempt FROM dispatched)
             ORDER BY log_index",
        )?;
        let rows = stmt.query_map([device], Assignment::from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn mark(&self, attempt: &str, outcome: &str) -> Result<()> {
        self.db().execute(
            "INSERT OR IGNORE INTO dispatched VALUES(?1,?2,?3)",
            params![attempt, outcome, sundancer_beacon::now_ms()],
        )?;
        Ok(())
    }

    pub fn outcome(&self, attempt: &str) -> Result<Option<String>> {
        Ok(self
            .db()
            .query_row(
                "SELECT outcome FROM dispatched WHERE attempt=?1",
                [attempt],
                |r| r.get(0),
            )
            .optional()?)
    }

    fn image(db: &Connection) -> io::Result<Vec<u8>> {
        let mut stmt = db
            .prepare(
                "SELECT * FROM assignments
                 ORDER BY log_index",
            )
            .map_err(ioe)?;
        let assignments = stmt
            .query_map([], Assignment::from_row)
            .map_err(ioe)?
            .collect::<rusqlite::Result<_>>()
            .map_err(ioe)?;
        let cluster_jobs = crate::cluster::store::jobs(db, false, None).map_err(ioe)?;
        serde_json::to_vec(&Image {
            assignments,
            cluster_jobs,
        })
        .map_err(ioe)
    }
}

impl Assignment {
    fn from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        let args: String = r.get("args")?;
        Ok(Self {
            attempt: r.get("attempt")?,
            task: r.get("task")?,
            device: r.get("device")?,
            grant: r.get("grant_id")?,
            args: serde_json::from_str(&args).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(4, rusqlite::types::Type::Text, e.into())
            })?,
            priority: r.get("priority")?,
            by: r.get("by_peer")?,
            queue: crate::OfflineQueue::read(r)?,
        })
    }

    /// Insert unless the attempt is already assigned. Replays and retried
    /// proposals of the same attempt therefore change nothing.
    fn insert(&self, db: &Connection, index: u64) -> io::Result<bool> {
        let n = db
            .execute(
                "INSERT OR IGNORE INTO assignments VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                params![
                    self.attempt,
                    self.task,
                    self.device,
                    self.grant,
                    serde_json::to_string(&self.args).map_err(ioe)?,
                    self.priority,
                    self.by,
                    index as i64,
                    self.queue.as_ref().map(|q| &q.run),
                    self.queue.as_ref().map(|q| q.slots)
                ],
            )
            .map_err(ioe)?;
        Ok(n == 1)
    }
}

fn range_sql<RB: RangeBounds<u64>>(range: &RB) -> (i64, i64) {
    let lo = match range.start_bound() {
        Bound::Included(n) => *n as i64,
        Bound::Excluded(n) => *n as i64 + 1,
        Bound::Unbounded => 0,
    };
    let hi = match range.end_bound() {
        Bound::Included(n) => *n as i64,
        Bound::Excluded(n) => *n as i64 - 1,
        Bound::Unbounded => i64::MAX,
    };
    (lo, hi)
}

impl RaftLogReader<Cfg> for Store {
    async fn try_get_log_entries<RB: RangeBounds<u64> + Clone + Debug + OptionalSend>(
        &mut self,
        range: RB,
    ) -> Result<Vec<EntryOf<Cfg>>, io::Error> {
        let (lo, hi) = range_sql(&range);
        let db = self.db();
        let mut stmt = db
            .prepare("SELECT entry FROM log WHERE idx>=?1 AND idx<=?2 ORDER BY idx")
            .map_err(ioe)?;
        let rows = stmt
            .query_map(params![lo, hi], |r| r.get::<_, String>(0))
            .map_err(ioe)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(serde_json::from_str(&row.map_err(ioe)?).map_err(ioe)?);
        }
        Ok(out)
    }

    async fn read_vote(&mut self) -> Result<Option<VoteOf<Cfg>>, io::Error> {
        Self::get(&self.db(), "vote")
    }
}

impl RaftLogStorage<Cfg> for Store {
    type LogReader = Store;

    async fn get_log_state(&mut self) -> Result<LogState<Cfg>, io::Error> {
        let db = self.db();
        let last_purged_log_id: Option<LogIdOf<Cfg>> = Self::get(&db, "purged")?;
        let last: Option<String> = db
            .query_row("SELECT entry FROM log ORDER BY idx DESC LIMIT 1", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(ioe)?;
        let last_log_id = match last {
            Some(text) => {
                let entry: EntryOf<Cfg> = serde_json::from_str(&text).map_err(ioe)?;
                Some(entry.log_id)
            }
            None => last_purged_log_id.clone(),
        };
        Ok(LogState {
            last_purged_log_id,
            last_log_id,
        })
    }

    async fn get_log_reader(&mut self) -> Self::LogReader {
        self.clone()
    }

    async fn save_vote(&mut self, vote: &VoteOf<Cfg>) -> Result<(), io::Error> {
        Self::put(&self.db(), "vote", vote)
    }

    async fn save_committed(&mut self, committed: Option<LogIdOf<Cfg>>) -> Result<(), io::Error> {
        Self::put(&self.db(), "committed", &committed)
    }

    async fn read_committed(&mut self) -> Result<Option<LogIdOf<Cfg>>, io::Error> {
        Ok(Self::get::<Option<LogIdOf<Cfg>>>(&self.db(), "committed")?.flatten())
    }

    async fn append<I>(&mut self, entries: I, callback: IOFlushed<Cfg>) -> Result<(), io::Error>
    where
        I: IntoIterator<Item = EntryOf<Cfg>> + OptionalSend,
        I::IntoIter: OptionalSend,
    {
        let result = (|| {
            let mut db = self.db();
            let tx = db.transaction_with_behavior(Immediate).map_err(ioe)?;
            for entry in entries {
                // Fence older binaries before they can misread even an
                // uncommitted queue entry. Legacy-only groups stay at v1.
                if let EntryPayload::Normal(Command::Cluster(change)) = &entry.payload {
                    if change.key().mission != self.mission {
                        return Err(ioe("cluster entry belongs to a different mission"));
                    }
                    tx.pragma_update(None, "user_version", 2).map_err(ioe)?;
                }
                tx.execute(
                    "INSERT OR REPLACE INTO log VALUES(?1,?2)",
                    params![
                        entry.log_id.index as i64,
                        serde_json::to_string(&entry).map_err(ioe)?
                    ],
                )
                .map_err(ioe)?;
            }
            tx.commit().map_err(ioe)
        })();
        let reply = result.as_ref().map(|_| ()).map_err(ioe);
        callback.io_completed(reply);
        result
    }

    async fn truncate_after(&mut self, last: Option<LogIdOf<Cfg>>) -> Result<(), io::Error> {
        let from = last.map_or(0, |id| id.index as i64 + 1);
        self.db()
            .execute("DELETE FROM log WHERE idx>=?1", [from])
            .map_err(ioe)?;
        Ok(())
    }

    async fn purge(&mut self, log_id: LogIdOf<Cfg>) -> Result<(), io::Error> {
        let mut db = self.db();
        let tx = db.transaction_with_behavior(Immediate).map_err(ioe)?;
        Self::put(&tx, "purged", &log_id)?;
        tx.execute("DELETE FROM log WHERE idx<=?1", [log_id.index as i64])
            .map_err(ioe)?;
        tx.commit().map_err(ioe)
    }
}

/// The state machine view of the same database.
#[derive(Clone)]
pub struct Machine(pub Store, pub Arc<tokio::sync::Notify>);

#[derive(Serialize, Deserialize)]
struct Saved {
    meta: SnapshotMetaOf<Cfg>,
    data: Vec<u8>,
}

impl RaftSnapshotBuilder<Cfg> for Machine {
    type SnapshotData = Vec<u8>;

    async fn build_snapshot(&mut self) -> Result<SnapshotOf<Cfg, Vec<u8>>, io::Error> {
        let mut db = self.0.db();
        let tx = db.transaction_with_behavior(Immediate).map_err(ioe)?;
        let last_log_id: Option<LogIdOf<Cfg>> = Store::get(&tx, "applied")?;
        let last_membership: StoredMembershipOf<Cfg> =
            Store::get(&tx, "membership")?.unwrap_or_default();
        let data = Store::image(&tx)?;
        let meta = SnapshotMetaOf::<Cfg> {
            last_log_id,
            last_membership,
        };
        Store::put(
            &tx,
            "snapshot",
            &Saved {
                meta: meta.clone(),
                data: data.clone(),
            },
        )?;
        tx.commit().map_err(ioe)?;
        Ok(SnapshotOf::<Cfg, Vec<u8>> {
            meta,
            snapshot: data,
        })
    }
}

impl RaftStateMachine<Cfg> for Machine {
    type SnapshotData = Vec<u8>;
    type SnapshotBuilder = Machine;

    async fn applied_state(
        &mut self,
    ) -> Result<(Option<LogIdOf<Cfg>>, StoredMembershipOf<Cfg>), io::Error> {
        let db = self.0.db();
        Ok((
            Store::get(&db, "applied")?,
            Store::get(&db, "membership")?.unwrap_or_default(),
        ))
    }

    async fn apply<Strm>(&mut self, mut entries: Strm) -> Result<(), io::Error>
    where
        Strm: Stream<Item = Result<EntryResponder<Cfg>, io::Error>> + Unpin + OptionalSend,
    {
        while let Some(item) = entries.next().await {
            let (entry, responder) = item?;
            let applied = {
                let mut db = self.0.db();
                let tx = db.transaction_with_behavior(Immediate).map_err(ioe)?;
                let applied = match &entry.payload {
                    EntryPayload::Blank => Applied { fresh: false },
                    EntryPayload::Normal(Command::Assign(a)) => Applied {
                        fresh: a.insert(&tx, entry.log_id.index)?,
                    },
                    EntryPayload::Normal(Command::Cluster(change)) => Applied {
                        fresh: change.key().mission == self.0.mission
                            && crate::cluster::store::apply(&tx, change, entry.log_id.index)
                                .map_err(ioe)?,
                    },
                    EntryPayload::Membership(m) => {
                        let stored =
                            StoredMembershipOf::<Cfg>::new(Some(entry.log_id.clone()), m.clone());
                        Store::put(&tx, "membership", &stored)?;
                        Applied { fresh: false }
                    }
                };
                Store::put(&tx, "applied", &Some(entry.log_id.clone()))?;
                tx.commit().map_err(ioe)?;
                applied
            };
            // Never wake admission for an uncommitted append, heartbeat
            // or replay. One permit covers all committed work in a burst.
            if applied.fresh {
                self.1.notify_one();
            }
            if let Some(responder) = responder {
                responder.send(applied);
            }
        }
        Ok(())
    }

    async fn get_snapshot_builder(&mut self) -> Self::SnapshotBuilder {
        self.clone()
    }

    async fn install_snapshot(
        &mut self,
        meta: &SnapshotMetaOf<Cfg>,
        snapshot: Vec<u8>,
    ) -> Result<(), io::Error> {
        let image: Image = serde_json::from_slice(&snapshot).map_err(ioe)?;
        if image
            .cluster_jobs
            .iter()
            .any(|job| job.manifest.key.mission != self.0.mission || job.manifest.voters.is_empty())
        {
            return Err(ioe("snapshot contains a job outside this voting group"));
        }
        let mut db = self.0.db();
        let tx = db.transaction_with_behavior(Immediate).map_err(ioe)?;
        tx.execute("DELETE FROM assignments", []).map_err(ioe)?;
        for (i, a) in image.assignments.iter().enumerate() {
            a.insert(&tx, i as u64)?;
        }
        if !image.cluster_jobs.is_empty() {
            tx.pragma_update(None, "user_version", 2).map_err(ioe)?;
        }
        crate::cluster::store::restore(&tx, &image.cluster_jobs).map_err(ioe)?;
        Store::put(&tx, "applied", &meta.last_log_id)?;
        Store::put(&tx, "membership", &meta.last_membership)?;
        Store::put(
            &tx,
            "snapshot",
            &Saved {
                meta: meta.clone(),
                data: snapshot,
            },
        )?;
        tx.commit().map_err(ioe)?;
        self.1.notify_one();
        Ok(())
    }

    async fn get_current_snapshot(
        &mut self,
    ) -> Result<Option<SnapshotOf<Cfg, Vec<u8>>>, io::Error> {
        let saved: Option<Saved> = Store::get(&self.0.db(), "snapshot")?;
        Ok(saved.map(|s| SnapshotOf::<Cfg, Vec<u8>> {
            meta: s.meta,
            snapshot: s.data,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openraft::{
        StorageError,
        testing::log::{StoreBuilder, Suite},
    };
    use tempfile::TempDir;

    struct Builder;
    impl StoreBuilder<Cfg, Store, Machine, TempDir> for Builder {
        async fn build(&self) -> Result<(TempDir, Store, Machine), StorageError<Cfg>> {
            let dir = TempDir::new().unwrap();
            let store = Store::open(&dir.path().canonicalize().unwrap().join("m.db"), "m").unwrap();
            Ok((dir, store.clone(), Machine(store, Arc::default())))
        }
    }

    #[test]
    fn legacy_assignments_keep_dispatch_state_and_have_no_queue() -> Result<()> {
        let dir = TempDir::new()?;
        let path = dir.path().canonicalize()?.join("legacy.db");
        let db = Connection::open(&path)?;
        db.execute_batch(SCHEMA)?;
        db.execute_batch(
            "INSERT INTO assignments VALUES ('a','t1','device','g','[]',1,'ctl',1);
             INSERT INTO assignments VALUES ('b','t2','device','g','[]',2,'ctl',2);
             INSERT INTO dispatched VALUES ('a','launched',1);",
        )?;
        drop(db);
        for _ in 0..2 {
            let store = Store::open(&path, "m")?;
            let tasks = store.undispatched("device")?;
            assert_eq!(tasks.len(), 1);
            assert_eq!(tasks[0].attempt, "b");
            assert!(tasks[0].queue.is_none());
        }
        let path = dir.path().canonicalize()?.join("future.db");
        let db = Connection::open(&path)?;
        db.pragma_update(None, "user_version", 42)?;
        assert!(Store::open(&path, "m").is_err());
        assert_eq!(
            db.query_row("SELECT count(*) FROM sqlite_master", [], |r| r
                .get::<_, usize>(0))?,
            0
        );
        Ok(())
    }

    #[tokio::test]
    async fn a_worker_sees_an_assignment_only_once_it_is_applied() {
        use crate::consensus::Peer;
        use openraft::{
            impls::{Entry, LogId, leader_id_adv::LeaderId},
            storage::IOFlushed,
        };
        let dir = TempDir::new().unwrap();
        let mut store = Store::open(&dir.path().canonicalize().unwrap().join("m.db"), "m").unwrap();
        let a = Assignment {
            task: "t".into(),
            attempt: "a1".into(),
            device: "dev".into(),
            grant: "g".into(),
            args: vec![],
            priority: 0,
            by: "ctl".into(),
            queue: None,
        };
        let entry = Entry {
            log_id: LogId::new(
                LeaderId {
                    term: 1,
                    node_id: Peer("ctl".into()),
                },
                1,
            ),
            payload: EntryPayload::Normal(Command::Assign(a.clone())),
        };
        // Replicated to this follower but not yet committed.
        store
            .append([entry.clone()], IOFlushed::noop())
            .await
            .unwrap();
        assert!(store.undispatched("dev").unwrap().is_empty());
        // Committed entries reach the state machine through apply.
        use futures_util::FutureExt;
        let ready: Arc<tokio::sync::Notify> = Arc::default();
        let mut machine = Machine(store.clone(), ready.clone());
        assert!(ready.notified().now_or_never().is_none());
        machine
            .apply(futures_util::stream::iter([Ok((entry.clone(), None))]))
            .await
            .unwrap();
        assert!(ready.notified().now_or_never().is_some());
        assert_eq!(store.undispatched("dev").unwrap(), std::slice::from_ref(&a));
        assert!(store.undispatched("other").unwrap().is_empty());
        store.mark("a1", "accepted").unwrap();
        assert!(store.undispatched("dev").unwrap().is_empty());
        // Applying the same attempt again, e.g. after a restart, changes nothing.
        machine
            .apply(futures_util::stream::iter([Ok((entry, None))]))
            .await
            .unwrap();
        assert_eq!(store.assignments().unwrap().len(), 1);
        assert!(ready.notified().now_or_never().is_none());
    }

    #[tokio::test]
    async fn storage_meets_the_openraft_contract() {
        Suite::test_all(Builder).await.unwrap();
    }
}
