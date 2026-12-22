//! Resource checks are advisory. The worker repeats grant, membership,
//! admission and budget checks at dispatch. No provider is queried here.
use super::*;
use crate::{client::Worker, delegation::Offer, plan::ProgramInfo};
use futures_util::{StreamExt, stream};
use serde_json::json;
use std::time::Duration;
use sundancer_beacon::{Dial, wire::Failure};
use sundancer_pilot::{
    Window,
    quota::{Availability, Quota},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Candidate {
    pub target: Target,
    pub reason: String,
    pub eligible: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub program_digest: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quota: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pressure: Option<f64>,
    pub retryable: bool,
    pub remaining: Option<u32>,
    #[serde(skip)]
    rank: (u8, u8, u32, u32),
    /// Used only to reserve a fresh call. Never send a controller's pool
    /// name to a worker, a preview or a persisted pipeline record.
    #[serde(skip)]
    pub(super) pool: Option<String>,
}

impl Candidate {
    fn blocked(t: &Target, reason: &str, retryable: bool) -> Self {
        Self {
            target: t.clone(),
            reason: reason.into(),
            eligible: false,
            program_digest: None,
            quota: None,
            pressure: None,
            retryable,
            remaining: None,
            rank: (u8::MAX, 0, 0, 0),
            pool: None,
        }
    }
}

fn fit(r: &Requirements, node: &Value) -> std::result::Result<(), (&'static str, bool)> {
    let res = &node["resources"];
    if r.os.as_ref().is_some_and(|s| node["os"] != *s)
        || r.arch.as_ref().is_some_and(|s| node["arch"] != *s)
    {
        return Err(("platform mismatch", false));
    }
    if r.min_cpus
        .is_some_and(|n| node["parallelism"].as_u64().unwrap_or(0) < u64::from(n))
    {
        return Err(("insufficient or unknown CPU count", false));
    }
    if r.min_memory_mib
        .is_some_and(|n| res["memory_mib"].as_u64().unwrap_or(0) < n)
    {
        return Err(("insufficient or unknown memory", false));
    }
    if let Some(required) = r.gpu.as_deref() {
        let gpu = res["gpu_vendor"].as_str();
        if gpu.is_none() || required != "any" && gpu != Some(required) {
            return Err(("GPU not detected or vendor mismatch", false));
        }
    }
    if let Some(runtime) = &r.runtime
        && !res["runtimes"]
            .as_array()
            .is_some_and(|list| list.iter().any(|v| v == runtime))
        && !(matches!(runtime.as_str(), "sh" | "python") && node[runtime] == true)
    {
        return Err(("required runtime not detected", false));
    }
    if let Some(max) = r.max_load_per_cpu {
        let (Some(load), Some(cores)) = (res["load_1m"].as_f64(), node["parallelism"].as_u64())
        else {
            return Err(("load unknown", true));
        };
        if cores == 0 || load / cores as f64 > max {
            return Err(("load above limit", true));
        }
    }
    Ok(())
}

fn pressure(node: &Value, reserved: usize) -> Option<f64> {
    let r = &node["resources"];
    let cpus = node["parallelism"].as_u64()?.max(1) as f64;
    let load = r["load_1m"].as_f64()?.clamp(0., 1e6);
    let running = r["running"].as_u64().unwrap_or(0).min(1_000_000) as f64;
    let queued = r["queued"].as_u64().unwrap_or(0).min(1_000_000) as f64;
    Some(((load.max(running) + queued + reserved as f64) / cpus * 1000.).round() / 1000.)
}

fn quota(dev: &Device, pool: &str, offer: &Offer) -> Result<(u8, u32, String)> {
    let now = now_ms();
    let q = Quota::open(dev.home())?;
    let local = q.availability(pool, now)?;
    let mut live = false;
    let mut used = None::<u32>;
    for w in &offer.windows {
        if w.resets_ms.is_some_and(|reset| reset <= now) {
            continue;
        }
        if w.state == Window::Exhausted || w.used_pct.is_some_and(|v| v >= 100.) {
            return Ok((2, 100, "exhausted".into()));
        }
        live = true;
        if let Some(pct) = w.used_pct {
            used = Some(
                used.unwrap_or_default()
                    .max(pct.ceil().clamp(0., 100.) as u32),
            );
        }
    }
    if local == Availability::Exhausted {
        return Ok((2, 100, "exhausted".into()));
    }
    if !live && local == Availability::Unknown {
        return Ok((1, 101, "unknown".into()));
    }
    Ok((
        0,
        used.unwrap_or(101),
        used.map_or("available".into(), |n| format!("available, {n}% used")),
    ))
}

// Resolve each worker and grant only once per scheduling pass. Independent
// stages see the same load sample and compete for the same remaining budget.
#[derive(Default)]
pub(super) struct Snapshot {
    nodes: BTreeMap<String, Node>,
}

struct Node {
    capabilities: Value,
    grants: BTreeMap<(String, Option<String>), Lookup>,
}

enum Lookup {
    Script(Box<ProgramInfo>),
    Analyst(Offer),
    Denied,
    Unavailable,
}

async fn lookup(worker: &Worker, mission: &str, grant: &str, agent: Option<&str>) -> Lookup {
    let result = if let Some(agent) = agent {
        worker
            .call(
                "pilot.offer",
                json!({"mission_id":mission,"agent":agent,"scope":"analysis"}),
            )
            .await
    } else {
        worker
            .call(
                "grant.describe",
                json!({"mission_id":mission,"grant_id":grant}),
            )
            .await
    };
    match result {
        Ok(v) if agent.is_some() => {
            serde_json::from_value(v).map_or(Lookup::Denied, Lookup::Analyst)
        }
        Ok(v) => serde_json::from_value(v).map_or(Lookup::Denied, Lookup::Script),
        Err(e) if e.downcast_ref::<Failure>().is_some_and(|f| !f.retryable) => Lookup::Denied,
        Err(_) => Lookup::Unavailable,
    }
}

pub(super) async fn observe<'a>(
    dev: &Device,
    mission: &str,
    stages: impl Iterator<Item = &'a Stage>,
) -> Snapshot {
    let mut wanted = BTreeMap::<_, BTreeSet<_>>::new();
    for stage in stages {
        for t in &stage.targets {
            wanted
                .entry(t.device.clone())
                .or_default()
                .insert((t.grant.clone(), t.agent.clone()));
        }
    }
    let probes = stream::iter(wanted.into_iter().map(|(device, grants)| async move {
        let query = async {
            let worker = Worker::dial(dev, &device, Dial::default()).await?;
            let capabilities = worker.call("node.capabilities", json!({})).await?;
            ensure!(capabilities["endpoint"] == device, "wrong device");
            let mut node = Node {
                capabilities,
                grants: BTreeMap::new(),
            };
            for key in grants {
                let mut value = lookup(&worker, mission, &key.0, key.1.as_deref()).await;
                // Merge fresh counters before ranking any device. An exhausted
                // subscription on one peer must affect all peers sharing it.
                if let (Some(agent), Lookup::Analyst(offer)) = (&key.1, &value)
                    && offer.grant_id == key.0
                    && !offer.windows.is_empty()
                    && offer
                        .observe(dev, agent, &device, &Quota::open(dev.home())?)
                        .is_err()
                {
                    value = Lookup::Unavailable;
                }
                node.grants.insert(key, value);
            }
            worker.close().await;
            Ok::<_, anyhow::Error>(node)
        };
        let result = tokio::time::timeout(Duration::from_secs(12), query).await;
        (device, result)
    }))
    .buffer_unordered(MAX_CANDIDATES);
    futures_util::pin_mut!(probes);
    let mut snapshot = Snapshot::default();
    while let Some((device, result)) = probes.next().await {
        if let Ok(Ok(node)) = result {
            snapshot.nodes.insert(device, node);
        }
    }
    snapshot
}

