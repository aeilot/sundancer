//! A live, bounded view of paired machines. Observations are hints only.
//! Never infer physical GPU counts from a vendor or an admission limit.
use crate::{
    Refusal,
    harness::Connections,
    pipeline::{self, Requirements, schedule},
    plan::ProgramInfo,
    valid_id,
};
use anyhow::{Result, ensure};
use futures_util::{StreamExt, stream};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Duration};
use sundancer_beacon::{Device, now_ms};
use tokio::time::{Instant, timeout_at};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Check {
    pub mission: String,
    pub grant: String,
    #[serde(default)]
    pub digest: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub expect: Vec<String>,
    #[serde(default)]
    pub requires: Requirements,
}

impl Check {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            valid_id(&self.mission) && valid_id(&self.grant),
            "invalid mission or grant"
        );
        ensure!(
            !self.digest.is_empty(),
            "pin the script digest from list_programs or sundancer task programs"
        );
        self.requires.validate("pool")?;
        pipeline::validate_script(&self.args, &self.expect, Some(&self.digest))
    }

    pub(crate) fn matches(&self, grant: &ProgramInfo, node: &Value) -> Result<(), Rejection> {
        if grant.mission != self.mission
            || grant.grant != self.grant
            || grant.expires_ms <= now_ms()
        {
            return Err(Rejection::DENIED);
        }
        if grant.remaining_runs == Some(0) {
            return Err(Rejection::fixed("spent", "grant exhausted"));
        }
        if self
            .requires
            .snapshot
            .as_ref()
            .is_some_and(|s| grant.snapshot.as_ref() != Some(s))
        {
            return Err(Rejection::fixed("inputs_required", "snapshot mismatch"));
        }
        if !grant.file_policy.imports.is_empty() {
            return Err(Rejection::fixed(
                "inputs_required",
                "explicit pipeline inputs required",
            ));
        }
        schedule::script_fit(
            grant,
            &self.args,
            &self.expect,
            Some(&self.digest),
            &self.requires,
        )
        .map_err(|reason| Rejection::fixed("script_mismatch", reason))?;
        schedule::fit(&self.requires, node).map_err(|(reason, retryable)| Rejection {
            code: if retryable { "load" } else { "resources" },
            reason,
            retryable,
        })
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
pub(crate) struct Rejection {
    pub code: &'static str,
    pub reason: &'static str,
    pub retryable: bool,
}

impl Rejection {
    const DENIED: Self = Self::fixed("denied", "grant unavailable");
    const fn fixed(code: &'static str, reason: &'static str) -> Self {
        Self {
            code,
            reason,
            retryable: false,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct SlotUsage {
    pub limit: u64,
    pub launched: Option<u64>,
    pub queued: Option<u64>,
    pub free: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct ResourceSample {
    pub os: Option<String>,
    pub arch: Option<String>,
    pub parallelism: Option<u64>,
    pub memory_mib: Option<u64>,
    pub gpu_vendor: Option<String>,
    pub runtimes: Vec<String>,
    pub load_1m: Option<f64>,
    pub running: Option<u64>,
    pub queued: Option<u64>,
    pub slots: BTreeMap<String, SlotUsage>,
}

impl ResourceSample {
    pub fn parse(caps: &Value) -> Self {
        let r = &caps["resources"];
        let bounded = |n: &Value| n.as_u64().filter(|v| *v <= u32::MAX as u64);
        let ident = |s: &Value| s.as_str().filter(|s| valid_id(s)).map(str::to_owned);
        let mut slots = BTreeMap::new();
        for (name, size) in caps["slots"].as_object().into_iter().flatten() {
            let Some(limit) = bounded(size).filter(|_| valid_id(name)) else {
                continue;
            };
            let u = &r["slot_usage"][name];
            let launched = bounded(&u["launched"]);
            slots.insert(
                name.clone(),
                SlotUsage {
                    limit,
                    launched,
                    queued: bounded(&u["queued"]),
                    free: launched.map(|n| limit.saturating_sub(n)),
                },
            );
        }
        Self {
            os: ident(&caps["os"]),
            arch: ident(&caps["arch"]),
            parallelism: bounded(&caps["parallelism"]).filter(|&n| n > 0),
            memory_mib: r["memory_mib"].as_u64().filter(|&n| n > 0 && n < 1 << 44),
            gpu_vendor: ident(&r["gpu_vendor"])
                .filter(|g| matches!(g.as_str(), "nvidia" | "apple" | "amd" | "intel")),
            runtimes: r["runtimes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(ident)
                .filter(|s| {
                    matches!(
                        s.as_str(),
                        "python" | "sh" | "node" | "ruby" | "bash" | "cargo" | "rustc"
                    )
                })
                .take(16)
                .collect(),
            load_1m: r["load_1m"].as_f64().filter(|v| (0.0..=1e6).contains(v)),
            running: bounded(&r["running"]),
            queued: bounded(&r["queued"]),
            slots,
        }
    }

    // Rebuild the small subset used by Pipeline so malformed observations
    // never make a resource requirement pass.
    pub(crate) fn metrics(&self, caps: &Value) -> Value {
        json!({"os":self.os,"arch":self.arch,"parallelism":self.parallelism,
            "sh":caps["sh"]==true,"python":caps["python"]==true,
            "resources":{"memory_mib":self.memory_mib,"gpu_vendor":self.gpu_vendor,
            "runtimes":self.runtimes,"load_1m":self.load_1m,"running":self.running,"queued":self.queued}})
    }
}

#[derive(Debug, Serialize)]
pub struct Candidate {
    pub eligible: bool,
    pub code: &'static str,
    pub reason: &'static str,
    pub retryable: bool,
    pub pressure: Option<f64>,
    pub pool: Option<String>,
    pub free: Option<u64>,
}

impl Candidate {
    pub(crate) fn rank(&self) -> (u8, u64) {
        let group = match (self.eligible, self.free) {
            (false, _) => 3,
            (true, Some(0)) => 2,
            (true, None) => 1,
            _ => 0,
        };
        (
            group,
            self.pressure
                .map_or(u64::MAX, |v| (v * 1000.).round() as u64),
        )
    }

    pub(crate) fn assess(
        check: &Check,
        grant: Result<&ProgramInfo, Rejection>,
        resources: &ResourceSample,
        caps: &Value,
    ) -> Self {
        let metrics = resources.metrics(caps);
        let pressure = schedule::pressure(&metrics, 0);
        let result = grant.and_then(|g| check.matches(g, &metrics).map(|_| g));
        match result {
            Ok(g) => {
                let free = resources.slots.get(&g.pool).and_then(|s| s.free);
                let (code, reason) = match free {
                    Some(0) => ("busy", "eligible, pool full"),
                    Some(_) => ("available", "eligible, observed spare slots"),
                    None => ("eligible", "eligible, no observed slot limit or usage"),
                };
                Self {
                    eligible: true,
                    code,
                    reason,
                    retryable: false,
                    pressure,
                    pool: valid_id(&g.pool).then(|| g.pool.clone()),
                    free,
                }
            }
            Err(e) => Self {
                eligible: false,
                code: e.code,
                reason: e.reason,
                retryable: e.retryable,
                pressure,
                pool: None,
                free: None,
            },
        }
    }
}

#[derive(Debug, Serialize)]
pub struct DeviceObservation {
    pub device: String,
    pub status: &'static str,
    pub observed_ms: Option<i64>,
    pub sampled_ms: Option<i64>,
    pub cluster_protocol: Option<u64>,
    pub resources: Option<ResourceSample>,
    pub candidate: Option<Candidate>,
}

impl DeviceObservation {
    fn unavailable(device: &str, status: &'static str) -> Self {
        Self {
            device: device.to_owned(),
            status,
            observed_ms: None,
            sampled_ms: None,
            cluster_protocol: None,
            resources: None,
            candidate: None,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct PoolSnapshot {
    pub observed_ms: i64,
    pub devices: Vec<DeviceObservation>,
    pub summary: Value,
    pub preferred: Option<String>,
}

impl PoolSnapshot {
    fn from_rows(mut devices: Vec<DeviceObservation>) -> Self {
        // An inventory is ordered by stable identity. For a check, show
        // the best fitting programs first and unanswered probes last.
        let rank =
            |d: &DeviceObservation| d.candidate.as_ref().map_or((4, u64::MAX), Candidate::rank);
        devices.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.device.cmp(&b.device)));
        let samples: Vec<_> = devices
            .iter()
            .filter_map(|d| d.resources.as_ref())
            .collect();
        let total = |get: fn(&ResourceSample) -> Option<u64>| {
            let mut count = 0;
            let sum = samples
                .iter()
                .filter_map(|r| get(r))
                .try_fold(0_u64, |sum, n| {
                    count += 1;
                    sum.checked_add(n)
                });
            json!({"total":sum.filter(|_|count>0),"reported":count})
        };
        let mut gpu_hosts = BTreeMap::<&str, usize>::new();
        for name in samples.iter().filter_map(|r| r.gpu_vendor.as_deref()) {
            *gpu_hosts.entry(name).or_default() += 1;
        }
        let eligible: Vec<_> = devices
            .iter()
            .filter_map(|d| {
                d.candidate
                    .as_ref()
                    .filter(|c| c.eligible)
                    .map(|c| (c.rank(), &d.device))
            })
            .collect();
        let preferred = eligible.iter().min().map(|(_, id)| (*id).clone());
        let count = |status: &str| devices.iter().filter(|r| r.status == status).count();
        let summary = json!({"registered":devices.len(), "online":samples.len(),
            "timeout":count("timeout"),"unavailable":count("unavailable"),"not_probed":count("not_probed"),
            "identity_mismatch":count("identity_mismatch"),
            "cluster_capable":devices.iter().filter(|r|r.cluster_protocol==Some(1)).count(),
            "eligible":eligible.len(),"parallelism":total(|r|r.parallelism),"memory_mib":total(|r|r.memory_mib),
            "running":total(|r|r.running),"queued":total(|r|r.queued),
            "gpu_hosts":gpu_hosts,"gpu_reported":gpu_hosts.values().sum::<usize>()});
        Self {
            observed_ms: now_ms(),
            devices,
            summary,
            preferred,
        }
    }
}

async fn probe(
    connections: &Connections<'_>,
    device: &str,
    check: Option<&Check>,
) -> Result<DeviceObservation> {
    let h = connections.open(device, None).await?;
    let caps = h.capabilities().await?;
    let observed_ms = Some(now_ms());
    let resources = ResourceSample::parse(&caps);
    let candidate = if let Some(check) = check {
        let grant = match h
            .worker
            .call(
                "grant.describe",
                json!({"mission_id":check.mission,"grant_id":check.grant}),
            )
            .await
        {
            Ok(v) => serde_json::from_value(v).map_err(|_| Rejection::DENIED),
            Err(e) if crate::harness::refusal(&e).is_some() => Err(Rejection::DENIED),
            Err(_) => Err(Rejection {
                code: "unavailable",
                reason: "grant check unavailable",
                retryable: true,
            }),
        };
        Some(Candidate::assess(
            check,
            grant.as_ref().map_err(|r| *r),
            &resources,
            &caps,
        ))
    } else {
        None
    };
    h.release();
    Ok(DeviceObservation {
        device: device.to_owned(),
        status: "online",
        observed_ms,
        sampled_ms: caps["sampled_ms"].as_i64().filter(|t| *t > 0),
        cluster_protocol: caps["cluster_protocol"].as_u64(),
        resources: Some(resources),
        candidate,
    })
}

pub async fn inspect(
    dev: &Device,
    connections: &Connections<'_>,
    check: Option<&Check>,
) -> Result<PoolSnapshot> {
    if let Some(check) = check {
        check.validate()?;
    }
    let roster = dev.roster()?.members;
    let end = Instant::now() + Duration::from_secs(8);
    let mut devices: Vec<_> = stream::iter(roster.keys().map(|device| async move {
        let now = Instant::now();
        if now >= end {
            return DeviceObservation::unavailable(device, "not_probed");
        }
        match timeout_at(
            end.min(now + Duration::from_secs(3)),
            probe(connections, device, check),
        )
        .await
        {
            Ok(Ok(row)) => row,
            Ok(Err(e)) if e.downcast_ref::<Refusal>() == Some(&Refusal("WRONG_DEVICE")) => {
                DeviceObservation::unavailable(device, "identity_mismatch")
            }
            Ok(Err(_)) => DeviceObservation::unavailable(device, "unavailable"),
            Err(_) => DeviceObservation::unavailable(device, "timeout"),
        }
    }))
    .buffer_unordered(4)
    .collect()
    .await;
    let current = dev.roster()?.members;
    devices.retain(|d| current.get(&d.device) == roster.get(&d.device));
    Ok(PoolSnapshot::from_rows(devices))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_or_missing_telemetry_does_not_create_capacity() {
        let raw = json!({"parallelism":-1,"slots":{"gpu":2,"cpu":1},"resources":{"gpu_vendor":"unknown",
            "memory_mib":u64::MAX,"load_1m":-2,"runtimes":["/user/bin/python","sh"],
            "slot_usage":{"cpu":{"launched":4,"queued":1},"secret":{"launched":2}}}});
        let r = ResourceSample::parse(&raw);
        assert_eq!(r.parallelism, None);
        assert_eq!(r.memory_mib, None);
        assert_eq!(r.load_1m, None);
        assert_eq!(r.runtimes, ["sh"]);
        assert_eq!(r.gpu_vendor, None);
        assert_eq!(r.slots["gpu"].free, None);
        assert_eq!(r.slots["cpu"].free, Some(0));
        assert!(!r.slots.contains_key("secret"));
        assert_eq!(
            PoolSnapshot::from_rows(vec![]).summary["parallelism"],
            json!({"total":null,"reported":0})
        );
    }

    #[test]
    fn candidates_beyond_pipeline_limit_compete_on_fresh_slots_before_load() {
        let digest = "a".repeat(64);
        let check: Check = serde_json::from_value(
            json!({"mission":"lab","grant":"g","digest":digest,"requires":{"min_cpus":4}}),
        )
        .unwrap();
        let mut g: ProgramInfo = serde_json::from_value(json!({
            "grant":"g","mission":"lab","digest":digest,"args":[],"expires_ms":now_ms()+10_000,
            "pool":"gpu","os":"linux","arch":"arm","backend":"native","sandbox":false
        }))
        .unwrap();
        let make = |i| {
            let caps = json!({"parallelism":4,"slots":{"gpu":1},"resources":{
                "load_1m":i, "slot_usage":{"gpu":{"launched":u64::from(i!=8)}}}});
            let r = ResourceSample::parse(&caps);
            let candidate = Some(Candidate::assess(&check, Ok(&g), &r, &caps));
            DeviceObservation {
                candidate,
                resources: Some(r),
                ..DeviceObservation::unavailable(&format!("w{i}"), "online")
            }
        };
        let view = PoolSnapshot::from_rows((0..9).map(make).collect());
        assert_eq!(view.preferred.as_deref(), Some("w8"));
        assert_eq!(view.devices[0].device, "w8");
        assert_eq!(view.summary["eligible"], 9);
        assert_eq!(view.summary["parallelism"]["total"], 36);
        let caps = json!({"parallelism":4});
        assert_eq!(check.matches(&g, &json!({})).unwrap_err().code, "resources");
        let mut constrained = check.clone();
        constrained.requires.snapshot = Some("1".repeat(64));
        assert_eq!(
            constrained.matches(&g, &caps).unwrap_err().code,
            "inputs_required"
        );
        constrained.requires.snapshot = None;
        constrained.requires.max_load_per_cpu = Some(0.8);
        let reason = constrained
            .matches(&g, &json!({"parallelism":4,"resources":{"load_1m":4.0}}))
            .unwrap_err();
        assert_eq!(reason.code, "load");
        assert!(reason.retryable);
        constrained.requires.max_load_per_cpu = None;
        g.args = vec![crate::ledger::ArgRule::Range(1, 4)];
        constrained.args = vec!["5".to_owned()];
        assert_eq!(
            constrained.matches(&g, &caps).unwrap_err().code,
            "script_mismatch"
        );
        constrained.args = vec!["4".to_owned()];
        assert!(constrained.matches(&g, &caps).is_ok());
        g.args.clear();
        g.digest = "b".repeat(64);
        assert!(check.matches(&g, &caps).is_err());
        g.digest = digest;
        g.remaining_runs = Some(0);
        assert_eq!(check.matches(&g, &caps).unwrap_err().code, "spent");
        g.remaining_runs = Some(1);
        g.expires_ms = 0;
        assert_eq!(check.matches(&g, &caps).unwrap_err().code, "denied");
    }
}
