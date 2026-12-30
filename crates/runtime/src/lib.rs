//! Local authorization and dispatch over authenticated Beacon sessions.
//!
//! A task names a worker-issued grant and supplies only arguments inside its
//! range. Inert proposals and scoped approvals have a separate lifecycle.
pub mod activity;
pub mod analysis;
mod analysis_remote;
pub mod approvals;
pub mod client;
pub mod cluster;
mod consensus;
pub mod control;
mod controller_lease;
pub mod conversation;
pub mod delegation;
pub mod design;
pub mod diagnostics;
pub mod draft;
pub mod events;
pub mod execution;
pub mod harness;
pub mod history;
pub mod inputs;
mod ledger;
mod local_files;
pub mod matrix;
pub mod personal;
pub mod pipeline;
pub mod plan;
pub mod pool;
pub mod project;
mod read_only;
pub mod recent;
pub mod refine;
pub mod report;
pub mod review;
pub mod session;
pub mod sharing;
pub mod storage;
pub mod workflow;

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fmt,
    io::{Seek, SeekFrom},
    sync::{Arc, Mutex},
    time::Duration,
};
use sundancer_beacon::{Device, Listener, SendStream, Session, read_request, reply, wire};
use sundancer_ignition::{Job, Spec, Store};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    task::{JoinSet, spawn_blocking},
};

pub use ledger::{
    ArgRule, Artifact, Grant, GrantPreview, Ledger, NewGrant, Program, valid_id, valid_name,
};
pub use sundancer_pilot as pilot;
pub use sundancer_strata as strata;
use sundancer_strata::{Strata, Unavailable};

/// A protocol error code. Never carries remote input or local paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refusal(pub &'static str);
impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for Refusal {}

fn code(err: &anyhow::Error) -> &'static str {
    // Anything that is not a deliberate refusal is reported as retryable.
    // Repeating the same request is always safe: attempts are deduplicated.
    err.downcast_ref::<Refusal>().map_or("BUSY", |r| r.0)
}

/// Starts an Ignition job. The host supplies its supervisor executable.
pub type Launch = Arc<dyn Fn(&Store, &Spec, &[(String, OsString)]) -> Result<Job> + Send + Sync>;

const MAX_ARG: usize = 256;
const IDLE: Duration = Duration::from_secs(60);
const ADMISSION_TICK: Duration = Duration::from_millis(250);
const RECONCILE_INTERVAL: Duration = Duration::from_secs(30);

/// Concurrency reserved for a controller's run on this worker. Workers
/// continue to apply local resource limits independently of this ceiling.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfflineQueue {
    pub run: String,
    pub slots: usize,
}

impl OfflineQueue {
    fn valid(&self, task: &str, attempt: &str) -> bool {
        valid_id(&self.run)
            && self.run.len() <= 24
            && (1..=256).contains(&self.slots)
            && attempt
                .strip_prefix(&format!("{}-{task}-a", self.run))
                .and_then(|s| s.parse::<u32>().ok())
                .is_some_and(|n| (1..=20).contains(&n))
    }

    fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Option<Self>> {
        let run: Option<String> = row.get("queue_run")?;
        run.map(|run| {
            Ok(Self {
                run,
                slots: row.get("queue_slots")?,
            })
        })
        .transpose()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Submit {
    pub mission_id: String,
    pub task_id: String,
    pub attempt_id: String,
    pub grant_id: String,
    pub args: Vec<String>,
    /// Orders waiting work on the worker. Never widens a grant.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub priority: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<OfflineQueue>,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AttemptRef {
    mission_id: String,
    attempt_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fetch {
    mission_id: String,
    artifact_id: String,
    offset: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

pub(crate) fn params<T: serde::de::DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|_| Refusal("INVALID_ARGUMENT").into())
}

fn ids(values: &[&str]) -> Result<()> {
    if values.iter().all(|v| valid_id(v)) {
        Ok(())
    } else {
        bail!(Refusal("INVALID_ARGUMENT"))
    }
}

pub fn terminal(state: &str) -> bool {
    !matches!(state, "accepted" | "queued" | "starting" | "running")
}

// Losing a supervisor ends status polling, but its child may still be
// writing. Only a recorded outcome can make the output directory final.
fn recorded_outcome(state: &str) -> bool {
    matches!(state, "succeeded" | "failed" | "cancelled" | "timed_out")
}

fn view(
    record: &ledger::Attempt,
    grant: &ledger::Grant,
    state: Option<&str>,
    job: Option<Job>,
    artifacts: Option<Vec<Artifact>>,
) -> Value {
    let mut value = json!({
        "mission_id": record.mission,
        "task_id": record.task,
        "attempt_id": record.attempt,
        "grant_id": record.grant_id,
        "program": plan::ProgramInfo::from(grant),
        "args": record.args,
        "priority": record.priority,
        "state": state.unwrap_or("accepted"),
        "revision": 0,
    });
    if !record.bound_inputs.is_empty() {
        value["bound_inputs"] = json!(record.bound_inputs);
    }
    if let Some(queue) = &record.queue {
        value["queue"] = json!(queue);
    }
    if let Some(inputs) = record
        .inputs
        .as_deref()
        .and_then(|t| serde_json::from_str::<Value>(t).ok())
    {
        let mut inputs = inputs;
        if let Some(entries) = inputs.as_array_mut() {
            for input in entries {
                if let Some(obj) = input.as_object_mut() {
                    obj.remove("location");
                }
            }
        }
        value["inputs"] = inputs;
    }
    if let Some(job) = job
        && let Ok(Value::Object(fields)) = serde_json::to_value(job)
    {
        let map = value.as_object_mut().expect("object");
        for (k, v) in fields {
            if !matches!(k.as_str(), "id" | "pid" | "supervisor_pid") {
                map.insert(k, v);
            }
        }
    }
    if let Some(artifacts) = artifacts {
        value["artifacts"] = json!(artifacts);
    }
    value
}

/// Node settings that are not part of any grant.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Concurrent attempts per pool. A pool without an entry is unlimited.
    pub slots: BTreeMap<String, usize>,
    /// Honor the worker discovery setting when pulling from an input producer.
    pub no_mdns: bool,
}

struct Context {
    dev: Device,
    launch: Launch,
    options: Options,
    groups: Arc<consensus::Groups>,
    cluster: Arc<cluster::Local>,
    cluster_links: harness::Connections<'static>,
    exits: tokio::sync::broadcast::Sender<Arc<str>>,
    // One admission pass at a time, so two requests cannot both take the
    // last slot of a pool.
    admission: Mutex<()>,
}

impl Context {
    fn submit(
        &self,
        peer: &str,
        req: Submit,
        defer_launch: bool,
        bindings: &[inputs::Binding],
    ) -> Result<Value> {
        let attempt = AttemptRef {
            mission_id: req.mission_id.clone(),
            attempt_id: req.attempt_id.clone(),
        };
        if self.groups.get(&req.mission_id).is_some() {
            // Replicated missions must never bypass the quorum via task.submit.
            bail!(Refusal("DENIED"));
        }
        let queued = defer_launch || req.queue.is_some();
        // Reuse the connection, never a transaction or authorization decision.
        let mut ledger = Ledger::open(self.dev.home())?;
        let (record, grant) = self.enqueue(&mut ledger, peer, req, bindings)?;
        // The attempt is durable. If admission fails now, the periodic pass
        // retries it; the caller sees `queued` and can keep asking.
        if queued || !matches!(self.admit(&ledger), Ok(false)) {
            self.groups.ready.notify_one();
        }
        if queued && record.phase == "queued" && record.inputs.is_none() {
            // Return the authorized program even before launch. This lets a
            // pinned pipeline check the snapshot without another ledger read.
            return Ok(view(&record, &grant, Some("queued"), None, None));
        }
        self.status(&mut ledger, peer, attempt, false)
    }

