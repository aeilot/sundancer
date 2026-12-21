//! Experiment matrix on the controller: expand parameters into stable tasks,
//! dispatch attempts under a concurrency cap, retry clear failures with a new
//! attempt, and collect one verified result per task. Every decision is a
//! rule; no model is involved. State is kept in SQLite so a run can resume.
use crate::{Submit, client, terminal, valid_id, valid_name};
use anyhow::{Context, Result, bail, ensure};
use nix::libc;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, OpenOptions},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use sundancer_beacon::{Device, Dial, EndpointId, Session, now_ms, wire::Failure};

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
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub device: String,
    pub grant: String,
}

/// How this invocation runs. May change between resumes, for example after
/// a device moved to another network.
pub struct Settings {
    pub concurrency: usize,
    pub priority: i64,
    pub routes: HashMap<String, String>,
    pub per_device: Option<usize>,
    pub no_mdns: bool,
    pub into: PathBuf,
    pub poll: Duration,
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
    pub problems: Vec<Value>,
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
        ensure!(!self.params.is_empty(), "add at least one --param");
        ensure!(
            (1..=1000).contains(&self.repeats),
            "repeats must be 1 to 1000"
        );
        ensure!(
            (1..=20).contains(&self.max_attempts),
            "max attempts must be 1 to 20"
        );
        ensure!(!self.targets.is_empty(), "add at least one --target");
        for (name, values) in &self.params {
            ensure!(valid_id(name), "invalid parameter name {name}");
            ensure!(!values.is_empty(), "parameter {name} has no values");
        }
        for name in &self.expect {
            ensure!(valid_name(name), "invalid expected file name {name}");
        }
        for t in &self.targets {
            ensure!(
                t.device.parse::<EndpointId>().is_ok() && valid_id(&t.grant),
                "invalid target"
            );
        }
        ensure!(self.tasks().len() <= 100_000, "matrix too large");
        Ok(())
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
                out.push((format!("c{i:0width$}-r{rep}"), args.clone()));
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

impl Runs {
    pub fn open(home: &Path) -> Result<Self> {
        let dir = home.join("runtime");
        fs::create_dir_all(&dir)?;
        let path = dir.canonicalize()?.join("runs.db");
        if !path.try_exists()? {
            OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW)
                .open(&path)?;
        }
        let db = Connection::open_with_flags(
            &path,
            OpenFlags::default() | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.pragma_update(None, "foreign_keys", "ON")?;
        let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
        match version {
            0 => {
                db.execute_batch(include_str!("runs.sql"))?;
                db.execute_batch(include_str!("runs_v2.sql"))?;
            }
            1 => db.execute_batch(include_str!("runs_v2.sql"))?,
            2 => {}
            v => bail!("unsupported runs database version {v}"),
        }
        Ok(Self { db })
    }

