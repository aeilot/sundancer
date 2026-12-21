//! Controller half of remote decisions. After submission only read receipts,
//! even if QUIC disconnects before the acknowledgment arrives.
use crate::{
    client::Worker,
    delegation::{Call, MAX_BRIEF, MAX_SECONDS, Offer, Scope},
    matrix::{Runs, Settings},
};
use anyhow::{Context as _, Result, bail, ensure};
use serde_json::{Value, json};
use std::{path::Path, time::Duration};
use sundancer_beacon::{Device, wire};
use sundancer_pilot::{Adapter, Outcome, Status, quota::Quota};
use tokio::time::{Instant, sleep, timeout};

pub(super) struct Remote {
    pub peer: String,
    pub agent: String,
    pub pool: String,
    pub grant: String,
    dev: Device,
    settings: Settings,
    scope: Scope,
}

impl Remote {
    pub(super) async fn prepare(
        home: &Path,
        run: &str,
        mission: &str,
        name: &str,
        quota: &Quota,
        planner: Option<&Settings>,
    ) -> Result<Self> {
        let (agent, peer) = name.split_once('@').context("use agent@endpoint")?;
        let local = Adapter::named(agent)?;
        let dev = Device::open(home)?;
        ensure!(
            peer != dev.id().to_string(),
            "use {agent} for the local CLI"
        );
        let mut query = json!({"agent":agent,"mission_id":mission});
        let (settings, scope) = if let Some(planner) = planner {
            query["scope"] = json!(Scope::Plan);
            (planner.clone(), Scope::Plan)
        } else {
            (Runs::open(home)?.settings(run)?, Scope::Analysis)
        };
        let worker = Worker::connect(&dev, peer, &settings).await?;
        let reply = worker.call("pilot.offer", query).await;
        worker.close().await;
        let offer: Offer = serde_json::from_value(reply?)?;
        ensure!(offer.remaining > 0, "BUDGET_EXCEEDED");
        let tag = crate::delegation::pool_tag(agent, &local.pool, &dev.id().to_string(), peer);
        let pool = if tag.is_some() && tag == offer.pool_tag {
            local.pool
        } else {
            name.into()
        };
        let now = sundancer_pilot::now_ms();
        let refresh = offer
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
        let refused = offer.windows.iter().any(|w| w.window == "usage");
        for mut window in offer.windows {
            window.pool = pool.clone();
            window.source = "pilot.offer".into();
            quota.observe(peer, &window)?;
        }
        if let Some(at) = refresh.filter(|_| !refused) {
            quota.clear_remote_refusal(&pool, peer, at)?;
        }
        Ok(Self {
            dev,
            peer: peer.into(),
            agent: agent.into(),
            pool,
            settings,
            grant: offer.grant_id,
            scope,
        })
    }

    pub(super) async fn run(
        &self,
        req: &crate::analysis::Request,
        context: &Value,
        previous: Option<Status>,
        scope: &str,
        id: &str,
    ) -> Result<Outcome> {
        // Allow-list the data we send. Never forward raw files, task logs,
        // prior provider errors, local result paths or session identifiers.
        let mut brief = if self.scope == Scope::Plan {
            json!({"grants":context["grants"]})
        } else {
            let s = &context["summary"];
            let rows:Vec<_>=context["groups"].as_array().into_iter().flatten().map(|g|json!({
            "stage":g["stage"],"device":g["device"],"args":g["args"],"backend":g["backend"],"hardware":g["hardware"],
            "unit":g["unit"],"script":g["script"],"input":g["input"],"mean":g["mean"],
            "count":g["samples"].as_array().map(Vec::len),
        })).collect();
            json!({"run":req.run,"tasks":s["tasks"],"valid":s["valid"],"failed":s["failed"],
            "pending":s["pending"],"blocked":s["blocked"],"verified":context["verified"],
            "missing":context["gaps"],"groups":rows,"groups_truncated":context["groups_truncated"]})
        };
        if self.scope == Scope::Analysis
            && let Some(excerpt) = context.get("previous_decision")
        {
            brief["previous_decision"] = excerpt.clone();
        }
        ensure!(
            brief.to_string().len() <= MAX_BRIEF,
            "aggregate exceeds 48 KiB"
        );
        let seconds = req.timeout.as_secs().clamp(1, MAX_SECONDS);
        let call = Call {
            id: id.into(),
            agent: self.agent.clone(),
            mission_id: context["mission"].as_str().context("mission")?.into(),
            grant_id: self.grant.clone(),
            question: req.question.clone(),
            brief,
            handoff: previous,
            timeout_secs: seconds,
            scope: self.scope,
        };
        let mut worker = Worker::connect(&self.dev, &self.peer, &self.settings).await?;
        let name = format!("{}@{}", self.agent, self.peer);
        Quota::open(self.dev.home())?.begin_request(id, scope, &name, &self.pool)?;
        let receipt = self.submit_and_wait(&mut worker, call).await;
        worker.close().await;
        let mut outcome=receipt.with_context(||format!(
            "no confirmed answer for {id}. Do not repeat the decision. Check with sundancer agent result --from {} --id {id}",self.peer))?;
        ensure!(outcome.agent == self.agent, "wrong agent");
        outcome.session = None;
        outcome.record = Some(format!("delegated:{id}"));
        outcome.message = match outcome.status {
            Status::Completed => None,
            Status::Failed => Some("remote decision failed".into()),
            Status::Exhausted => Some("remote quota exhausted".into()),
        };
        Ok(outcome)
    }

    async fn submit_and_wait(&self, worker: &mut Worker, call: Call) -> Result<Outcome> {
        let deadline = Instant::now() + Duration::from_secs(call.timeout_secs + 10);
        let mut next = worker.call("pilot.submit", json!(call)).await;
        let mut pause = Duration::from_millis(150);
        let mut reconnects = 0;
        loop {
            match next {
                Ok(v) => {
                    ensure!(v["id"] == call.id, "wrong receipt");
                    match v["state"].as_str() {
                        Some("finished") => {
                            return Ok(serde_json::from_value(v["outcome"].clone())?);
                        }
                        Some("pending") => {}
                        _ => bail!("unknown outcome"),
                    }
                }
                Err(err) if err.is::<wire::Failure>() || reconnects >= 2 => return Err(err),
                Err(_) => {
                    worker.close().await;
                    *worker = Worker::connect(&self.dev, &self.peer, &self.settings).await?;
                    reconnects += 1;
                }
            }
            ensure!(Instant::now() < deadline, "remote decision timed out");
            sleep(pause).await;
            pause = (pause * 2).min(Duration::from_secs(3));
            next = timeout(
                deadline.saturating_duration_since(Instant::now()),
                worker.call("pilot.result", json!({"id":call.id})),
            )
            .await?;
        }
    }
}