    /// Check a request against this device's grants and record it, once.
    /// Used for direct submissions and for committed Mission assignments.
    fn enqueue(
        &self,
        ledger: &mut Ledger,
        peer: &str,
        req: Submit,
        bindings: &[inputs::Binding],
    ) -> Result<(ledger::Attempt, ledger::Grant)> {
        let grant = self.check_submission(ledger, peer, &req, bindings)?;
        Ok((ledger.accept(peer, &req, bindings)?, grant))
    }

    fn check_submission(
        &self,
        ledger: &Ledger,
        peer: &str,
        req: &Submit,
        bindings: &[inputs::Binding],
    ) -> Result<Grant> {
        ids(&[
            &req.mission_id,
            &req.task_id,
            &req.attempt_id,
            &req.grant_id,
        ])?;
        if req
            .queue
            .as_ref()
            .is_some_and(|q| !q.valid(&req.task_id, &req.attempt_id))
            || req.args.len() > 32
            || req
                .args
                .iter()
                .any(|a| a.len() > MAX_ARG || a.contains('\0'))
        {
            bail!(Refusal("INVALID_ARGUMENT"));
        }
        let grant = ledger.authorize(&self.dev, peer, &req.mission_id, &req.grant_id)?;
        if !grant.admits(&req.args) {
            bail!(Refusal("DENIED"));
        }
        if grant.snapshot.is_none() {
            ledger.argv(&grant, &req.args, None)?;
        }
        grant.file_policy.admits(&self.dev, bindings)?;
        Ok(grant)
    }

    /// No supervisor will signal the end of a job that never launched.
    fn finish_queued(&self, ledger: &Ledger, job: &str, phase: &str) -> Result<bool> {
        let changed = ledger.set_phase(job, "queued", phase)?;
        if changed {
            let _ = self.exits.send(job.into());
        }
        Ok(changed)
    }

    /// Start waiting attempts while their pools have room: highest priority
    /// first, then arrival order. Authorization is checked again at launch.
    /// Running attempts are never stopped to make room.
    /// Returns true if there is work still waiting for a slot or launch.
    fn admit(&self, ledger: &Ledger) -> Result<bool> {
        let mut waiting = false;
        let _guard = self.admission.lock().unwrap_or_else(|e| e.into_inner());
        let mut store = Store::open(self.dev.home())?;
        let mut busy: BTreeMap<String, usize> = BTreeMap::new();
        let mut running = BTreeMap::new();
        for a in ledger.launched()? {
            match store.status(&a.job) {
                Ok(job) if !job.active() => {
                    ledger.set_phase(&a.job, "launched", "finished")?;
                }
                _ => {
                    let pool = ledger.grant_by_id(&a.grant_id)?.pool;
                    *busy.entry(pool).or_default() += 1;
                    if let Some(queue) = a.queue {
                        *running.entry((a.peer, a.mission, queue.run)).or_insert(0) += 1;
                    }
                }
            }
        }
        for q in ledger.queued()? {
            let lane = q.queue.as_ref().map(|queue| {
                (
                    (q.peer.clone(), q.mission.clone(), queue.run.clone()),
                    queue.slots,
                )
            });
            if lane
                .as_ref()
                .is_some_and(|(key, cap)| running.get(key).is_some_and(|n| n >= cap))
            {
                waiting = true;
                continue;
            }
            let grant = match ledger.authorize(&self.dev, &q.peer, &q.mission, &q.grant_id) {
                Ok(grant) => grant,
                Err(e) if e.is::<Refusal>() => {
                    self.finish_queued(ledger, &q.job, "denied")?;
                    continue;
                }
                Err(e) => return Err(e),
            };
            let used = busy.get(&grant.pool).copied().unwrap_or(0);
            if self
                .options
                .slots
                .get(&grant.pool)
                .is_some_and(|limit| used >= *limit)
            {
                waiting = true;
                continue;
            }
            let committed = events::completion_hint(self.exits.clone());
            let exited = committed.clone();
            store = store.with_exit_hook(move |job| exited(&job));
            match self.start(ledger, &store, &q, &grant) {
                Ok(()) => {
                    ledger.set_phase(&q.job, "queued", "launched")?;
                    committed(&q.job);
                    *busy.entry(grant.pool).or_default() += 1;
                    if let Some((key, _)) = lane {
                        *running.entry(key).or_insert(0) += 1;
                    }
                }
                Err(e) if e.is::<Unavailable>() || e.is::<Refusal>() => {
                    let reason = if e.is::<Unavailable>() {
                        e.to_string()
                    } else {
                        session::explain(code(&e))
                            .unwrap_or("approved program failed its integrity check")
                            .into()
                    };
                    ledger.set_inputs(&q.job, &json!({"blocked": reason}).to_string())?;
                    self.finish_queued(ledger, &q.job, "blocked")?;
                }
                // Launch not confirmed: stay queued. Ignition deduplicates the retry.
                Err(_) => waiting = true,
            }
        }
        Ok(waiting)
    }