    /// Create the run, or confirm that an existing one has the same spec.
    pub fn prepare(&mut self, spec: &Spec) -> Result<()> {
        spec.validate()?;
        let text = serde_json::to_string(spec)?;
        let tx = self.db.transaction()?;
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
                        "INSERT INTO run_tasks VALUES (?1,?2,?3,?4,'pending',NULL)",
                        params![spec.run, task, i as i64, serde_json::to_string(&args)?],
                    )?;
                }
            }
        }
        tx.commit()?;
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
             AND state IN ('submitting','accepted','queued','starting','running','collecting')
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

    fn next_pending(&self, run: &str) -> Result<Option<(String, Vec<String>, u32)>> {
        let row: Option<(String, String)> = self
            .db
            .query_row(
                "SELECT task,args FROM run_tasks WHERE run=?1 AND state='pending'
                 ORDER BY position LIMIT 1",
                [run],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((task, args)) = row else {
            return Ok(None);
        };
        let last: Option<u32> = self.db.query_row(
            "SELECT max(ordinal) FROM run_attempts WHERE run=?1 AND task=?2",
            params![run, task],
            |r| r.get(0),
        )?;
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
             WHERE run=?1 AND attempt=?2",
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

    pub fn summary(&self, run: &str) -> Result<Summary> {
        let spec = self.spec(run)?;
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut stmt = self
            .db
            .prepare("SELECT state, count(*) FROM run_tasks WHERE run=?1 GROUP BY state")?;
        for row in stmt.query_map([run], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
            let (state, n) = row?;
            counts.insert(state, n as usize);
        }
        let attempts: i64 = self.db.query_row(
            "SELECT count(*) FROM run_attempts WHERE run=?1",
            [run],
            |r| r.get(0),
        )?;
        let retried: i64 = self.db.query_row(
            "SELECT count(DISTINCT task) FROM run_attempts WHERE run=?1 AND ordinal>1",
            [run],
            |r| r.get(0),
        )?;
        let mut stmt = self.db.prepare(
            "SELECT task,state,reason FROM run_tasks WHERE run=?1 AND state IN ('failed','blocked')
             ORDER BY position LIMIT 50",
        )?;
        let problems = stmt
            .query_map([run], |r| {
                Ok(
                    json!({"task":r.get::<_,String>(0)?,"state":r.get::<_,String>(1)?,
                    "reason":r.get::<_,Option<String>>(2)?}),
                )
            })?
            .collect::<rusqlite::Result<_>>()?;
        let get = |k: &str| counts.get(k).copied().unwrap_or(0);
        Ok(Summary {
            run: run.into(),
            mission: spec.mission,
            tasks: counts.values().sum(),
            valid: get("valid"),
            failed: get("failed"),
            blocked: get("blocked"),
            pending: get("pending") + get("active"),
            attempts: attempts as usize,
            retried: retried as usize,
            problems,
        })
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
                 FROM run_attempts a WHERE a.run=t.run AND a.task=t.task)
             FROM run_tasks t WHERE t.run=?1 ORDER BY t.position",
        )?;
        let rows: Vec<Value> = stmt
            .query_map([run], |r| {
                let args: String = r.get(1)?;
                let attempts: String = r.get(4)?;
                Ok(json!({"task":r.get::<_,String>(0)?,
                    "args":serde_json::from_str::<Value>(&args).unwrap_or(Value::Null),
                    "state":r.get::<_,String>(2)?,"reason":r.get::<_,Option<String>>(3)?,
                    "attempts":serde_json::from_str::<Value>(&attempts).unwrap_or(Value::Null)}))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(json!(rows))
    }
}

enum Outcome {
    /// Keep polling this attempt.
    Wait,
    /// The device or link is unavailable; try again later.
    Offline,
}

fn failure_code(err: &anyhow::Error) -> Option<&str> {
    err.downcast_ref::<Failure>().map(|f| f.code.as_str())
}

struct Runner<'a> {
    dev: &'a Device,
    spec: Spec,
    settings: Settings,
    runs: Runs,
    sessions: HashMap<String, Session>,
    down_until: HashMap<String, Instant>,
}

