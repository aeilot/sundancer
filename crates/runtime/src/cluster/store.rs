//! Only cluster_jobs belongs to the replicated state machine. Worker pins,
//! source arguments, file permissions and cancellation fences are local.
use super::*;
use crate::{Refusal, ledger::private_dir};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use std::{
    fs,
    os::unix::fs::OpenOptionsExt,
    path::Path,
    sync::{Mutex, MutexGuard},
    time::Duration,
};

pub(crate) const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS cluster_jobs(
        mission TEXT NOT NULL, owner TEXT NOT NULL, name TEXT NOT NULL,
        active INTEGER NOT NULL, body TEXT NOT NULL,
        PRIMARY KEY(mission, owner, name)
    ) STRICT;
    CREATE INDEX IF NOT EXISTS cluster_active ON cluster_jobs(active);
";

const PRIVATE: &str = "
    CREATE TABLE IF NOT EXISTS cluster_pins(
        mission TEXT NOT NULL, owner TEXT NOT NULL, name TEXT NOT NULL,
        payload TEXT NOT NULL, PRIMARY KEY(mission,owner,name)
    ) STRICT;
    CREATE TABLE IF NOT EXISTS cluster_fences(
        attempt TEXT PRIMARY KEY
    ) STRICT;
    CREATE TABLE IF NOT EXISTS cluster_readers(
        grant_id TEXT NOT NULL, reader TEXT NOT NULL, revision INTEGER NOT NULL,
        PRIMARY KEY(grant_id,reader)
    ) STRICT;
    CREATE TABLE IF NOT EXISTS cluster_collections(
        mission TEXT NOT NULL, owner TEXT NOT NULL, name TEXT NOT NULL,
        attempt TEXT NOT NULL, output TEXT NOT NULL, digest TEXT NOT NULL,
        verified_ms INTEGER NOT NULL,
        PRIMARY KEY(mission,owner,name,attempt,output)
    ) STRICT;
    CREATE TABLE IF NOT EXISTS cluster_clock(id INTEGER PRIMARY KEY, tick INTEGER NOT NULL) STRICT;
    INSERT OR IGNORE INTO cluster_clock VALUES(1,0);
    PRAGMA user_version=1;
";

pub(crate) struct Local {
    db: Mutex<Connection>,
    pub wake: tokio::sync::Notify,
    pub execution: Mutex<()>,
    pub(super) confirmations: worker::Confirmations,
}