fn assess(
    dev: &Device,
    observation: &Node,
    mission: &str,
    s: &Stage,
    t: &Target,
) -> Result<Candidate> {
    let node = &observation.capabilities;
    let grant = observation.grants.get(&(t.grant.clone(), t.agent.clone()));
    if matches!(grant, None | Some(Lookup::Unavailable)) {
        return Ok(Candidate::blocked(t, "worker unreachable or busy", true));
    }
    if let Err((reason, retry)) = fit(&s.requires, node) {
        return Ok(Candidate::blocked(t, reason, retry));
    }
    let mut c = Candidate::blocked(t, "", false);
    let (availability, used) = if let Some(Lookup::Analyst(offer)) = grant {
        if offer.grant_id != t.grant || offer.remaining == 0 {
            return Ok(Candidate::blocked(
                t,
                "analysis grant changed or spent",
                false,
            ));
        }
        if offer.installed == Some(false) {
            return Ok(Candidate::blocked(t, "agent CLI unavailable", false));
        }
        c.remaining = Some(offer.remaining);
        let pool = offer.pool(dev, t.agent.as_deref().expect("analyst target"), &t.device)?;
        let (availability, used, label) = quota(dev, &pool, offer)?;
        c.pool = Some(pool);
        if availability == 2 {
            return Ok(Candidate::blocked(t, "agent quota exhausted", true));
        }
        c.quota = Some(label);
        (availability, used)
    } else if let Some(Lookup::Script(g)) = grant {
        if g.mission != mission
            || g.grant != t.grant
            || g.expires_ms <= now_ms()
            || g.remaining_runs == Some(0)
        {
            return Ok(Candidate::blocked(
                t,
                "script grant expired, changed or spent",
                false,
            ));
        }
        if !g.admits(&s.args)
            || (!g.outputs.is_empty() && !s.expect.iter().all(|n| g.outputs.contains(n)))
        {
            return Ok(Candidate::blocked(
                t,
                "arguments or outputs outside grant",
                false,
            ));
        }
        if s.digest.as_ref().is_some_and(|d| d != &g.digest) {
            return Ok(Candidate::blocked(t, "script digest mismatch", false));
        }
        c.program_digest = Some(g.digest.clone());
        c.remaining = g.remaining_runs;
        (0, 0)
    } else {
        return Ok(Candidate::blocked(
            t,
            "grant denied, missing or worker unsupported",
            false,
        ));
    };
    c.eligible = true;
    c.rank = (0, availability, used, 0);
    Ok(c)
}

