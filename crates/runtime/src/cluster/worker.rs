//! Cluster-specific authorization. A leader sends identifiers, never shell
//! arguments. The worker uses only the immutable request it received directly
//! from the original authenticated submitter and rechecks its local grant.
use super::*;
use crate::{
    Artifact, AttemptRef, Ledger, Submit, client,
    plan::ProgramInfo,
    pool::{Candidate, ResourceSample},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    io::{Read, Seek, SeekFrom},
    sync::{Mutex, Weak},
};
use tokio::{
    sync::Mutex as AsyncMutex,
    time::{Instant, timeout_at},
};

/// Do not send arguments with a capability probe. Provision only an endpoint
/// already offering the pinned program to this controller.
pub(super) async fn provision(ctx: &Context, pin: &Pin, refresh: bool) -> BTreeSet<String> {
    let links = &ctx.cluster_links;
    let program = &pin.spec.program;
    let local = ctx.dev.id().to_string();
    let mut attempts = stream::iter(
        pin.manifest
            .workers
            .iter()
            .filter(|id| **id != local && !consensus::blocked(id) && pin.current(&ctx.dev, id))
            .map(|id| async move {
                let probe = async {
                    if refresh
                        && rpc(links, id, "cluster.pinned", json!(pin.manifest.key)).await? == true
                    {
                        return Ok(());
                    }
                    let h = links.open(id, None).await?;
                    let caps = h.capabilities().await?;
                    ensure!(caps["cluster_protocol"] == 1, Refusal("UNSUPPORTED"));
                    let grant: ProgramInfo = params(
                        h.worker
                            .call(
                                "grant.describe",
                                json!({
                                    "mission_id":program.mission,"grant_id":program.grant
                                }),
                            )
                            .await?,
                    )?;
                    ensure!(
                        grant.grant == program.grant
                            && grant.mission == program.mission
                            && grant.digest == program.digest
                            && grant.expires_ms > now_ms()
                            && grant.remaining_runs != Some(0)
                            && program
                                .requires
                                .snapshot
                                .as_ref()
                                .is_none_or(|s| grant.snapshot.as_ref() == Some(s))
                            && pin.current(&ctx.dev, id),
                        Refusal("DENIED")
                    );
                    let reply = h.worker.call("cluster.pin", json!(pin)).await?;
                    ensure!(reply["pinned"] == true, Refusal("NOT_READY"));
                    h.release();
                    Ok::<(), anyhow::Error>(())
                };
                matches!(timeout(Duration::from_secs(3), probe).await, Ok(Ok(())))
                    .then(|| id.clone())
            })
            .collect::<Vec<_>>(),
    )
    .buffer_unordered(8);
    let mut pinned = BTreeSet::new();
    let collect = async {
        while let Some(result) = attempts.next().await {
            if let Some(id) = result {
                pinned.insert(id);
            }
        }
    };
    // Bound the initial receipt latency. A background pass can visit all 64
    // workers even when the first several groups of eight are unreachable.
    if refresh {
        collect.await;
    } else {
        let _ = timeout(Duration::from_secs(7), collect).await;
    }
    pinned
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Probe {
    pub key: Key,
    pub digest: String,
    pub index: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Step {
    pub key: Key,
    pub digest: String,
    pub index: usize,
    pub number: usize,
    pub cancel: bool,
    pub start: bool,
}

pub(super) fn confirm(ctx: &Context, worker: &str, step: Step) -> Result<Value> {
    let job = find(ctx, &step.key)?;
    ensure!(
        job.manifest.workers.contains(worker) && job.manifest.digest == step.digest,
        Refusal("DENIED")
    );
    let sample = job
        .samples
        .get(step.index)
        .ok_or(Refusal("INVALID_ARGUMENT"))?;
    Ok(json!(
        step.cancel == job.cancel
            && sample.len() == step.number
            && sample.last().is_some_and(|a| a.device == worker
                && a.outcome.active()
                && (!step.start || a.outcome.phase == Phase::Assigned))
    ))
}

fn authorized(ctx: &Context, peer: &str, key: &Key, digest: &str) -> Result<Pin> {
    let pin = ctx.cluster.pinned(key)?;
    let m = &pin.manifest;
    let here = ctx.dev.id().to_string();
    ensure!(
        m.digest == digest
            && m.workers.contains(&here)
            && pin.current(&ctx.dev, &here)
            && pin.current(&ctx.dev, peer)
            && pin.current(&ctx.dev, &key.by)
            && (if m.voters.is_empty() {
                key.by == peer
            } else {
                m.voters.contains(peer)
            }),
        Refusal("DENIED")
    );
    if let Some(group) = ctx.groups.get(&key.mission) {
        ensure!(voters(&group) == m.voters, Refusal("DENIED"));
    }
    Ok(pin)
}

/// One in-flight read per voter on this worker. Once a majority answers,
/// dropping the remaining dials mid-handshake would leave the slow voter
/// holding connection slots until timeout, eventually starving Raft.
#[derive(Default)]
pub(super) struct Confirmations {
    voters: Mutex<BTreeMap<String, Weak<AsyncMutex<()>>>>,
}

impl Confirmations {
    fn voter(&self, id: &str) -> Arc<AsyncMutex<()>> {
        let mut voters = self.voters.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(lock) = voters.get(id).and_then(Weak::upgrade) {
            return lock;
        }
        voters.retain(|_, lock| lock.strong_count() > 0);
        let lock = Arc::new(AsyncMutex::new(()));
        voters.insert(id.to_owned(), Arc::downgrade(&lock));
        lock
    }

    pub(super) async fn read<F>(&self, id: &str, start: impl FnOnce() -> F) -> bool
    where
        F: Future<Output = bool> + Send + 'static,
    {
        let deadline = Instant::now() + Duration::from_secs(2);
        let Ok(guard) = timeout_at(deadline, self.voter(id).lock_owned()).await else {
            return false;
        };
        // A queued check can be dropped. Only an admitted read may finish
        // after quorum, under its original deadline. Never reuse its vote.
        let read = start();
        tokio::spawn(async move {
            let _guard = guard;
            if Instant::now() >= deadline {
                return false;
            }
            timeout_at(deadline, read).await.unwrap_or(false)
        })
        .await
        .unwrap_or(false)
    }
}

/// A voting worker has local applied evidence. Other workers ask independent
/// voters for the same applied assignment. A single request from an old leader
/// cannot create an assignment, move it to another machine, or change its args.
async fn committed(ctx: &Arc<Context>, pin: &Pin, decision: &Step) -> Result<()> {
    let voters = &pin.manifest.voters;
    if voters.is_empty() {
        return Ok(());
    }
    let here = ctx.dev.id().to_string();
    if voters.contains(&here) {
        ensure!(
            ctx.groups.get(&decision.key.mission).is_some()
                && confirm(ctx, &here, decision.clone())? == true,
            Refusal("NOT_READY")
        );
        return Ok(());
    }
    let mut replies = stream::iter(
        voters
            .iter()
            .map(|id| {
                ctx.cluster.confirmations.read(id, || {
                    let current = pin.current(&ctx.dev, id);
                    let ctx = Arc::clone(ctx);
                    let target = id.clone();
                    let args = json!(decision);
                    async move {
                        current
                            && matches!(
                                rpc(&ctx.cluster_links, &target, "cluster.confirm", args).await,
                                Ok(Value::Bool(true))
                            )
                    }
                })
            })
            .collect::<Vec<_>>(),
    )
    .buffer_unordered(8);
    let mut votes = 0;
    while let Some(ok) = replies.next().await {
        votes += usize::from(ok);
        if votes > voters.len() / 2 {
            return Ok(());
        }
    }
    bail!(Refusal("NO_QUORUM"))
}

pub(super) async fn step(ctx: Arc<Context>, peer: &str, decision: Step) -> Result<Value> {
    let pin = authorized(&ctx, peer, &decision.key, &decision.digest)?;
    ensure!(
        (1..=pin.manifest.max_attempts).contains(&decision.number)
            && decision.index < pin.manifest.count,
        Refusal("INVALID_ARGUMENT")
    );
    // Polls look up an already recorded attempt. They never enqueue or
    // cancel it. Only a committed decision may change a worker's queue.
    if decision.start || decision.cancel {
        committed(&ctx, &pin, &decision).await?;
    }
    tokio::task::spawn_blocking(move || Ok(json!(execute(&ctx, &pin, &decision)?))).await?
}

fn execute(ctx: &Context, pin: &Pin, decision: &Step) -> Result<Outcome> {
    let m = &pin.manifest;
    let k = &m.key;
    let p = pin.spec.sample(decision.index)?;
    let attempt = m.attempt(decision.index, decision.number);
    let mut ledger = Ledger::open(ctx.dev.home())?;
    // A cancellation arriving before a delayed first submission records a
    // durable fence. A later submission cannot launch that cancelled attempt.
    let guard = ctx
        .cluster
        .execution
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if decision.cancel {
        ctx.cluster.fence(&attempt)?;
    }
    let cancel = decision.cancel || ctx.cluster.fenced(&attempt)?;
    match ledger.attempt(&k.by, &k.mission, &attempt) {
        Ok(existing) => {
            ensure!(
                existing.task == attempt && existing.grant_id == p.grant && existing.args == p.args,
                Refusal("CONFLICT")
            );
        }
        Err(e) if crate::code(&e) == "NOT_FOUND" => {
            if cancel {
                return Ok(Outcome::phase(Phase::Cancelled));
            }
            if !decision.start {
                return Ok(Outcome::phase(Phase::NeedsReview));
            }
            let grant = match ledger.authorize(&ctx.dev, &k.by, &k.mission, &p.grant) {
                Ok(g) => g,
                // Under the execution lock we have proof that this attempt
                // never entered the ledger. A denied poll has no such proof.
                Err(e) if matches!(crate::code(&e), "DENIED" | "EXPIRED") => {
                    return Ok(Outcome {
                        issue: Some(Issue::Permission),
                        ..Outcome::phase(Phase::Refused)
                    });
                }
                Err(e) => return Err(e),
            };
            let info = ProgramInfo::read(&ledger, &grant)?;
            let caps = crate::review::capabilities(&ctx.dev, &ctx.options);
            if let Err(reason) = p.matches(&info, &caps) {
                if reason.retryable {
                    bail!(Refusal("NO_CAPACITY"));
                }
                return Ok(Outcome::phase(Phase::Refused));
            }
            let req = Submit {
                mission_id: k.mission.clone(),
                task_id: attempt.clone(),
                attempt_id: attempt.clone(),
                grant_id: p.grant.clone(),
                args: p.args.clone(),
                priority: i64::from(m.priority),
                queue: None,
            };
            if let Err(err) = ctx.enqueue(&mut ledger, &k.by, req, &[]) {
                if matches!(crate::code(&err), "DENIED" | "EXPIRED" | "BUDGET_EXCEEDED") {
                    return Ok(Outcome {
                        issue: Some(Issue::Permission),
                        ..Outcome::phase(Phase::Refused)
                    });
                }
                return Err(err);
            }
            ctx.groups.ready.notify_one();
        }
        Err(e) => return Err(e),
    }
    drop(guard);
    let status = ctx.status(
        &mut ledger,
        &k.by,
        AttemptRef {
            mission_id: k.mission.clone(),
            attempt_id: attempt.clone(),
        },
        cancel,
    )?;
    ensure!(
        status["program"]["digest"] == p.digest
            && status["task_id"] == attempt
            && status["grant_id"] == p.grant
            && status["args"] == json!(p.args),
        Refusal("INTEGRITY")
    );
    let exit_code = status["exit_code"]
        .as_i64()
        .and_then(|x| i32::try_from(x).ok());
    let mut artifacts = Vec::new();
    let phase = match status["state"].as_str() {
        Some("accepted" | "queued" | "starting") => Phase::Accepted,
        Some("running") => Phase::Running,
        Some("succeeded") if exit_code == Some(0) => {
            artifacts = client::artifacts(&status)?;
            if !p.expect.is_empty() {
                artifacts.retain(|a| p.expect.contains(&a.name));
            }
            if !p
                .expect
                .iter()
                .all(|name| artifacts.iter().any(|a| a.name == *name))
            {
                return Ok(Outcome {
                    exit_code,
                    issue: Some(Issue::MissingOutput),
                    ..Outcome::phase(Phase::NeedsReview)
                });
            }
            Phase::Succeeded
        }
        Some("failed" | "timed_out") => Phase::Failed,
        Some("denied" | "blocked") => Phase::Refused,
        Some("cancelled") => Phase::Cancelled,
        _ => Phase::NeedsReview,
    };
    let outcome = Outcome {
        phase,
        exit_code,
        artifacts,
        issue: match status["state"].as_str() {
            Some("denied") => Some(Issue::Permission),
            Some("blocked") if status["program"]["snapshot"].is_string() => {
                Some(Issue::InputsUnavailable)
            }
            _ => None,
        },
    };
    ensure!(outcome.valid(), Refusal("INTEGRITY"));
    Ok(outcome)
}

pub(super) fn request(ctx: &Context, peer: &str, method: &str, value: Value) -> Result<Value> {
    match method {
        "cluster.pinned" => {
            let key: Key = params(value)?;
            ensure!(key.by == peer, Refusal("DENIED"));
            Ok(json!(
                ctx.cluster
                    .pinned(&key)
                    .is_ok_and(|pin| pin.current(&ctx.dev, peer))
            ))
        }
        "cluster.pin" => {
            let pin: Pin = params(value)?;
            pin.validate(&ctx.dev, peer)?;
            let p = &pin.spec.program;
            let grant =
                Ledger::open(ctx.dev.home())?.authorize(&ctx.dev, peer, &p.mission, &p.grant)?;
            ensure!(grant.digest == p.digest, Refusal("DENIED"));
            if let Some(group) = ctx.groups.get(&p.mission) {
                ensure!(pin.manifest.voters == voters(&group), Refusal("DENIED"));
            }
            let existing = ctx.cluster.pin(&pin)?;
            ensure!(existing.manifest == pin.manifest, Refusal("CONFLICT"));
            Ok(json!({"pinned":true}))
        }
        "cluster.probe" => {
            let req: Probe = params(value)?;
            let pin = authorized(ctx, peer, &req.key, &req.digest)?;
            let p = pin.spec.sample(req.index)?;
            let ledger = Ledger::open(ctx.dev.home())?;
            let grant = ledger.authorize(&ctx.dev, &req.key.by, &p.mission, &p.grant)?;
            let info = ProgramInfo::read(&ledger, &grant)?;
            let caps = crate::review::capabilities(&ctx.dev, &ctx.options);
            let resources = ResourceSample::parse(&caps);
            let c = Candidate::assess(&p, Ok(&info), &resources, &caps);
            if c.eligible
                && let Some(id) = &info.snapshot
            {
                // Check presence without repeatedly hashing a large data set.
                // Materialization revalidates the snapshot at actual launch.
                let available = crate::Strata::open(ctx.dev.home())?.get(id).is_ok_and(|s| {
                    s.entries.iter().all(|entry| match entry {
                        sundancer_strata::Entry::External { location, .. } => {
                            std::path::Path::new(location).exists()
                        }
                        _ => true,
                    })
                });
                if !available {
                    return Ok(json!({"eligible":false,"code":"inputs_required","rank":[3,0]}));
                }
            }
            Ok(
                json!({"eligible":c.eligible,"code":c.code,"rank":c.rank(),"free":c.free,
                "pool":c.pool,"queued":resources.slots.get(&info.pool).and_then(|s|s.queued),"remaining":info.remaining_runs}),
            )
        }
        "cluster.bytes" => bytes(ctx, peer, params(value)?),
        _ => bail!(Refusal("UNSUPPORTED")),
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct ResultKey {
    pub key: Key,
    pub index: usize,
    pub name: String,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Location {
    pub device: String,
    pub attempt: String,
    pub result: ResultKey,
    pub artifact: Artifact,
}

pub(super) fn result(ctx: &Context, req: ResultKey) -> Result<Location> {
    let job = find(ctx, &req.key)?;
    ensure!(job.manifest.visible(&ctx.dev), Refusal("DENIED"));
    let a = job
        .samples
        .get(req.index)
        .and_then(|s| s.last())
        .ok_or(Refusal("NOT_FOUND"))?;
    let item = a
        .outcome
        .artifacts
        .iter()
        .find(|a| a.name == req.name)
        .ok_or(Refusal("NOT_FOUND"))?;
    Ok(Location {
        device: a.device.clone(),
        attempt: a.attempt.clone(),
        artifact: item.clone(),
        result: req,
    })
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct ReadChunk {
    pub location: Location,
    pub offset: u64,
}

fn bytes(ctx: &Context, peer: &str, read: ReadChunk) -> Result<Value> {
    let l = read.location;
    let k = &l.result.key;
    let pin = ctx.cluster.pinned(k)?;
    let m = &pin.manifest;
    ensure!(
        l.device == ctx.dev.id().to_string()
            && m.may_read(peer)
            && pin.current(&ctx.dev, peer)
            && pin.current(&ctx.dev, &k.by)
            && pin.current(&ctx.dev, &l.device),
        Refusal("DENIED")
    );
    let spec = pin.spec.sample(l.result.index)?;
    let db = Ledger::open(ctx.dev.home())?;
    let grant = db.authorize(&ctx.dev, &k.by, &k.mission, &spec.grant)?;
    ensure!(
        peer == k.by
            || ctx
                .cluster
                .can_read(&grant.id, peer, ctx.dev.member(peer)?)?,
        Refusal("DENIED")
    );
    let (actual, attempt, path) = db.artifact(&l.artifact.artifact_id)?;
    ensure!(
        l.artifact == actual
            && actual.name == l.result.name
            && attempt.peer == k.by
            && attempt.mission == k.mission
            && attempt.grant_id == grant.id
            && attempt.attempt == l.attempt
            && attempt.task == l.attempt
            && attempt.args == spec.args
            && (spec.expect.is_empty() || spec.expect.contains(&actual.name))
            && (1..=m.max_attempts).any(|n| m.attempt(l.result.index, n) == l.attempt),
        Refusal("DENIED")
    );
    let mut file = Ledger::open_result(ctx.dev.home(), &attempt.job, &path)?;
    ensure!(
        sundancer_ignition::Store::open(ctx.dev.home())?
            .status(&attempt.job)?
            .state
            == "succeeded",
        Refusal("DENIED")
    );
    ensure!(
        read.offset <= actual.size && file.metadata()?.len() == actual.size,
        Refusal("INTEGRITY")
    );
    file.seek(SeekFrom::Start(read.offset))?;
    let mut bytes = vec![0; (actual.size - read.offset).min(64 * 1024) as usize];
    file.read_exact(&mut bytes)?;
    Ok(json!({"offset":read.offset,"data":STANDARD.encode(bytes)}))
}
