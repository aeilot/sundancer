//! Durable scheduling inside the node. Work is scoped by (mission, submitting
//! endpoint, job ID). A new leader can continue only the exact job that its
//! submitter pinned on each worker, subject to live worker authorization.
mod driver;
mod result;
pub use result::collect;
mod state;
pub(crate) mod store;
#[cfg(test)]
mod tests;
mod worker;

use crate::{
    Context, Refusal,
    consensus::{self, Group},
    harness::Connections,
    params, valid_id,
};
use anyhow::{Result, bail, ensure};
use futures_util::{StreamExt, stream};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
pub use state::Spec;
pub(crate) use state::{Change, Job};
use state::{Event, Issue, Key, Manifest, Outcome, Phase, Wait};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::Duration,
};
use sundancer_beacon::{Device, now_ms};
use tokio::time::timeout;

pub(crate) use driver::run;
pub(crate) use store::Local;

fn fingerprint<T: Serialize>(v: &T) -> String {
    format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(v).expect("serializable job"))
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pin {
    manifest: Manifest,
    spec: Spec,
    // A remove/rejoin is a different delegation even with the same ID.
    revisions: BTreeMap<String, u64>,
}

fn voters(group: &Group) -> BTreeSet<String> {
    group.raft.voter_ids().map(|p| p.0).collect()
}

impl Pin {
    fn create(ctx: &Context, id: String, spec: Spec) -> Result<Self> {
        spec.validate()?;
        let key = Key {
            mission: spec.program.mission.clone(),
            by: ctx.dev.id().to_string(),
            id,
        };
        key.validate()?;
        let roster = ctx.dev.roster()?.members;
        let workers = if spec.workers.is_empty() {
            roster.keys().cloned().collect()
        } else {
            spec.workers.clone()
        };
        let voters = if let Some(g) = ctx.groups.get(&key.mission) {
            let v = voters(&g);
            ensure!(v.contains(&key.by), Refusal("NOT_READY"));
            v
        } else {
            ensure!(
                !crate::plan::replicated(&ctx.dev, &key.mission)?,
                Refusal("NOT_READY")
            );
            BTreeSet::new()
        };
        let mut revisions = BTreeMap::new();
        for id in workers.iter().chain(&voters).chain([&key.by]) {
            revisions.insert(id.clone(), *roster.get(id).ok_or(Refusal("DENIED"))?);
        }
        let access = revisions
            .iter()
            .filter(|(id, _)| **id == key.by || spec.readers.contains(*id))
            .map(|(id, &rev)| (id.clone(), rev))
            .collect();
        let manifest = Manifest {
            key,
            digest: fingerprint(&spec),
            workers,
            voters,
            readers: spec.readers.clone(),
            access,
            count: spec.samples.len(),
            requires_snapshot: spec.program.requires.snapshot.is_some(),
            max_parallel: spec.max_parallel,
            max_attempts: spec.max_attempts,
            priority: spec.priority,
            created_ms: now_ms(),
        };
        manifest.validate()?;
        Ok(Self {
            manifest,
            spec,
            revisions,
        })
    }
    fn current(&self, dev: &Device, peer: &str) -> bool {
        dev.member(peer)
            .is_ok_and(|r| self.revisions.get(peer) == Some(&r))
    }
    fn validate(&self, dev: &Device, peer: &str) -> Result<()> {
        let m = &self.manifest;
        let spec = &self.spec;
        m.validate()?;
        spec.validate()?;
        let here = dev.id().to_string();
        ensure!(
            m.key.by == peer
                && m.key.mission == spec.program.mission
                && m.workers.contains(&here)
                && m.digest == fingerprint(spec)
                && m.count == spec.samples.len()
                && m.requires_snapshot == spec.program.requires.snapshot.is_some()
                && m.priority == spec.priority
                && m.max_parallel == spec.max_parallel
                && m.max_attempts == spec.max_attempts
                && (spec.workers.is_empty() || spec.workers == m.workers)
                && spec.readers == m.readers
                && m.access
                    .iter()
                    .all(|(id, rev)| self.revisions.get(id) == Some(rev))
                && self.current(dev, peer)
                && self.current(dev, &here),
            Refusal("DENIED")
        );
        Ok(())
    }
}