    fn start(
        &self,
        ledger: &Ledger,
        store: &Store,
        q: &ledger::Attempt,
        grant: &Grant,
    ) -> Result<()> {
        let out = ledger.outputs(&q.job)?;
        let mut work = match &grant.snapshot {
            Some(id) => {
                let work = ledger.workdir(&q.job)?;
                if !work.exists() {
                    let strata = Strata::open(self.dev.home())?;
                    let snapshot = strata.get(id).map_err(|_| Refusal("INTEGRITY"))?;
                    let inputs = strata.materialize(&snapshot, &work).map_err(|e| {
                        if e.is::<Unavailable>() {
                            e
                        } else {
                            Refusal("INTEGRITY").into()
                        }
                    })?;
                    ledger.set_inputs(&q.job, &serde_json::to_string(&inputs)?)?;
                }
                Some(work)
            }
            None => None,
        };
        if !q.bound_inputs.is_empty() {
            let dir = ledger.workdir(&q.job)?;
            inputs::install(&self.dev, ledger, grant, q, &dir).map_err(|_| Refusal("INTEGRITY"))?;
            work = Some(dir);
        }
        let mut argv = ledger.argv(grant, &q.args, work.as_deref())?;
        if grant.execution.is_some() {
            argv = vec![
                std::env::current_exe()?
                    .to_str()
                    .context("invalid executable path")?
                    .into(),
                "container-job".into(),
                self.dev
                    .home()
                    .canonicalize()?
                    .to_str()
                    .context("invalid home")?
                    .into(),
                q.peer.clone(),
                q.mission.clone(),
                q.attempt.clone(),
            ];
        }
        let cwd = work.clone().unwrap_or_else(|| out.clone());
        let spec = Spec::new(
            Some(q.job.clone()),
            argv.into_iter().map(Into::into).collect(),
            grant.timeout_secs,
        )?
        .with_cwd(Some(cwd))?;
        let mut env = vec![
            ("SUNDANCER_OUTPUT_DIR".to_owned(), out.into_os_string()),
            ("SUNDANCER_MISSION_ID".to_owned(), q.mission.clone().into()),
            ("SUNDANCER_TASK_ID".to_owned(), q.task.clone().into()),
            ("SUNDANCER_ATTEMPT_ID".to_owned(), q.attempt.clone().into()),
        ];
        if let Some(work) = work {
            env.push(("SUNDANCER_INPUT_DIR".to_owned(), work.into_os_string()));
        }
        env.extend(session::prepare(&self.dev, ledger, store, q, grant)?);
        (self.launch)(store, &spec, &env)?;
        Ok(())
    }

