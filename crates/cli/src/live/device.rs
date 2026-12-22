//! Identity-bound device checks. Observations are never execution grants.
use super::{Answer, Fleet, Live, Sheet, Work, direct, grants, picker, render::preview};
use anyhow::{Result, ensure};
use crossterm::event::KeyCode::{self, *};
use serde_json::Value;
use std::time::Duration;
use sundancer_beacon::{Device, Dial, now_ms};
use sundancer_runtime::{
    conversation,
    harness::Harness,
    plan::{Choice, ProgramInfo},
};

pub(super) struct Profile {
    pub peer: String,
    mission: String,
    data: Option<Observation>,
    editing: Option<String>,
    error: Option<String>,
}

struct Observation {
    caps: Value,
    grants: Vec<ProgramInfo>,
    agents: Vec<String>,
    tasks: Option<Value>,
}

async fn observe(dev: &Device, peer: &str, mission: &str) -> Result<Observation> {
    let h = Harness::connect(dev, peer, Dial::default()).await?;
    let result = async {
        let mut catalog = h.programs().await?;
        let caps = catalog["capabilities"].take();
        let grants = serde_json::from_value(catalog["programs"].take())?;
        let agents = conversation::offers(&h, mission)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|g| format!("{} × {}", g.agent, g.remaining))
            .collect();
        let tasks = h.tasks(None, 0).await.ok();
        Ok(Observation {
            caps,
            grants,
            agents,
            tasks,
        })
    }
    .await;
    h.close().await;
    result
}

pub(super) async fn check(dev: &Device, peer: String, mission: String) -> Result<Answer> {
    dev.member(&peer)?;
    let data = tokio::time::timeout(Duration::from_secs(12), observe(dev, &peer, &mission))
        .await
        .ok()
        .and_then(Result::ok);
    dev.member(&peer)?;
    Ok(Answer::Device(Box::new(Profile {
        peer,
        mission,
        data,
        editing: None,
        error: None,
    })))
}