impl Local {
    pub fn open(home: &Path) -> Result<Self> {
        let root = home.join("runtime");
        private_dir(&root)?;
        let path = root.canonicalize()?.join("cluster.sqlite3");
        fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&path)?;
        ensure!(
            fs::symlink_metadata(&path)?.is_file(),
            "invalid cluster database"
        );
        let mut db = Connection::open_with_flags(
            path,
            OpenFlags::default() | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "FULL")?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        ensure!(
            (0..=1).contains(&version),
            "unsupported cluster database version"
        );
        tx.execute_batch(SCHEMA)?;
        tx.execute_batch(PRIVATE)?;
        tx.commit()?;
        Ok(Self {
            db: Mutex::new(db),
            wake: Default::default(),
            execution: Mutex::new(()),
            confirmations: Default::default(),
        })
    }

    pub fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn write(&self, change: &Change) -> Result<bool> {
        let mut db = self.db();
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let sequence: u64 = tx.query_row(
            "UPDATE cluster_clock SET tick=tick+1 WHERE id=1 RETURNING tick",
            [],
            |r| r.get(0),
        )?;
        let changed = apply(&tx, change, sequence)?;
        tx.commit()?;
        Ok(changed)
    }

    pub(super) fn pin(&self, pin: &Pin) -> Result<Pin> {
        let key = &pin.manifest.key;
        let db = self.db();
        db.execute(
            "INSERT OR IGNORE INTO cluster_pins VALUES(?1,?2,?3,?4)",
            params![key.mission, key.by, key.id, serde_json::to_string(pin)?],
        )?;
        let existing = lookup_pin(&db, key)?.ok_or(Refusal("NOT_FOUND"))?;
        ensure!(
            existing.manifest.digest == pin.manifest.digest
                && existing.manifest.voters == pin.manifest.voters,
            Refusal("CONFLICT")
        );
        Ok(existing)
    }

    pub(super) fn pinned(&self, key: &Key) -> Result<Pin> {
        lookup_pin(&self.db(), key)?.ok_or_else(|| Refusal("NOT_FOUND").into())
    }

    pub fn fence(&self, attempt: &str) -> Result<()> {
        self.db()
            .execute("INSERT OR IGNORE INTO cluster_fences VALUES(?1)", [attempt])?;
        Ok(())
    }

    pub fn fenced(&self, attempt: &str) -> Result<bool> {
        Ok(self.db().query_row(
            "SELECT EXISTS(SELECT 1 FROM cluster_fences WHERE attempt=?1)",
            [attempt],
            |r| r.get(0),
        )?)
    }

    pub fn set_reader(&self, grant: &str, reader: &str, revision: Option<u64>) -> Result<()> {
        if let Some(rev) = revision {
            self.db().execute(
                "INSERT OR REPLACE INTO cluster_readers VALUES(?1,?2,?3)",
                params![grant, reader, rev],
            )?;
        } else {
            self.db().execute(
                "DELETE FROM cluster_readers WHERE grant_id=?1 AND reader=?2",
                params![grant, reader],
            )?;
        }
        Ok(())
    }

    pub fn can_read(&self, grant: &str, reader: &str, revision: u64) -> Result<bool> {
        Ok(self.db().query_row("SELECT EXISTS(SELECT 1 FROM cluster_readers WHERE grant_id=?1 AND reader=?2 AND revision=?3)",
            params![grant,reader,revision],|r|r.get(0))?)
    }

    // These are local delivery receipts, not additional replicas. Do not
    // persist destination paths or imply a saved file still exists today.
    pub(super) fn collected(&self, location: &worker::Location) -> Result<()> {
        let key = &location.result.key;
        let item = &location.artifact;
        self.db().execute(
            "INSERT OR REPLACE INTO cluster_collections VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![
                key.mission,
                key.by,
                key.id,
                location.attempt,
                item.name,
                item.digest,
                now_ms()
            ],
        )?;
        Ok(())
    }

    pub(super) fn collections(&self, key: &Key) -> Result<Collections> {
        let db = self.db();
        let mut query = db.prepare(
            "SELECT attempt,output,digest,verified_ms FROM cluster_collections
             WHERE mission=?1 AND owner=?2 AND name=?3",
        )?;
        let mut receipts = Collections::new();
        let mut rows = query.query(params![key.mission, key.by, key.id])?;
        while let Some(row) = rows.next()? {
            receipts.insert((row.get(0)?, row.get(1)?, row.get(2)?), row.get(3)?);
        }
        Ok(receipts)
    }
}

pub(super) type Collections = BTreeMap<(String, String, String), i64>;

fn lookup_pin(db: &Connection, key: &Key) -> Result<Option<Pin>> {
    let raw: Option<String> = db
        .query_row(
            "SELECT payload FROM cluster_pins WHERE mission=?1 AND owner=?2 AND name=?3",
            params![key.mission, key.by, key.id],
            |r| r.get(0),
        )
        .optional()?;
    raw.map(|text| Ok(serde_json::from_str(&text)?)).transpose()
}

pub(crate) fn has_jobs(db: &Connection, mission: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM cluster_jobs WHERE mission=?1)",
        [mission],
        |row| row.get(0),
    )?)
}