impl Runner<'_> {
    async fn session(&mut self, device: &str) -> Option<&Session> {
        if self
            .down_until
            .get(device)
            .is_some_and(|t| Instant::now() < *t)
        {
            return None;
        }
        if !self.sessions.contains_key(device) {
            let dial = Dial {
                via: self.settings.routes.get(device).cloned(),
                no_mdns: self.settings.no_mdns,
                ..Default::default()
            };
            let peer = device.parse::<EndpointId>().ok()?;
            match dial.node(self.dev, peer).await {
                Ok(session) => {
                    self.sessions.insert(device.to_owned(), session);
                }
                Err(err) => {
                    eprintln!("device {} unreachable: {err}", &device[..8]);
                    self.down_until
                        .insert(device.to_owned(), Instant::now() + Duration::from_secs(2));
                    return None;
                }
            }
        }
        self.sessions.get(device)
    }

    async fn offline(&mut self, device: &str) {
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

    fn retry_or_fail(&self, row: &Row, reason: &str) -> Result<()> {
        let run = &self.spec.run;
        if row.ordinal < self.spec.max_attempts {
            self.runs.set_task(run, &row.task, "pending", Some(reason))
        } else {
            self.runs.set_task(run, &row.task, "failed", Some(reason))
        }
    }

    /// Apply a remote attempt state to the local records.
    fn apply(&self, row: &Row, status: &Value) -> Result<()> {
        let run = &self.spec.run;
        let state = status["state"].as_str().unwrap_or("accepted");
        let exit = status["exit_code"].as_i64();
        if !terminal(state) {
            return self.runs.set_attempt(run, &row.attempt, state, exit);
        }
        match state {
            "succeeded" => {
                let names: Vec<String> = client::artifacts(status)
                    .map(|a| a.into_iter().map(|a| a.name).collect())
                    .unwrap_or_default();
                if let Some(missing) = self.spec.expect.iter().find(|n| !names.contains(n)) {
                    self.runs.set_attempt(run, &row.attempt, "invalid", exit)?;
                    self.retry_or_fail(row, &format!("missing result {missing}"))
                } else {
                    self.runs.set_attempt(run, &row.attempt, "collecting", exit)
                }
            }
            "failed" | "timed_out" => {
                self.runs.set_attempt(run, &row.attempt, state, exit)?;
                self.retry_or_fail(row, state)
            }
            // A human decision or an unclear outcome: never retried automatically.
            other => {
                self.runs.set_attempt(run, &row.attempt, other, exit)?;
                let reason = if other == "unknown" {
                    "outcome unknown; check the worker before retrying".to_owned()
                } else {
                    other.to_owned()
                };
                self.runs.set_task(run, &row.task, "blocked", Some(&reason))
            }
        }
    }

    fn refuse(&self, row: &Row, code: &str) -> Result<()> {
        self.runs
            .set_attempt(&self.spec.run, &row.attempt, "refused", None)?;
        self.runs
            .set_task(&self.spec.run, &row.task, "blocked", Some(code))
    }

    async fn step(&mut self, row: &Row) -> Result<Outcome> {
        let mission = self.spec.mission.clone();
        let grant = self.grant_for(&row.device)?;
        let args: Vec<String> = serde_json::from_str(&self.runs.db.query_row(
            "SELECT args FROM run_tasks WHERE run=?1 AND task=?2",
            params![self.spec.run, row.task],
            |r| r.get::<_, String>(0),
        )?)?;
        let priority = self.settings.priority;
        let into = self.settings.into.join(&row.task);
        let Some(session) = self.session(&row.device).await else {
            return Ok(Outcome::Offline);
        };
        let result = match row.state.as_str() {
            "submitting" => {
                let req = Submit {
                    mission_id: mission.clone(),
                    task_id: row.task.clone(),
                    attempt_id: row.attempt.clone(),
                    grant_id: grant,
                    args,
                    priority,
                };
                client::submit(session, &req).await
            }
            "collecting" => {
                let fetched = async {
                    let status = client::status(session, &mission, &row.attempt).await?;
                    for artifact in client::artifacts(&status)? {
                        client::fetch(session, &mission, &artifact, &into).await?;
                    }
                    Ok::<_, anyhow::Error>(())
                }
                .await;
                return match fetched {
                    Ok(()) => {
                        self.runs
                            .set_attempt(&self.spec.run, &row.attempt, "valid", None)?;
                        self.runs
                            .set_task(&self.spec.run, &row.task, "valid", None)?;
                        Ok(Outcome::Wait)
                    }
                    Err(err) if failure_code(&err).is_some() => {
                        self.refuse(row, failure_code(&err).unwrap_or("REMOTE_ERROR"))?;
                        Ok(Outcome::Wait)
                    }
                    Err(_) => {
                        self.offline(&row.device).await;
                        Ok(Outcome::Offline)
                    }
                };
            }
            _ => client::status(session, &mission, &row.attempt).await,
        };
        match result {
            Ok(status) => {
                self.apply(row, &status)?;
                Ok(Outcome::Wait)
            }
            Err(err) => match failure_code(&err) {
                // The attempt was never persisted remotely: send it again.
                Some("NOT_FOUND") if row.state != "submitting" => {
                    self.runs
                        .set_attempt(&self.spec.run, &row.attempt, "submitting", None)?;
                    Ok(Outcome::Wait)
                }
                Some("BUSY" | "NOT_READY" | "NO_QUORUM" | "OUTCOME_UNKNOWN") => Ok(Outcome::Wait),
                Some(code) => {
                    let code = code.to_owned();
                    self.refuse(row, &code)?;
                    Ok(Outcome::Wait)
                }
                None => {
                    self.offline(&row.device).await;
                    Ok(Outcome::Offline)
                }
            },
        }
    }

    fn pick_target(&self, load: &HashMap<String, usize>) -> Option<String> {
        self.spec
            .targets
            .iter()
            .map(|t| &t.device)
            .filter(|d| !self.down_until.get(*d).is_some_and(|t| Instant::now() < *t))
            .filter(|d| {
                self.settings
                    .per_device
                    .is_none_or(|cap| load.get(*d).copied().unwrap_or(0) < cap)
            })
            .min_by_key(|d| load.get(*d).copied().unwrap_or(0))
            .cloned()
    }

    async fn run(&mut self) -> Result<Summary> {
        let run = self.spec.run.clone();
        loop {
            for row in self.runs.active(&run)? {
                self.step(&row).await?;
            }
            let mut active = self.runs.active(&run)?;
            loop {
                if active.len() >= self.settings.concurrency {
                    break;
                }
                let mut load: HashMap<String, usize> = HashMap::new();
                for row in &active {
                    *load.entry(row.device.clone()).or_default() += 1;
                }
                let Some(device) = self.pick_target(&load) else {
                    break;
                };
                let Some((task, _, ordinal)) = self.runs.next_pending(&run)? else {
                    break;
                };
                let attempt = self.runs.begin(&run, &task, ordinal, &device)?;
                let row = Row {
                    attempt,
                    task,
                    ordinal,
                    device,
                    state: "submitting".into(),
                };
                self.step(&row).await?;
                active = self.runs.active(&run)?;
            }
            let summary = self.runs.summary(&run)?;
            if summary.pending == 0 {
                fs::create_dir_all(&self.settings.into)?;
                fs::write(
                    self.settings.into.join("summary.json"),
                    serde_json::to_vec_pretty(
                        &json!({"summary":summary,"tasks":self.runs.table(&run)?}),
                    )?,
                )?;
                for (_, session) in self.sessions.drain() {
                    session.close().await;
                }
                return Ok(summary);
            }
            tokio::time::sleep(self.settings.poll).await;
        }
    }
}