impl Profile {
    pub(super) fn lines(&self, app: &Live, width: usize) -> (String, Vec<String>, &'static str) {
        let local = self.peer == app.fleet.local;
        let name = app.fleet.label(&self.peer);
        let title = ui_format!("Device   /   @{name}", name = name,);
        if let Some(text) = &self.editing {
            let mut lines = vec![
                ui_text!("Local nickname").into(),
                format!("› @{text}▏"),
                ui_text!("1–22 letters, digits, - or _").into(),
            ];
            if let Some(message) = &self.error {
                lines.push(message.clone());
            }
            lines.push(self.peer.clone());
            return (title, lines, ui_text!("Enter Save   Esc Back"));
        }
        let mut lines = vec![];
        let Some(obs) = &self.data else {
            lines.push(ui_format!("@{name}   ·   unavailable", name = name,));
            if local {
                lines.push(
                    ui_text!("No local worker response. Press S to review starting one.").into(),
                );
                lines.push(app.setup.summary());
            } else {
                lines.push(ui_text!("Check /node on the other device. If its address changed, press F to enter a new route.").into());
                lines.push(ui_text!("N Rename   ·   F Route").into());
            }
            lines.push(self.peer.clone());
            return (
                title,
                lines,
                if local {
                    ui_text!("S Start   R Retry   Esc")
                } else {
                    ui_text!("N Name   F Route   R Retry   Esc")
                },
            );
        };
        let c = &obs.caps;
        let r = &c["resources"];
        let value = |v: &Value| preview(v.as_str().unwrap_or("unknown"), 100);
        let count = |v: &Value| v.as_u64().map_or("—".into(), |n| n.to_string());
        let version = c["version"].as_str().unwrap_or("unknown");
        lines.push(ui_format!(
            "Online   ·   {} {}   ·   Sundancer {}",
            value(&c["os"]),
            value(&c["arch"]),
            preview(version, 32)
        ));
        if version != env!("CARGO_PKG_VERSION") || c["nearby_pairing"] != true {
            lines.push(ui_format!(
                "Version mismatch   ·   UI {}. Finish active work, update and restart the worker.",
                env!("CARGO_PKG_VERSION")
            ));
            if c["nearby_pairing"] != true {
                lines.push(ui_text!("Invitation only   ·   use M in /pair.").into());
            }
            lines.push(if local {
                ui_text!("Press U to review restarting the local worker.").into()
            } else {
                ui_text!("Use /restart on that device after active work finishes.").into()
            });
        }
        if !local {
            lines.push(ui_text!("N Rename   ·   T Tasks   ·   G Grants").into());
        }
        lines.push(ui_format!("System   {}", value(&r["os_version"])));
        lines.push(ui_format!(
            "CPU   {}   ·   {} logical",
            value(&r["cpu_model"]),
            count(&c["parallelism"])
        ));
        let ram = r["memory_mib"]
            .as_u64()
            .map_or("unknown".into(), |n| format!("{:.1} GiB", n as f64 / 1024.));
        let load = r["load_1m"]
            .as_f64()
            .map_or("—".into(), |n| format!("{n:.2}"));
        lines.push(ui_format!(
            "RAM   {ram}   ·   GPU   {}",
            value(&r["gpu_vendor"]),
            ram = ram,
        ));
        lines.push(ui_format!(
            "Load 1m   {load}   ·   {} running   ·   {} queued",
            count(&r["running"]),
            count(&r["queued"]),
            load = load,
        ));
        let tools = r["runtimes"]
            .as_array()
            .into_iter()
            .flatten()
            .take(8)
            .map(value)
            .collect::<Vec<_>>()
            .join(", ");
        lines.push(ui_format!(
            "Runtimes   {}",
            if tools.is_empty() { "unknown" } else { &tools }
        ));
        if local {
            lines.push(app.setup.summary());
        }
        let analysts = if obs.agents.is_empty() {
            ui_text!("none available").into()
        } else {
            obs.agents.join(", ")
        };
        lines.push(ui_format!(
            "Analysts   {}   ·   {analysts}",
            self.mission,
            analysts = analysts,
        ));
        let active = obs
            .grants
            .iter()
            .filter(|p| {
                p.mission == self.mission && p.expires_ms > now_ms() && p.remaining_runs != Some(0)
            })
            .count();
        lines.push(ui_format!(
            "Grants   {active} usable for {}   ·   {} listed",
            self.mission,
            obs.grants.len(),
            active = active,
        ));
        if obs.grants.iter().any(|g| {
            g.mission == self.mission && (g.expires_ms <= now_ms() || g.remaining_runs == Some(0))
        }) {
            lines.push(ui_text!("Grant expired or spent. Press A to request new access.").into());
        }
        if active == 0 {
            lines.push(
                ui_text!("No usable program. Press A to prepare a request for review.").into(),
            );
        }
        if let Some(tasks) = obs.tasks.as_ref().and_then(|t| t["tasks"].as_array()) {
            lines.push(ui_text!("Recent tasks").into());
            if tasks.is_empty() {
                lines.push(ui_text!("No visible tasks.").into());
            }
            for t in tasks.iter().take(5) {
                lines.push(format!(
                    "  {} / {}   ·   {}",
                    value(&t["mission"]),
                    value(&t["task"]),
                    super::language::state(&value(&t["state"]))
                ));
            }
        }
        lines.extend([String::new(), self.peer.clone()]);
        (
            title,
            lines,
            if width < 50 {
                ui_text!("T Tasks  G Grants  R Refresh  Esc")
            } else if local {
                ui_text!("G Grants   A Request   T Tasks   R Refresh   Esc")
            } else {
                ui_text!("N Rename   G Grants   A Request   T Tasks   R Refresh   Esc")
            },
        )
    }