    fn status(
        &self,
        ledger: &mut Ledger,
        peer: &str,
        req: AttemptRef,
        cancel: bool,
    ) -> Result<Value> {
        ids(&[&req.mission_id, &req.attempt_id])?;
        // Serialize cancellation with admission. Otherwise an admission pass
        // can launch a job from its queue snapshot after we mark it cancelled.
        let admission = cancel.then(|| self.admission.lock().unwrap_or_else(|e| e.into_inner()));
        let mut record = match ledger.attempt(peer, &req.mission_id, &req.attempt_id) {
            Ok(record) => record,
            Err(e) if code(&e) == "NOT_FOUND" => {
                if let Some(reason) =
                    self.groups
                        .dispatch_refusal(&req.mission_id, peer, &req.attempt_id)?
                {
                    // Admission can complete between checking the two ledgers.
                    ledger
                        .attempt(peer, &req.mission_id, &req.attempt_id)
                        .map_err(|_| reason)?
                } else {
                    return Err(e);
                }
            }
            Err(e) => return Err(e),
        };
        let grant = ledger.authorize(&self.dev, peer, &record.mission, &record.grant_id)?;
        if cancel
            && record.phase == "queued"
            && self.finish_queued(ledger, &record.job, "cancelled")?
        {
            record.phase = "cancelled".into();
        }
        // A launched job cannot return to the queue. Do not hold up other
        // pools while inspecting the job or hashing a completed task's files.
        drop(admission);
        match record.phase.as_str() {
            "queued" | "cancelled" | "denied" | "blocked" => {
                return Ok(view(&record, &grant, Some(&record.phase), None, None));
            }
            _ => {}
        }
        let store = Store::open(self.dev.home())?;
        let job = if cancel {
            store.cancel(&record.job).ok()
        } else {
            store.inspect(&record.job).ok()
        };
        let artifacts = match &job {
            Some(job) if recorded_outcome(&job.state) => {
                if grant.command_path().is_some() && !record.collected {
                    // Publish only the bounded stdout of this exact supervised
                    // process. Keep stderr private to the worker account.
                    let dir = ledger.outputs(&record.job)?;
                    let mut stdout = Vec::new();
                    let skipped = store.log_tail(
                        &job.id,
                        false,
                        Some(crate::harness::INLINE_LIMIT),
                        &mut stdout,
                    )?;
                    if skipped > 0 || job.stdout_dropped_bytes.is_some_and(|n| n > 0) {
                        let marker = b"[earlier stdout omitted]\n";
                        stdout.splice(..marker.len().min(stdout.len()), marker.iter().copied());
                    }
                    let mut file = tempfile::NamedTempFile::new_in(&dir)?;
                    std::io::Write::write_all(&mut file, &stdout)?;
                    file.persist(dir.join("stdout.txt"))?;
                }
                Some(ledger.collect_outputs(&record, Some(&job.id))?)
            }
            _ => None,
        };
        Ok(view(&record, &grant, None, job, artifacts))
    }

    async fn request(self: Arc<Self>, peer: String, method: String, value: Value) -> Result<Value> {
        if method.starts_with("cluster.") {
            return cluster::handle(self, peer, method, value).await;
        }
        if method.starts_with("approvals.") {
            self.dev.member(&peer).map_err(|_| Refusal("DENIED"))?;
            return approvals::handle(&self.dev, &peer, &method, value).await;
        }
        if method == "task.with-inputs" {
            return inputs::receive(self, peer, value).await;
        }
        if method == "pilot.wait" {
            return delegation::wait(self, peer, value).await;
        }
        spawn_blocking(move || self.control(&peer, &method, value)).await?
    }