/// Run or resume a matrix until every task is valid, failed after its
/// attempts, or blocked on something a person must decide.
pub async fn run(dev: &Device, spec: Spec, settings: Settings) -> Result<Summary> {
    ensure!(settings.concurrency >= 1, "concurrency must be at least 1");
    let mut runs = Runs::open(dev.home())?;
    runs.prepare(&spec)?;
    for t in &spec.targets {
        dev.member(&t.device)
            .with_context(|| format!("target {} is not a fleet member", &t.device[..8]))?;
    }
    let mut runner = Runner {
        dev,
        spec,
        settings,
        runs,
        sessions: HashMap::new(),
        down_until: HashMap::new(),
    };
    runner.run().await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> Spec {
        Spec {
            run: "bench".into(),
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
        let (task, _, n) = runs.next_pending("bench")?.unwrap();
        assert_eq!((task.as_str(), n), ("c000-r1", 1));
        let a1 = runs.begin("bench", &task, n, "dev")?;
        runs.set_attempt("bench", &a1, "failed", Some(1))?;
        runs.set_task("bench", &task, "pending", Some("failed"))?;
        let (_, _, n) = runs.next_pending("bench")?.unwrap();
        assert_eq!(n, 2);
        let a2 = runs.begin("bench", &task, n, "dev")?;
        assert_eq!(a2, "bench-c000-r1-a2");
        runs.set_task("bench", &task, "valid", None)?;
        let (next, _, _) = runs.next_pending("bench")?.unwrap();
        assert_eq!(next, "c000-r2");
        let s = runs.summary("bench")?;
        assert_eq!((s.valid, s.attempts, s.retried), (1, 2, 1));
        Ok(())
    }
}
