//! Experiment matrix on the controller: expand parameters into stable tasks,
//! dispatch attempts under a concurrency cap, retry clear failures with a new
//! attempt, and collect one verified result per task. Every decision is a
//! rule; no model is involved. State is kept in SQLite so a run can resume.
mod collection;
mod placement;

use crate::{
    Submit,
    client::{self, Worker, failure_code},
    plan::{self, Plan},
    report::Receipt,
    terminal, valid_id, valid_name,
};
use anyhow::{Context, Result, ensure};
use nix::libc;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, OpenOptions},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use sundancer_beacon::{Device, EndpointId, now_ms};

/// What defines the run. Resuming requires the same spec.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub run: String,
    pub mission: String,
    pub params: Vec<(String, Vec<String>)>,
    pub repeats: u32,
    pub max_attempts: u32,
    /// Result files every valid sample must have.
    pub expect: Vec<String>,
    pub targets: Vec<Target>,
    /// Benchmark each device independently instead of sharing the work.
    #[serde(default)]
    pub each_target: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retest: Option<crate::refine::Rule>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub device: String,
    pub grant: String,
}

/// How this invocation runs. May change between resumes, for example after
/// a device moved to another network.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    pub concurrency: usize,
    pub priority: i64,
    pub routes: HashMap<String, String>,
    pub per_device: Option<usize>,
    /// Hand the whole matrix to workers ahead of time. Each worker enforces
    /// its portion of the parallel limit even if the controller disappears.
    #[serde(default)]
    pub offline: bool,
    /// Opt into minimizing predicted makespan times total execution cost.
    /// The fixed cost per attempt is expressed in equivalent worker ms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roi_attempt_ms: Option<u32>,
    pub no_mdns: bool,
    pub into: PathBuf,
    pub poll: Duration,
}

impl Settings {
    /// User-facing defaults for a new experiment. The CLI may override
    /// these explicitly, while a resumed controller uses its recorded settings.
    pub fn for_run(dev: &Device, run: &str) -> Self {
        Self {
            concurrency: 4,
            per_device: Some(1),
            offline: false,
            roi_attempt_ms: None,
            priority: 0,
            routes: Default::default(),
            no_mdns: false,
            into: dev.home().join("results").join(run),
            poll: Duration::from_millis(250),
        }
    }

    pub fn worker_limit(&self, spec: &Spec) -> usize {
        let total = if self.offline {
            self.concurrency / spec.targets.len().max(1)
        } else {
            self.concurrency
        };
        self.per_device.unwrap_or(total).min(total)
    }

    pub fn needs_preview(&self, spec: &Spec) -> bool {
        self.offline || spec.retest.is_some() || self.roi_attempt_ms.is_some()
    }

    fn async_launch(&self, spec: &Spec) -> bool {
        // A shared ROI plan may intentionally leave a slow lane idle. For
        // that decision we need evidence of running work, not a queue ack.
        let shared_roi =
            self.roi_attempt_ms.is_some() && !spec.each_target && spec.targets.len() > 1;
        !self.offline && !shared_roi && self.worker_limit(spec) > 1
    }

    fn queue(&self, spec: &Spec) -> Option<crate::OfflineQueue> {
        self.offline.then(|| crate::OfflineQueue {
            run: spec.run.clone(),
            slots: self.worker_limit(spec),
        })
    }

    pub fn validate(&self, spec: &Spec) -> Result<()> {
        ensure!(
            (1..=256).contains(&self.concurrency),
            "concurrency must be 1 to 256"
        );
        ensure!(
            self.per_device != Some(0),
            "per-device concurrency must be positive"
        );
        ensure!(!self.poll.is_zero(), "poll interval must be positive");
        if self.offline {
            ensure!(
                self.concurrency >= spec.targets.len(),
                "offline queues need at least one slot per target"
            );
            ensure!(
                spec.sample_count()? <= 1024,
                "offline queues support up to 1024 samples per run"
            );
        }
        ensure!(
            self.routes
                .keys()
                .all(|d| spec.targets.iter().any(|t| t.device == *d)),
            "route for non-target"
        );
        ensure!(
            !self.into.as_os_str().is_empty(),
            "missing results directory"
        );
        Ok(())
    }
}

#[derive(Debug, Serialize)]
pub struct DeviceProgress {
    pub device: String,
    /// A split matrix has no fixed allocation per device.
    pub assigned: Option<usize>,
    pub valid: usize,
    pub active: usize,
    pub attempts: usize,
}

#[derive(Debug, Serialize)]
pub struct Summary {
    pub run: String,
    pub mission: String,
    pub tasks: usize,
    pub valid: usize,
    pub failed: usize,
    pub blocked: usize,
    pub pending: usize,
    pub attempts: usize,
    pub retried: usize,
    pub devices: Vec<DeviceProgress>,
    pub problems: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offline: Option<QueueProgress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retest: Option<crate::refine::Progress>,
}

#[derive(Debug, Serialize)]
pub struct QueueProgress {
    /// Worker-confirmed tasks, including those already collected. A Raft
    /// commit or an unacknowledged submit alone is insufficient.
    pub received: usize,
    pub ready: bool,
}

/// Local, point-in-time evidence for a client taking over a Matrix session.
#[derive(Debug, Serialize)]
pub struct Details {
    pub summary: Summary,
    pub paused: bool,
    pub controller_job: Option<String>,
    /// Latest recorded attempt transition or observation change, not a heartbeat.
    pub last_update_ms: Option<i64>,
    pub tasks: Value,
}

impl Summary {
    pub fn complete(&self) -> bool {
        self.valid == self.tasks
    }
}

impl Spec {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            valid_id(&self.run) && self.run.len() <= 24,
            "run id: 1 to 24 letters, digits, - or _"
        );
        ensure!(valid_id(&self.mission), "invalid mission id");
        // An argument-free program has one empty tuple, never an implicit sweep.
        ensure!(
            !self.params.is_empty() || (self.repeats == 1 && self.retest.is_none()),
            "repeated samples require parameters"
        );
        ensure!(
            (1..=1000).contains(&self.repeats),
            "repeats must be 1 to 1000"
        );
        ensure!(
            (1..=20).contains(&self.max_attempts),
            "max attempts must be 1 to 20"
        );
        ensure!(!self.targets.is_empty(), "add at least one --target");
        ensure!(self.params.len() <= 32, "too many parameters");
        ensure!(self.targets.len() <= 128, "too many targets");
        let mut count = self.repeats as usize * self.fanout();
        let mut seen = HashSet::new();
        let mut row_bytes = 0;
        for (name, values) in &self.params {
            ensure!(seen.insert(name), "duplicate parameter {name}");
            ensure!(valid_id(name), "invalid parameter name {name}");
            ensure!(!values.is_empty(), "parameter {name} has no values");
            ensure!(values.len() <= 100_000 / count, "matrix too large");
            count *= values.len();
            let mut unique = HashSet::new();
            for value in values {
                ensure!(
                    (1..=256).contains(&value.len()) && !value.chars().any(char::is_control),
                    "invalid value for {name}"
                );
                ensure!(unique.insert(value), "duplicate value for {name}");
            }
            row_bytes += values.iter().map(String::len).max().unwrap_or(0) + 24;
        }
        if let Some(rule) = self.retest {
            rule.validate(self, count)?;
            count += rule.samples(self);
        }
        ensure!(
            count <= 100_000 && count * row_bytes <= 64 * 1024 * 1024,
            "expanded arguments too large"
        );
        let mut names = HashSet::new();
        for name in &self.expect {
            ensure!(
                valid_name(name) && names.insert(name),
                "invalid or duplicate expected file name {name}"
            );
        }
        let mut devices = HashSet::new();
        for t in &self.targets {
            let id: EndpointId = t.device.parse().context("invalid target device")?;
            ensure!(
                id.to_string() == t.device && devices.insert(id) && valid_id(&t.grant),
                "invalid or duplicate target"
            );
        }
        Ok(())
    }

    pub(crate) fn fanout(&self) -> usize {
        if self.each_target {
            self.targets.len()
        } else {
            1
        }
    }

    pub fn sample_count(&self) -> Result<usize> {
        self.validate()?;
        Ok(self
            .params
            .iter()
            .fold(self.repeats as usize * self.fanout(), |n, (_, v)| {
                n * v.len()
            })
            + self.retest.map_or(0, |rule| rule.samples(self)))
    }

    /// Every parameter combination and repeat, in a stable order. The first
    /// parameter varies slowest.
    pub fn tasks(&self) -> Vec<(String, Vec<String>)> {
        let mut combos: Vec<Vec<String>> = vec![vec![]];
        for (_, values) in &self.params {
            combos = combos
                .into_iter()
                .flat_map(|prefix| {
                    values.iter().map(move |v| {
                        let mut next = prefix.clone();
                        next.push(v.clone());
                        next
                    })
                })
                .collect();
        }
        let width = combos.len().to_string().len().max(3);
        let mut out = Vec::new();
        for (i, args) in combos.iter().enumerate() {
            for rep in 1..=self.repeats {
                let suffix = format!("c{i:0width$}-r{rep}");
                if self.each_target {
                    for device in 1..=self.targets.len() {
                        out.push((format!("d{device}-{suffix}"), args.clone()));
                    }
                } else {
                    out.push((suffix, args.clone()));
                }
            }
        }
        out
    }
}

pub struct Runs {
    db: Connection,
}

struct Row {
    attempt: String,
    task: String,
    ordinal: u32,
    device: String,
    state: String,
}

// The WAL index uses shared memory on a single host. Default to the
// rollback journal on network mounts and unrecognized filesystems.
#[cfg(target_os = "macos")]
fn local_history(path: &Path) -> bool {
    nix::sys::statfs::statfs(path).is_ok_and(|fs| fs.filesystem_type_name() == "apfs")
}

