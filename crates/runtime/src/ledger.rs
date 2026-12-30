//! Local authorization records. A worker issues grants through local approval
//! or an explicit delegation. A task request cannot widen an existing grant.
use crate::Refusal;
use anyhow::{Context, Result, bail, ensure};
use nix::libc;
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior::Immediate, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    time::Duration,
};
use sundancer_beacon::{Device, EndpointId, now_ms};
use sundancer_strata::{Entry as StrataEntry, Strata};

pub const MAX_SCRIPT: u64 = 16 * 1024 * 1024;
pub const MAX_ARTIFACTS: usize = 64;
pub const MAX_TTL: u64 = 30 * 24 * 3600;
const MAX_CHOICES: usize = 64;
const MAX_ARGS: usize = 32;

/// One positional argument a remote device may choose.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ArgRule {
    Choice(Vec<String>),
    Range(i64, i64),
}

impl ArgRule {
    pub(crate) fn admit_all(rules: &[Self], args: &[String]) -> bool {
        args.len() == rules.len() && rules.iter().zip(args).all(|(r, a)| r.admits(a))
    }

    /// `a,b,c` lists exact values. `1..5` is an inclusive integer range.
    pub fn parse(text: &str) -> Result<Self> {
        if let Some((lo, hi)) = text.split_once("..")
            && let (Ok(lo), Ok(hi)) = (lo.parse::<i64>(), hi.parse::<i64>())
        {
            ensure!(lo <= hi, "empty range {text}");
            return Ok(Self::Range(lo, hi));
        }
        let values: Vec<String> = text.split(',').map(str::to_owned).collect();
        let rule = Self::Choice(values);
        rule.validate()?;
        Ok(rule)
    }

    fn validate(&self) -> Result<()> {
        match self {
            Self::Range(lo, hi) => ensure!(lo <= hi, "empty range"),
            Self::Choice(values) => {
                ensure!(
                    (1..=MAX_CHOICES).contains(&values.len()),
                    "a choice needs 1 to {MAX_CHOICES} values"
                );
                for (i, value) in values.iter().enumerate() {
                    ensure!(
                        (1..=256).contains(&value.len()) && !value.contains('\0'),
                        "invalid choice value"
                    );
                    ensure!(!values[..i].contains(value), "duplicate choice {value}");
                }
            }
        }
        Ok(())
    }

    pub(crate) fn admits(&self, value: &str) -> bool {
        match self {
            Self::Choice(values) => values.iter().any(|v| v == value),
            // Canonical decimal only, so "05" and "+5" cannot alias "5".
            Self::Range(lo, hi) => value
                .parse::<i64>()
                .is_ok_and(|n| (lo..=hi).contains(&&n) && n.to_string() == value),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Grant {
    pub id: String,
    pub peer: String,
    pub member_rev: u64,
    pub mission: String,
    pub interpreter: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub execution: Option<crate::execution::Target>,
    pub script: String,
    pub digest: String,
    pub args: Vec<ArgRule>,
    pub timeout_secs: Option<u64>,
    pub created_ms: i64,
    pub expires_ms: i64,
    pub revoked_ms: Option<i64>,
    /// Strata snapshot materialized for each attempt, and the entry to run.
    pub snapshot: Option<String>,
    pub run: Option<String>,
    /// Local admission pool. Pools without a configured limit admit at once.
    pub pool: String,
    pub outputs: Vec<String>,
    pub max_runs: Option<u32>,
    #[serde(skip_serializing_if = "crate::inputs::Policy::is_empty")]
    pub file_policy: crate::inputs::Policy,
}

fn from_json<T: serde::de::DeserializeOwned>(
    row: &rusqlite::Row<'_>,
    col: &str,
) -> rusqlite::Result<T> {
    serde_json::from_str(&row.get::<_, String>(col)?).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, e.into())
    })
}

impl Grant {
    // Script paths are absolute, review/... or snapshot IDs. A separate
    // namespace preserves the on-disk schema and the immutable argv digest.
    pub(crate) fn command_path(&self) -> Option<&str> {
        self.script.strip_prefix("command:")
    }
    pub fn executable(&self) -> Option<&str> {
        self.command_path().or(self.interpreter.as_deref())
    }

    fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        let args: String = row.get("args")?;
        Ok(Self {
            id: row.get("id")?,
            peer: row.get("peer")?,
            member_rev: row.get("member_rev")?,
            mission: row.get("mission")?,
            interpreter: row.get("interpreter")?,
            execution: row
                .get::<_, Option<String>>("execution")?
                .map(|text| serde_json::from_str(&text))
                .transpose()
                .map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(
                        0,
                        rusqlite::types::Type::Text,
                        e.into(),
                    )
                })?,
            script: row.get("script")?,
            digest: row.get("digest")?,
            args: serde_json::from_str(&args).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, e.into())
            })?,
            timeout_secs: row.get("timeout_secs")?,
            created_ms: row.get("created_ms")?,
            expires_ms: row.get("expires_ms")?,
            revoked_ms: row.get("revoked_ms")?,
            snapshot: row.get("snapshot")?,
            run: row.get("run")?,
            pool: row.get("pool")?,
            outputs: serde_json::from_str(&row.get::<_, String>("outputs")?).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, e.into())
            })?,
            max_runs: row.get("max_runs")?,
            file_policy: from_json(row, "file_policy")?,
        })
    }

    pub fn admits(&self, args: &[String]) -> bool {
        ArgRule::admit_all(&self.args, args)
    }
}

/// What a grant runs.
pub enum Program {
    /// A single script, copied when approved.
    Script(PathBuf),
    /// A reviewed source buffer. The caller cannot supply a destination path.
    Source(String),
    /// An entry of a Strata snapshot; the whole snapshot is the input view.
    Snapshot { snapshot: String, run: String },
}

/// Locally reviewed, immutable authorization. Preparing reads the script or
/// snapshot but never copies a file or grants the controller any access.
pub struct GrantPreview(Grant, Option<String>);

impl GrantPreview {
    pub(crate) fn fixed_command(mut self, path: &Path) -> Result<Self> {
        ensure!(
            path.is_absolute() && self.1.is_some() && self.0.interpreter.is_none(),
            "invalid command"
        );
        self.0.script = format!("command:{}", path.to_str().context("non UTF-8 executable")?);
        Ok(self)
    }

    pub(crate) fn with_interpreter_for(
        mut self,
        target: crate::execution::Target,
        script: crate::review::Script,
    ) -> Result<Self> {
        self.0
            .interpreter
            .get_or_insert_with(|| script.executable.to_string());
        self.in_guest(target)
    }

