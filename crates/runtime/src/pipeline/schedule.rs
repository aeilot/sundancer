//! Resource checks are advisory. The worker repeats grant, membership,
//! admission and budget checks at dispatch. No provider is queried here.
use super::*;
use crate::{client::Worker, delegation::Offer, plan::ProgramInfo};
use futures_util::{StreamExt, stream};
use serde_json::json;
use std::{fmt::Write as _, time::Duration};
use sundancer_beacon::wire::Failure;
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
    pub backend: Option<String>,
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
    fn has_capacity(&self, selected: &[Option<Target>]) -> bool {
        self.remaining.is_none_or(|n| {
            n as usize > selected.len()
                || selected
                    .iter()
                    .flatten()
                    .filter(|&t| t == &self.target)
                    .count()
                    < n as usize
        })
    }

    fn blocked(t: &Target, reason: &str, retryable: bool) -> Self {
        Self {
            target: t.clone(),
            reason: reason.into(),
            eligible: false,
            program_digest: None,
            backend: None,
            quota: None,
            pressure: None,
            retryable,
            remaining: None,
            rank: (u8::MAX, 0, 0, 0),
            pool: None,
        }
    }
}

pub(crate) fn fit(r: &Requirements, node: &Value) -> std::result::Result<(), (&'static str, bool)> {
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

pub(crate) fn pressure(node: &Value, reserved: usize) -> Option<f64> {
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
    links: BTreeMap<String, bindings::Links>,
}

struct Node {
    capabilities: Value,
    grants: BTreeMap<(String, Option<String>), Lookup>,
}

impl Snapshot {
    fn requires_inputs(&self, target: &Target) -> bool {
        if target.agent.is_some() {
            return false;
        }
        let grant = self
            .nodes
            .get(&target.device)
            .and_then(|n| n.grants.get(&(target.grant.clone(), None)));
        matches!(grant, Some(Lookup::Script(g)) if !g.file_policy.imports.is_empty())
    }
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
    spec: &Spec,
    stages: impl Iterator<Item = &'a Stage>,
    connections: &crate::harness::Connections<'_>,
) -> Snapshot {
    let mission = &spec.mission;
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
            let h = connections.open(&device, None).await?;
            let worker = &h.worker;
            let capabilities = worker.call("node.capabilities", json!({})).await?;
            ensure!(capabilities["endpoint"] == device, "wrong device");
            let mut node = Node {
                capabilities,
                grants: BTreeMap::new(),
            };
            // A pipeline can have many distinct programs on one worker.
            // Limit concurrent descriptions and keep quota queries serial.
            let width = if grants.iter().any(|(_, agent)| agent.is_some()) {
                1
            } else {
                4
            };
            let mut descriptions = stream::iter(grants.into_iter().map(|key| async move {
                let value = lookup(worker, mission, &key.0, key.1.as_deref()).await;
                (key, value)
            }))
            .buffered(width);
            while let Some((key, mut value)) = descriptions.next().await {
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
            drop(descriptions);
            h.release();
            Ok::<_, anyhow::Error>(node)
        };
        let result = tokio::time::timeout(Duration::from_secs(12), query).await;
        (device, result)
    }))
    .buffer_unordered(MAX_CANDIDATES);
    futures_util::pin_mut!(probes);
    let mut snapshot = Snapshot {
        links: bindings::links(spec),
        ..Default::default()
    };
    while let Some((device, result)) = probes.next().await {
        if let Ok(Ok(node)) = result {
            snapshot.nodes.insert(device, node);
        }
    }
    snapshot
}

pub(crate) fn script_fit(
    grant: &ProgramInfo,
    args: &[String],
    expect: &[String],
    digest: Option<&str>,
    requires: &Requirements,
) -> std::result::Result<(), &'static str> {
    if !grant.admits(args)
        || (!grant.outputs.is_empty() && !expect.iter().all(|n| grant.outputs.contains(n)))
    {
        return Err("arguments or outputs outside grant");
    }
    if digest.is_some_and(|d| d != grant.digest) {
        return Err("script digest mismatch");
    }
    if let Some(expected) = &requires.snapshot
        && grant.snapshot.as_ref() != Some(expected)
    {
        return Err("snapshot mismatch");
    }
    Ok(())
}