    fn control(&self, peer: &str, method: &str, value: Value) -> Result<Value> {
        if self.dev.member(peer).is_err() {
            bail!(Refusal("DENIED"));
        }
        match method {
            "node.capabilities" => {
                params::<Empty>(value)?;
                let mut node = review::capabilities(&self.dev, &self.options);
                node["personal"] = json!(personal::access(&self.dev, peer)?);
                Ok(node)
            }
            "personal.run" | "personal.logs" => personal::handle(self, peer, method, value),
            "review.offer" | "review.status" => review::handle(&self.dev, peer, method, value),
            "ci.offer" | "ci.status" => project::handle(&self.dev, peer, method, value),
            "session.check" | "session.send" | "session.status" | "session.finish" => {
                session::handle(&self.dev, peer, method, value)
            }
            "pilot.offer" | "pilot.submit" | "pilot.result" => {
                delegation::handle(self, peer, method, value)
            }
            "input.cancel" => inputs::cancel(self, peer, params(value)?),
            "input.authorize" => {
                inputs::authorize_export(&self.dev, peer, &params(value)?)?;
                Ok(json!({"authorized":true}))
            }
            "snapshot.manifest" => sharing::describe(&self.dev, peer, value),
            "grant.describe" => {
                let req: plan::GrantRef = params(value)?;
                ids(&[&req.mission_id, &req.grant_id])?;
                let ledger = Ledger::open(self.dev.home())?;
                let grant = ledger.authorize(&self.dev, peer, &req.mission_id, &req.grant_id)?;
                if grant.snapshot.is_none() {
                    ledger.argv(&grant, &[], None)?;
                }
                Ok(json!(plan::ProgramInfo::read(&ledger, &grant)?))
            }
            "grant.list" => {
                params::<Empty>(value)?;
                let ledger = Ledger::open(self.dev.home())?;
                let grants: Vec<_> = ledger
                    .catalog_grants(peer)?
                    .iter()
                    .filter(|g| ledger.authorize(&self.dev, peer, &g.mission, &g.id).is_ok())
                    .map(|g| plan::ProgramInfo::read(&ledger, g))
                    .collect::<Result<_>>()?;
                Ok(json!(grants))
            }
            "task.list" => harness::list(&self.dev, peer, value),
            "task.submit" | "task.enqueue" => {
                self.submit(peer, params(value)?, method == "task.enqueue", &[])
            }
            "task.status" | "task.cancel" => {
                let req = params(value)?;
                self.status(
                    &mut Ledger::open(self.dev.home())?,
                    peer,
                    req,
                    method == "task.cancel",
                )
            }
            _ => bail!(Refusal("UNSUPPORTED")),
        }
    }

