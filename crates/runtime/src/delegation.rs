//! Explicit, bounded grants for remote decisions. A script grant can never
//! spend a model call. A remote peer supplies data, never CLI flags or paths.
use crate::{Ledger, Refusal, analysis, ids, ledger, params, valid_id};
use anyhow::{Result, bail, ensure};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior::Immediate, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, sync::Arc, time::Duration};
use sundancer_beacon::{Device, now_ms};
use sundancer_pilot::{
    Adapter, Observation, Outcome, Status, Turn,
    quota::{Availability, Quota},
};

const MAX_TTL: u64 = 24 * 3600;
pub(crate) const MAX_SECONDS: u64 = 600;
pub(crate) const MAX_BRIEF: usize = 48 * 1024;
const DENIED: Refusal = Refusal("DENIED");

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Scope {
    #[default]
    Analysis,
    Plan,
}

impl Scope {
    fn key(self) -> &'static str {
        match self {
            Self::Analysis => "analysis",
            Self::Plan => "plan",
        }
    }

    fn is_analysis(&self) -> bool {
        *self == Self::Analysis
    }
}

pub fn allow(
    dev: &Device,
    peer: &str,
    mission: &str,
    agent: &str,
    scope: &str,
    calls: u32,
    ttl: u64,
) -> Result<Value> {
    issue(
        dev,
        peer,
        mission,
        Adapter::configured(dev.home(), agent)?,
        scope,
        calls,
        ttl,
    )
}

pub fn allow_local(
    dev: &Device,
    mission: &str,
    agent: &str,
    model: Option<String>,
    calls: u32,
) -> Result<Value> {
    let mut selected = Adapter::named(agent)?;
    if let Some(id) = &model {
        sundancer_pilot::model::validate(agent, id)?;
    }
    selected.model = model;
    issue(
        dev,
        &dev.id().to_string(),
        mission,
        selected,
        "analysis",
        calls,
        3600,
    )
}

fn issue(
    dev: &Device,
    peer: &str,
    mission: &str,
    adapter: Adapter,
    scope: &str,
    calls: u32,
    ttl: u64,
) -> Result<Value> {
    let agent = adapter.name.as_str();
    let rev = dev.member(peer)?;
    ensure!(
        peer != dev.id().to_string() || scope == "analysis",
        "self grants are only used for pipeline analysis"
    );
    ensure!(
        sundancer_pilot::DELEGATES.contains(&agent)
            || (peer == dev.id().to_string() && sundancer_pilot::LOCAL_AGENTS.contains(&agent)),
        "Gemini and OpenCode can only analyze on this device"
    );
    let model = adapter.model;
    ensure!(
        matches!(scope, "analysis" | "plan"),
        "choose analysis or plan"
    );
    ensure!(valid_id(mission), "invalid mission");
    ensure!((1..=100).contains(&calls), "choose 1 to 100 calls");
    ensure!(
        (1..=MAX_TTL).contains(&ttl),
        "choose 1 to {MAX_TTL} seconds"
    );
    let id = format!("ag-{}", uuid::Uuid::new_v4().simple());
    let expires = now_ms() + ttl as i64 * 1000;
    let mut ledger = Ledger::open(dev.home())?;
    let tx = ledger.db.transaction_with_behavior(Immediate)?;
    tx.execute("UPDATE agent_grants SET revoked_ms=?1 WHERE peer=?2 AND mission=?3 AND agent=?4 AND scope=?5 AND revoked_ms IS NULL",
        params![now_ms(),peer,mission,agent,scope])?;
    tx.execute(
        "INSERT INTO agent_grants(id,peer,member_rev,mission,agent,max_calls,expires_ms,scope,model) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![id, peer, rev, mission, agent, calls, expires,scope,model],
    )?;
    tx.commit()?;
    Ok(
        json!({"id":id,"peer":peer,"mission":mission,"agent":agent,"scope":scope,"model":model,"max_calls":calls,"expires_ms":expires}),
    )
}