fn score_load(c: &mut Candidate, node: &Value, reserved: usize) {
    c.pressure = pressure(node, reserved);
    c.rank.3 = c.pressure.map_or(u32::MAX, |v| (v * 1000.) as u32);
    c.reason = format!(
        "grant valid, {} CPUs, load and queue per CPU {}{}",
        node["parallelism"]
            .as_u64()
            .map_or("unknown".to_owned(), |n| n.to_string()),
        c.pressure
            .map_or("unknown".to_owned(), |n| format!("{n:.3}")),
        c.quota
            .as_ref()
            .map_or(String::new(), |q| format!(", quota {q}"))
    );
}

/// First serve ready stages with the fewest live choices. Otherwise a
/// flexible stage listed first can take the only grant a sibling can use.
/// The preview and the controller use the same reservation logic.
pub(super) fn assign(
    snapshot: &Snapshot,
    mut plans: Vec<(&str, Vec<Candidate>)>,
    mut reservations: BTreeMap<String, usize>,
    mut slots: usize,
) -> BTreeMap<String, Vec<Candidate>> {
    plans.sort_by_key(|(_, choices)| choices.iter().filter(|c| c.eligible).count());
    let mut grants = BTreeMap::<_, u32>::new();
    let mut result = BTreeMap::new();
    for (id, mut choices) in plans {
        if slots == 0 {
            break;
        }
        for c in choices.iter_mut().filter(|c| c.eligible) {
            let device = &c.target.device;
            let node = &snapshot.nodes[device].capabilities;
            score_load(
                c,
                node,
                reservations.get(device).copied().unwrap_or_default(),
            );
            let key = (c.target.device.clone(), c.target.grant.clone());
            if let Some(left) = c.remaining
                && grants.get(&key).copied().unwrap_or_default() >= left
            {
                c.eligible = false;
                c.reason = "budget reserved for another ready stage".into();
                c.retryable = true;
            }
        }
        choices.sort_by_key(|c| c.rank);
        if let Some(c) = choices.iter().find(|c| c.eligible) {
            *grants
                .entry((c.target.device.clone(), c.target.grant.clone()))
                .or_default() += 1;
            *reservations.entry(c.target.device.clone()).or_default() += 1;
            slots -= 1;
        }
        result.insert(id.to_owned(), choices);
    }
    result
}