#[cfg(target_os = "linux")]
fn local_history(path: &Path) -> bool {
    use nix::sys::statfs::{BTRFS_SUPER_MAGIC, EXT4_SUPER_MAGIC, TMPFS_MAGIC, statfs};
    statfs(path).is_ok_and(|fs| {
        matches!(
            fs.filesystem_type(),
            BTRFS_SUPER_MAGIC | EXT4_SUPER_MAGIC | TMPFS_MAGIC
        )
    })
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn local_history(_: &Path) -> bool {
    false
}

impl Runs {
    pub fn open(home: &Path) -> Result<Self> {
        Self::connect(home, false)
    }

    /// Passive terminal refreshes only need the columns already present in
    /// v6. Leave an earlier terminal's run history readable until an upgrade
    /// actually needs collection state.
    pub fn for_display(home: &Path) -> Result<Self> {
        let runs = Self::connect(home, true)?;
        runs.db.pragma_update(None, "query_only", "ON")?;
        Ok(runs)
    }

    fn connect(home: &Path, display: bool) -> Result<Self> {
        let dir = home.join("runtime");
        fs::create_dir_all(&dir)?;
        let path = dir.canonicalize()?.join("runs.db");
        let creating = if path.try_exists()? {
            false
        } else {
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW)
                .open(&path)
            {
                Ok(_) => true,
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => false,
                Err(error) => return Err(error.into()),
            }
        };
        let db = Connection::open_with_flags(
            &path,
            OpenFlags::default() | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.pragma_update(None, "foreign_keys", "ON")?;
        // Serialize concurrent first opens, including upgrades from v1/v2.
        let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        // Select WAL only while initializing a new local store. Never
        // convert a user's existing history, even during an upgrade.
        if creating && !display && version == 0 && local_history(&path) {
            match db.pragma_update(None, "journal_mode", "WAL") {
                Ok(()) => {}
                // Another opener may have taken the initial write lock.
                // In that case keep its journal mode and use the usual
                // serialized schema setup below.
                Err(e)
                    if matches!(
                        e.sqlite_error_code(),
                        Some(
                            rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
                        )
                    ) => {}
                Err(e) => return Err(e.into()),
            }
        }
        // Synchronous is per-connection, including on reopen after a crash.
        if !display {
            db.pragma_update(None, "synchronous", "FULL")?;
        }
        if version != 7 && !(display && version == 6) {
            let tx = rusqlite::Transaction::new_unchecked(
                &db,
                rusqlite::TransactionBehavior::Immediate,
            )?;
            let version: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
            ensure!(
                (0..=7).contains(&version),
                "unsupported runs database version {version}"
            );
            if version < 1 {
                tx.execute_batch(include_str!("runs.sql"))?;
            }
            if version < 2 {
                tx.execute_batch(include_str!("runs_v2.sql"))?;
            }
            if version < 3 {
                tx.execute_batch(include_str!("runs_v3.sql"))?;
            }
            if version < 4 {
                tx.execute_batch(include_str!("runs_v4.sql"))?;
            }
            if version < 5 {
                tx.execute_batch(include_str!("runs_v5.sql"))?;
            }
            if version < 6 {
                tx.execute_batch(include_str!("runs_v6.sql"))?;
            }
            if version < 7 {
                tx.execute_batch(include_str!("runs_v7.sql"))?;
            }
            tx.commit()?;
        }
        Ok(Self { db })
    }

    /// Create the run, or confirm that an existing one has the same spec.
    pub fn prepare(&mut self, spec: &Spec) -> Result<()> {
        spec.validate()?;
        let tx = self
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        Self::prepare_tasks(&tx, spec)?;
        tx.commit()?;
        Ok(())
    }

    pub fn exists(&self, run: &str) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM runs WHERE id=?1)",
            [run],
            |r| r.get(0),
        )?)
    }

    fn prepare_tasks(tx: &Connection, spec: &Spec) -> Result<()> {
        let text = serde_json::to_string(spec)?;
        let existing: Option<String> = tx
            .query_row("SELECT spec FROM runs WHERE id=?1", [&spec.run], |r| {
                r.get(0)
            })
            .optional()?;
        match existing {
            Some(old) => {
                let old: Spec = serde_json::from_str(&old)?;
                ensure!(
                    &old == spec,
                    "run {} already exists with a different matrix; use a new run id",
                    spec.run
                );
            }
            None => {
                tx.execute(
                    "INSERT INTO runs VALUES (?1,?2,?3)",
                    params![spec.run, text, now_ms()],
                )?;
                for (i, (task, args)) in spec.tasks().into_iter().enumerate() {
                    tx.execute(
                        "INSERT INTO run_tasks(run,task,position,args,state) VALUES (?1,?2,?3,?4,'pending')",
                        params![spec.run, task, i as i64, serde_json::to_string(&args)?],
                    )?;
                }
                if let Some(rule) = spec.retest {
                    rule.reserve(tx, spec)?;
                }
            }
        }
        Ok(())
    }

    /// Persist settings before detaching. An approved UI plan never silently
    /// changes its program, scheduler, or result directory on resume.
    pub fn configure(
        &mut self,
        dev: &Device,
        spec: &Spec,
        mut settings: Settings,
        approved: Option<&Plan>,
    ) -> Result<Settings> {
        spec.validate()?;
        settings.validate(spec)?;
        for target in &spec.targets {
            dev.member(&target.device)
                .with_context(|| format!("target {} is not a fleet member", &target.device[..8]))?;
        }
        let replicated = plan::replicated(dev, &spec.mission)?;
        if let Some(plan) = approved {
            ensure!(
                plan.spec == *spec
                    && plan.replicated == replicated
                    && serde_json::to_value(&plan.settings)? == serde_json::to_value(&settings)?,
                "plan changed, preview again"
            );
        }
        fs::create_dir_all(&settings.into)?;
        settings.into = settings.into.canonicalize()?;
        let destination = settings.into.to_str().context("non UTF-8 results path")?;
        let tx = self
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        Self::prepare_tasks(&tx, spec)?;
        let saved: Option<(String, bool, Option<String>, String)> = tx
            .query_row(
                "SELECT destination,replicated,approved,settings FROM run_context WHERE run=?1",
                [&spec.run],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let approval = approved
            .map(|p| serde_json::to_string(&p.programs))
            .transpose()?;
        if let Some((path, use_raft, old, prior)) = saved {
            let prior: Settings = serde_json::from_str(&prior)?;
            ensure!(
                prior.queue(spec) == settings.queue(spec),
                "cannot change an offline queue or its parallel limit on resume"
            );
            ensure!(
                prior.roi_attempt_ms == settings.roi_attempt_ms,
                "cannot change the ROI objective on resume"
            );
            ensure!(path == destination, "results for this run belong in {path}");
            ensure!(
                use_raft == replicated,
                "mission replication changed, create a new run"
            );
            if let Some(plan) = approved {
                let prior: BTreeMap<String, plan::ProgramInfo> = serde_json::from_str(
                    old.as_deref()
                        .context("run already started without this approval")?,
                )?;
                ensure!(
                    prior.len() == plan.programs.len()
                        && plan
                            .programs
                            .iter()
                            .all(|(id, p)| prior.get(id).is_some_and(|old| old.matches(p.clone()))),
                    "approval differs, use a new run id"
                );
            }
        } else {
            ensure!(
                !settings.needs_preview(spec) || approved.is_some(),
                "preview the grants and device capabilities before starting this run"
            );
            for name in ["summary.json", "report.json", "report.md"] {
                ensure!(
                    !settings.into.join(name).try_exists()?,
                    "results directory already contains {name}, choose a new directory"
                );
            }
        }
        tx.execute("INSERT INTO run_context(run,destination,settings,replicated,approved)
                     VALUES (?1,?2,?3,?4,?5) ON CONFLICT(run) DO UPDATE SET settings=excluded.settings",
            params![spec.run,destination,serde_json::to_string(&settings)?,replicated,approval])
            .context("use a separate results directory for each run")?;
        tx.commit()?;
        Ok(settings)
    }

    pub fn settings(&self, run: &str) -> Result<Settings> {
        let text: String = self
            .db
            .query_row(
                "SELECT settings FROM run_context WHERE run=?1",
                [run],
                |r| r.get(0),
            )
            .optional()?
            .context("no saved settings, resume with the original matrix command")?;
        Ok(serde_json::from_str(&text)?)
    }

    pub fn supervisor(&self, run: &str) -> Result<Option<String>> {
        Ok(self
            .db
            .query_row(
                "SELECT supervisor FROM run_context WHERE run=?1",
                [run],
                |r| r.get(0),
            )
            .optional()?
            .flatten())
    }

    pub fn set_supervisor(&self, run: &str, job: &str) -> Result<()> {
        ensure!(
            self.db.execute(
                "UPDATE run_context SET supervisor=?2 WHERE run=?1",
                params![run, job]
            )? == 1,
            "unknown run"
        );
        Ok(())
    }

    /// Pausing holds new admissions. Active jobs and result collection continue.
    pub fn pause(&self, run: &str, paused: bool) -> Result<()> {
        ensure!(
            self.db.execute(
                "UPDATE run_context SET paused=?2 WHERE run=?1",
                params![run, paused]
            )? == 1,
            "run has no active controller settings"
        );
        Ok(())
    }

    pub fn paused(&self, run: &str) -> Result<bool> {
        Ok(self
            .db
            .query_row("SELECT paused FROM run_context WHERE run=?1", [run], |r| {
                r.get(0)
            })
            .optional()?
            .unwrap_or(false))
    }

    fn cursor(&self, run: &str, attempt: &str) -> Result<i64> {
        Ok(self
            .db
            .query_row(
                "SELECT seq FROM run_cursors WHERE run=?1 AND attempt=?2",
                params![run, attempt],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(0))
    }

    /// Only progress is projected from the event stream. Terminal evidence
    /// always goes through the full authorized status and artifact checks.
    fn project(&self, run: &str, attempt: &str, event: &crate::events::Event) -> Result<()> {
        // Reserve the writer before reading the cursor. A second
        // controller may be updating a different run in this database.
        let tx = rusqlite::Transaction::new_unchecked(
            &self.db,
            rusqlite::TransactionBehavior::Immediate,
        )?;
        let last = self.cursor(run, attempt)?;
        if event.seq <= last {
            return Ok(());
        }
        ensure!(
            event.snapshot || last + 1 == event.seq,
            "progress cursor gap"
        );
        ensure!(
            !terminal(&event.state),
            "terminal events require status verification"
        );
        self.set_attempt(run, attempt, &event.state, None)?;
        self.observe(run, attempt, event.progress.as_ref(), None)?;
        tx.execute(
            "INSERT INTO run_cursors VALUES (?1,?2,?3)
            ON CONFLICT(run,attempt) DO UPDATE SET seq=excluded.seq",
            params![run, attempt, event.seq],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn recent(&self, run: &str) -> Result<Vec<Value>> {
        let mut stmt = self.db.prepare("SELECT a.task, a.device, a.state, o.progress, o.detail, a.attempt,c.seq
            FROM run_attempts a LEFT JOIN run_observations o USING(run,attempt)
            LEFT JOIN run_cursors c USING(run,attempt)
            WHERE a.run=?1 ORDER BY a.state IN ('submitting','committed','accepted','queued','starting','running','collecting') DESC,
            coalesce(o.updated_ms,a.updated_ms) DESC, a.rowid DESC LIMIT 12")?;
        let items = stmt.query_map([run], |r| {
            let progress: Option<String> = r.get(3)?;
            Ok(json!({"task":r.get::<_,String>(0)?,"device":r.get::<_,String>(1)?,"state":r.get::<_,String>(2)?,
            "progress":progress.and_then(|s| serde_json::from_str::<Value>(&s).ok()),"detail":r.get::<_,Option<String>>(4)?,
            "attempt": r.get::<_,String>(5)?,"cursor":r.get::<_,Option<i64>>(6)?}))
        })?;
        Ok(items.collect::<rusqlite::Result<_>>()?)
    }

    fn observe(
        &self,
        run: &str,
        attempt: &str,
        progress: Option<&Value>,
        detail: Option<&str>,
    ) -> Result<()> {
        // Successful acknowledgements with no progress would otherwise
        // create an empty row and force a separate durable write per task.
        // Clear a previous connection error, retaining any real progress.
        let progress = progress.filter(|v| !v.is_null());
        if progress.is_none() && detail.is_none() {
            self.db.execute(
                "UPDATE run_observations SET detail=NULL,updated_ms=?3
                 WHERE run=?1 AND attempt=?2 AND detail IS NOT NULL",
                params![run, attempt, now_ms()],
            )?;
            return Ok(());
        }
        self.db.execute("INSERT INTO run_observations VALUES (?1,?2,?3,?4,?5)
            ON CONFLICT(run,attempt) DO UPDATE SET progress=coalesce(excluded.progress,progress),detail=excluded.detail,
            updated_ms=excluded.updated_ms WHERE (excluded.progress IS NOT NULL AND progress IS NOT excluded.progress)
            OR detail IS NOT excluded.detail",
            params![run,attempt,progress.map(Value::to_string),detail,now_ms()])?;
        Ok(())
    }

    pub fn spec(&self, run: &str) -> Result<Spec> {
        let text: String = self
            .db
            .query_row("SELECT spec FROM runs WHERE id=?1", [run], |r| r.get(0))
            .optional()?
            .with_context(|| format!("unknown run {run}"))?;
        Ok(serde_json::from_str(&text)?)
    }

    fn active(&self, run: &str) -> Result<Vec<Row>> {
        let mut stmt = self.db.prepare(
            "SELECT attempt,task,ordinal,device,state FROM run_attempts WHERE run=?1
             AND state IN ('submitting','committed','accepted','queued','starting','running','collecting')
             ORDER BY rowid",
        )?;
        Ok(stmt
            .query_map([run], |r| {
                Ok(Row {
                    attempt: r.get(0)?,
                    task: r.get(1)?,
                    ordinal: r.get(2)?,
                    device: r.get(3)?,
                    state: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    fn next_pending(
        &self,
        run: &str,
        lane: Option<(usize, usize)>,
    ) -> Result<Option<(String, Vec<String>, u32)>> {
        let row: Option<(String, String)> = self
            .db
            .prepare_cached(
                "SELECT task,args FROM run_tasks WHERE run=?1 AND state='pending'
                 AND (stage=1 OR (args!='[]' AND EXISTS(SELECT 1 FROM selections WHERE run=?1 AND issue IS NULL)))
                 AND position % ?2 = ?3 ORDER BY position LIMIT 1",
            )?
            .query_row(
                params![run, lane.map_or(1, |(_, n)| n), lane.map_or(0, |(i, _)| i)],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((task, args)) = row else {
            return Ok(None);
        };
        let last: Option<u32> = self
            .db
            .prepare_cached("SELECT max(ordinal) FROM run_attempts WHERE run=?1 AND task=?2")?
            .query_row(params![run, task], |r| r.get(0))?;
        Ok(Some((
            task,
            serde_json::from_str(&args)?,
            last.unwrap_or(0) + 1,
        )))
    }

    /// Record the attempt before it is sent, so a crash can only lead to
    /// re-sending the same attempt, never to a second one.
    fn begin(&self, run: &str, task: &str, ordinal: u32, device: &str) -> Result<String> {
        let attempt = format!("{run}-{task}-a{ordinal}");
        ensure!(valid_id(&attempt), "attempt id too long");
        let tx = self.db.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO run_attempts VALUES (?1,?2,?3,?4,?5,'submitting',NULL,?6)",
            params![run, attempt, task, ordinal, device, now_ms()],
        )?;
        tx.execute(
            "UPDATE run_tasks SET state='active' WHERE run=?1 AND task=?2",
            params![run, task],
        )?;
        tx.commit()?;
        Ok(attempt)
    }

    fn set_attempt(&self, run: &str, attempt: &str, state: &str, exit: Option<i64>) -> Result<()> {
        self.db.execute(
            "UPDATE run_attempts SET state=?3, exit_code=coalesce(?4,exit_code), updated_ms=?5
             WHERE run=?1 AND attempt=?2 AND (state != ?3 OR (?4 IS NOT NULL AND exit_code IS NOT ?4))",
            params![run, attempt, state, exit, now_ms()],
        )?;
        Ok(())
    }

    fn set_task(&self, run: &str, task: &str, state: &str, reason: Option<&str>) -> Result<()> {
        self.db.execute(
            "UPDATE run_tasks SET state=?3, reason=?4 WHERE run=?1 AND task=?2",
            params![run, task, state, reason],
        )?;
        Ok(())
    }

    /// Read the counts and attempts on one revision while the controller continues.
    pub fn details(&self, run: &str) -> Result<Details> {
        let _snapshot = self.db.unchecked_transaction()?;
        let last_update_ms = self.db.query_row(
            "SELECT max(stamp) FROM (
                SELECT max(updated_ms) AS stamp FROM run_attempts WHERE run=?1
                UNION ALL
                SELECT max(updated_ms) FROM run_observations WHERE run=?1
            )",
            [run],
            |row| row.get(0),
        )?;
        Ok(Details {
            summary: self.summary(run)?,
            paused: self.paused(run)?,
            controller_job: self.supervisor(run)?,
            last_update_ms,
            tasks: self.table(run)?,
        })
    }

    pub fn summary(&self, run: &str) -> Result<Summary> {
        // Keep counts from separate tables on one revision, also when called
        // inside the report's existing read transaction.
        let _snapshot = self
            .db
            .is_autocommit()
            .then(|| self.db.unchecked_transaction())
            .transpose()?;
        let spec = self.spec(run)?;
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut stmt = self
            .db
            .prepare("SELECT state, count(*) FROM run_tasks WHERE run=?1 GROUP BY state")?;
        for row in stmt.query_map([run], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
            let (state, n) = row?;
            counts.insert(state, n as usize);
        }
        let tasks: usize = counts.values().sum();
        let mut stmt = self.db.prepare(
            "SELECT device, count(*), sum(state='valid'),
                    sum(state IN ('submitting','committed','accepted','queued','starting','running','collecting'))
             FROM run_attempts WHERE run=?1 GROUP BY device",
        )?;
        let per_device = stmt
            .query_map([run], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    (
                        r.get::<_, usize>(1)?,
                        r.get::<_, usize>(2)?,
                        r.get::<_, usize>(3)?,
                    ),
                ))
            })?
            .collect::<rusqlite::Result<HashMap<_, _>>>()?;
        let attempts = per_device.values().map(|(n, _, _)| n).sum();
        let assigned =
            (spec.each_target || spec.targets.len() == 1).then(|| tasks / spec.targets.len());
        let devices = spec
            .targets
            .iter()
            .map(|target| {
                let (attempts, valid, active) =
                    per_device.get(&target.device).copied().unwrap_or_default();
                DeviceProgress {
                    device: target.device.clone(),
                    assigned,
                    valid,
                    active,
                    attempts,
                }
            })
            .collect();
        let retried: i64 = self.db.query_row(
            "SELECT count(DISTINCT task) FROM run_attempts WHERE run=?1 AND ordinal>1",
            [run],
            |r| r.get(0),
        )?;
        let mut stmt = self.db.prepare(
            "SELECT t.task,t.state,t.reason,a.attempt,a.device,a.state
             FROM run_tasks t LEFT JOIN run_attempts a ON a.run=t.run AND a.task=t.task
              AND a.ordinal=(SELECT max(b.ordinal) FROM run_attempts b WHERE b.run=t.run AND b.task=t.task)
             WHERE t.run=?1 AND t.state IN ('failed','blocked') ORDER BY t.position LIMIT 50",
        )?;
        let problems = stmt
            .query_map([run], |r| {
                Ok(
                    json!({"task":r.get::<_,String>(0)?,"state":r.get::<_,String>(1)?,
                    "reason":r.get::<_,Option<String>>(2)?,
                    "attempt":r.get::<_,Option<String>>(3)?,
                    "device":r.get::<_,Option<String>>(4)?,
                    "recovery":if r.get::<_,Option<String>>(5)?.as_deref()==Some("collection_failed") {"collect_existing"}else{"review"}}),
                )
            })?
            .collect::<rusqlite::Result<_>>()?;
        let get = |k: &str| counts.get(k).copied().unwrap_or(0);
        let offline = if self.db.query_row(
            "SELECT coalesce(json_extract(settings,'$.offline'),0) FROM run_context WHERE run=?1",
            [run], |r| r.get::<_,bool>(0)
        ).optional()?.unwrap_or(false) {
            let received = self.db.query_row(
                "SELECT count(*) FROM run_attempts WHERE run=?1
                 AND state IN ('accepted','queued','starting','running','collecting','valid')",
                [run], |r| r.get::<_,usize>(0)
            )?;
            Some(QueueProgress {received, ready: received == tasks})
        } else { None };
        let retest = spec
            .retest
            .map(|rule| rule.progress(self, &spec, tasks))
            .transpose()?;
        Ok(Summary {
            run: run.into(),
            mission: spec.mission,
            tasks,
            devices,
            valid: get("valid"),
            failed: get("failed"),
            blocked: get("blocked"),
            pending: get("pending") + get("active"),
            attempts,
            retried: retried as usize,
            problems,
            offline,
            retest,
        })
    }

    /// The newest run of each mission in the same order as list(). Retrieve
    /// only the two identifiers instead of decoding each complete matrix.
    pub fn missions(&self) -> Result<Vec<(String, String)>> {
        let mut stmt = self.db.prepare(
            "SELECT mission,id FROM (
                SELECT json_extract(spec,'$.mission') AS mission,id,created_ms,
                       row_number() OVER (
                           PARTITION BY json_extract(spec,'$.mission')
                           ORDER BY created_ms DESC,id
                       ) AS rank
                FROM runs
             ) WHERE rank=1 ORDER BY created_ms DESC,id",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every run, newest first.
    pub fn list(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .db
            .prepare("SELECT id FROM runs ORDER BY created_ms DESC, id")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn db(&self) -> &Connection {
        &self.db
    }

    /// Per-task record for the results directory.
    pub fn table(&self, run: &str) -> Result<Value> {
        let mut stmt = self.db.prepare(
            "SELECT t.task, t.args, t.state, t.reason,
                (SELECT json_group_array(json_object('attempt',a.attempt,'device',a.device,
                    'state',a.state,'exit_code',a.exit_code))
                 FROM run_attempts a WHERE a.run=t.run AND a.task=t.task),t.stage
             FROM run_tasks t WHERE t.run=?1 ORDER BY t.position",
        )?;
        let rows: Vec<Value> = stmt
            .query_map([run], |r| {
                let args: String = r.get(1)?;
                let attempts: String = r.get(4)?;
                Ok(json!({"task":r.get::<_,String>(0)?,
                    "args":serde_json::from_str::<Value>(&args).unwrap_or(Value::Null),
                    "state":r.get::<_,String>(2)?,"reason":r.get::<_,Option<String>>(3)?,
                    "attempts":serde_json::from_str::<Value>(&attempts).unwrap_or(Value::Null),
                    "stage":r.get::<_,i64>(5)?}))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(json!(rows))
    }
}

enum Outcome {
    /// The worker finished and the collecting state is already durable.
    Collect(Arc<Worker>, Value),
    /// Keep polling this attempt.
    Wait,
    /// The device or link is unavailable; try again later.
    Offline,
}

struct Runner<'a> {
    dev: &'a Device,
    spec: Spec,
    settings: Settings,
    runs: Runs,
    sessions: HashMap<String, Arc<Worker>>,
    replicated: bool,
    programs: BTreeMap<String, plan::ProgramInfo>,
    down_until: HashMap<String, Instant>,
    watches: HashMap<String, crate::events::Watch>,
    wake: Arc<tokio::sync::Notify>,
    fallback: HashSet<String>,
    online: placement::Online,
}

impl Runner<'_> {
    async fn session(&mut self, device: &str) -> Option<Arc<Worker>> {
        if self
            .down_until
            .get(device)
            .is_some_and(|t| Instant::now() < *t)
        {
            return None;
        }
        if !self.sessions.contains_key(device) {
            match Worker::connect(self.dev, device, &self.settings).await {
                Ok(session) => {
                    self.sessions.insert(device.to_owned(), Arc::new(session));
                }
                Err(err) => {
                    eprintln!("device {} unreachable: {err}", &device[..8]);
                    self.down_until
                        .insert(device.to_owned(), Instant::now() + Duration::from_secs(2));
                    return None;
                }
            }
        }
        self.sessions.get(device).cloned()
    }

    async fn offline(&mut self, device: &str) {
        if let Ok(active) = self.runs.active(&self.spec.run) {
            for row in active.iter().filter(|a| a.device == device) {
                self.watches.remove(&row.attempt);
            }
        }
        if let Some(session) = self.sessions.remove(device) {
            session.close().await;
        }
        self.down_until
            .insert(device.to_owned(), Instant::now() + Duration::from_secs(1));
    }

    fn grant_for(&self, device: &str) -> Result<String> {
        self.spec
            .targets
            .iter()
            .find(|t| t.device == device)
            .map(|t| t.grant.clone())
            .context("device is no longer a target")
    }

    /// Atomic attempt + task transition. A crash before commit leaves the same
    /// attempt active, including when its verified files have already arrived.
    fn finish(
        &self,
        row: &Row,
        state: &str,
        exit: Option<i64>,
        reason: Option<&str>,
        receipt: Option<Receipt>,
    ) -> Result<()> {
        let run = &self.spec.run;
        let tx = self.runs.db.unchecked_transaction()?;
        let task_state = match state {
            "valid" => {
                let receipt = receipt.context("missing receipt")?;
                tx.execute(
                    "INSERT INTO run_receipts VALUES (?1,?2,?3,?4)",
                    params![run, row.task, row.attempt, serde_json::to_string(&receipt)?],
                )?;
                "valid"
            }
            "failed" | "timed_out" | "invalid" if row.ordinal < self.spec.max_attempts => "pending",
            "failed" | "timed_out" | "invalid" => "failed",
            _ => "blocked",
        };
        self.runs.set_attempt(run, &row.attempt, state, exit)?;
        self.runs.set_task(run, &row.task, task_state, reason)?;
        tx.commit()?;
        Ok(())
    }

    fn refuse(&self, row: &Row, code: &str) -> Result<()> {
        self.finish(row, "refused", None, Some(code), None)
    }

    /// Return true only after validating the manifest and durably entering
    /// collection. A failed transfer can then resume against the same attempt.
    fn apply(&self, row: &Row, status: &Value) -> Result<bool> {
        let run = &self.spec.run;
        let state = status["state"].as_str().unwrap_or("unknown");
        let exit = status["exit_code"].as_i64();
        self.runs
            .observe(run, &row.attempt, status.get("progress"), None)?;
        if !terminal(state) {
            if state != row.state {
                self.runs.set_attempt(run, &row.attempt, state, exit)?;
            }
            // Start subscriptions on the next pass without waiting
            // for a poll. The normal pass still limits offline queue watches.
            if matches!(row.state.as_str(), "submitting" | "committed") {
                self.wake.notify_one();
            }
            return Ok(false);
        }
        match state {
            "succeeded" => {
                let Ok(files) = client::artifacts(status) else {
                    self.refuse(row, "invalid artifact manifest")?;
                    return Ok(false);
                };
                if let Some(missing) = self
                    .spec
                    .expect
                    .iter()
                    .find(|n| !files.iter().any(|a| &a.name == *n))
                {
                    self.finish(
                        row,
                        "invalid",
                        exit,
                        Some(&format!("missing result {missing}")),
                        None,
                    )
                } else {
                    if !self.runs.pin_collection(run, row, status)? {
                        self.refuse(row, "result manifest changed")?;
                        return Ok(false);
                    }
                    return Ok(true);
                }
            }
            "failed" | "timed_out" => self.finish(row, state, exit, Some(state), None),
            "cancelled" | "denied" | "blocked" => self.finish(row, state, exit, Some(state), None),
            _ => self.finish(
                row,
                "unknown",
                exit,
                Some("outcome unknown, check the worker"),
                None,
            ),
        }?;
        Ok(false)
    }

    async fn submit(&self, worker: &Worker, row: &Row, req: Submit) -> Result<Value> {
        if let Some(expected) = self.programs.get(&row.device) {
            let actual: plan::ProgramInfo = serde_json::from_value(
                worker
                    .call(
                        "grant.describe",
                        json!({"mission_id":req.mission_id,"grant_id":req.grant_id}),
                    )
                    .await?,
            )?;
            ensure!(expected.matches(actual), crate::Refusal("INTEGRITY"));
        }
        if self.replicated {
            let ack = crate::control::local(
                self.dev.home(),
                "mission.assign",
                json!({
                "mission":req.mission_id,"task":req.task_id,"attempt":req.attempt_id,
                "device":row.device,"grant":req.grant_id,"args":req.args,"priority":req.priority,
                "queue":req.queue,
                "wait_ms":2500}),
            )
            .await?;
            ensure!(
                ack["committed"] == true && ack["attempt"] == row.attempt,
                crate::Refusal("CONFLICT")
            );
            return Ok(json!({"state":"committed"}));
        }
        worker
            .submit_direct(&req, self.settings.async_launch(&self.spec))
            .await
    }

    async fn collect(&self, worker: &Worker, row: &Row, status: &Value) -> Result<Receipt> {
        let mut files = client::artifacts(status)?;
        if !self.spec.expect.is_empty() {
            files.retain(|a| self.spec.expect.contains(&a.name));
            ensure!(
                files.len() == self.spec.expect.len(),
                "result manifest changed"
            );
        }
        let program: plan::ProgramInfo = serde_json::from_value(status["program"].clone())
            .context("worker did not supply program provenance")?;
        ensure!(
            program.grant == self.grant_for(&row.device)?
                && program.mission == self.spec.mission
                && self
                    .programs
                    .get(&row.device)
                    .is_none_or(|p| p.matches(program.clone())),
            "grant changed"
        );
        let into = self.settings.into.join(&row.task);
        for artifact in &files {
            let output = worker
                .fetch(&self.spec.mission, artifact, &into)
                .await
                .context(collection::Download)?;
            if artifact.name == "benchmark.json" && self.spec.expect.contains(&artifact.name) {
                let bytes = crate::report::verified_bytes(&output, artifact, 65536)?;
                let args: Vec<String> = serde_json::from_value(status["args"].clone())?;
                let measurement =
                    crate::report::Measurement::check(&bytes, &row.task, &row.attempt, &args)?;
                if self.spec.retest.is_some() {
                    self.runs.check_measurement(
                        &self.spec.run,
                        &row.task,
                        &row.device,
                        &measurement,
                    )?;
                }
            }
        }
        Ok(Receipt {
            device: row.device.clone(),
            program,
            artifacts: files,
            inputs: status["inputs"].clone(),
            elapsed_ms: status["elapsed_ms"].as_u64(),
            collected_ms: now_ms(),
        })
    }

    /// A subscribed attempt needs no status RPC until terminal evidence,
    /// a connection error, or a change in authorization.
    fn progress(&mut self, worker: &Arc<Worker>, row: &Row) -> Result<bool> {
        if self.fallback.contains(&row.attempt)
            || !matches!(
                row.state.as_str(),
                "starting" | "running" | "queued" | "accepted"
            )
        {
            return Ok(false);
        }
        let run = &self.spec.run;
        if !self.watches.contains_key(&row.attempt) {
            let after = self.runs.cursor(run, &row.attempt)?;
            let watch = crate::events::Watch::start(
                worker.clone(),
                &self.spec.mission,
                &row.attempt,
                after,
                self.wake.clone(),
            );
            self.watches.insert(row.attempt.clone(), watch);
        }
        let watch = self.watches.get_mut(&row.attempt).expect("watch");
        loop {
            match watch.read() {
                Ok(None) => return Ok(true),
                Ok(Some(e)) if !terminal(&e.state) => self.runs.project(run, &row.attempt, &e)?,
                Ok(Some(_)) => break,
                Err(err) => {
                    if failure_code(&err).is_none() {
                        self.watches.remove(&row.attempt);
                        return Err(err.context(client::Interrupted));
                    }
                    if matches!(
                        failure_code(&err),
                        Some("UNSUPPORTED" | "BUSY" | "CURSOR_EXPIRED")
                    ) {
                        self.fallback.insert(row.attempt.clone());
                    }
                    // Reconcile against task.status. It rechecks the grant
                    // and tells us whether the connection is still usable.
                    break;
                }
            }
        }
        self.watches.remove(&row.attempt);
        Ok(false)
    }

    async fn step(&mut self, row: &Row) -> Result<Outcome> {
        let Some(worker) = self.session(&row.device).await else {
            self.runs
                .observe(&self.spec.run, &row.attempt, None, Some("device offline"))?;
            return Ok(Outcome::Offline);
        };
        match self.progress(&worker, row) {
            Ok(true) => return Ok(Outcome::Wait),
            Ok(false) => {}
            Err(e) if e.is::<client::Interrupted>() => {
                self.runs.observe(
                    &self.spec.run,
                    &row.attempt,
                    None,
                    Some("event stream interrupted"),
                )?;
                self.offline(&row.device).await;
                return Ok(Outcome::Offline);
            }
            Err(e) => return Err(e),
        }
        let run = &self.spec.run;
        let mission = &self.spec.mission;
        let args: Vec<String> = serde_json::from_str(&self.runs.db.query_row(
            "SELECT args FROM run_tasks WHERE run=?1 AND task=?2",
            params![run, row.task],
            |r| r.get::<_, String>(0),
        )?)?;
        let grant = self.grant_for(&row.device)?;
        let result = if row.state == "submitting" {
            self.submit(
                &worker,
                row,
                Submit {
                    mission_id: mission.clone(),
                    task_id: row.task.clone(),
                    attempt_id: row.attempt.clone(),
                    grant_id: grant.clone(),
                    args: args.clone(),
                    priority: self.settings.priority,
                    queue: self.settings.queue(&self.spec),
                },
            )
            .await
        } else {
            worker.status(mission, &row.attempt).await
        };
        let err = match result {
            Ok(status)
                if self.replicated
                    && row.state == "submitting"
                    && status["state"] == "committed" =>
            {
                self.runs
                    .set_attempt(run, &row.attempt, "committed", None)?;
                self.runs
                    .observe(run, &row.attempt, None, Some("waiting for dispatch"))?;
                return Ok(Outcome::Wait);
            }
            Ok(status) => {
                if status["mission_id"] != *mission
                    || status["attempt_id"] != row.attempt
                    || status["task_id"] != row.task
                    || status["grant_id"] != grant
                    || status["args"] != json!(args)
                    || status["queue"] != json!(self.settings.queue(&self.spec))
                {
                    self.refuse(row, "mismatched attempt")?;
                    return Ok(Outcome::Wait);
                }
                // Reuse the authorized terminal status in this pass. After
                // interruption, a collecting row receives a fresh status.
                if row.state != "collecting" && !self.apply(row, &status)? {
                    return Ok(Outcome::Wait);
                }
                if status["state"] != "succeeded" {
                    self.refuse(row, "outcome changed during collection")?;
                    return Ok(Outcome::Wait);
                }
                if row.state == "collecting" && !self.runs.pin_collection(run, row, &status)? {
                    self.refuse(row, "result manifest changed")?;
                    return Ok(Outcome::Wait);
                }
                if self.can_overlap(&worker, row) {
                    return Ok(Outcome::Collect(worker, status));
                }
                return self.download(&worker, row, &status).await;
            }
            Err(e) if row.state == "committed" && failure_code(&e) == Some("NOT_FOUND") => {
                return Ok(Outcome::Wait);
            }
            Err(e) => e,
        };
        self.handle_failure(row, err).await
    }

    /// The only operation left is a local file copy. Single-slot runs and
    /// resumed transfers retain their strict order. Remote, replicated and
    /// mixed runs may need the receipt to decide where to dispatch next.
    fn can_overlap(&self, worker: &Worker, row: &Row) -> bool {
        matches!(worker, Worker::Local(_))
            && self.spec.targets.len() == 1
            && !self.replicated
            && self.settings.async_launch(&self.spec)
            && matches!(
                row.state.as_str(),
                "starting" | "running" | "queued" | "accepted"
            )
    }

    async fn download(&mut self, worker: &Worker, row: &Row, status: &Value) -> Result<Outcome> {
        let err = match self.collect(worker, row, status).await {
            Ok(receipt) => {
                self.learn(&receipt);
                self.finish(row, "valid", None, None, Some(receipt))?;
                return Ok(Outcome::Wait);
            }
            Err(e)
                if failure_code(&e).is_none()
                    && e.downcast_ref::<client::Interrupted>().is_none() =>
            {
                let run = &self.spec.run;
                let detail = format!(
                    "collection failed: {e:#}. Resolve the local conflict or storage issue, then use sundancer matrix resume {run} to fetch this attempt again"
                );
                if status["exit_code"] == 0 && e.is::<collection::Download>() {
                    self.finish(row, "collection_failed", Some(0), Some(&detail), None)?;
                } else {
                    self.refuse(row, &format!("collection failed: {e}"))?;
                }
                return Ok(Outcome::Wait);
            }
            Err(e) => e,
        };
        self.handle_failure(row, err).await
    }

    async fn handle_failure(&mut self, row: &Row, err: anyhow::Error) -> Result<Outcome> {
        let run = &self.spec.run;
        match failure_code(&err) {
            Some(code @ ("BUSY" | "NOT_READY" | "NO_QUORUM")) => {
                self.runs.observe(run, &row.attempt, None, Some(code))?;
                Ok(Outcome::Wait)
            }
            Some(code) => {
                // A missing accepted attempt is ambiguous. Never turn it
                // back into a new submission after a worker loses evidence.
                self.refuse(row, code)?;
                Ok(Outcome::Wait)
            }
            None => {
                self.runs
                    .observe(run, &row.attempt, None, Some("connection interrupted"))?;
                self.offline(&row.device).await;
                Ok(Outcome::Offline)
            }
        }
    }

    fn reservations(&self) -> Result<HashMap<String, u32>> {
        // For shared runs a fast target may use up its allowance long
        // before the other targets. Include all in-flight reservations
        // and retries in the local estimate. Admission remains authoritative.
        if self.spec.each_target
            || (self.settings.roi_attempt_ms.is_none()
                && self.programs.values().all(|g| g.remaining_runs.is_none()))
        {
            return Ok(HashMap::new());
        }
        let mut totals = self
            .runs
            .db
            .prepare("SELECT device,count(*) FROM run_attempts WHERE run=?1 GROUP BY device")?;
        Ok(totals
            .query_map([&self.spec.run], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    fn pick_target(
        &self,
        load: &HashMap<String, usize>,
        used: &HashMap<String, u32>,
        allocation: &placement::Allocation,
    ) -> Result<Option<(String, String, u32)>> {
        let depleted = |id: &str| {
            !self.spec.each_target
                && self
                    .programs
                    .get(id)
                    .and_then(|g| g.remaining_runs)
                    .is_some_and(|n| used.get(id).copied().unwrap_or(0) >= n)
        };
        let all_depleted = self.spec.targets.iter().all(|t| depleted(&t.device));
        let choices = self
            .spec
            .targets
            .iter()
            .enumerate()
            .filter(|(_, t)| all_depleted || !depleted(&t.device))
            .filter(|(_, t)| {
                self.down_until
                    .get(&t.device)
                    .is_none_or(|until| Instant::now() >= *until)
            })
            .filter(|(_, t)| {
                self.settings.offline
                    || self
                        .settings
                        .per_device
                        .is_none_or(|cap| load.get(&t.device).copied().unwrap_or(0) < cap)
            });
        let rank = |(i, t): &(usize, &Target)| {
            let queued = load.get(&t.device).copied().unwrap_or(0);
            let assigned = if self.settings.offline {
                queued
            } else {
                used.get(&t.device).copied().unwrap_or(0) as usize
            };
            let exhausted = allocation
                .limits
                .get(*i)
                .is_some_and(|&limit| assigned >= limit);
            // Replay breaks ties by load and declaration order. Use new
            // timing evidence when dispatching outside the planned counts.
            let estimate = if allocation.limits.is_empty() || exhausted {
                self.online.estimate(&t.device)
            } else {
                None
            };
            (exhausted, allocation.rank(*i, assigned), queued, estimate)
        };
        // In a shared queue the next task does not depend on the worker.
        // min_by_key preserves the first declaration on equal ranks.
        if !self.spec.each_target {
            let Some((_, target)) = choices.min_by_key(rank) else {
                return Ok(None);
            };
            return Ok(self
                .runs
                .next_pending(&self.spec.run, None)?
                .map(|(task, _, ordinal)| (target.device.clone(), task, ordinal)));
        }
        let mut choices: Vec<_> = choices.collect();
        choices.sort_by_cached_key(rank);
        for (i, target) in choices {
            let lane = Some((i, self.spec.targets.len()));
            if let Some((task, _, ordinal)) = self.runs.next_pending(&self.spec.run, lane)? {
                return Ok(Some((target.device.clone(), task, ordinal)));
            }
        }
        Ok(None)
    }

    async fn run(&mut self) -> Result<Summary> {
        let run = self.spec.run.clone();
        let service_ms = if (self.settings.offline || self.settings.roi_attempt_ms.is_some())
            && !self.spec.each_target
            && self.spec.targets.len() > 1
        {
            self.runs
                .paired_timings(&self.spec, &self.programs)
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        // This controller holds the run lease. Every new reservation from
        // here on is accounted for immediately after begin, including retries.
        let mut used = self.reservations()?;
        let mut allocation = placement::Allocation::default();
        let mut planned = false;
        loop {
            // Monitor the head of each offline queue. Farther queued tasks
            // have already been acknowledged and need no per-task stream yet.
            let mut queued = HashMap::new();
            let mut completed = Vec::new();
            for row in self.runs.active(&run)? {
                if self.settings.offline && row.state == "queued" {
                    let position = queued.entry(row.device.clone()).or_insert(0usize);
                    *position += 1;
                    if *position > self.settings.worker_limit(&self.spec).clamp(2, 32)
                        && !self.watches.contains_key(&row.attempt)
                    {
                        continue;
                    }
                }
                if let Outcome::Collect(worker, status) = self.step(&row).await? {
                    completed.push((row, worker, status));
                }
            }
            // Fill slots released by confirmed local completions before
            // fsync of their files. Keep the original attempt active in the
            // journal until every download has been verified and recorded.
            let mut active = self.runs.active(&run)?;
            if !completed.is_empty() {
                active.retain(|row| {
                    row.state != "collecting"
                        || !completed.iter().any(|(r, _, _)| r.attempt == row.attempt)
                });
            }
            let mut load = HashMap::new();
            for row in &active {
                *load.entry(row.device.clone()).or_default() += 1;
            }
            if !planned || self.settings.offline {
                allocation = self.preload(&load, &used, &service_ms)?;
                if !self.settings.offline {
                    // The online target counts include completed attempts,
                    // while the model only considered outstanding work.
                    for (limit, target) in allocation.limits.iter_mut().zip(&self.spec.targets) {
                        let id = &target.device;
                        *limit += (used.get(id).copied().unwrap_or_default() as usize)
                            .saturating_sub(load.get(id).copied().unwrap_or_default());
                    }
                }
                planned = true;
            }
            let mut defer = None;
            loop {
                if (!self.settings.offline && active.len() >= self.settings.concurrency)
                    || self.runs.paused(&run)?
                {
                    break;
                }
                let Some((device, task, ordinal)) = self.pick_target(&load, &used, &allocation)?
                else {
                    break;
                };
                defer = if !self.settings.offline && !allocation.limits.is_empty() {
                    self.wait_for_plan(&device, &used, &allocation.limits, &service_ms)?
                } else {
                    self.defer(&device, &load)?
                };
                if defer.is_some() {
                    break;
                }
                let attempt = self.runs.begin(&run, &task, ordinal, &device)?;
                let row = Row {
                    attempt,
                    task,
                    ordinal,
                    device,
                    state: "submitting".into(),
                };
                self.step(&row).await?;
                *used.entry(row.device.clone()).or_default() += 1;
                // A rejected or immediately completed submission might
                // have freed this slot already. Only the current task can
                // change here. Avoid reloading the whole queue per sample.
                let reserved: bool = self.runs.db.query_row(
                    "SELECT state='active' FROM run_tasks WHERE run=?1 AND task=?2",
                    params![run, row.task],
                    |r| r.get(0),
                )?;
                if reserved {
                    *load.entry(row.device.clone()).or_default() += 1;
                    active.push(row);
                }
            }
            for (row, worker, status) in completed {
                self.download(&worker, &row, &status).await?;
            }
            // Skip full matrix aggregation while a worker is still running.
            if active.is_empty()
                && let Some(rule) = self.spec.retest
                && rule.advance(&self.runs, &self.spec)?
            {
                planned = false;
                continue;
            }
            if active.is_empty() && !self.runs.db.query_row(
                "SELECT EXISTS(SELECT 1 FROM run_tasks WHERE run=?1 AND state IN ('pending','active'))",
                [&run], |r| r.get::<_,bool>(0),
            )? {
                let report = self.runs.publish(&run)?;
                ensure!(
                    report.verified == report.summary.valid,
                    "collected results missing or changed, see report.md"
                );
                // All results are published. Drain independent endpoints
                // together and wait for every close to finish.
                futures_util::future::join_all(self.sessions.drain().map(|(_, session)| async move {
                    session.close().await;
                })).await;
                return Ok(report.summary);
            }
            let interval = if !active.is_empty()
                && active.iter().all(|r| self.watches.contains_key(&r.attempt))
            {
                Duration::from_secs(2)
            } else {
                self.settings.poll
            };
            tokio::select! {
                _=self.wake.notified()=>{},
                _=tokio::time::sleep(defer.unwrap_or(interval).min(interval))=>{},
            }
        }
    }
}

fn lock_file(home: &Path, run: &str, kind: &str) -> Result<fs::File> {
    ensure!(valid_id(run) && run.len() <= 24, "invalid run id");
    Ok(OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(home.join("runtime").join(format!("{kind}-{run}.lock")))?)
}

/// Serialize registration of foreground and background controllers. The
/// short-lived launch guard is separate from the controller's lifetime lock.
pub fn launch_guard(home: &Path, run: &str) -> Result<fs::File> {
    let lock = lock_file(home, run, "launch")?;
    lock.lock()?;
    Ok(lock)
}

pub fn controller_active(home: &Path, run: &str) -> Result<bool> {
    Ok(crate::controller_lease::active(
        lock_file(home, run, "probe")?,
        lock_file(home, run, "controller")?,
    )?)
}

fn controller_lock(home: &Path, run: &str) -> Result<fs::File> {
    crate::controller_lease::claim(
        lock_file(home, run, "probe")?,
        lock_file(home, run, "controller")?,
    )
    .context("this run already has a controller")
}

/// Run or resume a matrix until every task is valid, failed after its
/// attempts, or blocked on something a person must decide.
pub async fn run(dev: &Device, spec: Spec, settings: Settings) -> Result<Summary> {
    spec.validate()?;
    let mut runs = Runs::open(dev.home())?;
    let approval = if settings.needs_preview(&spec) && !runs.exists(&spec.run)? {
        Some(plan::preview(dev, spec.clone(), settings.clone()).await?)
    } else {
        None
    };
    let launch = launch_guard(dev.home(), &spec.run)?;
    let _lock = controller_lock(dev.home(), &spec.run)?;
    let settings = runs.configure(dev, &spec, settings, approval.as_ref())?;
    drop(launch);
    let replicated = plan::replicated(dev, &spec.mission)?;
    let approved: Option<String> = runs.db.query_row(
        "SELECT approved FROM run_context WHERE run=?1",
        [&spec.run],
        |r| r.get(0),
    )?;
    let programs = approved
        .map(|s| serde_json::from_str(&s))
        .transpose()?
        .unwrap_or_default();
    let mut runner = Runner {
        dev,
        spec,
        settings,
        runs,
        replicated,
        programs,
        sessions: HashMap::new(),
        down_until: HashMap::new(),
        watches: HashMap::new(),
        wake: Arc::new(tokio::sync::Notify::new()),
        fallback: HashSet::new(),
        online: placement::Online::default(),
    };
    runner.run().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controller_probes_respect_the_existing_lifetime_lock() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path();
        fs::create_dir(home.join("runtime"))?;
        let legacy = lock_file(home, "lab", "controller")?;
        legacy.try_lock()?;
        assert!(controller_active(home, "lab")?);
        assert!(controller_lock(home, "lab").is_err());
        assert!(!controller_active(home, "other")?);
        drop(legacy);
        let current = controller_lock(home, "lab")?;
        assert!(controller_active(home, "lab")?);
        assert!(matches!(
            lock_file(home, "lab", "controller")?.try_lock(),
            Err(fs::TryLockError::WouldBlock)
        ));
        drop(current);
        assert!(!controller_active(home, "lab")?);
        Ok(())
    }

    #[test]
    fn journal_mode_is_chosen_only_for_new_local_history() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mode = |db: &Connection| {
            db.pragma_query_value(None, "journal_mode", |r| r.get::<_, String>(0))
        };
        let sync =
            |db: &Connection| db.pragma_query_value(None, "synchronous", |r| r.get::<_, i64>(0));
        let expected = if local_history(dir.path()) {
            "wal"
        } else {
            "delete"
        };
        {
            let runs = Runs::open(dir.path())?;
            assert_eq!(mode(&runs.db)?, expected);
            assert!(sync(&runs.db)? >= 2);
            runs.select_agent("codex")?;
            let view = Runs::for_display(dir.path())?;
            assert_eq!(view.focus()?.1, "codex");
            assert_eq!(mode(&view.db)?, expected);
        }
        let reopened = Runs::open(dir.path())?;
        assert_eq!(mode(&reopened.db)?, expected);
        assert!(sync(&reopened.db)? >= 2);
        assert_eq!(reopened.focus()?.1, "codex");

        let existing = tempfile::tempdir()?;
        let path = existing.path().join("runtime");
        fs::create_dir_all(&path)?;
        fs::File::create(path.join("runs.db"))?;
        assert_eq!(mode(&Runs::open(existing.path())?.db)?, "delete");
        let display = tempfile::tempdir()?;
        assert_eq!(mode(&Runs::for_display(display.path())?.db)?, "delete");
        assert_eq!(mode(&Runs::open(display.path())?.db)?, "delete");
        Ok(())
    }

    #[test]
    fn concurrent_first_opens_keep_one_consistent_history() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().canonicalize()?;
        let barrier = std::sync::Barrier::new(8);
        std::thread::scope(|scope| -> Result<()> {
            let mut handles = Vec::new();
            for _ in 0..8 {
                handles.push(scope.spawn(|| -> Result<()> {
                    barrier.wait();
                    let runs = Runs::open(&home)?;
                    assert_eq!(
                        runs.db
                            .pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))?,
                        7
                    );
                    runs.select_agent("codex")?;
                    Ok(())
                }));
            }
            for h in handles {
                h.join().unwrap()?;
            }
            Ok(())
        })?;
        let reopened = Runs::open(&home)?;
        assert_eq!(reopened.focus()?.1, "codex");
        assert_eq!(
            reopened
                .db
                .pragma_query_value(None, "integrity_check", |r| r.get::<_, String>(0))?,
            "ok"
        );
        Ok(())
    }

    #[test]
    fn a_lost_writer_preserves_only_committed_history() -> Result<()> {
        const CHILD: &str = "SUNDANCER_TEST_LOST_WRITER";
        if std::env::var_os(CHILD).is_some() {
            let runs = Runs::open(&std::env::current_dir()?)?;
            runs.select_agent("codex")?;
            runs.db.execute_batch("BEGIN IMMEDIATE")?;
            runs.select_agent("claude")?;
            // No connection close, rollback or application checkpoint.
            std::process::exit(73);
        }
        let dir = tempfile::tempdir()?;
        let status = std::process::Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "matrix::tests::a_lost_writer_preserves_only_committed_history",
            ])
            .current_dir(dir.path())
            .env(CHILD, "1")
            .status()?;
        assert_eq!(status.code(), Some(73));
        if local_history(dir.path()) {
            assert!(dir.path().join("runtime/runs.db-wal").metadata()?.len() > 0);
        }
        let reopened = Runs::open(dir.path())?;
        assert_eq!(reopened.focus()?.1, "codex");
        assert_eq!(
            reopened
                .db
                .pragma_query_value(None, "integrity_check", |r| r.get::<_, String>(0))?,
            "ok"
        );
        Ok(())
    }

    #[test]
    fn displaying_v6_history_defers_migration_and_cannot_write() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("runtime");
        fs::create_dir_all(&root)?;
        let db = Connection::open(root.join("runs.db"))?;
        for ddl in [
            include_str!("runs.sql"),
            include_str!("runs_v2.sql"),
            include_str!("runs_v3.sql"),
            include_str!("runs_v4.sql"),
            include_str!("runs_v5.sql"),
            include_str!("runs_v6.sql"),
        ] {
            db.execute_batch(ddl)?;
        }
        let version = || db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0));
        let view = Runs::for_display(dir.path())?;
        assert_eq!(view.focus()?, (None, "auto".into()));
        assert!(view.finished()?.is_empty());
        assert!(view.select_agent("codex").is_err());
        assert_eq!(version()?, 6);
        Runs::open(dir.path())?.select_agent("claude")?;
        assert_eq!(version()?, 7);
        assert_eq!(view.focus()?, (None, "claude".into()));
        Ok(())
    }

    #[test]
    fn v4_runs_keep_old_settings_and_gain_private_history() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().canonicalize()?;
        let root = home.join("runtime");
        fs::create_dir_all(&root)?;
        let path = root.join("runs.db");
        {
            let db = Connection::open(&path)?;
            for ddl in [
                include_str!("runs.sql"),
                include_str!("runs_v2.sql"),
                include_str!("runs_v3.sql"),
                include_str!("runs_v4.sql"),
            ] {
                db.execute_batch(ddl)?;
            }
            let settings = json!({"concurrency":2,"priority":0,"routes":{},"per_device":1,
                "no_mdns":true,"into":home.join("old"),"poll":{"secs":1,"nanos":0}});
            db.execute(
                "INSERT INTO runs VALUES ('bench',?1,10)",
                [serde_json::to_string(&spec())?],
            )?;
            db.execute("INSERT INTO run_context(run,destination,settings,replicated) VALUES ('bench','old',?1,0)",
                [settings.to_string()])?;
            db.execute_batch(
                "INSERT INTO run_tasks VALUES('bench','t1',0,'[]','valid',NULL);
                INSERT INTO analyses VALUES('an-old',0,'bench','why?','codex',NULL,'completed',NULL,
                '{\"summary\":\"the first measurement\",\"findings\":[\"local finding\"],\"next_steps\":[\"local suggestion\"]}',11);",
            )?;
        }
        let runs = Runs::open(&home)?;
        assert_eq!(runs.spec("bench")?, spec());
        assert!(!runs.settings("bench")?.offline);
        assert_eq!(runs.focus()?, (None, "auto".to_string()));
        assert_eq!(
            runs.db()
                .query_row("SELECT stage FROM run_tasks", [], |r| r.get::<_, usize>(0))?,
            1
        );
        runs.select_run("bench")?;
        runs.select_agent("claude")?;
        runs.note("bench", "local only")?;
        assert!(runs.note("bench", "sd1.secret").is_err());
        drop(runs);
        let runs = Runs::open(&home)?;
        assert_eq!(runs.focus()?, (Some("bench".into()), "claude".to_string()));
        assert_eq!(runs.history("bench", false)?.len(), 3);
        let summary = serde_json::to_string(&runs.history("bench", false)?)?;
        assert!(!summary.contains("details") && !summary.contains("status"));
        let revision = runs.conversation_revision("bench")?;
        for _ in 0..100 {
            runs.note("bench", "another local note")?;
        }
        assert_eq!(runs.conversation_revision("bench")?, revision);
        let entries = runs.conversation("bench")?;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].status.as_deref(), Some("completed"));
        let details = entries[0].details.as_ref().unwrap();
        assert_eq!(details.findings, ["local finding"]);
        assert_eq!(details.next_steps, ["local suggestion"]);
        let excerpt = runs.excerpt("bench")?;
        assert_eq!(excerpt.question, "why?");
        assert_eq!(excerpt.summary, "the first measurement");
        assert!(!serde_json::to_string(&excerpt)?.contains("local"));
        assert!(runs.excerpt("foreign").is_err());
        runs.db().pragma_update(None, "user_version", 100)?;
        assert!(Runs::open(&home).is_err());
        Ok(())
    }

    fn spec() -> Spec {
        Spec {
            run: "bench".into(),
            retest: None,
            each_target: false,
            mission: "m1".into(),
            params: vec![
                ("batch".into(), vec!["1".into(), "2".into()]),
                ("ctx".into(), vec!["a".into(), "b".into(), "c".into()]),
            ],
            repeats: 2,
            max_attempts: 2,
            expect: vec!["result.csv".into()],
            targets: vec![Target {
                device: "1d1dd761b43bc1942fde21ad1ab2dbd49000396b34c7b170d0c4327846d0fc69".into(),
                grant: "g1".into(),
            }],
        }
    }

    fn runner(dev: &Device, spec: Spec) -> Result<Runner<'_>> {
        let mut runs = Runs::open(dev.home())?;
        runs.prepare(&spec)?;
        Ok(Runner {
            dev,
            settings: Settings::for_run(dev, &spec.run),
            spec,
            runs,
            replicated: false,
            programs: BTreeMap::new(),
            sessions: HashMap::new(),
            down_until: HashMap::new(),
            watches: HashMap::new(),
            wake: Arc::new(tokio::sync::Notify::new()),
            fallback: HashSet::new(),
            online: placement::Online::default(),
        })
    }

    #[test]
    fn selecting_a_worker_observes_current_capacity_and_pending_lanes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let dev = Device::open(&dir.path().join("ctl"))?;
        let mut spec = spec();
        let first = spec.targets[0].device.clone();
        let second = dev.id().to_string();
        spec.targets.push(Target {
            device: second.clone(),
            grant: "g1".into(),
        });
        let used = HashMap::new();
        let plan = placement::Allocation::default();
        for separate in [false, true] {
            spec.run = if separate { "lanes" } else { "shared" }.into();
            spec.each_target = separate;
            let r = runner(&dev, spec.clone())?;
            let pick = |busy: &HashMap<String, usize>| r.pick_target(busy, &used, &plan);
            let empty = HashMap::new();
            let (peer, task, ordinal) = pick(&empty)?.unwrap();
            assert_eq!(peer, first);
            assert_eq!(ordinal, 1);
            let (peer, other, _) = pick(&HashMap::from([(first.clone(), 1)]))?.unwrap();
            assert_eq!(peer, second);
            assert_eq!(task == other, !separate);
            // Reusing a prepared query must see changes to earlier lanes.
            r.runs.db.execute(
                "UPDATE run_tasks SET state='blocked' WHERE run=?1 AND position%2=0",
                [&spec.run],
            )?;
            let (peer, next, _) = pick(&empty)?.unwrap();
            assert_ne!(next, task);
            assert_eq!(&peer, if separate { &second } else { &first });
            r.runs.db.execute(
                "UPDATE run_tasks SET state='blocked' WHERE run=?1",
                [&spec.run],
            )?;
            assert!(pick(&empty)?.is_none());
        }
        Ok(())
    }

    fn with_history(dev: &Device) -> Result<Runner<'_>> {
        let mut spec = spec();
        spec.params[1].1.truncate(2); // Two parameters, two values each, two repeats.
        spec.targets.push(Target {
            device: dev.id().to_string(),
            grant: "g1".into(),
        });
        let mut runner = runner(dev, spec.clone())?;
        let program: plan::ProgramInfo = serde_json::from_value(json!({
            "grant":"g1", "mission":"m1", "digest":"a".repeat(64), "args":[],
            "expires_ms":i64::MAX, "remaining_runs":8, "pool":"cpu",
            "os":"linux", "arch":"x86_64", "backend":"native", "sandbox":false
        }))?;
        for t in &spec.targets {
            runner.programs.insert(t.device.clone(), program.clone());
        }
        let mut prior = spec.clone();
        prior.run = "history".into();
        prior.each_target = true;
        runner.runs.prepare(&prior)?;
        for (i, target) in spec.targets.iter().enumerate() {
            for arg in 0..2 {
                let task = format!("d{}-c00{arg}-r1", i + 1);
                let attempt = runner.runs.begin("history", &task, 1, &target.device)?;
                runner
                    .runs
                    .set_attempt("history", &attempt, "valid", Some(0))?;
                runner.runs.set_task("history", &task, "valid", None)?;
                let receipt = Receipt {
                    device: target.device.clone(),
                    program: program.clone(),
                    inputs: Value::Null,
                    artifacts: vec![],
                    elapsed_ms: Some([100, 400][i]),
                    collected_ms: now_ms(),
                };
                runner.runs.db.execute(
                    "INSERT INTO run_receipts VALUES ('history',?1,?2,?3)",
                    params![task, attempt, serde_json::to_string(&receipt)?],
                )?;
            }
            if i == 0 {
                assert!(
                    runner
                        .runs
                        .paired_timings(&spec, &runner.programs)?
                        .is_empty()
                );
            }
        }
        Ok(runner)
    }

    #[test]
    fn a_plan_breaks_ties_in_declaration_order_even_after_learning() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let dev = Device::open(&dir.path().join("ctl"))?;
        let mut runner = with_history(&dev)?;
        let fast = runner.spec.targets[0].device.clone();
        let slow = runner.spec.targets[1].device.clone();
        runner.settings.roi_attempt_ms = Some(10);
        runner.spec.targets.swap(0, 1);
        let empty = HashMap::new();
        let mut planned = runner.preload(&empty, &HashMap::new(), &[100, 100])?;
        assert_eq!(planned.limits, [4, 4]);
        for (id, elapsed) in [(&fast, 100), (&slow, 400)] {
            runner.learn(&Receipt {
                device: id.clone(),
                program: runner.programs[id].clone(),
                inputs: Value::Null,
                artifacts: vec![],
                elapsed_ms: Some(elapsed),
                collected_ms: now_ms(),
            });
        }
        assert_eq!(runner.online.estimate(&fast), Some(100));
        assert_eq!(runner.online.estimate(&slow), Some(400));
        let used = HashMap::from([(fast.clone(), 1), (slow.clone(), 1)]);
        let pick = |plan: &placement::Allocation| {
            runner
                .pick_target(&empty, &used, plan)
                .map(|v| v.unwrap().0)
        };
        assert_eq!(pick(&placement::Allocation::default())?, fast);
        assert_eq!(pick(&planned)?, slow);
        planned.limits.fill(1);
        assert_eq!(pick(&planned)?, fast);
        Ok(())
    }

    #[test]
    fn online_only_defers_a_short_backlog_for_a_healthy_faster_worker() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let dev = Device::open(&dir.path().join("ctl"))?;
        let mut runner = with_history(&dev)?;
        let fast = runner.spec.targets[0].device.clone();
        let slow = runner.spec.targets[1].device.clone();
        let load = HashMap::from([(fast.clone(), 1)]);
        let attempt = runner.runs.begin("bench", "c000-r1", 1, &fast)?;
        runner
            .runs
            .set_attempt("bench", &attempt, "running", None)?;
        assert_eq!(runner.defer(&slow, &load)?, None);
        let mut receipt = Receipt {
            device: fast.clone(),
            program: runner.programs[&fast].clone(),
            inputs: Value::Null,
            artifacts: vec![],
            elapsed_ms: Some(100),
            collected_ms: now_ms(),
        };
        runner.learn(&receipt);
        assert_eq!(runner.online.estimate(&fast), None);
        receipt.device = slow.clone();
        receipt.elapsed_ms = Some(400);
        runner.learn(&receipt);
        assert_eq!(runner.online.estimate(&fast), Some(100));
        assert_eq!(runner.defer(&slow, &load)?, None); // Seven tasks still pending.
        runner.runs.db.execute(
            "UPDATE run_tasks SET state='valid' WHERE run='bench' AND position BETWEEN 1 AND 5",
            [],
        )?;
        assert!(runner.defer(&slow, &load)?.is_some());
        runner
            .down_until
            .insert(fast.clone(), Instant::now() + Duration::from_secs(10));
        assert_eq!(runner.defer(&slow, &load)?, None);
        runner.down_until.clear();
        runner
            .runs
            .db
            .execute("UPDATE run_attempts SET updated_ms=0 WHERE run='bench'", [])?;
        assert_eq!(runner.defer(&slow, &load)?, None);
        receipt.program.max_runs = Some(1);
        runner.learn(&receipt);
        assert_eq!(runner.online.estimate(&fast), None);
        Ok(())
    }

    #[test]
    fn online_roi_waits_only_for_the_live_worker_with_planned_work() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let dev = Device::open(&dir.path().join("ctl"))?;
        let mut runner = with_history(&dev)?;
        runner.settings.per_device = Some(2);
        assert!(runner.settings.async_launch(&runner.spec));
        runner.settings.roi_attempt_ms = Some(10);
        assert!(!runner.settings.async_launch(&runner.spec));
        let fast = runner.spec.targets[0].device.clone();
        let slow = runner.spec.targets[1].device.clone();
        let times = runner.runs.paired_timings(&runner.spec, &runner.programs)?;
        let limits = runner
            .preload(&HashMap::new(), &HashMap::new(), &times)?
            .limits;
        assert_eq!(limits, [8, 0]);
        let attempt = runner.runs.begin("bench", "c000-r1", 1, &fast)?;
        let used = runner.reservations()?;
        let wait = |r: &Runner<'_>| r.wait_for_plan(&slow, &used, &limits, &times);
        assert_eq!(wait(&runner)?, None);
        runner
            .runs
            .set_attempt("bench", &attempt, "running", None)?;
        assert!(wait(&runner)?.is_some_and(|d| d <= Duration::from_millis(350)));
        assert_eq!(runner.wait_for_plan(&fast, &used, &limits, &times)?, None);
        assert_eq!(runner.wait_for_plan(&slow, &used, &[1, 0], &times)?, None);
        runner
            .down_until
            .insert(fast.clone(), Instant::now() + Duration::from_secs(5));
        assert_eq!(wait(&runner)?, None);
        runner.down_until.clear();
        runner
            .runs
            .db
            .execute("UPDATE run_attempts SET updated_ms=0 WHERE run='bench'", [])?;
        assert_eq!(wait(&runner)?, None);
        runner.programs.get_mut(&fast).unwrap().remaining_runs = Some(4);
        assert_eq!(
            runner
                .preload(&HashMap::from([(fast, 1)]), &used, &times)?
                .limits,
            [4, 4]
        );
        Ok(())
    }

    #[test]
    fn offline_queue_uses_only_recent_paired_timings_within_grants() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let dev = Device::open(&dir.path().join("ctl"))?;
        let mut runner = with_history(&dev)?;
        runner.settings.offline = true;
        let spec = runner.spec.clone();
        let times = runner.runs.paired_timings(&spec, &runner.programs)?;
        assert_eq!(times, [100, 400]);
        let fast = &spec.targets[0].device;
        let slow = &spec.targets[1].device;
        let mut load = HashMap::new();
        let allocation = runner.preload(&load, &HashMap::new(), &times)?;
        for _ in 0..8 {
            let (device, _, _) = runner
                .pick_target(&load, &HashMap::new(), &allocation)?
                .unwrap();
            *load.entry(device).or_default() += 1;
        }
        assert_eq!((load[fast], load[slow]), (7, 1));
        let used = HashMap::from([(fast.clone(), 8)]);
        assert_eq!(
            runner
                .pick_target(&HashMap::new(), &used, &allocation)?
                .unwrap()
                .0,
            *slow
        );
        let mut changed = runner.programs.clone();
        changed.get_mut(fast).unwrap().expires_ms -= 1;
        assert!(runner.runs.paired_timings(&spec, &changed)?.is_empty());
        runner.runs.db.execute(
            "UPDATE run_receipts SET receipt=json_set(receipt,'$.collected_ms',0)
            WHERE task='d1-c000-r1'",
            [],
        )?;
        assert!(
            runner
                .runs
                .paired_timings(&spec, &runner.programs)?
                .is_empty()
        );
        Ok(())
    }

    #[test]
    fn collection_resume_is_bound_to_a_success_and_unchanged_manifest() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let dev = Device::open(&dir.path().join("ctl"))?;
        let mut runner = runner(&dev, spec())?;
        let device = &runner.spec.targets[0].device;
        for task in ["c000-r1", "c000-r2", "c001-r1"] {
            runner.runs.begin("bench", task, 1, device)?;
        }
        let rows = runner.runs.active("bench")?;
        let mut done = json!({"state":"succeeded","exit_code":0,"artifacts":[
            {"name":"result.csv","artifact_id":"a","size":1,"digest":"a".repeat(64)}
        ]});
        assert!(runner.apply(&rows[0], &done)?);
        runner.finish(
            &rows[0],
            "collection_failed",
            Some(0),
            Some("output conflict"),
            None,
        )?;
        runner.refuse(&rows[1], "DENIED")?;
        runner.finish(&rows[2], "unknown", None, Some("outcome unknown"), None)?;
        assert_eq!(runner.runs.retry_collections("bench")?, 1);
        assert_eq!(runner.runs.retry_collections("bench")?, 0);
        let active = runner.runs.active("bench")?;
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].attempt, rows[0].attempt);
        assert_eq!(active[0].state, "collecting");
        assert!(runner.runs.pin_collection("bench", &active[0], &done)?);
        done["artifacts"][0]["digest"] = json!("b".repeat(64));
        assert!(!runner.runs.pin_collection("bench", &active[0], &done)?);
        assert_eq!(runner.runs.summary("bench")?.attempts, 3);
        Ok(())
    }

    #[test]
    fn new_work_wakes_once_and_only_a_valid_manifest_enters_collection() -> Result<()> {
        use futures_util::FutureExt;

        let dir = tempfile::tempdir()?;
        let dev = Device::open(&dir.path().join("ctl"))?;
        let runner = runner(&dev, spec())?;
        let device = &runner.spec.targets[0].device;
        runner.runs.begin("bench", "c000-r1", 1, device)?;
        runner.runs.begin("bench", "c000-r2", 1, device)?;
        let rows = runner.runs.active("bench")?;
        let running = json!({"state":"running"});
        assert!(!runner.apply(&rows[0], &running)?);
        assert!(runner.wake.notified().now_or_never().is_some());
        let rows = runner.runs.active("bench")?;
        assert!(!runner.apply(&rows[0], &running)?);
        assert!(runner.wake.notified().now_or_never().is_none());

        let mut done = json!({"state":"succeeded","exit_code":0,"artifacts":[]});
        assert!(!runner.apply(&rows[1], &done)?);
        done["artifacts"] = json!([{"name":"result.csv","artifact_id":"a","size":1,
            "digest":"a".repeat(64)}]);
        assert!(runner.apply(&rows[0], &done)?);
        let reopened = Runs::open(dev.home())?;
        let active = reopened.active("bench")?;
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].attempt, rows[0].attempt);
        assert_eq!(active[0].state, "collecting");
        assert_eq!(reopened.next_pending("bench", None)?.unwrap().2, 2);
        Ok(())
    }

    #[test]
    fn only_new_completions_on_a_parallel_local_queue_can_overlap() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let dev = Device::open(&dir.path().join("ctl"))?;
        let mut config = spec();
        config.targets[0].device = dev.id().to_string();
        let mut runner = runner(&dev, config)?;
        let worker = Worker::Local(dev.clone());
        let device = dev.id().to_string();
        runner.runs.begin("bench", "c000-r1", 1, &device)?;
        let mut row = runner.runs.active("bench")?.remove(0);
        runner.settings.per_device = Some(2);
        assert!(!runner.can_overlap(&worker, &row));
        row.state = "collecting".into();
        assert!(!runner.can_overlap(&worker, &row));
        row.state = "running".into();
        assert!(runner.can_overlap(&worker, &row));
        runner.settings.per_device = Some(1);
        assert!(!runner.can_overlap(&worker, &row));
        runner.settings.per_device = Some(2);
        runner.settings.offline = true;
        assert!(!runner.can_overlap(&worker, &row));
        runner.settings.offline = false;
        runner.replicated = true;
        assert!(!runner.can_overlap(&worker, &row));
        runner.replicated = false;
        runner.spec.targets.push(spec().targets.remove(0));
        assert!(!runner.can_overlap(&worker, &row));
        Ok(())
    }

    #[test]
    fn empty_acknowledgements_do_not_create_rows_or_erase_progress() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut runs = Runs::open(dir.path())?;
        runs.prepare(&spec())?;
        let attempt = runs.begin("bench", "c000-r1", 1, "device")?;
        runs.observe("bench", &attempt, None, None)?;
        runs.observe("bench", &attempt, Some(&Value::Null), None)?;
        let n: i64 = runs
            .db
            .query_row("SELECT count(*) FROM run_observations", [], |r| r.get(0))?;
        assert_eq!(n, 0);
        runs.observe("bench", &attempt, Some(&json!({"step":2})), Some("offline"))?;
        runs.observe("bench", &attempt, Some(&Value::Null), None)?;
        let last = &runs.recent("bench")?[0];
        assert_eq!(last["progress"]["step"], 2);
        assert!(last["detail"].is_null());
        Ok(())
    }

    #[test]
    fn cursors_cannot_skip_or_overwrite_progress() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut runs = Runs::open(dir.path())?;
        runs.prepare(&spec())?;
        let attempt = runs.begin("bench", "c000-r1", 1, "device")?;
        let e = |seq, snapshot| crate::events::Event {
            seq,
            state: "running".into(),
            progress: Some(json!({"step":seq})),
            at_ms: 1000,
            revision: 2,
            snapshot,
        };
        runs.project("bench", &attempt, &e(1, false))?;
        assert!(runs.project("bench", &attempt, &e(3, false)).is_err());
        assert_eq!(runs.cursor("bench", &attempt)?, 1);
        runs.project("bench", &attempt, &e(50, true))?;
        runs.project("bench", &attempt, &e(1, false))?;
        drop(runs);
        let runs = Runs::open(dir.path())?;
        assert_eq!(runs.recent("bench")?[0]["progress"]["step"], 50);
        assert_eq!(runs.cursor("bench", &attempt)?, 50);
        Ok(())
    }

    #[test]
    fn tasks_are_stable_and_complete() -> Result<()> {
        let s = spec();
        s.validate()?;
        let tasks = s.tasks();
        assert_eq!(tasks.len(), 12);
        assert_eq!(tasks[0], ("c000-r1".into(), vec!["1".into(), "a".into()]));
        assert_eq!(tasks[1], ("c000-r2".into(), vec!["1".into(), "a".into()]));
        assert_eq!(tasks[11], ("c005-r2".into(), vec!["2".into(), "c".into()]));
        assert_eq!(s.tasks(), tasks);
        Ok(())
    }

    #[test]
    fn a_run_resumes_only_with_the_same_matrix() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut runs = Runs::open(dir.path())?;
        runs.prepare(&spec())?;
        runs.prepare(&spec())?;
        assert_eq!(runs.summary("bench")?.pending, 12);
        let mut changed = spec();
        changed.repeats = 3;
        assert!(runs.prepare(&changed).is_err());

        // Attempt ordinals continue after a failure; a valid task is not rerun.
        let (task, _, n) = runs.next_pending("bench", None)?.unwrap();
        assert_eq!((task.as_str(), n), ("c000-r1", 1));
        let a1 = runs.begin("bench", &task, n, "dev")?;
        runs.set_attempt("bench", &a1, "failed", Some(1))?;
        runs.set_task("bench", &task, "pending", Some("failed"))?;
        let (_, _, n) = runs.next_pending("bench", None)?.unwrap();
        assert_eq!(n, 2);
        let a2 = runs.begin("bench", &task, n, "dev")?;
        assert_eq!(a2, "bench-c000-r1-a2");
        runs.set_task("bench", &task, "valid", None)?;
        let (next, _, _) = runs.next_pending("bench", None)?.unwrap();
        assert_eq!(next, "c000-r2");
        let s = runs.summary("bench")?;
        assert_eq!((s.valid, s.attempts, s.retried), (1, 2, 1));
        Ok(())
    }
}
