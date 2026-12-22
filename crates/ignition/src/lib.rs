//! Local, persistent jobs for trusted Unix programs. No shell interpolation.
mod logs;
mod metrics;
mod supervisor;
mod wake;

use anyhow::{Context, Result, ensure};
pub use logs::DEFAULT_LOG_BYTES;
pub use metrics::Metrics;
use nix::{libc, unistd::Uid};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use serde::Serialize;
use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io,
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
pub use supervisor::{Spec, launch, supervise};

pub struct Store {
    db: Connection,
    root: PathBuf,
    on_exit: Option<std::sync::Arc<dyn Fn(String) + Send + Sync>>,
}

#[derive(Debug, Serialize)]
pub struct Job {
    pub id: String,
    pub state: String,
    pub revision: i64,
    pub pid: Option<u32>,
    pub supervisor_pid: u32,
    pub created_ms: i64,
    pub updated_ms: i64,
    pub exit_code: Option<i32>,
    pub signal: Option<i32>,
    pub detail: Option<String>,
    pub stdout_dropped_bytes: Option<u64>,
    pub stderr_dropped_bytes: Option<u64>,
    #[serde(flatten)]
    pub metrics: Metrics,
    #[serde(skip)]
    fingerprint: String,
}

#[derive(Debug, Serialize)]
pub struct Event {
    pub revision: i64,
    pub state: String,
    pub at_ms: i64,
}

impl Job {
    pub fn active(&self) -> bool {
        matches!(self.state.as_str(), "starting" | "running")
    }

    /// Used only to reconstruct a launch fingerprint after the binary path
    /// changed. This observation never authorizes signalling a stored PID.
    pub fn executable(&self) -> Option<PathBuf> {
        let pid = self.pid?;
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::ffi::OsStrExt;
            let mut path = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
            // SAFETY: proc_pidpath writes at most the supplied buffer size.
            let n = unsafe {
                libc::proc_pidpath(
                    pid.try_into().ok()?,
                    path.as_mut_ptr().cast(),
                    path.len() as u32,
                )
            };
            if n <= 0 {
                return None;
            }
            let name = path.split(|&b| b == 0).next()?;
            Some(PathBuf::from(std::ffi::OsStr::from_bytes(name)))
        }
        #[cfg(not(target_os = "macos"))]
        {
            fs::read_link(format!("/proc/{pid}/exe")).ok()
        }
    }

    fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            state: row.get("state")?,
            revision: row.get("revision")?,
            pid: row.get("pid")?,
            supervisor_pid: row.get("supervisor_pid")?,
            created_ms: row.get("created_ms")?,
            updated_ms: row.get("updated_ms")?,
            exit_code: row.get("exit_code")?,
            signal: row.get("signal")?,
            detail: row.get("detail")?,
            stdout_dropped_bytes: row.get("stdout_dropped_bytes")?,
            stderr_dropped_bytes: row.get("stderr_dropped_bytes")?,
            metrics: Metrics::from_row(row)?,
            fingerprint: row.get("fingerprint")?,
        })
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn directory(path: &Path) -> Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_dir()
            && meta.uid() == Uid::effective().as_raw()
            && meta.permissions().mode() & 0o077 == 0,
        "expected private directory (mode 0700): {}",
        path.display()
    );
    Ok(())
}

fn open_job_file(path: PathBuf) -> io::Result<File> {
    let file = OpenOptions::new()
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .create(true)
        .append(true)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a regular file",
        ));
    }
    Ok(file)
}

fn read_job_file(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .read(true)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a regular file",
        ));
    }
    Ok(file)
}

fn try_claim(path: &Path) -> Result<Option<File>> {
    let lock = open_job_file(path.join("supervisor.lock"))?;
    match lock.try_lock() {
        Ok(()) => Ok(Some(lock)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e.into()),
    }
}

fn schema_version(db: &Connection) -> Result<i64> {
    let versioned: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='ignition_schema')",
        [],
        |row| row.get(0),
    )?;
    if !versioned {
        return Ok(0);
    }
    Ok(
        db.query_row("SELECT max(version) FROM ignition_schema", [], |row| {
            row.get(0)
        })?,
    )
}

impl Store {
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let root = std::path::absolute(root)?;
        directory(&root)?;
        directory(&root.join("jobs"))?;
        let root = root.canonicalize()?;
        let database = root.join("state.db");
        if !database.try_exists()? {
            open_job_file(database.clone())?;
        }
        ensure!(
            fs::symlink_metadata(&database)?.is_file(),
            "invalid state.db"
        );
        let mut db = Connection::open_with_flags(
            database,
            OpenFlags::default() | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.pragma_update(None, "foreign_keys", "ON")?;
        if schema_version(&db)? != 2 {
            // Another process may have finished setup while we waited for the write lock.
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            match schema_version(&tx)? {
                0 => tx.execute_batch(include_str!("schema.sql"))?,
                1 => {
                    tx.execute_batch(include_str!("migrate_v1.sql"))?;
                    tx.execute_batch(include_str!("schema.sql"))?;
                }
                2 => {}
                version => anyhow::bail!("unsupported Ignition schema version {version}"),
            }
            tx.commit()?;
        }
        Ok(Self {
            db,
            root,
            on_exit: None,
        })
    }

