//! Local authorization and dispatch over authenticated Beacon sessions.
//!
//! A remote device never sends a command line. It names a grant that the user
//! of this device recorded, plus arguments inside that grant's range.
pub mod analysis;
pub mod client;
mod consensus;
pub mod control;
mod ledger;
pub mod matrix;
pub mod workflow;

use anyhow::{Result, bail};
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
    time::timeout,
};

pub use ledger::{ArgRule, Artifact, Grant, Ledger, NewGrant, Program, valid_id, valid_name};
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

fn view(
    record: &ledger::Attempt,
    state: Option<&str>,
    job: Option<Job>,
    artifacts: Option<Vec<Artifact>>,
) -> Value {
    let mut value = json!({
        "mission_id": record.mission,
        "task_id": record.task,
        "attempt_id": record.attempt,
        "grant_id": record.grant_id,
        "args": record.args,
        "priority": record.priority,
        "state": state.unwrap_or("accepted"),
        "revision": 0,
    });
    if let Some(inputs) = record
        .inputs
        .as_deref()
        .and_then(|t| serde_json::from_str::<Value>(t).ok())
    {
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
}

struct Context {
    dev: Device,
    launch: Launch,
    options: Options,
    groups: Arc<consensus::Groups>,
    // One admission pass at a time, so two requests cannot both take the
    // last slot of a pool.
    admission: Mutex<()>,
}

impl Context {
    fn submit(&self, peer: &str, req: Submit) -> Result<Value> {
        let attempt = AttemptRef {
            mission_id: req.mission_id.clone(),
            attempt_id: req.attempt_id.clone(),
        };
        self.enqueue(peer, req)?;
        // The attempt is durable. If admission fails now, the periodic pass
        // retries it; the caller sees `queued` and can keep asking.
        let _ = self.admit();
        self.status(peer, attempt, false)
    }

    /// Check a request against this device's grants and record it, once.
    /// Used for direct submissions and for committed Mission assignments.
    fn enqueue(&self, peer: &str, req: Submit) -> Result<()> {
        ids(&[
            &req.mission_id,
            &req.task_id,
            &req.attempt_id,
            &req.grant_id,
        ])?;
        if req.args.len() > 32
            || req
                .args
                .iter()
                .any(|a| a.len() > MAX_ARG || a.contains('\0'))
        {
            bail!(Refusal("INVALID_ARGUMENT"));
        }
        let mut ledger = Ledger::open(self.dev.home())?;
        let grant = ledger.authorize(&self.dev, peer, &req.mission_id, &req.grant_id)?;
        if !grant.admits(&req.args) {
            bail!(Refusal("DENIED"));
        }
        if grant.snapshot.is_none() {
            ledger.argv(&grant, &req.args, None)?;
        }
        ledger.accept(
            peer,
            &req.mission_id,
            &req.attempt_id,
            &req.task_id,
            &req.grant_id,
            &req.args,
            req.priority,
        )?;
        Ok(())
    }

    /// Start waiting attempts while their pools have room: highest priority
    /// first, then arrival order. Authorization is checked again at launch.
    /// Running attempts are never stopped to make room.
    fn admit(&self) -> Result<()> {
        let _guard = self.admission.lock().unwrap_or_else(|e| e.into_inner());
        let ledger = Ledger::open(self.dev.home())?;
        let store = Store::open(self.dev.home())?;
        let mut busy: BTreeMap<String, usize> = BTreeMap::new();
        for a in ledger.launched()? {
            match store.status(&a.job) {
                Ok(job) if !job.active() => {
                    ledger.set_phase(&a.job, "launched", "finished")?;
                }
                _ => {
                    let pool = ledger.grant_by_id(&a.grant_id)?.pool;
                    *busy.entry(pool).or_default() += 1;
                }
            }
        }
        for q in ledger.queued()? {
            let grant = match ledger.authorize(&self.dev, &q.peer, &q.mission, &q.grant_id) {
                Ok(grant) => grant,
                Err(e) if e.is::<Refusal>() => {
                    ledger.set_phase(&q.job, "queued", "denied")?;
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
                continue;
            }
            match self.start(&ledger, &store, &q, &grant) {
                Ok(()) => {
                    ledger.set_phase(&q.job, "queued", "launched")?;
                    *busy.entry(grant.pool).or_default() += 1;
                }
                Err(e) if e.is::<Unavailable>() || e.is::<Refusal>() => {
                    let reason = if e.is::<Unavailable>() {
                        e.to_string()
                    } else {
                        "approved program failed its integrity check".into()
                    };
                    ledger.set_inputs(&q.job, &json!({"blocked": reason}).to_string())?;
                    ledger.set_phase(&q.job, "queued", "blocked")?;
                }
                // Launch not confirmed: stay queued. Ignition deduplicates the retry.
                Err(_) => {}
            }
        }
        Ok(())
    }

    fn start(
        &self,
        ledger: &Ledger,
        store: &Store,
        q: &ledger::Attempt,
        grant: &Grant,
    ) -> Result<()> {
        let out = ledger.outputs(&q.job)?;
        let work = match &grant.snapshot {
            Some(id) => {
                let work = ledger.workdir(&q.job)?;
                if !work.exists() {
                    let strata = Strata::open(self.dev.home())?;
                    let inputs = strata.materialize(&strata.get(id)?, &work)?;
                    ledger.set_inputs(&q.job, &serde_json::to_string(&inputs)?)?;
                }
                Some(work)
            }
            None => None,
        };
        let argv = ledger.argv(grant, &q.args, work.as_deref())?;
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
        (self.launch)(store, &spec, &env)?;
        Ok(())
    }

    fn status(&self, peer: &str, req: AttemptRef, cancel: bool) -> Result<Value> {
        ids(&[&req.mission_id, &req.attempt_id])?;
        let mut ledger = Ledger::open(self.dev.home())?;
        let mut record = ledger.attempt(peer, &req.mission_id, &req.attempt_id)?;
        ledger.authorize(&self.dev, peer, &record.mission, &record.grant_id)?;
        if cancel
            && record.phase == "queued"
            && ledger.set_phase(&record.job, "queued", "cancelled")?
        {
            record.phase = "cancelled".into();
        }
        match record.phase.as_str() {
            "queued" | "cancelled" | "denied" | "blocked" => {
                return Ok(view(&record, Some(&record.phase), None, None));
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
            Some(job) if !job.active() => Some(ledger.collect(&record)?),
            _ => None,
        };
        Ok(view(&record, None, job, artifacts))
    }

    fn control(&self, peer: &str, method: &str, value: Value) -> Result<Value> {
        if self.dev.member(peer).is_err() {
            bail!(Refusal("DENIED"));
        }
        match method {
            "node.capabilities" => {
                params::<Empty>(value)?;
                Ok(
                    json!({"endpoint":self.dev.id().to_string(),"backend":"native",
                    "sandbox":false,"slots":self.options.slots,
                    "sampled_ms":sundancer_beacon::now_ms()}),
                )
            }
            "task.submit" => self.submit(peer, params(value)?),
            "task.status" => self.status(peer, params(value)?, false),
            "task.cancel" => self.status(peer, params(value)?, true),
            _ => bail!(Refusal("UNSUPPORTED")),
        }
    }

    /// Resolve an artifact the caller may read and position it at `offset`.
    fn open(&self, peer: &str, req: &Fetch) -> Result<(Artifact, std::fs::File, u64)> {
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
        let mut file = Ledger::open_artifact(&path).map_err(|_| Refusal("INTEGRITY"))?;
        if file.metadata()?.len() != artifact.size {
            bail!(Refusal("INTEGRITY"));
        }
        if req.offset > artifact.size {
            bail!(Refusal("INVALID_ARGUMENT"));
        }
        file.seek(SeekFrom::Start(req.offset))?;
        let length = artifact.size - req.offset;
        Ok((artifact, file, length))
    }
}

pub async fn serve(
    dev: Device,
    listener: Listener,
    launch: Launch,
    options: Options,
) -> Result<()> {
    let home = dev.home().to_owned();
    // Settle jobs whose supervisor vanished while no node was serving.
    spawn_blocking(move || Store::open(&home)?.reconcile()).await??;
    let groups = consensus::Groups::open(dev.clone()).await?;
    let (control, token) = control::bind(dev.home()).await?;
    tokio::spawn(control::serve(control, token, groups.clone()));
    let ctx = Arc::new(Context {
        dev,
        launch,
        options,
        groups,
        admission: Mutex::new(()),
    });
    let mut active = JoinSet::new();
    // Jobs end without telling anyone; a cheap local pass frees their slots.
    let mut tick = tokio::time::interval(ADMISSION_TICK);
    loop {
        tokio::select! {
            Some(_) = active.join_next(), if !active.is_empty() => {}
            _ = tick.tick() => {
                let ctx = ctx.clone();
                let _ = spawn_blocking(move || {
                    // Committed assignments for this device join local admission.
                    let _ = ctx.groups.dispatch(|by, req| ctx.enqueue(by, req));
                    ctx.admit()
                })
                .await;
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
    loop {
        let (mut tx, mut rx) = timeout(IDLE, session.conn.accept_bi()).await??;
        let (kind, req) = read_request(&mut rx, session.max).await?;
        if kind == wire::ARTIFACT {
            if req.method != "artifact.fetch" {
                reply(&mut tx, &wire::failure(&req.id, "UNSUPPORTED"), session.max).await?;
                continue;
            }
            send_artifact(&ctx, &peer, &req.id, req.params, &mut tx, session.max).await?;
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
        let worker = ctx.clone();
        let who = peer.clone();
        let value = spawn_blocking(move || worker.control(&who, &req.method, req.params))
            .await
            .map_err(anyhow::Error::from)
            .and_then(|r| r);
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
    id: &str,
    value: Value,
    tx: &mut SendStream,
    max: usize,
) -> Result<()> {
    let worker = ctx.clone();
    let who = peer.to_owned();
    let opened = spawn_blocking(move || {
        let req: Fetch = params(value)?;
        let opened = worker.open(&who, &req)?;
        Ok::<_, anyhow::Error>((req, opened))
    })
    .await
    .map_err(anyhow::Error::from)
    .and_then(|r| r);
    let (req, (artifact, file, length)) = match opened {
        Ok(v) => v,
        Err(err) => return reply(tx, &wire::failure(id, code(&err)), max).await,
    };
    let meta = json!({"artifact_id":artifact.artifact_id,"name":artifact.name,
        "size":artifact.size,"offset":req.offset,"length":length,"digest":artifact.digest});
    wire::write(tx, &wire::success(id, meta), max).await?;
    let mut body = tokio::fs::File::from_std(file).take(length);
    tokio::io::copy(&mut body, tx).await?;
    tx.flush().await?;
    tx.finish()?;
    Ok(())
}