    /// Container bindings are added only on the authorizing device.
    pub fn in_guest(mut self, target: crate::execution::Target) -> Result<Self> {
        ensure!(
            self.0.snapshot.is_none(),
            "Guest execution accepts reviewed single-file scripts only"
        );
        ensure!(
            self.0.interpreter.is_some(),
            "choose the interpreter inside the container"
        );
        ensure!(
            !self.0.outputs.is_empty(),
            "list the files permitted to leave the container"
        );
        ensure!(
            self.0.timeout_secs.is_none_or(|s| s <= 86400),
            "container timeout must be at most 86400 seconds"
        );
        self.0.timeout_secs.get_or_insert(3600);
        target.verify()?;
        self.0.execution = Some(target);
        Ok(self)
    }

    /// Only a local grant preview can add explicit pipeline transfer permissions.
    pub fn with_file_policy(mut self, dev: &Device, policy: crate::inputs::Policy) -> Result<Self> {
        policy.validate(dev, &self.0)?;
        self.0.file_policy = policy;
        Ok(self)
    }

    pub fn details(&self) -> &Grant {
        &self.0
    }
}

pub struct NewGrant {
    pub id: Option<String>,
    pub peer: EndpointId,
    pub mission: String,
    pub program: Program,
    pub pool: Option<String>,
    pub interpreter: Option<PathBuf>,
    pub args: Vec<ArgRule>,
    pub timeout_secs: Option<u64>,
    pub ttl_secs: u64,
    pub outputs: Vec<String>,
    pub max_runs: Option<u32>,
}

pub struct Attempt {
    pub peer: String,
    pub mission: String,
    pub attempt: String,
    pub task: String,
    pub grant_id: String,
    pub args: Vec<String>,
    pub job: String,
    pub collected: bool,
    pub priority: i64,
    pub phase: String,
    pub inputs: Option<String>,
    pub bound_inputs: Vec<crate::inputs::Binding>,
    pub queue: Option<crate::OfflineQueue>,
}

impl Attempt {
    fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        let args: String = row.get("args")?;
        Ok(Self {
            peer: row.get("peer")?,
            mission: row.get("mission")?,
            attempt: row.get("attempt")?,
            task: row.get("task")?,
            grant_id: row.get("grant_id")?,
            args: serde_json::from_str(&args).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, e.into())
            })?,
            job: row.get("job")?,
            collected: row.get("collected")?,
            priority: row.get("priority")?,
            phase: row.get("phase")?,
            inputs: row.get("inputs")?,
            bound_inputs: from_json(row, "bound_inputs")?,
            queue: crate::OfflineQueue::read(row)?,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub artifact_id: String,
    pub name: String,
    pub size: u64,
    pub digest: String,
}

/// Opaque identifiers: 1 to 64 ASCII letters, digits, `_` or `-`.
pub fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

/// Result file names are reproduced on the receiving device. Keep them flat.
pub fn valid_name(name: &str) -> bool {
    (1..=128).contains(&name.len())
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn hex(bytes: impl AsRef<[u8]>) -> String {
    bytes.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn private_dir(path: &Path) -> Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_dir() && meta.uid() == nix::unistd::Uid::effective().as_raw(),
        "expected a private directory: {}",
        path.display()
    );
    Ok(())
}

pub(crate) fn open_nofollow(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    Ok(file)
}

pub(crate) fn digest_reader(mut reader: impl Read, limit: u64) -> Result<(String, u64)> {
    let mut hash = Sha256::new();
    let mut total = 0u64;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        ensure!(total <= limit, "file exceeds {limit} bytes");
        hash.update(&buf[..n]);
    }
    Ok((hex(hash.finalize()), total))
}

pub struct Ledger {
    pub(crate) db: Connection,
    root: PathBuf,
}

#[derive(Clone, Copy, PartialEq)]
enum Access {
    Normal,
    WorkerStartup,
    Inbox,
    Shutdown,
}

// Bursts of short admissions and completions often hold a write lock
// for less than a millisecond. Back off on longer transactions.
fn lock_delay(prior: i32) -> Option<Duration> {
    Some(match prior {
        0..8 => Duration::from_micros(250),
        8..16 => Duration::from_millis(1),
        16..25 => Duration::from_millis(10),
        25..74 => Duration::from_millis(100),
        _ => return None,
    })
}

fn retry_writer(prior: i32) -> bool {
    let Some(delay) = lock_delay(prior) else {
        return false;
    };
    std::thread::sleep(delay);
    true
}

impl Ledger {
    /// Check a managed worker under its current schema. Only its replacement
    /// may migrate the database, after taking the listener lease.
    pub fn stop_for_restart(
        home: &Path,
        store: &sundancer_ignition::Store,
        stop: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        Self::connect(home, Access::Shutdown)?.restart_idle_worker(store, stop)
    }