    /// Receive a hint from the reaper of each new supervisor launched through
    /// this handle. A replay or restart can miss the hint. Always recheck status.
    pub fn with_exit_hook(mut self, hook: impl Fn(String) + Send + Sync + 'static) -> Self {
        self.on_exit = Some(std::sync::Arc::new(hook));
        self
    }

    fn path(&self, id: &str) -> Result<PathBuf> {
        ensure!(
            (1..=64).contains(&id.len())
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
            "invalid job id"
        );
        // Keep distinct case-sensitive IDs on case-insensitive volumes.
        let mut key = String::new();
        for ch in id.chars() {
            if ch.is_ascii_uppercase() {
                key.push('~');
            }
            key.push(ch);
        }
        Ok(self.root.join("jobs").join(key))
    }

    fn lookup(&self, id: &str) -> Result<Option<Job>> {
        Ok(self
            .db
            .query_row("SELECT * FROM jobs WHERE id=?1", [id], Job::from_row)
            .optional()?)
    }

    pub fn status(&self, id: &str) -> Result<Job> {
        let path = self.path(id)?;
        let job = self.lookup(id)?.context("job not found")?;
        if job.active() {
            directory(&path)?;
            if let Some(guard) = try_claim(&path)? {
                return self.after_supervisor(id, guard);
            }
        }
        Ok(job)
    }

    /// Block on the supervisor's lifetime lock without polling SQLite.
    pub fn wait(&self, id: &str) -> Result<Job> {
        let path = self.path(id)?;
        let job = self.lookup(id)?.context("job not found")?;
        if !job.active() {
            return Ok(job);
        }
        directory(&path)?;
        let guard = open_job_file(path.join("supervisor.lock"))?;
        guard.lock()?;
        self.after_supervisor(id, guard)
    }

    fn after_supervisor(&self, id: &str, _guard: File) -> Result<Job> {
        // A normal exit can commit between lookup and acquiring the lock.
        // If no final record was committed, never signal a PID read from disk.
        let job = self.lookup(id)?.context("job not found")?;
        if !job.active() {
            return Ok(job);
        }
        self.db.execute(
            "UPDATE jobs SET state='unknown',revision=revision+1,
            detail='supervisor unavailable',updated_ms=?2
            WHERE id=?1 AND state IN ('starting','running')",
            params![id, now_ms()],
        )?;
        self.lookup(id)?.context("job not found")
    }

    /// Sample the running program only when asked. No background DB heartbeats.
    pub fn inspect(&self, id: &str) -> Result<Job> {
        let mut job = self.status(id)?;
        if job.active()
            && let Some(pid) = job.pid
        {
            job.metrics = Metrics::live(pid, job.updated_ms, &self.path(id)?);
            // The process could have exited during the sample. Prefer its final record.
            let current = self.status(id)?;
            if !current.active() {
                return Ok(current);
            }
        }
        Ok(job)
    }

    /// Reconcile unfinished entries at Worker startup, without scanning history.
    pub fn reconcile(&self) -> Result<()> {
        let mut stmt = self
            .db
            .prepare("SELECT id FROM jobs WHERE state IN ('starting','running')")?;
        let ids = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(stmt);
        for id in ids {
            self.status(&id)?;
        }
        Ok(())
    }

    pub fn events(&self, id: &str) -> Result<Vec<Event>> {
        self.status(id)?;
        let mut stmt = self.db.prepare(
            "SELECT revision,state,at_ms FROM job_events WHERE job_id=?1 ORDER BY revision",
        )?;
        Ok(stmt
            .query_map([id], |row| {
                Ok(Event {
                    revision: row.get(0)?,
                    state: row.get(1)?,
                    at_ms: row.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn list(&self) -> Result<Vec<Job>> {
        self.reconcile()?;
        let mut stmt = self
            .db
            .prepare("SELECT * FROM jobs ORDER BY created_ms DESC,id")?;
        Ok(stmt
            .query_map([], Job::from_row)?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn cancel(&self, id: &str) -> Result<Job> {
        let job = self.status(id)?;
        if job.active() {
            let path = self.path(id)?;
            open_job_file(path.join("cancel"))?;
            wake::notify(&path);
        }
        Ok(job)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn journal_and_current_state_commit_together() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut store = Store::open(dir.path().join("store"))?;
        store.db.execute(
            "INSERT INTO jobs(id,fingerprint,state,supervisor_pid,created_ms,updated_ms)
            VALUES ('ab','example','starting',42,1,1)",
            [],
        )?;
        let tx = store.db.transaction()?;
        tx.execute(
            "UPDATE jobs SET revision=2,state='running' WHERE id='ab'",
            [],
        )?;
        tx.rollback()?;
        assert_eq!(store.lookup("ab")?.unwrap().revision, 1);
        let count: i64 = store
            .db
            .query_row("SELECT count(*) FROM job_events", [], |r| r.get(0))?;
        assert_eq!(count, 1);
        Ok(())
    }

    #[test]
    fn paths_are_distinct_even_on_case_insensitive_volumes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::open(dir.path().join("store"))?;
        directory(&store.path("Sample")?)?;
        assert!(!store.path("sample")?.exists());
        assert!(store.path("../Sample").is_err());
        Ok(())
    }
}