async fn rpc(
    connections: &Connections<'_>,
    device: &str,
    method: &str,
    value: Value,
) -> Result<Value> {
    ensure!(!consensus::blocked(device), Refusal("NOT_READY"));
    let h = connections.open(device, None).await?;
    let result = h.worker.call(method, value).await;
    if result.is_ok()
        || result
            .as_ref()
            .is_err_and(|e| crate::client::failure_code(e).is_some())
    {
        h.release();
    }
    result
}

pub(crate) fn find(ctx: &Context, key: &Key) -> Result<Job> {
    let job = if let Some(group) = ctx.groups.get(&key.mission) {
        store::get(&group.store.db(), key)?
    } else {
        store::get(&ctx.cluster.db(), key)?
    };
    job.ok_or_else(|| Refusal("NOT_FOUND").into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Recent {
    mission: Option<String>,
    limit: usize,
}

fn recent(ctx: &Context, q: Recent) -> Result<Value> {
    ensure!(
        q.mission.as_deref().is_none_or(valid_id) && (1..=50).contains(&q.limit),
        Refusal("INVALID_ARGUMENT")
    );
    let view = store::View {
        dev: &ctx.dev,
        mission: q.mission.as_deref(),
        by: None,
        offset: 0,
        limit: q.limit,
        recent: true,
    };
    let mut jobs = view.page(&ctx.cluster.db())?;
    for group in ctx.groups.all() {
        if q.mission
            .as_ref()
            .is_none_or(|mission| *mission == group.mission)
        {
            jobs.extend(view.page(&group.store.db())?);
        }
    }
    jobs.sort_by_key(|j| std::cmp::Reverse(j["updated_ms"].as_i64().unwrap_or_default()));
    jobs.truncate(q.limit);
    Ok(Value::Array(jobs))
}

async fn propose(ctx: &Context, change: Change) -> Result<bool> {
    let mission = &change.key().mission;
    if let Some(group) = ctx.groups.get(mission) {
        ensure!(group.raft.is_leader(), Refusal("NOT_READY"));
        let command = consensus::Command::Cluster(Box::new(change));
        let receipt = timeout(Duration::from_secs(5), group.raft.client_write(command))
            .await
            .map_err(|_| Refusal("NO_QUORUM"))?
            .map_err(|_| Refusal("NO_QUORUM"))?;
        Ok(receipt.data.fresh)
    } else {
        ensure!(
            !crate::plan::replicated(&ctx.dev, mission)?,
            Refusal("NOT_READY")
        );
        ctx.groups.standalone(&change).await
    }
}

// Before the first cluster command, require every voter to understand the
// new log and snapshot formats. An absent or old member cannot be skipped.
async fn compatibility(ctx: &Context, manifest: &Manifest) -> Result<()> {
    let links = Connections::new(&ctx.dev, 4);
    let probes = stream::iter(
        manifest
            .voters
            .iter()
            .map(|id| {
                let links = &links;
                async move {
                    let v = rpc(
                        links,
                        id,
                        "cluster.protocol",
                        json!({"mission":manifest.key.mission}),
                    )
                    .await?;
                    ensure!(
                        v["protocol"] == 1 && v["voters"] == json!(manifest.voters),
                        Refusal("UNSUPPORTED")
                    );
                    Ok::<(), anyhow::Error>(())
                }
            })
            .collect::<Vec<_>>(),
    )
    .buffer_unordered(4);
    futures_util::pin_mut!(probes);
    while let Some(result) = probes.next().await {
        result?;
    }
    Ok(())
}

async fn decide(ctx: &Context, peer: &str, change: Change, forward: bool) -> Result<Value> {
    let key = change.key().clone();
    key.validate()?;
    ensure!(
        peer == key.by && !matches!(change, Change::Update { .. }),
        Refusal("DENIED")
    );
    if let Some(group) = ctx.groups.get(&key.mission) {
        let members = voters(&group);
        ensure!(members.contains(peer), Refusal("DENIED"));
        if let Change::Submit(m) = &change {
            m.validate()?;
            ensure!(m.voters == members, Refusal("CONFLICT"));
            ensure!(
                m.access
                    .iter()
                    .all(|(id, &rev)| ctx.dev.member(id).ok() == Some(rev)),
                Refusal("DENIED")
            );
        }
        if !group.raft.is_leader() {
            ensure!(forward, Refusal("NOT_READY"));
            let leader = group
                .raft
                .current_leader()
                .await
                .ok_or(Refusal("NO_QUORUM"))?;
            let links = Connections::new(&ctx.dev, 1);
            return timeout(
                Duration::from_secs(12),
                rpc(&links, &leader.0, "cluster.forward", json!(change)),
            )
            .await
            .map_err(|_| Refusal("NO_QUORUM"))?;
        }
        // A committed job is durable evidence that this fixed group has
        // upgraded. Further submissions need only a majority.
        if let Change::Submit(m) = &change
            && !store::has_jobs(&group.store.db(), &key.mission)?
        {
            timeout(Duration::from_secs(6), compatibility(ctx, m))
                .await
                .map_err(|_| Refusal("NOT_READY"))??;
        }
    } else {
        ensure!(
            forward && peer == ctx.dev.id().to_string(),
            Refusal("DENIED")
        );
        if let Change::Submit(m) = &change {
            ensure!(m.voters.is_empty(), Refusal("CONFLICT"));
        }
    }
    let digest = match &change {
        Change::Submit(m) => Some(m.digest.clone()),
        _ => {
            let job = find(ctx, &key)?;
            ensure!(
                job.manifest.access.get(peer) == Some(&ctx.dev.member(peer)?),
                Refusal("DENIED")
            );
            None
        }
    };
    let fresh = propose(ctx, change).await?;
    let job = find(ctx, &key)?;
    ensure!(
        digest.is_none_or(|d| d == job.manifest.digest),
        Refusal("CONFLICT")
    );
    ctx.cluster.wake.notify_one();
    let mut summary = job.summary();
    summary["fresh"] = json!(fresh);
    Ok(summary)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Submission {
    id: String,
    spec: Spec,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    mission: String,
    id: Option<String>,
    by: Option<String>,
    #[serde(default)]
    offset: u32,
    limit: Option<usize>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reader {
    grant: String,
    reader: String,
}

fn scheduler(ctx: &Context, mission: &str) -> Value {
    ctx.groups
        .get(mission)
        .map_or_else(|| json!({"state":"local"}), |g| g.observation())
}

async fn local(ctx: &Context, method: &str, value: Value) -> Result<Value> {
    let me = ctx.dev.id().to_string();
    match method {
        "cluster.submit" => {
            let req: Submission = params(value)?;
            let pin = ctx.cluster.pin(&Pin::create(ctx, req.id, req.spec)?)?;
            ensure!(pin.current(&ctx.dev, &me), Refusal("DENIED"));
            // Provision exact arguments while the submitter is connected.
            // Missed workers can be provisioned later by the original node.
            let pinned = worker::provision(ctx, &pin, false).await;
            let mut receipt = decide(ctx, &me, Change::Submit(pin.manifest), true).await?;
            // A voter never learns which peers received the private inputs
            // merely by looking at the replicated job.
            receipt["pinned_remote_workers"] = json!(pinned);
            Ok(receipt)
        }
        "cluster.cancel" => {
            let key: Key = params(value)?;
            decide(
                ctx,
                &me,
                Change::Cancel {
                    key,
                    at_ms: now_ms(),
                },
                true,
            )
            .await
        }
        "cluster.activity" => recent(ctx, params(value)?),
        "cluster.inspect" | "cluster.list" => {
            let q: Query = params(value)?;
            let offset = q.offset as usize;
            let limit = q.limit.unwrap_or(50);
            ensure!(
                valid_id(&q.mission) && (1..=50).contains(&limit),
                Refusal("INVALID_ARGUMENT")
            );
            if method == "cluster.inspect" {
                let k = Key {
                    mission: q.mission,
                    by: q.by.unwrap_or_else(|| me.clone()),
                    id: q.id.ok_or(Refusal("INVALID_ARGUMENT"))?,
                };
                k.validate()?;
                let job = find(ctx, &k)?;
                ensure!(job.manifest.visible(&ctx.dev), Refusal("DENIED"));
                let mut page = job.details(offset, limit, &ctx.cluster.collections(&k)?);
                page["scheduler"] = scheduler(ctx, &k.mission);
                Ok(page)
            } else {
                ensure!(q.id.is_none(), Refusal("INVALID_ARGUMENT"));
                ensure!(
                    q.by.as_ref()
                        .is_none_or(|s| s.parse::<sundancer_beacon::EndpointId>().is_ok()),
                    Refusal("INVALID_ARGUMENT")
                );
                let view = store::View {
                    dev: &ctx.dev,
                    mission: Some(&q.mission),
                    by: q.by.as_deref(),
                    offset,
                    limit: limit + 1,
                    recent: false,
                };
                let mut jobs = if let Some(group) = ctx.groups.get(&q.mission) {
                    view.page(&group.store.db())?
                } else {
                    view.page(&ctx.cluster.db())?
                };
                let next = (jobs.len() > limit).then_some(offset + limit);
                jobs.truncate(limit);
                Ok(json!({"jobs":jobs,"next_offset":next,"scheduler":scheduler(ctx,&q.mission)}))
            }
        }
        "cluster.allow_read" | "cluster.revoke_read" => {
            let r: Reader = params(value)?;
            let allow = method == "cluster.allow_read";
            let revision = if allow {
                crate::Ledger::open(ctx.dev.home())?.grant_by_id(&r.grant)?;
                Some(ctx.dev.member(&r.reader)?)
            } else {
                None
            };
            ctx.cluster.set_reader(&r.grant, &r.reader, revision)?;
            Ok(json!({"grant":r.grant,"reader":r.reader,"allowed":allow}))
        }
        "cluster.result" => Ok(json!(worker::result(ctx, params(value)?)?)),
        "cluster.collected" => {
            let receipt: worker::Location = params(value)?;
            let location = worker::result(ctx, receipt.result)?;
            ensure!(
                location.device == receipt.device
                    && location.attempt == receipt.attempt
                    && location.artifact == receipt.artifact,
                Refusal("CONFLICT")
            );
            ctx.cluster.collected(&location)?;
            Ok(json!(true))
        }
        _ => bail!(Refusal("UNSUPPORTED")),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Protocol {
    mission: String,
}

pub(super) async fn handle(
    ctx: Arc<Context>,
    peer: String,
    method: String,
    value: Value,
) -> Result<Value> {
    ensure!(!consensus::blocked(&peer), Refusal("NOT_READY"));
    ensure!(ctx.dev.member(&peer).is_ok(), Refusal("DENIED"));
    match method.as_str() {
        "cluster.protocol" => {
            let req: Protocol = params(value)?;
            let group = ctx.groups.get(&req.mission).ok_or(Refusal("NOT_FOUND"))?;
            let ids = voters(&group);
            ensure!(ids.contains(&peer), Refusal("DENIED"));
            Ok(json!({"voters":ids,"protocol":1}))
        }
        "cluster.forward" => decide(&ctx, &peer, params(value)?, false).await,
        "cluster.confirm" => worker::confirm(&ctx, &peer, params(value)?),
        "cluster.step" => worker::step(ctx, &peer, params(value)?).await,
        "cluster.pin" | "cluster.pinned" | "cluster.probe" | "cluster.bytes" => {
            tokio::task::spawn_blocking(move || worker::request(&ctx, &peer, &method, value))
                .await?
        }
        _ if peer == ctx.dev.id().to_string() => local(&ctx, &method, value).await,
        _ => bail!(Refusal("DENIED")),
    }
}