    /// Resolve an artifact the caller may read and position it at `offset`.
    fn open(&self, peer: &str, req: &Fetch) -> Result<(Artifact, std::fs::File, u64, String)> {
        ids(&[&req.mission_id])?;
        if self.dev.member(peer).is_err() {
            bail!(Refusal("DENIED"));
        }
        let ledger = Ledger::open(self.dev.home())?;
        let (artifact, record, path) = ledger.artifact(&req.artifact_id)?;
        // Do not reveal artifacts of other devices or missions.
        if record.peer != peer || record.mission != req.mission_id {
            bail!(Refusal("NOT_FOUND"));
        }
        ledger.authorize(&self.dev, peer, &record.mission, &record.grant_id)?;
        let mut file = Ledger::open_result(self.dev.home(), &record.job, &path)
            .map_err(|_| Refusal("INTEGRITY"))?;
        if file.metadata()?.len() != artifact.size {
            bail!(Refusal("INTEGRITY"));
        }
        if req.offset > artifact.size {
            bail!(Refusal("INVALID_ARGUMENT"));
        }
        file.seek(SeekFrom::Start(req.offset))?;
        let length = artifact.size - req.offset;
        Ok((artifact, file, length, record.grant_id))
    }
}

/// Announce readiness only after recovery and publication of the new control
/// ticket. Callers may send local commands as soon as they read the announcement.
pub async fn serve(
    dev: Device,
    listener: Listener,
    launch: Launch,
    options: Options,
    ready: impl FnOnce(&Device, &Listener) -> Result<()>,
) -> Result<()> {
    let home = dev.home().to_owned();
    // Upgrade while holding the listener lease. No old worker can still be
    // using this ledger. Reconcile lost supervisors before serving requests.
    spawn_blocking(move || {
        Ledger::prepare_worker(&home)?;
        Store::open(&home)?.reconcile()
    })
    .await??;
    let groups = consensus::Groups::open(dev.clone()).await?;
    let (control, token) = control::bind(dev.home()).await?;
    let ctx = Arc::new(Context {
        cluster: groups.cluster.clone(),
        cluster_links: harness::Connections::owned(dev.clone(), 16),
        dev,
        launch,
        options,
        groups,
        exits: tokio::sync::broadcast::Sender::new(256),
        admission: Mutex::new(()),
    });
    tokio::spawn(control::serve(control, token, ctx.clone()));
    ready(&ctx.dev, &listener)?;
    tokio::spawn(cluster::run(ctx.clone()));
    let mut active = JoinSet::new();
    // Direct submissions run admission immediately. Raft wakes us *after*
    // commit. Only a non-empty queue needs fast polling for newly free slots.
    // Keep expensive snapshot preparation off the connection accept loop.
    let mut next_scan = tokio::time::Instant::now();
    let mut exits = ctx.exits.subscribe();
    let mut waiting = false;
    let mut scans = JoinSet::new();
    let mut retention = JoinSet::new();
    let mut maintenance = tokio::time::interval(Duration::from_secs(3600));
    maintenance.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            Some(_) = active.join_next(), if !active.is_empty() => {}
            _ = maintenance.tick(), if retention.is_empty() => {
                let home = ctx.dev.home().to_owned();
                retention.spawn_blocking(move || storage::maintain(&home));
            }
            Some(result) = retention.join_next(), if !retention.is_empty() => {
                if !matches!(result, Ok(Ok(()))) {
                    eprintln!("Storage maintenance deferred. Check sundancer storage inspect.");
                }
            }
            Some(scanned) = scans.join_next(), if !scans.is_empty() => {
                waiting = !matches!(scanned, Ok(false));
                let interval = if waiting { ADMISSION_TICK } else { RECONCILE_INTERVAL };
                next_scan = tokio::time::Instant::now() + interval;
            }
            _ = async {
                tokio::select! {
                    _ = ctx.groups.ready.notified() => {}
                    _ = exits.recv(), if waiting => {}
                    _ = tokio::time::sleep_until(next_scan) => {}
                }
            }, if scans.is_empty() => {
                // One scan reconciles every released slot, including exits
                // that happened during the previous scan.
                exits = ctx.exits.subscribe();
                let ctx = ctx.clone();
                scans.spawn_blocking(move || {
                    let Ok(mut ledger) = Ledger::open(ctx.dev.home()) else { return true };
                    let retry = ctx.groups.dispatch(|by, req| ctx.enqueue(&mut ledger, by, req, &[]).map(drop));
                    let waiting = ctx.admit(&ledger);
                    !matches!((retry,waiting), (Ok(false),Ok(false)))
                });
            }
            incoming = listener.accept(), if active.len() < 64 => {
                let Some(incoming) = incoming else { break };
                let ctx = ctx.clone();
                active.spawn(async move {
                    // Malformed requests and pairing credentials must not reach logs.
                    if let Ok(session) = Session::accept(&ctx.dev, incoming).await {
                        let _ = handle(ctx, session).await;
                    }
                });
            }
        }
    }
    Ok(())
}

async fn handle(ctx: Arc<Context>, session: Session) -> Result<()> {
    let peer = session.peer();
    let mut streams = JoinSet::new();
    loop {
        let (mut tx, mut rx) = tokio::select! {
            _ = streams.join_next(), if !streams.is_empty() => continue,
            _ = tokio::time::sleep(IDLE), if streams.is_empty() => return Ok(()),
            incoming = session.conn.accept_bi() => incoming?,
        };
        let (kind, req) = read_request(&mut rx, session.max).await?;
        if kind == wire::EVENTS {
            if req.method != "event.subscribe" || streams.len() >= 64 {
                let err = if req.method != "event.subscribe" {
                    "UNSUPPORTED"
                } else {
                    "BUSY"
                };
                reply(&mut tx, &wire::failure(&req.id, err), session.max).await?;
            } else {
                streams.spawn(events::serve(
                    ctx.clone(),
                    peer.clone(),
                    req,
                    tx,
                    session.max,
                ));
            }
            continue;
        }
        if kind == wire::ARTIFACT {
            if !matches!(
                req.method.as_str(),
                "artifact.fetch" | "snapshot.fetch" | "input.fetch"
            ) {
                reply(&mut tx, &wire::failure(&req.id, "UNSUPPORTED"), session.max).await?;
                continue;
            }
            send_artifact(&ctx, &peer, req, &mut tx, session.max).await?;
            continue;
        }
        let id = req.id.clone();
        if req.method.starts_with("raft.") || req.method.starts_with("mission.") {
            let value = if ctx.dev.member(&peer).is_err() {
                Err(Refusal("DENIED").into())
            } else {
                ctx.groups.serve(&peer, &req.method, req.params).await
            };
            let frame = match value {
                Ok(result) => wire::success(&id, result),
                Err(err) => wire::failure(&id, code(&err)),
            };
            reply(&mut tx, &frame, session.max).await?;
            continue;
        }
        let value = ctx
            .clone()
            .request(peer.clone(), req.method, req.params)
            .await;
        let frame = match value {
            Ok(result) => wire::success(&id, result),
            Err(err) => wire::failure(&id, code(&err)),
        };
        reply(&mut tx, &frame, session.max).await?;
    }
}