fn assess(
    dev: &Device,
    observation: &Node,
    links: Option<&bindings::Links>,
    mission: &str,
    s: &Stage,
    t: &Target,
) -> Result<Candidate> {
    let node = &observation.capabilities;
    let grant = observation.grants.get(&(t.grant.clone(), t.agent.clone()));
    if matches!(grant, None | Some(Lookup::Unavailable)) {
        return Ok(Candidate::blocked(t, "worker unreachable or busy", true));
    }
    let mut c = Candidate::blocked(t, "", false);
    let (availability, used) = if let Some(Lookup::Analyst(offer)) = grant {
        if offer.grant_id != t.grant || offer.remaining == 0 {
            c.reason = "analysis grant changed or spent".into();
            c.remaining = (offer.grant_id == t.grant).then_some(offer.remaining);
            return Ok(c);
        }
        if offer.installed == Some(false) {
            return Ok(Candidate::blocked(t, "agent CLI unavailable", false));
        }
        c.remaining = Some(offer.remaining);
        let pool = offer.pool(dev, t.agent.as_deref().expect("analyst target"), &t.device)?;
        let (availability, used, label) = quota(dev, &pool, offer)?;
        c.pool = Some(pool);
        if availability == 2 {
            c.reason = "agent quota exhausted".into();
            c.retryable = true;
            return Ok(c);
        }
        c.quota = Some(label);
        (availability, used)
    } else if let Some(Lookup::Script(g)) = grant {
        if g.mission != mission || g.grant != t.grant || g.expires_ms <= now_ms() {
            return Ok(Candidate::blocked(
                t,
                "script grant expired, changed or spent",
                false,
            ));
        }
        if let Some(reason) = bindings::incompatible(dev, links, s, g) {
            return Ok(Candidate::blocked(t, reason, false));
        }
        if let Err(reason) = script_fit(g, &s.args, &s.expect, s.digest.as_deref(), &s.requires) {
            return Ok(Candidate::blocked(t, reason, false));
        }
        c.program_digest = Some(g.digest.clone());
        c.backend = Some(g.backend.clone());
        c.remaining = g.remaining_runs;
        if c.remaining == Some(0) {
            c.reason = "script grant expired, changed or spent".into();
            return Ok(c);
        }
        (0, 0)
    } else {
        return Ok(Candidate::blocked(
            t,
            "grant denied, missing or worker unsupported",
            false,
        ));
    };
    if let Err((reason, retryable)) = fit(&s.requires, node) {
        c.reason = reason.into();
        c.retryable = retryable;
        return Ok(c);
    }
    c.eligible = true;
    c.rank = (0, availability, used, 0);
    Ok(c)
}

fn score_load(c: &mut Candidate, node: &Value, reserved: usize) {
    c.pressure = pressure(node, reserved);
    c.rank.3 = c.pressure.map_or(u32::MAX, |v| (v * 1000.) as u32);
    let mut reason = String::with_capacity(80);
    reason.push_str("grant valid, ");
    if let Some(cpus) = node["parallelism"].as_u64() {
        write!(reason, "{cpus}").unwrap();
    } else {
        reason.push_str("unknown");
    }
    reason.push_str(" CPUs, load and queue per CPU ");
    if let Some(load) = c.pressure {
        write!(reason, "{load:.3}").unwrap();
    } else {
        reason.push_str("unknown");
    }
    if let Some(quota) = &c.quota {
        reason.push_str(", quota ");
        reason.push_str(quota);
    }
    c.reason = reason;
}

mod rounds;

pub(super) fn ordered(spec: &Spec) -> Vec<&Stage> {
    if spec.stages.iter().all(|s| s.needs.is_empty()) {
        return spec.stages.iter().collect();
    }
    let (mut order, parents) = labels(spec);
    rounds::improve(&mut order, spec.parallelism, parents);
    order
}

fn bits(mut mask: u32) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        if mask == 0 {
            return None;
        }
        let i = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        Some(i)
    })
}