pub fn list(dev: &Device) -> Result<Value> {
    let ledger = Ledger::open(dev.home())?;
    let mut q=ledger.db.prepare("SELECT g.id,g.peer,g.member_rev,g.mission,g.agent,g.max_calls,g.expires_ms,g.revoked_ms,
        (SELECT count(*) FROM agent_calls WHERE grant_id=g.id),g.scope,g.model FROM agent_grants g ORDER BY rowid DESC")?;
    let rows = q.query_map([], |r| {
        let peer: String = r.get(1)?;
        let rev: u64 = r.get(2)?;
        let expires: i64 = r.get(6)?;
        let revoked: Option<i64> = r.get(7)?;
        let limit: u32 = r.get(5)?;
        let calls: u32 = r.get(8)?;
        let active = revoked.is_none() && expires > now_ms() && dev.member(&peer).ok() == Some(rev);
        Ok(
            json!({"id":r.get::<_,String>(0)?,"peer":peer,"mission":r.get::<_,String>(3)?,
            "agent":r.get::<_,String>(4)?,"scope":r.get::<_,String>(9)?,"model":r.get::<_,Option<String>>(10)?,"max_calls":limit,"calls":calls,
            "remaining":if active {limit.saturating_sub(calls)} else {0},
            "expires_ms":expires,"revoked_ms":revoked,"active":active}),
        )
    })?;
    Ok(json!(rows.collect::<rusqlite::Result<Vec<_>>>()?))
}

pub fn revoke(dev: &Device, id: &str) -> Result<Value> {
    let ledger = Ledger::open(dev.home())?;
    ensure!(
        ledger.db.execute(
            "UPDATE agent_grants SET revoked_ms=coalesce(revoked_ms,?1) WHERE id=?2",
            params![now_ms(), id]
        )? == 1,
        "unknown agent grant"
    );
    Ok(json!({"revoked":id}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    mission_id: String,
    agent: String,
    #[serde(default)]
    scope: Scope,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Offer {
    pub grant_id: String,
    pub remaining: u32,
    pub windows: Vec<Observation>,
    #[serde(default)]
    pub pool_tag: Option<String>,
    /// Only an authorized caller can ask whether this agent is on PATH.
    /// This check never starts the CLI or reveals the path or login.
    #[serde(default)]
    pub installed: Option<bool>,
}

impl Offer {
    /// Use the same subscription mapping for matrix and pipeline decisions.
    /// A remote worker never chooses a pool name on the controller.
    pub(crate) fn pool(&self, dev: &Device, agent: &str, peer: &str) -> Result<String> {
        let local = Adapter::named(agent)?;
        let controller = dev.id().to_string();
        let tag = pool_tag(agent, &local.pool, &controller, peer);
        Ok(
            if controller == peer || tag.is_some() && tag == self.pool_tag {
                local.pool
            } else {
                format!("{agent}@{peer}")
            },
        )
    }

    pub(crate) fn observe(
        &self,
        dev: &Device,
        agent: &str,
        peer: &str,
        quota: &Quota,
    ) -> Result<String> {
        let pool = self.pool(dev, agent, peer)?;
        if peer == dev.id().to_string() {
            return Ok(pool);
        }
        let now = now_ms();
        let refresh = self
            .windows
            .iter()
            .filter(|w| {
                agent == "codex"
                    && w.source == "app-server"
                    && w.observed_ms <= now
                    && w.resets_ms.is_none_or(|expiry| expiry > now)
            })
            .map(|w| w.observed_ms)
            .max();
        let refused = self.windows.iter().any(|w| w.window == "usage");
        for mut window in self.windows.iter().cloned() {
            window.pool = pool.clone();
            window.source = "pilot.offer".into();
            quota.observe(peer, &window)?;
        }
        if let Some(at) = refresh.filter(|_| !refused) {
            quota.clear_remote_refusal(&pool, peer, at)?;
        }
        Ok(pool)
    }
}

// The operator can opt two devices into one subscription by setting the
// same non-default pool name. Scope the comparison to this pair and CLI.
pub(crate) fn pool_tag(agent: &str, pool: &str, controller: &str, worker: &str) -> Option<String> {
    if pool == agent || pool.trim().is_empty() {
        return None;
    }
    let text = format!("sundancer/shared-quota/1\0{controller}\0{worker}\0{agent}\0{pool}");
    Some(format!("{:x}", Sha256::digest(text.as_bytes())))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Call {
    pub id: String,
    pub grant_id: String,
    pub mission_id: String,
    pub agent: String,
    pub question: String,
    pub brief: Value,
    pub handoff: Option<Status>,
    pub timeout_secs: u64,
    // Keep the serialized form (and receipt digest) of old calls unchanged.
    #[serde(default, skip_serializing_if = "Scope::is_analysis")]
    pub scope: Scope,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Lookup {
    id: String,
}

fn authorized(
    db: &Connection,
    dev: &Device,
    peer: &str,
    mission: &str,
    agent: &str,
    scope: Scope,
) -> Result<(String, u32)> {
    ids(&[mission, agent])?;
    ensure!(
        sundancer_pilot::DELEGATES.contains(&agent)
            || (peer == dev.id().to_string()
                && scope.is_analysis()
                && sundancer_pilot::LOCAL_AGENTS.contains(&agent)),
        DENIED
    );
    let rev = dev.member(peer).map_err(|_| DENIED)?;
    db.query_row(
        "SELECT id,max_calls-(SELECT count(*) FROM agent_calls WHERE grant_id=g.id)
        FROM agent_grants g WHERE peer=?1 AND member_rev=?2 AND mission=?3 AND agent=?4
        AND revoked_ms IS NULL AND expires_ms>?5 AND scope=?6",
        params![peer, rev, mission, agent, now_ms(), scope.key()],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()?
    .ok_or_else(|| DENIED.into())
}

// Share provider counters with the authorized controller. Do not publish
// user-defined pool names, source labels, or other devices' identities.
fn public_windows(windows: Vec<Observation>) -> Vec<Observation> {
    windows
        .into_iter()
        .filter(|o| valid_id(&o.window))
        .take(16)
        .map(|mut o| {
            o.pool.clear();
            // Only a fresh App Server observation can retire an earlier
            // un-timed refusal. Never relay arbitrary source labels.
            o.source = if o.source == "codex:app-server" {
                "app-server"
            } else {
                "pilot"
            }
            .into();
            o
        })
        .collect()
}

fn lookup(db: &Connection, dev: &Device, peer: &str, id: &str) -> Result<Value> {
    ids(&[id])?;
    let rev = dev.member(peer).map_err(|_| DENIED)?;
    let (deadline,outcome):(i64,Option<String>)=db.query_row(
        "SELECT c.deadline_ms,c.outcome FROM agent_calls c JOIN agent_grants g ON c.grant_id=g.id
         WHERE c.id=?1 AND g.peer=?2 AND g.member_rev=?3 AND g.revoked_ms IS NULL AND g.expires_ms>?4",
         params![id,peer,rev,now_ms()],|r|Ok((r.get(0)?,r.get(1)?))).optional()?.ok_or(DENIED)?;
    if let Some(body) = outcome {
        return Ok(
            json!({"id":id,"state":"finished","outcome":serde_json::from_str::<Outcome>(&body)?}),
        );
    }
    Ok(json!({"id":id,"state":if now_ms()>deadline {"unknown"}else{"pending"}}))
}

/// Long-poll an existing decision. The caller always retrieves and checks
/// the actual receipt separately, even after a successful notification.
pub(super) async fn wait(ctx: Arc<crate::Context>, peer: String, value: Value) -> Result<Value> {
    let Lookup { id } = params(value)?;
    let mut exits = ctx.exits.subscribe();
    let check = || {
        let ctx = ctx.clone();
        let peer = peer.clone();
        let id = id.clone();
        tokio::task::spawn_blocking(move || {
            let db = Ledger::open(ctx.dev.home())?;
            Ok::<_, anyhow::Error>(lookup(&db.db, &ctx.dev, &peer, &id)?["state"] != "pending")
        })
    };
    let mut ready = check().await??;
    if !ready {
        let key = format!("pilot:{id}");
        let _ = tokio::time::timeout(
            Duration::from_secs(4),
            crate::events::wait_exit(&mut exits, &key),
        )
        .await;
        ready = check().await??;
    }
    Ok(json!({"id":id, "ready":ready}))
}

/// Only use this on a confirmed pending ID. Older workers refuse the
/// extension, and the caller falls back to polling pilot.result.
pub(crate) async fn wait_ready(worker: &crate::client::Worker, id: &str) -> Result<()> {
    loop {
        let start = tokio::time::Instant::now();
        let answer = worker.call("pilot.wait", json!({"id":id})).await?;
        ensure!(
            answer["id"] == id && answer["ready"].is_boolean(),
            "invalid pilot notification"
        );
        if answer["ready"] == true {
            return Ok(());
        }
        tokio::time::sleep_until(start + Duration::from_millis(100)).await;
    }
}

pub(super) fn handle(
    ctx: &crate::Context,
    peer: &str,
    method: &str,
    value: Value,
) -> Result<Value> {
    let dev = &ctx.dev;
    let mut ledger = Ledger::open(dev.home())?;
    match method {
        "pilot.offer" => {
            let q: Query = params(value)?;
            let (grant_id, remaining) =
                authorized(&ledger.db, dev, peer, &q.mission_id, &q.agent, q.scope)?;
            let adapter = Adapter::named(&q.agent)?;
            let pool = adapter.pool;
            let windows = public_windows(Quota::open(dev.home())?.windows(&pool)?);
            Ok(json!(Offer {
                grant_id,
                remaining,
                installed: Some(crate::review::installed(&adapter.bin)),
                pool_tag: pool_tag(&q.agent, &pool, peer, &dev.id().to_string()),
                windows
            }))
        }
        "pilot.result" => lookup(&ledger.db, dev, peer, &params::<Lookup>(value)?.id),
        "pilot.submit" => {
            let req: Call = params(value)?;
            ids(&[&req.id, &req.grant_id])?;
            ensure!(
                (1..=4096).contains(&req.question.len())
                    && req.brief.is_object()
                    && req.brief.to_string().len() <= MAX_BRIEF
                    && (1..=MAX_SECONDS).contains(&req.timeout_secs),
                Refusal("INVALID_ARGUMENT")
            );
            if req.scope == Scope::Plan {
                ensure!(
                    crate::plan::valid_catalogue(&req.brief, &req.mission_id),
                    Refusal("INVALID_ARGUMENT")
                );
            }
            let digest = format!("{:x}", Sha256::digest(serde_json::to_vec(&req)?));
            let tx = ledger.db.transaction_with_behavior(Immediate)?;
            let (grant, remaining) =
                authorized(&tx, dev, peer, &req.mission_id, &req.agent, req.scope)?;
            ensure!(grant == req.grant_id, DENIED);
            if let Some((prior, hash)) = tx
                .query_row(
                    "SELECT grant_id,digest FROM agent_calls WHERE id=?1",
                    [&req.id],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
                )
                .optional()?
            {
                ensure!(prior == grant, DENIED);
                ensure!(hash == digest, Refusal("CONFLICT"));
                return lookup(&tx, dev, peer, &req.id);
            }
            ensure!(remaining > 0, Refusal("BUDGET_EXCEEDED"));
            let mut adapter = Adapter::named(&req.agent)?;
            // Only the grant owner chooses a model. Preference changes
            // cannot redirect an existing grant to a different model.
            adapter.model = tx.query_row(
                "SELECT model FROM agent_grants WHERE id=?1",
                [&grant],
                |r| r.get(0),
            )?;
            ensure!(
                Quota::open(dev.home())?.availability(&adapter.pool, now_ms())?
                    != Availability::Exhausted,
                Refusal("QUOTA_EXHAUSTED")
            );
            // Charge before launching. Losing the node at either side of
            // this commit can never cause an automatic second CLI call.
            let start = now_ms();
            tx.execute(
                "INSERT INTO agent_calls VALUES(?1,?2,?3,?4,?5,NULL)",
                params![
                    req.id,
                    grant,
                    digest,
                    start,
                    start + req.timeout_secs as i64 * 1000 + 5000
                ],
            )?;
            tx.commit()?;
            let id = req.id.clone();
            let device = dev.clone();
            let who = peer.to_owned();
            let done = ctx.exits.clone();
            let key = format!("pilot:{id}");
            tokio::spawn(async move {
                if let Err(err) = execute(&device, &who, adapter, req).await {
                    eprintln!("could not finish delegated analysis: {err:#}");
                }
                let _ = done.send(key.into());
            });
            Ok(json!({"id":id,"state":"pending"}))
        }
        _ => bail!(Refusal("UNSUPPORTED")),
    }
}

async fn execute(dev: &Device, peer: &str, adapter: Adapter, req: Call) -> Result<()> {
    let cwd = dev
        .home()
        .join("pilot")
        .join("work")
        .join(uuid::Uuid::new_v4().simple().to_string());
    ledger::private_dir(&cwd)?;
    let handoff = req
        .handoff
        .map(|reason| json!({"reason":reason,"action":"answer from the aggregate only"}));
    let turn = Turn {
        prompt: match req.scope {
            Scope::Analysis => analysis::prompt(&req.question, &req.brief, handoff.as_ref()),
            Scope::Plan => crate::plan::prompt(&req.question, &req.brief),
        },
        schema: match req.scope {
            Scope::Analysis => analysis::schema(),
            Scope::Plan => crate::plan::schema(),
        },
        resume: None,
        cwd: cwd.clone(),
        timeout: Duration::from_secs(req.timeout_secs),
    };
    let request_id = format!("incoming:{}", req.id);
    Quota::open(dev.home())?.begin_request(&request_id, &req.id, &adapter.name, &adapter.pool)?;
    let result = async {
        lookup(&Ledger::open(dev.home())?.db, dev, peer, &req.id)?;
        adapter.run_once(&turn).await
    }
    .await;
    let _ = fs::remove_dir(cwd);
    let mut out = analysis::checked(
        result,
        &req.agent,
        match req.scope {
            Scope::Analysis => analysis::valid_summary,
            Scope::Plan => crate::plan::valid_proposal,
        },
    );
    // Persist only the validated answer and safe counters in the shared receipt.
    out.session = None;
    out.record = None;
    out.message = match out.status {
        Status::Completed => None,
        Status::Exhausted => Some("remote quota exhausted".into()),
        Status::Failed => Some("remote decision failed".into()),
    };
    let limits = std::mem::take(&mut out.limits);
    out.limits = public_windows(limits.clone());
    let mut quota = Quota::open(dev.home())?;
    for o in limits {
        quota.observe(&dev.id().to_string(), &o)?;
    }
    if let Some(usage) = out.usage {
        quota.record_usage(
            &adapter.name,
            &req.id,
            &format!("delegated:{}", req.id),
            &req.id,
            usage,
            false,
        )?;
    }
    quota.finish_request(&request_id, &out)?;
    Ledger::open(dev.home())?.db.execute(
        "UPDATE agent_calls SET outcome=?1 WHERE id=?2 AND outcome IS NULL",
        params![serde_json::to_string(&out)?, req.id],
    )?;
    Ok(())
}