    /// Hold the writer lock while an idle worker shuts down so a new
    /// admission or delegated model call cannot slip past the activity check.
    /// The callback must not write this ledger or wait for a new worker.
    pub fn restart_idle_worker(
        &mut self,
        store: &sundancer_ignition::Store,
        stop: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let tx = self.db.transaction_with_behavior(Immediate)?;
        let pending: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM attempts WHERE phase='queued')
             OR EXISTS(SELECT 1 FROM agent_calls WHERE outcome IS NULL AND deadline_ms>=?1)",
            [now_ms()],
            |r| r.get(0),
        )?;
        ensure!(
            !pending,
            "worker has queued tasks or an active agent call. Wait for them to finish before restarting"
        );
        {
            let mut stmt = tx.prepare("SELECT job FROM attempts WHERE phase='launched'")?;
            for job in stmt.query_map([], |r| r.get::<_, String>(0))? {
                ensure!(
                    !store.status(&job?)?.active(),
                    "worker has active tasks. Wait for them to finish before restarting"
                );
            }
        }
        stop()?;
        tx.commit()?;
        Ok(())
    }

    pub fn open(home: &Path) -> Result<Self> {
        Self::connect(home, Access::Normal)
    }

    /// Called by serve while holding the listener lease, before advertising readiness.
    pub(super) fn prepare_worker(home: &Path) -> Result<()> {
        Self::connect(home, Access::WorkerStartup)?;
        Ok(())
    }

    pub(crate) fn inbox(home: &Path) -> Result<Connection> {
        let ledger = Self::connect(home, Access::Inbox)?;
        ledger.db.pragma_update(None, "query_only", "ON")?;
        Ok(ledger.db)
    }

    fn connect(home: &Path, access: Access) -> Result<Self> {
        let root = home.join("runtime");
        private_dir(&root)?;
        // macOS temporary homes often start at /var, an alias of /private/var.
        // Resolve parent aliases before asking SQLite to reject symlinks.
        let root = root.canonicalize()?;
        private_dir(&root.join("scripts"))?;
        private_dir(&root.join("attempts"))?;
        let path = root.join("runtime.db");
        if access != Access::Shutdown && !path.try_exists()? {
            OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW)
                .open(&path)?;
        }
        ensure!(fs::symlink_metadata(&path)?.is_file(), "invalid runtime.db");
        let mut db = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        db.busy_handler(Some(retry_writer))?;
        db.pragma_update(None, "foreign_keys", "ON")?;
        let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        // These queries have identical columns in 1.3 through 1.6. An
        // inbox refresh or a refused restart cannot upgrade a live worker.
        if access == Access::Shutdown {
            ensure!(
                matches!(version, 10..=12),
                "cannot check activity for runtime database version {version}. Stop the worker manually after work finishes"
            );
            return Ok(Self { db, root });
        }
        if access == Access::Inbox && matches!(version, 10 | 11) {
            return Ok(Self { db, root });
        }
        if version != 12 {
            // Another process may have migrated while we waited for the lock.
            let tx = db.transaction_with_behavior(Immediate)?;
            let version: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
            ensure!(
                (0..=12).contains(&version),
                "unsupported runtime database version {version}"
            );
            let _lease = if (1..12).contains(&version) && access != Access::WorkerStartup {
                Some(Device::listener_lease(home).context(
                    "an older worker is using this ledger. Wait for its tasks, then run sundancer restart",
                )?)
            } else {
                None
            };
            if version < 1 {
                tx.execute_batch(include_str!("ledger.sql"))?;
            }
            if version < 2 {
                tx.execute_batch(include_str!("ledger_v2.sql"))?;
            }
            if version < 3 {
                tx.execute_batch(include_str!("ledger_v3.sql"))?;
            }
            if version < 4 {
                tx.execute_batch(include_str!("ledger_v4.sql"))?;
            }
            if version < 5 {
                tx.execute_batch(include_str!("ledger_v5.sql"))?;
            }
            if version < 6 {
                tx.execute_batch(include_str!("ledger_v6.sql"))?;
            }
            if version < 7 {
                tx.execute_batch(include_str!("ledger_v7.sql"))?;
            }
            if version < 8 {
                tx.execute_batch(include_str!("ledger_v8.sql"))?;
            }
            if version < 9 {
                tx.execute_batch(include_str!("ledger_v9.sql"))?;
            }
            if version < 10 {
                tx.execute_batch(include_str!("ledger_v10.sql"))?;
            }
            if version < 11 {
                tx.execute_batch(include_str!("ledger_v11.sql"))?;
            }
            if version < 12 {
                tx.execute_batch(include_str!("ledger_v12.sql"))?;
            }
            tx.commit()?;
        }
        Ok(Self { db, root })
    }

    fn script_path(&self, digest: &str) -> PathBuf {
        self.root.join("scripts").join(digest)
    }

    /// Private, writable view of the grant's snapshot for one attempt.
    pub fn workdir(&self, job: &str) -> Result<PathBuf> {
        ensure!(valid_id(job), "invalid job");
        let dir = self.root.join("attempts").join(job);
        private_dir(&dir)?;
        Ok(dir.join("work"))
    }

    /// Directory a remote attempt may write results into, and its working directory.
    pub fn outputs(&self, job: &str) -> Result<PathBuf> {
        ensure!(valid_id(job), "invalid job");
        let dir = self.root.join("attempts").join(job);
        private_dir(&dir)?;
        let out = dir.join("out");
        private_dir(&out)?;
        Ok(out)
    }

    /// Record a grant after pinning what it runs: a copied script or a
    /// snapshot entry. Later edits to the source do not change the grant.
    pub fn grant(&self, dev: &Device, new: NewGrant) -> Result<Grant> {
        self.approve_grant(dev, self.preview_grant(dev, new)?)
    }

    pub fn preview_grant(&self, dev: &Device, new: NewGrant) -> Result<GrantPreview> {
        let pool = new.pool.clone().unwrap_or_else(|| "default".into());
        ensure!(valid_id(&pool), "invalid pool name");
        let id = new
            .id
            .unwrap_or_else(|| format!("g-{}", &uuid::Uuid::new_v4().simple().to_string()[..12]));
        ensure!(valid_id(&id), "invalid grant id");
        ensure!(valid_id(&new.mission), "invalid mission id");
        ensure!(
            (1..=MAX_TTL).contains(&new.ttl_secs),
            "grant duration must be 1 to {MAX_TTL} seconds"
        );
        ensure!(new.timeout_secs != Some(0), "timeout must be positive");
        ensure!(new.args.len() <= MAX_ARGS, "too many arguments");
        ensure!(new.max_runs != Some(0), "max runs must be positive");
        let mut names = std::collections::HashSet::new();
        ensure!(
            new.outputs.len() <= MAX_ARTIFACTS
                && new
                    .outputs
                    .iter()
                    .all(|name| valid_name(name) && names.insert(name.to_ascii_lowercase())),
            "invalid or duplicate output name"
        );
        for rule in &new.args {
            rule.validate()?;
        }
        // The controller can also execute a lane locally under its own explicit grant.
        let peer = new.peer.to_string();
        let member_rev = dev
            .member(&peer)
            .context("the device must join this fleet before it can be granted work")?;
        let interpreter = match &new.interpreter {
            Some(path) => {
                ensure!(path.is_absolute(), "interpreter must be an absolute path");
                Some(
                    path.to_str()
                        .context("interpreter path must be UTF-8")?
                        .to_owned(),
                )
            }
            None => None,
        };
        let mut text = None;
        let (script, digest, snapshot, run) = match new.program {
            Program::Source(source) => {
                let (digest, _) = digest_reader(source.as_bytes(), MAX_SCRIPT)?;
                text = Some(source);
                (format!("review/{id}"), digest, None, None)
            }
            Program::Script(path) => {
                let source = path.canonicalize().context("read script")?;
                let (digest, _) = digest_reader(open_nofollow(&source)?, MAX_SCRIPT)?;
                (
                    source
                        .to_str()
                        .context("script path must be UTF-8")?
                        .to_string(),
                    digest,
                    None,
                    None,
                )
            }
            Program::Snapshot { snapshot, run } => {
                let snap = Strata::open(dev.home())?.get(&snapshot)?;
                let Some(StrataEntry::File { digest, .. }) = snap.entry(&run) else {
                    bail!("{run} is not a file in snapshot {}", snap.id);
                };
                (
                    format!("{}/{run}", snap.id),
                    digest.clone(),
                    Some(snap.id),
                    Some(run),
                )
            }
        };
        let now = now_ms();
        let grant = Grant {
            id,
            peer,
            member_rev,
            mission: new.mission,
            interpreter,
            execution: None,
            script,
            digest,
            args: new.args,
            outputs: new.outputs,
            max_runs: new.max_runs,
            file_policy: Default::default(),
            timeout_secs: new.timeout_secs,
            created_ms: now,
            expires_ms: now + new.ttl_secs as i64 * 1000,
            revoked_ms: None,
            snapshot,
            run,
            pool,
        };
        Ok(GrantPreview(grant, text))
    }

    /// Bind the reviewed bytes and membership revision. Re-reading a changed
    /// script or using an invitation after a rejoin requires a fresh review.
    pub fn approve_grant(&self, dev: &Device, preview: GrantPreview) -> Result<Grant> {
        let grant = preview.0;
        grant.file_policy.validate(dev, &grant)?;
        ensure!(grant.expires_ms > now_ms(), "grant preview expired");
        if let Some(target) = &grant.execution {
            target.verify()?;
        }
        ensure!(
            dev.member(&grant.peer)? == grant.member_rev,
            "membership changed, review again"
        );
        if grant.snapshot.is_none() {
            let source: Box<dyn Read> = match preview.1 {
                Some(text) => Box::new(io::Cursor::new(text.into_bytes())),
                None => Box::new(open_nofollow(Path::new(&grant.script))?),
            };
            self.pin_script(source, &grant.digest)?;
        }
        let inserted = self.db.execute(
            "INSERT OR IGNORE INTO grants(id,peer,member_rev,mission,interpreter,script,digest,
             args,timeout_secs,created_ms,expires_ms,snapshot,run,pool,outputs,max_runs,execution,file_policy)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)",
            params![
                grant.id,
                grant.peer,
                grant.member_rev,
                grant.mission,
                grant.interpreter,
                grant.script,
                grant.digest,
                serde_json::to_string(&grant.args)?,
                grant.timeout_secs,
                grant.created_ms,
                grant.expires_ms,
                grant.snapshot,
                grant.run,
                grant.pool,
                serde_json::to_string(&grant.outputs)?,
                grant.max_runs,
                grant
                    .execution
                    .as_ref()
                    .map(serde_json::to_string)
                    .transpose()?,
                serde_json::to_string(&grant.file_policy)?
            ],
        )?;
        ensure!(inserted == 1, "grant {} already exists", grant.id);
        Ok(grant)
    }

    fn pin_script(&self, source: impl Read, digest: &str) -> Result<()> {
        let copy = self.script_path(digest);
        let changed = "script changed since review, preview it again";
        if copy.try_exists()? {
            ensure!(digest_reader(source, MAX_SCRIPT)?.0 == digest, "{changed}");
            ensure!(
                digest_reader(open_nofollow(&copy)?, MAX_SCRIPT)?.0 == digest,
                "stored script failed integrity check"
            );
            return Ok(());
        }
        let tmp = self
            .root
            .join("scripts")
            .join(format!(".{}.tmp", uuid::Uuid::new_v4()));
        let mut out = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&tmp)?;
        let result = (|| -> Result<()> {
            io::copy(&mut source.take(MAX_SCRIPT + 1), &mut out)?;
            out.sync_all()?;
            drop(out);
            fs::set_permissions(&tmp, fs::Permissions::from_mode(0o500))?;
            ensure!(
                digest_reader(open_nofollow(&tmp)?, MAX_SCRIPT)?.0 == digest,
                "{changed}"
            );
            fs::rename(&tmp, &copy)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }

    pub fn grants(&self) -> Result<Vec<Grant>> {
        let mut stmt = self
            .db
            .prepare("SELECT * FROM grants ORDER BY created_ms, id")?;
        Ok(stmt
            .query_map([], Grant::from_row)?
            .collect::<rusqlite::Result<_>>()?)
    }

    // The program catalog only offers reusable, intentionally published
    // grants. A personal command remains in the owner's audit ledger.
    pub(crate) fn catalog_grants(&self, peer: &str) -> Result<Vec<Grant>> {
        let mut sql = "SELECT * FROM grants WHERE peer=?1 AND revoked_ms IS NULL".to_owned();
        if self.has_personal()? {
            sql.push_str(
                " AND NOT EXISTS (SELECT 1 FROM personal_commands WHERE grant_id=grants.id)",
            );
        }
        sql.push_str(" ORDER BY created_ms, id");
        let mut stmt = self.db.prepare(&sql)?;
        Ok(stmt
            .query_map([peer], Grant::from_row)?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn revoke(&self, id: &str) -> Result<Grant> {
        self.db.execute(
            "UPDATE grants SET revoked_ms=?2 WHERE id=?1 AND revoked_ms IS NULL",
            params![id, now_ms()],
        )?;
        let grant = self
            .db
            .query_row("SELECT * FROM grants WHERE id=?1", [id], Grant::from_row)
            .optional()?
            .context("grant not found")?;
        // Access already ended above. This keeps an instruction that a coding
        // client has not received from being delivered afterwards.
        crate::session::withdraw(self, id)?;
        Ok(grant)
    }

    /// Every remote operation passes through here: the authenticated peer, the
    /// signed roster, and a live local grant for this mission must all agree.
    pub fn authorize(
        &self,
        dev: &Device,
        peer: &str,
        mission: &str,
        grant_id: &str,
    ) -> Result<Grant> {
        let grant = self
            .db
            .query_row(
                "SELECT * FROM grants WHERE id=?1",
                [grant_id],
                Grant::from_row,
            )
            .optional()?
            .ok_or(Refusal("DENIED"))?;
        if grant.peer != peer || grant.mission != mission || grant.revoked_ms.is_some() {
            bail!(Refusal("DENIED"));
        }
        // Rejoining after removal yields a new join revision and voids old grants.
        if dev.member(peer).ok() != Some(grant.member_rev) {
            bail!(Refusal("DENIED"));
        }
        if mission == crate::personal::MISSION {
            crate::personal::check_grant(dev, self, peer, grant_id)?;
        }
        if grant.expires_ms <= now_ms() {
            bail!(Refusal("EXPIRED"));
        }
        Ok(grant)
    }

    /// Agree to keep Mission control data with `peer`, without granting it
    /// anything to run.
    pub fn allow_voting(&self, dev: &Device, mission: &str, peer: &str) -> Result<()> {
        ensure!(valid_id(mission), "invalid mission id");
        let rev = dev.member(peer)?;
        self.db.execute(
            "INSERT OR REPLACE INTO voting VALUES(?1,?2,?3,?4)",
            params![mission, peer, rev as i64, now_ms()],
        )?;
        Ok(())
    }

    /// Whether this device agreed to take part in `mission` with `peer`:
    /// an explicit voting consent or a live grant to that peer for the Mission.
    pub fn may_vote(&self, dev: &Device, mission: &str, peer: &str) -> Result<bool> {
        let Ok(rev) = dev.member(peer) else {
            return Ok(false);
        };
        let consent: Option<i64> = self
            .db
            .query_row(
                "SELECT 1 FROM voting WHERE mission=?1 AND peer=?2 AND member_rev=?3
                 UNION ALL
                 SELECT 1 FROM grants WHERE mission=?1 AND peer=?2 AND member_rev=?3
                   AND revoked_ms IS NULL AND expires_ms>?4
                 LIMIT 1",
                params![mission, peer, rev as i64, now_ms()],
                |r| r.get(0),
            )
            .optional()?;
        Ok(consent.is_some())
    }

    /// The exact program to run. The pinned script, or the snapshot entry in
    /// the attempt's own view, is rechecked against the grant on every launch.
    pub fn argv(&self, grant: &Grant, args: &[String], work: Option<&Path>) -> Result<Vec<String>> {
        let copy = match (&grant.run, work) {
            (Some(run), Some(work)) => work.join(run),
            (None, _) => self.script_path(&grant.digest),
            (Some(_), None) => bail!(Refusal("INTEGRITY")),
        };
        if let Some(program) = grant.command_path() {
            ensure!(
                args.is_empty() && Path::new(program).is_absolute(),
                Refusal("DENIED")
            );
            let mut bytes = Vec::new();
            open_nofollow(&copy)?.take(65537).read_to_end(&mut bytes)?;
            ensure!(
                crate::project::digest(&bytes) == grant.digest,
                Refusal("INTEGRITY")
            );
            let mut argv: Vec<String> = serde_json::from_slice(&bytes)?;
            ensure!(!argv.is_empty(), Refusal("INTEGRITY"));
            argv[0] = program.to_string();
            return Ok(argv);
        }
        let intact = open_nofollow(&copy)
            .map_err(anyhow::Error::from)
            .and_then(|f| digest_reader(f, MAX_SCRIPT))
            .is_ok_and(|(d, _)| d == grant.digest);
        if !intact {
            bail!(Refusal("INTEGRITY"));
        }
        let mut argv: Vec<String> = grant.interpreter.iter().cloned().collect();
        argv.push(copy.to_str().context("non UTF-8 home")?.to_owned());
        argv.extend(args.iter().cloned());
        Ok(argv)
    }

    pub fn job_id(peer: &str, mission: &str, attempt: &str) -> String {
        let mut hash = Sha256::new();
        for part in ["sundancer/attempt/1", peer, mission, attempt] {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part.as_bytes());
        }
        format!("r-{}", &hex(hash.finalize())[..40])
    }

    /// Persist the attempt before any process starts. Replaying the same
    /// attempt returns the stored record; a changed one is a conflict.
    pub(crate) fn accept(
        &mut self,
        peer: &str,
        req: &crate::Submit,
        bindings: &[crate::inputs::Binding],
    ) -> Result<Attempt> {
        let mission = req.mission_id.as_str();
        let attempt = req.attempt_id.as_str();
        let task = req.task_id.as_str();
        let grant_id = req.grant_id.as_str();
        let args = req.args.as_slice();
        let priority = req.priority;
        let job = Self::job_id(peer, mission, attempt);
        let tx = self.db.transaction_with_behavior(Immediate)?;
        let existing = tx
            .query_row(
                "SELECT * FROM attempts WHERE peer=?1 AND mission=?2 AND attempt=?3",
                params![peer, mission, attempt],
                Attempt::from_row,
            )
            .optional()?;
        let record = match existing {
            Some(found) => {
                if found.task != task
                    || found.grant_id != grant_id
                    || found.args != args
                    || found.queue != req.queue
                    || found.bound_inputs != bindings
                {
                    bail!(Refusal("CONFLICT"));
                }
                // Priority only orders waiting work; it is not part of identity.
                if found.phase == "queued" && found.priority != priority {
                    tx.execute(
                        "UPDATE attempts SET priority=?2 WHERE job=?1 AND phase='queued'",
                        params![found.job, priority],
                    )?;
                    Attempt { priority, ..found }
                } else {
                    found
                }
            }
            None => {
                // Charge a grant exactly once per new durable attempt, including
                // retries. A duplicate after a lost acknowledgement is free.
                if let Some(queue) = &req.queue {
                    let existing: Option<usize> = tx.query_row(
                        "SELECT queue_slots FROM attempts WHERE peer=?1 AND mission=?2 AND queue_run=?3 LIMIT 1",
                        params![peer, mission, queue.run], |r| r.get(0)
                    ).optional()?;
                    ensure!(
                        existing.is_none_or(|n| n == queue.slots),
                        Refusal("CONFLICT")
                    );
                }
                let grant = tx.query_row(
                    "SELECT * FROM grants WHERE id=?1",
                    [grant_id],
                    Grant::from_row,
                )?;
                ensure!(
                    grant.revoked_ms.is_none() && grant.peer == peer && grant.mission == mission,
                    Refusal("DENIED")
                );
                ensure!(grant.expires_ms > now_ms(), Refusal("EXPIRED"));
                if let Some(limit) = grant.max_runs {
                    let used: u32 = tx.query_row(
                        "SELECT count(*) FROM attempts WHERE grant_id=?1",
                        [grant_id],
                        |r| r.get(0),
                    )?;
                    ensure!(used < limit, Refusal("BUDGET_EXCEEDED"));
                }
                tx.execute(
                    "INSERT INTO attempts(peer,mission,attempt,task,grant_id,args,job,created_ms,
                     priority,queued_ms,phase,queue_run,queue_slots,bound_inputs)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?8,'queued',?10,?11,?12)",
                    params![
                        peer,
                        mission,
                        attempt,
                        task,
                        grant_id,
                        serde_json::to_string(args)?,
                        job,
                        now_ms(),
                        priority,
                        req.queue.as_ref().map(|q| &q.run),
                        req.queue.as_ref().map(|q| q.slots),
                        serde_json::to_string(bindings)?
                    ],
                )?;
                Attempt {
                    peer: peer.into(),
                    mission: mission.into(),
                    attempt: attempt.into(),
                    task: task.into(),
                    grant_id: grant_id.into(),
                    args: args.to_vec(),
                    job,
                    collected: false,
                    priority,
                    phase: "queued".into(),
                    inputs: None,
                    bound_inputs: bindings.to_vec(),
                    queue: req.queue.clone(),
                }
            }
        };
        tx.commit()?;
        Ok(record)
    }

    pub fn attempt(&self, peer: &str, mission: &str, attempt: &str) -> Result<Attempt> {
        Ok(self
            .db
            .query_row(
                "SELECT * FROM attempts WHERE peer=?1 AND mission=?2 AND attempt=?3",
                params![peer, mission, attempt],
                Attempt::from_row,
            )
            .optional()?
            .ok_or(Refusal("NOT_FOUND"))?)
    }

    /// Waiting attempts, highest priority first, then in arrival order.
    pub fn queued(&self) -> Result<Vec<Attempt>> {
        let mut stmt = self.db.prepare(
            "SELECT * FROM attempts WHERE phase='queued' ORDER BY priority DESC, queued_ms, rowid",
        )?;
        Ok(stmt
            .query_map([], Attempt::from_row)?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn launched(&self) -> Result<Vec<Attempt>> {
        let mut stmt = self
            .db
            .prepare("SELECT * FROM attempts WHERE phase='launched'")?;
        Ok(stmt
            .query_map([], Attempt::from_row)?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn grant_by_id(&self, id: &str) -> Result<Grant> {
        Ok(self
            .db
            .query_row("SELECT * FROM grants WHERE id=?1", [id], Grant::from_row)?)
    }

    /// Move an attempt between phases. Returns false if it was no longer in `from`.
    pub fn set_phase(&self, job: &str, from: &str, to: &str) -> Result<bool> {
        Ok(self.db.execute(
            "UPDATE attempts SET phase=?3 WHERE job=?1 AND phase=?2",
            params![job, from, to],
        )? == 1)
    }

    pub fn set_inputs(&self, job: &str, inputs: &str) -> Result<()> {
        self.db.execute(
            "UPDATE attempts SET inputs=?2 WHERE job=?1",
            params![job, inputs],
        )?;
        Ok(())
    }

    pub fn artifacts(&self, job: &str) -> Result<Vec<Artifact>> {
        let mut stmt = self
            .db
            .prepare("SELECT id,name,size,digest FROM artifacts WHERE job=?1 ORDER BY name")?;
        Ok(stmt
            .query_map([job], |r| {
                Ok(Artifact {
                    artifact_id: r.get(0)?,
                    name: r.get(1)?,
                    size: r.get(2)?,
                    digest: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Index result files once the job has ended. Only flat, regular files
    /// with portable names are offered; anything else stays on this device.
    pub fn collect(&mut self, record: &Attempt) -> Result<Vec<Artifact>> {
        self.collect_outputs(record, None)
    }

    /// A terminal observation from the supervisor lets us retire the
    /// admission record in the same transaction as the artifact index.
    /// Plain collection alone is not evidence of exit.
    pub(super) fn collect_outputs(
        &mut self,
        record: &Attempt,
        ended_job: Option<&str>,
    ) -> Result<Vec<Artifact>> {
        ensure!(
            ended_job.is_none_or(|id| id == record.job),
            "unexpected job"
        );
        if record.collected {
            return self.artifacts(&record.job);
        }
        let out = self.outputs(&record.job)?;
        let permitted = self.grant_by_id(&record.grant_id)?.outputs;
        let mut found = Vec::new();
        let mut names: Vec<_> = fs::read_dir(&out)?
            .filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| valid_name(n) && (permitted.is_empty() || permitted.contains(n)))
            .collect();
        names.sort();
        for name in names.into_iter().take(MAX_ARTIFACTS) {
            let path = out.join(&name);
            let Ok(file) = Self::open_artifact(&path) else {
                continue;
            };
            let (digest, size) = digest_reader(file, u64::MAX)?;
            let mut hash = Sha256::new();
            hash.update(record.job.as_bytes());
            hash.update([0]);
            hash.update(name.as_bytes());
            found.push(Artifact {
                artifact_id: format!("f-{}", &hex(hash.finalize())[..32]),
                name,
                size,
                digest,
            });
        }
        let tx = self.db.transaction_with_behavior(Immediate)?;
        let collected: bool = tx.query_row(
            "SELECT collected FROM attempts WHERE job=?1",
            [&record.job],
            |r| r.get(0),
        )?;
        if !collected {
            for a in &found {
                tx.execute(
                    "INSERT INTO artifacts VALUES (?1,?2,?3,?4,?5)",
                    params![a.artifact_id, record.job, a.name, a.size, a.digest],
                )?;
            }
            tx.execute(
                "UPDATE attempts SET collected=1,
                    phase=CASE WHEN job=?2 AND phase='launched' THEN 'finished' ELSE phase END
                 WHERE job=?1",
                params![record.job, ended_job],
            )?;
        }
        tx.commit()?;
        self.artifacts(&record.job)
    }

    /// Locate a recorded artifact and the attempt that owns it.
    pub fn artifact(&self, artifact_id: &str) -> Result<(Artifact, Attempt, PathBuf)> {
        let (job, artifact) = self
            .db
            .query_row(
                "SELECT job,id,name,size,digest FROM artifacts WHERE id=?1",
                [artifact_id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        Artifact {
                            artifact_id: r.get(1)?,
                            name: r.get(2)?,
                            size: r.get(3)?,
                            digest: r.get(4)?,
                        },
                    ))
                },
            )
            .optional()?
            .ok_or(Refusal("NOT_FOUND"))?;
        let record = self.db.query_row(
            "SELECT * FROM attempts WHERE job=?1",
            [&job],
            Attempt::from_row,
        )?;
        let path = self.outputs(&job)?.join(&artifact.name);
        Ok((artifact, record, path))
    }

    /// Older workers could index partial files after losing the supervisor.
    /// Recheck the original job even if a caller retained a valid artifact ID.
    pub(crate) fn open_result(home: &Path, job: &str, path: &Path) -> Result<File> {
        let status = sundancer_ignition::Store::open(home)?.status(job)?;
        ensure!(
            crate::recorded_outcome(&status.state),
            "task outcome unknown"
        );
        Ok(Self::open_artifact(path)?)
    }

    pub fn open_artifact(path: &Path) -> io::Result<File> {
        let file = open_nofollow(path)?;
        if file.metadata()?.nlink() != 1 {
            return Err(io::Error::other("result has extra links"));
        }
        Ok(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_retries_sleep_for_up_to_five_seconds_in_total() {
        let delays: Vec<_> = (0..=100).map_while(lock_delay).collect();
        assert!(delays.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(delays.iter().sum::<Duration>(), Duration::from_secs(5));
        assert!(!retry_writer(delays.len() as i32));
    }

    #[test]
    fn argument_rules_are_exact() -> Result<()> {
        let choice = ArgRule::parse("odd,even")?;
        assert!(choice.admits("odd") && choice.admits("even"));
        assert!(!choice.admits("odd ") && !choice.admits("") && !choice.admits("--odd"));
        let range = ArgRule::parse("1..5")?;
        assert!(range.admits("1") && range.admits("5"));
        for bad in ["0", "6", "05", "+3", " 3", "3.0", "-0"] {
            assert!(!range.admits(bad), "{bad}");
        }
        assert!(ArgRule::parse("5..1").is_err());
        assert!(ArgRule::parse("a,a").is_err());
        assert!(ArgRule::parse("a,,b").is_err());
        Ok(())
    }

    #[test]
    fn names_and_ids_cannot_escape() {
        for bad in ["", ".hidden", "../x", "a/b", "a b", "é", &"x".repeat(129)] {
            assert!(!valid_name(bad), "{bad}");
        }
        assert!(valid_name("squares-odd.csv"));
        assert!(!valid_id("a.b") && !valid_id("") && valid_id("a3_B-9"));
    }

    #[test]
    fn an_old_artifact_reference_cannot_publish_an_unconfirmed_file() -> Result<()> {
        let root = tempfile::tempdir()?;
        let home = root.path().join("worker");
        sundancer_ignition::Store::open(&home)?;
        let jobs = Connection::open(home.join("state.db"))?;
        let path = home.join("result");
        fs::write(&path, b"output")?;
        for state in ["unknown", "failed", "cancelled", "timed_out", "succeeded"] {
            jobs.execute(
                "INSERT INTO jobs(id,fingerprint,state,supervisor_pid,created_ms,updated_ms)
                 VALUES (?1,'fixture','starting',0,1,1)",
                [state],
            )?;
            jobs.execute(
                "UPDATE jobs SET state='running',revision=2 WHERE id=?1",
                [state],
            )?;
            jobs.execute("UPDATE jobs SET state=?1,revision=3 WHERE id=?1", [state])?;
            assert_eq!(
                Ledger::open_result(&home, state, &path).is_ok(),
                state != "unknown"
            );
        }
        assert!(Ledger::open_result(&home, "missing", &path).is_err());
        Ok(())
    }

    #[test]
    fn only_terminal_collection_retires_a_launched_attempt() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut ledger = Ledger::open(dir.path())?;
        ledger.db.execute(
            "INSERT INTO grants(id,peer,member_rev,mission,script,digest,args,created_ms,expires_ms)
             VALUES ('g','p',1,'m','s',?1,'[]',1,9999999999999)",
            ["a".repeat(64)],
        )?;
        for (id, phase, terminal, expected) in [
            ("regular", "launched", false, "launched"),
            ("complete", "launched", true, "finished"),
            ("known", "finished", true, "finished"),
            ("waiting", "queued", true, "queued"),
            ("stopped", "cancelled", true, "cancelled"),
        ] {
            ledger.db.execute(
                "INSERT INTO attempts(peer,mission,attempt,task,grant_id,args,job,created_ms,phase)
                 VALUES ('p','m',?1,'t','g','[]',?1,1,?2)",
                params![id, phase],
            )?;
            fs::write(ledger.outputs(id)?.join("output"), b"result")?;
            let pending = ledger.attempt("p", "m", id)?;
            assert!(ledger.collect_outputs(&pending, Some("other")).is_err());
            assert!(!ledger.attempt("p", "m", id)?.collected);
            // Fail the final write after the artifact INSERT. Recovery
            // must see neither a partial index nor a retired admission.
            if id == "complete" {
                ledger.db.execute_batch(
                    "CREATE TEMP TRIGGER interrupt_index BEFORE UPDATE OF collected ON attempts
                     BEGIN SELECT RAISE(ABORT,'interrupted'); END;",
                )?;
                assert!(ledger.collect_outputs(&pending, Some(id)).is_err());
                ledger.db.execute_batch("DROP TRIGGER interrupt_index")?;
                let untouched = ledger.attempt("p", "m", id)?;
                assert!(!untouched.collected);
                assert_eq!(untouched.phase, "launched");
                assert!(ledger.artifacts(id)?.is_empty());
            }
            let files = if terminal {
                ledger.collect_outputs(&pending, Some(id))?
            } else {
                ledger.collect(&pending)?
            };
            let done = ledger.attempt("p", "m", id)?;
            assert_eq!(done.phase, expected);
            assert!(done.collected);
            assert_eq!(files.len(), 1);
            assert_eq!(
                ledger.collect(&pending)?[0].artifact_id,
                files[0].artifact_id
            );
            assert_eq!(ledger.attempt("p", "m", id)?.phase, expected);
        }
        Ok(())
    }

    #[test]
    fn restart_protects_work_and_excludes_new_admissions_during_stop() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().join("worker");
        let store = sundancer_ignition::Store::open(&home)?;
        let mut ledger = Ledger::open(&home)?;
        let other = Ledger::open(&home)?;
        other.db.busy_timeout(std::time::Duration::ZERO)?;
        ledger.db.execute(
            "INSERT INTO grants(id,peer,member_rev,mission,script,digest,args,created_ms,expires_ms)
             VALUES ('g','p',1,'m','s',?1,'[]',1,9999999999999)",
            ["a".repeat(64)],
        )?;
        ledger.db.execute_batch(
            "INSERT INTO attempts(peer,mission,attempt,task,grant_id,args,job,created_ms,phase)
             VALUES('p','m','a','t','g','[]','j',1,'queued');",
        )?;
        let error = ledger.restart_idle_worker(&store, || panic!("stopped with work queued"));
        assert!(error.unwrap_err().to_string().contains("queued"));
        ledger.db.execute_batch(
            "UPDATE attempts SET phase='cancelled';
             INSERT INTO agent_grants VALUES ('ag','p',1,'m','claude',1,9999999999999,NULL,'analysis',NULL);
             INSERT INTO agent_calls VALUES ('receipt','ag','digest',1,9999999999999,NULL);",
        )?;
        let error = ledger.restart_idle_worker(&store, || panic!("interrupted an agent"));
        assert!(error.unwrap_err().to_string().contains("agent call"));
        ledger
            .db
            .execute_batch("UPDATE agent_calls SET outcome='{}'")?;
        let mut stopped = false;
        ledger.restart_idle_worker(&store, || {
            let busy = other.db.execute_batch("BEGIN IMMEDIATE").unwrap_err();
            assert_eq!(
                busy.sqlite_error_code(),
                Some(rusqlite::ErrorCode::DatabaseBusy)
            );
            stopped = true;
            Ok(())
        })?;
        assert!(stopped);
        other.db.execute_batch("BEGIN IMMEDIATE; ROLLBACK")?;
        Ok(())
    }

    #[test]
    fn only_the_replacement_worker_can_upgrade_a_live_v10_ledger() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let dev = Device::open(&dir.path().join("worker"))?;
        let home = dev.home();
        let store = sundancer_ignition::Store::open(home)?;
        let shutdown =
            |message: &'static str| Ledger::stop_for_restart(home, &store, || panic!("{message}"));
        assert!(shutdown("stopped without evidence").is_err());
        let path = home.join("runtime/runtime.db");
        assert!(!path.exists());
        let old = Connection::open(&path)?;
        for sql in [
            include_str!("ledger.sql"),
            include_str!("ledger_v2.sql"),
            include_str!("ledger_v3.sql"),
            include_str!("ledger_v4.sql"),
            include_str!("ledger_v5.sql"),
            include_str!("ledger_v6.sql"),
            include_str!("ledger_v7.sql"),
            include_str!("ledger_v8.sql"),
            include_str!("ledger_v9.sql"),
            include_str!("ledger_v10.sql"),
        ] {
            old.execute_batch(sql)?;
        }
        let version = || old.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0));
        let lease = Device::listener_lease(home)?;
        assert!(Ledger::open(home).is_err());
        assert!(crate::review::pending(&dev)?.is_empty());
        let inbox = Ledger::inbox(home)?;
        assert!(inbox.execute("DELETE FROM review_inbox", []).is_err());
        old.execute_batch(
            "INSERT INTO agent_grants VALUES ('a','p',1,'m','claude',1,9999999999999,NULL,'analysis');
             INSERT INTO agent_calls VALUES ('r','a','d',1,9999999999999,NULL);",
        )?;
        assert!(shutdown("interrupted a live call").is_err());
        assert_eq!(version()?, 10);
        old.execute_batch("UPDATE agent_calls SET outcome='{}'")?;
        Ledger::stop_for_restart(home, &store, || {
            drop(lease);
            Ok(())
        })?;
        assert_eq!(version()?, 10);
        let _next = Device::listener_lease(home)?;
        Ledger::prepare_worker(home)?;
        assert_eq!(version()?, 12);
        assert!(Ledger::open(home).is_ok());
        old.pragma_update(None, "user_version", 13)?;
        assert!(shutdown("stopped a newer worker").is_err());
        assert_eq!(version()?, 13);
        Ok(())
    }

    #[test]
    fn upgrading_agent_grants_preserves_scope_and_spent_calls() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().canonicalize()?;
        fs::create_dir_all(home.join("runtime"))?;
        {
            let db = Connection::open(home.join("runtime/runtime.db"))?;
            for sql in [
                include_str!("ledger.sql"),
                include_str!("ledger_v2.sql"),
                include_str!("ledger_v3.sql"),
                include_str!("ledger_v4.sql"),
                include_str!("ledger_v5.sql"),
                include_str!("ledger_v6.sql"),
                include_str!("ledger_v7.sql"),
            ] {
                db.execute_batch(sql)?;
            }
            db.execute_batch(
                "INSERT INTO agent_grants VALUES ('g-old','p',1,'m','claude',1,1234,NULL);
                 INSERT INTO agent_calls VALUES ('receipt','g-old','digest',1,2,NULL);",
            )?;
        }
        let ledger = Ledger::open(&home)?;
        let scope: String = ledger.db.query_row(
            "SELECT scope FROM agent_grants JOIN agent_calls ON grant_id=agent_grants.id
             WHERE agent_calls.id='receipt' AND outcome IS NULL",
            [],
            |r| r.get(0),
        )?;
        assert_eq!(scope, "analysis");
        ledger.db.execute_batch(
            "INSERT INTO agent_grants VALUES ('g-plan','p',1,'m','claude',1,1234,NULL,'plan',NULL);",
        )?;
        assert!(ledger.db.execute_batch(
            "INSERT INTO agent_grants VALUES ('g-more','p',1,'m','claude',1,1234,NULL,'analysis',NULL);"
        ).is_err());
        Ok(())
    }

    #[test]
    fn an_m2_database_upgrades_in_place() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().canonicalize()?;
        fs::create_dir_all(home.join("runtime"))?;
        {
            let db = Connection::open(home.join("runtime/runtime.db"))?;
            db.execute_batch(include_str!("ledger.sql"))?;
            let sql = "INSERT INTO grants VALUES ('g1','p',2,'m1',NULL,'/s','".to_owned()
                + &"a".repeat(64)
                + "','[]',NULL,1,9999999999999,NULL);
                 INSERT INTO attempts(peer,mission,attempt,task,grant_id,args,job,created_ms)
                 VALUES ('p','m1','a1','t','g1','[]','r-x',1);";
            db.execute_batch(&sql)?;
        }
        let ledger = Ledger::open(&home)?;
        let grant = ledger.grant_by_id("g1")?;
        assert_eq!((grant.pool.as_str(), grant.snapshot), ("default", None));
        let a = ledger.attempt("p", "m1", "a1")?;
        // M2 launched on acceptance, so old attempts are not re-queued.
        assert_eq!((a.phase.as_str(), a.priority), ("launched", 0));
        assert!(ledger.queued()?.is_empty());
        drop(ledger);
        Ledger::open(&home)?;
        Ok(())
    }

    #[test]
    fn job_ids_are_scoped_to_peer_and_mission() {
        let a = Ledger::job_id("p", "m1", "a1");
        assert_eq!(a, Ledger::job_id("p", "m1", "a1"));
        assert_ne!(a, Ledger::job_id("q", "m1", "a1"));
        assert_ne!(a, Ledger::job_id("p", "m2", "a1"));
        // Length prefixes keep ("ab","c") distinct from ("a","bc").
        assert_ne!(
            Ledger::job_id("ab", "c", "x"),
            Ledger::job_id("a", "bc", "x")
        );
        assert!(valid_id(&a));
    }
}