/// Label sinks first, breaking exact ties in reverse declaration order.
/// Resolve every dependency by name once. The search and the labels share
/// the same graph, with bits renumbered into the final topological order.
fn labels(spec: &Spec) -> (Vec<&Stage>, [u32; MAX_STAGES]) {
    let n = spec.stages.len();
    let mut inputs = [0u32; MAX_STAGES];
    let mut unlabelled = [0u32; MAX_STAGES];
    for (i, stage) in spec.stages.iter().enumerate() {
        for dep in &stage.needs {
            let parent = spec.stages.iter().position(|s| s.id == *dep).unwrap();
            inputs[i] |= 1 << parent;
            unlabelled[parent] |= 1 << i;
        }
    }
    let mut sinks = (0..n)
        .filter(|&i| unlabelled[i] == 0)
        .fold(0u32, |m, i| m | (1 << i));
    let mut labels = [0u32; MAX_STAGES];
    let mut parents = [0u32; MAX_STAGES];
    let mut order = Vec::with_capacity(n);
    for pos in (0..n).rev() {
        let i = bits(sinks)
            .min_by_key(|&i| (labels[i], std::cmp::Reverse(i)))
            .unwrap();
        sinks ^= 1 << i;
        // Bit k denotes the kth stage chosen from the end.
        for child in bits(labels[i]) {
            parents[n - 1 - child] |= 1 << pos;
        }
        for parent in bits(inputs[i]) {
            labels[parent] |= 1 << order.len();
            unlabelled[parent] &= !(1 << i);
            if unlabelled[parent] == 0 {
                sinks |= 1 << parent;
            }
        }
        order.push(&spec.stages[i]);
    }
    order.reverse();
    (order, parents)
}

/// First take the best free grant. Only when a stage would otherwise be
/// stranded, look for an augmenting path through *tentative* reservations.
/// A failed search leaves every earlier choice unchanged.
fn reserve(
    i: usize,
    plans: &[(&str, Vec<Candidate>)],
    selected: &mut [Option<Target>],
    seen: &mut [bool],
) -> bool {
    seen[i] = true;
    let choices = plans[i].1.iter().filter(|c| c.eligible);
    for c in choices.clone() {
        if c.has_capacity(selected) {
            selected[i] = Some(c.target.clone());
            return true;
        }
    }
    for c in choices {
        for other in (0..selected.len()).rev() {
            if !seen[other]
                && selected[other].as_ref() == Some(&c.target)
                && reserve(other, plans, selected, seen)
            {
                selected[i] = Some(c.target.clone());
                return true;
            }
        }
    }
    false
}

type Plan<'a> = (&'a str, Vec<Candidate>);

mod budget;
pub(super) use budget::select;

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
            assess(
                dev,
                node,
                snapshot.links.get(&stage.id),
                mission,
                stage,
                target,
            )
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

async fn initial(dev: &Device, spec: &Spec) -> Result<budget::Selection> {
    spec.validate(dev)?;
    let connections = crate::harness::Connections::new(dev, MAX_CANDIDATES);
    let snapshot = observe(dev, spec, spec.stages.iter(), &connections).await;
    connections.close().await;
    Ok(select(
        dev,
        &snapshot,
        &spec.mission,
        ordered(spec).into_iter(),
        &BTreeMap::new(),
        BTreeMap::new(),
        spec.parallelism,
    ))
}

/// Reject a provable grant deficit before persisting acceptance or starting
/// a controller. The worker still checks every grant at admission.
pub async fn preflight(dev: &Device, spec: &Spec) -> Result<()> {
    initial(dev, spec).await?.budget.check()
}

pub async fn preview(dev: &Device, spec: &Spec) -> Result<Value> {
    let mut allocation = initial(dev, spec).await?;
    let mut stages = BTreeMap::new();
    let mut calls = 0;
    let mut tasks = 0;
    for stage in &spec.stages {
        if stage.analysis.is_some() {
            calls += stage.max_attempts;
        } else {
            tasks += stage.max_attempts;
        }
        let choices = allocation
            .choices
            .remove(&stage.id)
            .expect("all stages ranked");
        stages.insert(
            &stage.id,
            json!({"needs":stage.needs,"candidates":choices,
            "preferred":choices.iter().find(|c| c.eligible).map(|c|&c.target)}),
        );
    }
    Ok(
        json!({"spec":spec,"stages":stages,"budget":allocation.budget,"max_agent_calls":calls,"max_task_attempts":tasks,"started":false}),
    )
}

#[cfg(test)]
mod bench;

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