pub(crate) fn get(db: &Connection, key: &Key) -> Result<Option<Job>> {
    let raw: Option<String> = db
        .query_row(
            "SELECT body FROM cluster_jobs WHERE mission=?1 AND owner=?2 AND name=?3",
            params![key.mission, key.by, key.id],
            |r| r.get(0),
        )
        .optional()?;
    raw.map(|text| Ok(serde_json::from_str(&text)?)).transpose()
}

pub(crate) fn jobs(db: &Connection, active: bool, mission: Option<&str>) -> Result<Vec<Job>> {
    let sql = if active {
        "SELECT body FROM cluster_jobs WHERE active=1 AND (?1 IS NULL OR mission=?1) ORDER BY mission,owner,name"
    } else {
        "SELECT body FROM cluster_jobs WHERE ?1 IS NULL OR mission=?1 ORDER BY mission,owner,name"
    };
    let mut stmt = db.prepare(sql)?;
    let mut rows = stmt.query([mission])?;
    let mut jobs = vec![];
    while let Some(row) = rows.next()? {
        jobs.push(serde_json::from_str(&row.get::<_, String>(0)?)?);
    }
    Ok(jobs)
}

/// Read only a bounded page into memory. Apply visibility before pagination
/// so a revoked reader cannot infer hidden rows from the offset.
pub(super) struct View<'a> {
    pub dev: &'a Device,
    pub mission: Option<&'a str>,
    pub by: Option<&'a str>,
    pub offset: usize,
    pub limit: usize,
    pub recent: bool,
}

impl View<'_> {
    pub fn page(&self, db: &Connection) -> Result<Vec<Value>> {
        let sort = if self.recent {
            "$.updated_ms"
        } else {
            "$.manifest.created_ms"
        };
        let mut stmt = db.prepare(
            "SELECT body FROM cluster_jobs WHERE (?1 IS NULL OR mission=?1) AND (?2 IS NULL OR owner=?2)
             ORDER BY json_extract(body,?3) DESC, mission, owner, name"
        )?;
        let mut rows = stmt.query(params![self.mission, self.by, sort])?;
        let mut page = vec![];
        let mut skip = self.offset;
        let me = self.dev.id().to_string();
        let members = self.dev.roster()?.members;
        while let Some(row) = rows.next()? {
            let job: Job = serde_json::from_str(&row.get::<_, String>(0)?)?;
            let m = &job.manifest;
            if !m.may_read(&me)
                || [&me, &m.key.by].into_iter().any(|id| {
                    !members
                        .get(id)
                        .is_some_and(|rev| m.access.get(id) == Some(rev))
                })
            {
                continue;
            }
            if skip > 0 {
                skip -= 1;
                continue;
            }
            page.push(job.summary());
            if page.len() >= self.limit {
                break;
            }
        }
        Ok(page)
    }
}

fn save(db: &Connection, job: &Job) -> Result<()> {
    let k = &job.manifest.key;
    db.execute(
        "INSERT OR REPLACE INTO cluster_jobs VALUES(?1,?2,?3,?4,?5)",
        params![
            k.mission,
            k.by,
            k.id,
            !job.terminal(),
            serde_json::to_string(job)?
        ],
    )?;
    Ok(())
}

pub(crate) fn apply(db: &Connection, change: &Change, sequence: u64) -> Result<bool> {
    let job = match (get(db, change.key())?, change) {
        (None, Change::Submit(manifest)) if manifest.validate().is_ok() => {
            Job::new(manifest.clone())
        }
        (Some(mut job), _) => {
            if !job.apply(change, sequence) {
                return Ok(false);
            }
            job
        }
        _ => return Ok(false),
    };
    save(db, &job)?;
    Ok(true)
}

pub(crate) fn restore(db: &Connection, rows: &[Job]) -> Result<()> {
    let mut seen = BTreeSet::new();
    for job in rows {
        job.validate()?;
        ensure!(seen.insert(&job.manifest.key), "duplicate job in snapshot");
    }
    db.execute("DELETE FROM cluster_jobs", [])?;
    for job in rows {
        save(db, job)?;
    }
    Ok(())
}
