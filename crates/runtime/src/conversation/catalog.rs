//! Only include active grants from this mission. The model gets numbered
//! entries, aliases and coarse capabilities, never routes or command lines.
use crate::{delegation::Offer, harness::Harness, pipeline::Target, plan::ProgramInfo};
use anyhow::{Result, ensure};
use futures_util::{StreamExt, stream};
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Duration};
use sundancer_beacon::{Device, Dial, now_ms};

pub(super) struct Choice {
    pub target: Target,
    pub program: Option<ProgramInfo>,
    pub remaining: Option<u32>,
}

impl Choice {
    pub fn brief(&self, index: usize, labels: &BTreeMap<String, String>) -> Value {
        let mut item = json!({"index":index,"device":labels.get(&self.target.device),"remaining":self.remaining});
        if let Some(g) = &self.program {
            item["script"] = json!(g.grant);
            item["digest"] = json!(g.digest);
            item["backend"] = json!(g.backend);
            item["args"] = json!(g.args);
            item["outputs"] = json!(g.outputs);
        } else {
            item["agent"] = json!(self.target.agent);
        }
        item
    }
}

#[derive(serde::Serialize)]
pub struct AnalystGrant {
    pub agent: String,
    pub grant: String,
    pub remaining: u32,
}

/// A paired controller can see only its own explicitly authorized analysts.
pub async fn offers(h: &Harness<'_>, mission: &str) -> Result<Vec<AnalystGrant>> {
    ensure!(crate::valid_id(mission), "invalid mission");
    let mut out = vec![];
    let agents: &[&str] = if h.is_local() {
        &sundancer_pilot::LOCAL_AGENTS
    } else {
        &sundancer_pilot::DELEGATES
    };
    for &agent in agents {
        let Ok(value) = h
            .worker
            .call(
                "pilot.offer",
                json!({"mission_id":mission,"agent":agent,"scope":"analysis"}),
            )
            .await
        else {
            continue;
        };
        let offer: Offer = serde_json::from_value(value)?;
        if offer.remaining > 0 && offer.installed != Some(false) && crate::valid_id(&offer.grant_id)
        {
            out.push(AnalystGrant {
                agent: agent.into(),
                grant: offer.grant_id,
                remaining: offer.remaining,
            });
        }
    }
    Ok(out)
}

pub(super) async fn collect(
    dev: &Device,
    mission: &str,
    labels: &BTreeMap<String, String>,
    options: &super::Options,
) -> Result<(Vec<Value>, Vec<Choice>)> {
    let mut devices = vec![];
    let mut choices = vec![];
    let mut list = dev.roster()?.members;
    if options.mode == super::Mode::Team {
        let local = dev.id().to_string();
        list.retain(|id, _| *id == local || options.selected.contains(id));
    }
    let queries = stream::iter(list.into_keys().map(|device| async move {
        let check = async {
            let h = Harness::connect(dev, &device, Dial::default()).await?;
            let data = h.programs().await?;
            let attempts = h.tasks(Some(mission), 0).await.ok().and_then(|page| {
                let tasks = page["tasks"].as_array()?;
                let recent = tasks
                    .iter()
                    .filter(|task| task["mission"] == mission)
                    .take(8)
                    .map(|task| {
                        json!({
                            "id": task["task"].as_str(),
                            "grant": task["grant"].as_str(),
                            "state": task["state"].as_str(),
                            "artifacts": task["artifact_count"].as_u64()
                        })
                    })
                    .collect::<Vec<_>>();
                Some(recent)
            });
            let grants = if options.allow_agents {
                offers(&h, mission).await?
            } else {
                vec![]
            };
            h.close().await;
            Ok::<_, anyhow::Error>((data, grants, attempts))
        };
        let result = tokio::time::timeout(Duration::from_secs(10), check).await;
        (device, result)
    }))
    .buffered(8);
    futures_util::pin_mut!(queries);
    while let Some((device, result)) = queries.next().await {
        let Some(alias) = labels.get(&device) else {
            continue;
        };
        let Ok(Ok((data, agents, attempts))) = result else {
            devices.push(json!({"name":alias,"online":false}));
            continue;
        };
        let c = &data["capabilities"];
        let r = &c["resources"];
        devices.push(
            json!({"name":alias,"online":true,"script_review":c["script_review"],"fixed_command":c["fixed_command"],"uv":c["uv"],"version":c["version"],"platform":[c["os"],c["arch"]],
            "cpus":c["parallelism"],"memory_mib":r["memory_mib"],"gpu_hint":r["gpu_vendor"],
            "load_1m":r["load_1m"],"runtimes":r["runtimes"], "cpu_model":r["cpu_model"],
            "running":r["running"],"queued":r["queued"], "recent_attempts":attempts}),
        );
        if options.mode == super::Mode::Code
            && let Some(device) = devices.last_mut()
        {
            device["coding_agents"] = c["agent_sessions"].clone();
        }
        let programs: Vec<ProgramInfo> = serde_json::from_value(data["programs"].clone())?;
        for g in programs {
            // Automatic proposals cannot invent permission to exchange files.
            if g.mission != mission
                || g.expires_ms <= now_ms()
                || g.remaining_runs == Some(0)
                || !g.file_policy.imports.is_empty()
            {
                continue;
            }
            let target = Target {
                device: device.clone(),
                grant: g.grant.clone(),
                agent: None,
            };
            choices.push(Choice {
                target,
                remaining: g.remaining_runs,
                program: Some(g),
            });
        }
        for offer in agents {
            let target = Target {
                device: device.clone(),
                grant: offer.grant,
                agent: Some(offer.agent),
            };
            choices.push(Choice {
                target,
                remaining: Some(offer.remaining),
                program: None,
            });
        }
    }
    Ok((devices, choices))
}