    pub(super) fn key(
        mut self: Box<Self>,
        app: &mut Live,
        key: KeyCode,
        pressed: bool,
    ) -> Result<()> {
        ensure!(
            app.fleet.members.contains_key(&self.peer),
            ui_text!("device is no longer paired")
        );
        let local = self.peer == app.fleet.local;
        if let Some(text) = &mut self.editing {
            self.error = None;
            match key {
                Esc => self.editing = None,
                Enter if pressed => {
                    let fleet = Fleet::read(&app.dev)?;
                    ensure!(
                        fleet.members.contains_key(&self.peer),
                        ui_text!("device is no longer paired")
                    );
                    match fleet.rename(&app.dev, &format!("@{} {text}", self.peer)) {
                        Ok(()) => {
                            self.editing = None;
                            app.refresh()?;
                            app.note(ui_text!("Device name updated."));
                        }
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
                Backspace => {
                    text.pop();
                }
                Char(c)
                    if pressed
                        && text.len() < 22
                        && (c.is_ascii_alphanumeric() || matches!(c, '-' | '_')) =>
                {
                    text.push(c)
                }
                _ => {}
            }
            app.scroll = 0;
        } else {
            match key {
                Esc | Enter => return Ok(()),
                Char('n' | 'N') if pressed && !local => {
                    self.editing = Some(String::new());
                    app.scroll = 0;
                }
                Char('u' | 'U') if pressed && local && self.data.is_some() => {
                    return app.dispatch(Work::Restart(None));
                }
                Char('r' | 'R') if pressed => return app.open_device(self.peer),
                Char('t' | 'T') if pressed && self.data.is_some() => {
                    return app.dispatch(Work::Direct(direct::Request::list(self.peer, None)));
                }
                Char('g' | 'G') if pressed && let Some(obs) = self.data.take() => {
                    let choices = obs
                        .grants
                        .into_iter()
                        .map(|program| Choice {
                            device: self.peer.clone(),
                            alias: app.fleet.label(&self.peer),
                            program,
                        })
                        .collect();
                    let reply = grants::programs(choices, vec![]);
                    app.scroll = 0;
                    match reply {
                        Answer::Picker(menu) => {
                            menu.acknowledge(&mut app.availability);
                            app.sheet = Some(Sheet::Picker(menu));
                        }
                        Answer::Page(title, lines) => app.page(&title, lines),
                        _ => unreachable!(),
                    }
                    return Ok(());
                }
                Char('a' | 'A') if pressed && self.data.is_some() => {
                    return app.request_script(&self.peer, &self.mission);
                }
                Char('f' | 'F') if pressed && !local && self.data.is_none() => {
                    app.editor.paste(&format!("/route @{} ", self.peer))?;
                    app.note(ui_text!(
                        "Add HOST:PORT, then press Enter to verify the device."
                    ));
                    return Ok(());
                }
                Char('s' | 'S') if pressed && local && self.data.is_none() => {
                    app.scroll = 0;
                    app.sheet=Some(Sheet::Confirm(ui_text!("Start local worker?").into(),vec![ui_text!("Allow paired devices to contact this workspace using their existing grants.").into(),ui_text!("The worker stays online when this terminal closes.").into()],Work::Serve));
                    return Ok(());
                }
                _ => app.scroll_page(key),
            }
        }
        app.sheet = Some(Sheet::Device(self));
        Ok(())
    }
}

impl Live {
    pub(super) fn mission_name(&self) -> String {
        self.thread
            .clone()
            .or_else(|| self.snapshot.spec.as_ref().map(|s| s.mission.clone()))
            .unwrap_or_else(|| "lab".into())
    }
    pub(super) fn paired(&mut self, id: String) {
        self.availability.paired(&id);
        self.new_peer = Some(id);
    }
    pub(super) fn open_device(&mut self, id: String) -> Result<()> {
        ensure!(
            self.fleet.members.contains_key(&id),
            ui_text!("device is no longer paired")
        );
        self.dispatch(Work::Device(id.clone(), self.mission_name()))?;
        if self.new_peer.as_ref() == Some(&id) {
            self.new_peer = None;
        }
        Ok(())
    }
    pub(super) fn choose_device(&mut self) -> Result<()> {
        let mut menu = picker::Picker::new(ui_text!("Device details"));
        for (id, alias) in &self.fleet.members {
            let state = if id == &self.fleet.local {
                ui_text!("this device")
            } else {
                match self.availability.status(id) {
                    Some((true, _)) => ui_text!("online"),
                    Some((false, _)) => ui_text!("unreachable"),
                    None => ui_text!("paired"),
                }
            };
            menu.add(
                format!("@{alias}"),
                id,
                state,
                picker::Action::Device(id.clone()),
            );
        }
        self.sheet = Some(Sheet::Picker(menu));
        Ok(())
    }
}