/// Stable ordering preserves the operator's order on a tie. A confirmed
/// failed attempt moves behind the other eligible placements on a retry.
pub(super) fn rank(
    dev: &Device,
    snapshot: &Snapshot,
    mission: &str,
    stage: &Stage,
    prior: &[Attempt],
) -> Vec<Candidate> {
    let mut choices: Vec<_> = stage
        .targets
        .iter()
        .map(|target| {
            let Some(node) = snapshot.nodes.get(&target.device) else {
                return Candidate::blocked(target, "worker unreachable or busy", true);
            };
            assess(dev, node, mission, stage, target)
                .unwrap_or_else(|_| Candidate::blocked(target, "cannot check quota", true))
        })
        .collect();
    for c in &mut choices {
        if c.eligible && prior.iter().any(|a| a.target == c.target) {
            c.rank.0 = 1;
        }
    }
    choices
}

pub async fn preview(dev: &Device, spec: &Spec) -> Result<Value> {
    spec.validate(dev)?;
    let snapshot = observe(dev, &spec.mission, spec.stages.iter()).await;
    let mut stages = BTreeMap::new();
    let ready = spec
        .stages
        .iter()
        .filter(|s| s.needs.is_empty())
        .map(|stage| {
            (
                stage.id.as_str(),
                rank(dev, &snapshot, &spec.mission, stage, &[]),
            )
        })
        .collect();
    let mut assigned = assign(&snapshot, ready, BTreeMap::new(), usize::MAX);
    let mut calls = 0;
    let mut tasks = 0;
    for stage in &spec.stages {
        if stage.analysis.is_some() {
            calls += stage.max_attempts;
        } else {
            tasks += stage.max_attempts;
        }
        // A dependent stage may see a different load and remaining budget
        // by the time its inputs are ready. Preview it independently.
        let choices = assigned.remove(&stage.id).unwrap_or_else(|| {
            let mut choices = rank(dev, &snapshot, &spec.mission, stage, &[]);
            for c in choices.iter_mut().filter(|c| c.eligible) {
                score_load(c, &snapshot.nodes[&c.target.device].capabilities, 0);
            }
            choices.sort_by_key(|c| c.rank);
            choices
        });
        stages.insert(
            &stage.id,
            json!({"needs":stage.needs,"candidates":choices,
            "preferred":choices.iter().find(|c| c.eligible).map(|c|&c.target)}),
        );
    }
    Ok(
        json!({"spec":spec,"stages":stages,"max_agent_calls":calls,"max_task_attempts":tasks,"started":false}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn constraints_fail_closed_and_recoverable_pressure_stays_distinct() {
        let node = json!({"parallelism":4,"os":"linux","arch":"x86_64","resources":{
            "gpu_vendor":"nvidia","runtimes":["python","sh"],"memory_mib":8192,"load_1m":2.0,"running":3,"queued":1}});
        let mut r: Requirements =
            serde_json::from_value(json!({"min_cpus":4,"min_memory_mib":8192,
            "gpu":"nvidia","runtime":"python","max_load_per_cpu":0.5}))
            .unwrap();
        assert!(fit(&r, &node).is_ok());
        assert_eq!(pressure(&node, 0), Some(1.0));
        assert_eq!(pressure(&node, 1), Some(1.25));
        r.max_load_per_cpu = Some(0.49);
        assert!(fit(&r, &node).unwrap_err().1);
        r.gpu = Some("amd".into());
        assert!(!fit(&r, &node).unwrap_err().1);
        r.gpu = Some("any".into());
        assert!(
            fit(
                &r,
                &json!({"parallelism":4,"resources":{"memory_mib":8192}})
            )
            .is_err()
        );
        assert_eq!(pressure(&Value::Null, 0), None);
    }
}