async fn send_artifact(
    ctx: &Arc<Context>,
    peer: &str,
    request: wire::Request,
    tx: &mut SendStream,
    max: usize,
) -> Result<()> {
    let worker = ctx.clone();
    let who = peer.to_owned();
    let id = &request.id;
    let opened = spawn_blocking(move || -> Result<_> {
        if request.method == "input.fetch" {
            let req: inputs::Fetch = params(request.params)?;
            let opened = inputs::open(&worker.dev, &who, &req)?;
            Ok((None, Some(req.claim), req.offset, opened))
        } else if request.method == "snapshot.fetch" {
            let req: sharing::Fetch = params(request.params)?;
            let opened = sharing::open(&worker.dev, &who, &req)?;
            Ok((None, None, req.offset, opened))
        } else {
            let req: Fetch = params(request.params)?;
            let opened = worker.open(&who, &req)?;
            Ok((Some(req.mission_id), None, req.offset, opened))
        }
    })
    .await
    .map_err(anyhow::Error::from)
    .and_then(|r| r);
    let (mission_id, input, offset, (artifact, file, length, grant)) = match opened {
        Ok(v) => v,
        Err(err) => return reply(tx, &wire::failure(id, code(&err)), max).await,
    };
    let meta = json!({"artifact_id":artifact.artifact_id,"name":artifact.name,
        "size":artifact.size,"offset":offset,"length":length,"digest":artifact.digest});
    wire::write(tx, &wire::success(id, meta), max).await?;
    // A long transfer cannot rely indefinitely on authorization at offset 0.
    // Keep one buffer in flight, recheck access at least once per MiB and
    // after a slow write. An interrupted stream remains a resumable partial.
    let mut body = tokio::fs::File::from_std(file).take(length);
    let mut buffer = vec![0; 64 * 1024];
    let mut since_check = 0;
    let mut checked = std::time::Instant::now();
    while body.limit() > 0 {
        if since_check >= 1024 * 1024 || checked.elapsed() >= Duration::from_secs(1) {
            let (dev, who, mission, scope) = (
                ctx.dev.clone(),
                peer.to_owned(),
                mission_id.clone(),
                grant.clone(),
            );
            let claim = input.clone();
            spawn_blocking(move || -> Result<()> {
                if let Some(claim) = claim {
                    inputs::authorize_export(&dev, &who, &claim)?;
                } else if let Some(mission) = mission {
                    Ledger::open(dev.home())?.authorize(&dev, &who, &mission, &scope)?;
                } else {
                    sharing::authorize(&dev, &who, &scope)?;
                }
                Ok(())
            })
            .await??;
            since_check = 0;
            checked = std::time::Instant::now();
        }
        let n = body.read(&mut buffer).await?;
        if n == 0 {
            bail!(Refusal("INTEGRITY"));
        }
        tokio::time::timeout(Duration::from_secs(30), tx.write_all(&buffer[..n])).await??;
        since_check += n;
    }
    tx.flush().await?;
    tx.finish()?;
    Ok(())
}
