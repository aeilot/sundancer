use super::{AGENTS, Live, Sheet};
use crate::{agents, models};
use anyhow::{Result, ensure};
use std::{env, fs, io::Write, path::Path};
use sundancer_runtime::pilot::{Adapter, LOCAL_AGENTS};
use tempfile::NamedTempFile;

const FILE: &str = "terminal-agent";

// Keep workspace_focus compatible with 1.4.0 workers. Read the old preference
// until this terminal explicitly chooses a backend.
pub(super) fn preference(home: &Path, legacy: &str) -> usize {
    let path = home.join(FILE);
    let saved = path
        .symlink_metadata()
        .ok()
        .filter(|meta| meta.is_file() && meta.len() <= 32)
        .and_then(|_| fs::read_to_string(path).ok());
    let name = saved.as_deref().unwrap_or(legacy).trim();
    LOCAL_AGENTS
        .iter()
        .position(|a| *a == name)
        .map_or(0, |i| i + 1)
}

impl Live {
    pub(super) fn select_agent(&mut self, index: usize) -> Result<()> {
        let mut file = NamedTempFile::new_in(self.dev.home())?;
        let name = if index == 0 {
            "auto"
        } else {
            LOCAL_AGENTS[index - 1]
        };
        writeln!(file, "{name}")?;
        file.persist(self.dev.home().join(FILE))?;
        self.agent = index;
        self.consent = None;
        self.note(format!("Pilot   ·   {}", AGENTS[index]));
        Ok(())
    }

    pub(super) fn backend_label(&self, index: usize) -> String {
        let name = LOCAL_AGENTS[index];
        let status = if index < 2 {
            self.setup.agent_label(index)
        } else {
            let path = env::var_os("PATH").unwrap_or_default();
            let installed = Adapter::named(name)
                .is_ok_and(|a| agents::find(&path, a.bin.as_os_str()).is_some());
            let label = if installed {
                ui_text!("found", "已找到")
            } else {
                ui_text!("not found", "未找到")
            };
            format!("{}   ·   {label}", AGENTS[index + 1])
        };
        format!("{status}   ·   {}", models::label(self.dev.home(), name))
    }

    pub(super) fn model_picker(&mut self, index: usize) -> Result<()> {
        use super::picker::{Action, Picker};
        let name = LOCAL_AGENTS[index - 1];
        let mut picker = Picker::new(ui_format!(
            "Default model   ·   {name}",
            "默认模型   ·   {name}"
        ));
        for entry in models::choices(self.dev.home(), name)? {
            let id = entry.id;
            picker.add(
                &id,
                format!("/model {name} {id}"),
                entry.detail,
                Action::Model(name, Some(id.clone())),
            );
        }
        // Ctrl+K can open the palette above an unsent draft. Do not replace it.
        if self.editor.text.is_empty() {
            picker.add(
                ui_text!("Custom model ID", "自定义模型名"),
                format!("/model {name} MODEL_ID"),
                ui_text!("Type ID", "手动输入"),
                Action::Model(name, None),
            );
        }
        self.selected = index;
        self.sheet = Some(Sheet::Picker(picker));
        Ok(())
    }

    pub(super) fn model(&mut self, args: &str) -> Result<()> {
        ensure!(
            self.task.is_none(),
            ui_text!("finish the current request first", "请先等待当前请求完成")
        );
        let mut words = args.split_whitespace();
        let Some(first) = words.next() else {
            self.selected = self.agent;
            self.sheet = Some(Sheet::Agents);
            return Ok(());
        };
        let mut id = words.next();
        let index = match LOCAL_AGENTS
            .iter()
            .position(|&a| a == first.trim_start_matches('@'))
        {
            Some(i) => i + 1,
            None if first == "auto" && id.is_none() => return self.select_agent(0),
            None if self.agent != 0 && id.is_none() => {
                id = Some(first);
                self.agent
            }
            None => anyhow::bail!("/model [auto|codex|claude|gemini|opencode] [ID|default]"),
        };
        ensure!(words.next().is_none(), "/model AGENT ID");
        let Some(id) = id else {
            return self.model_picker(index);
        };
        let agent = LOCAL_AGENTS[index - 1];
        models::settings(self.dev.home(), Some(agent), Some(id))?;
        self.select_agent(index)?;
        let choice = models::label(self.dev.home(), agent);
        self.note(ui_format!(
            "Model saved   ·   {agent}   ·   {choice}",
            "已保存模型   ·   {agent}   ·   {choice}"
        ));
        Ok(())
    }
}

pub(super) enum Analyst {
    Allow {
        mission: String,
        agent: String,
        model: Option<String>,
        calls: u32,
    },
    Revoke(String),
}

impl Analyst {
    pub(super) fn perform(self, dev: &sundancer_beacon::Device) -> Result<super::Answer> {
        use sundancer_runtime::delegation;
        Ok(super::Answer::Message(match self {
            Self::Allow {
                mission,
                agent,
                model,
                calls,
            } => {
                delegation::allow_local(dev, &mission, &agent, model, calls)?;
                ui_format!(
                    "Local analyst enabled   ·   {mission}   ·   {agent}   ·   /agents list",
                    "已授权本机分析 Agent   ·   {mission}   ·   {agent}   ·   /agents list"
                )
            }
            Self::Revoke(id) => {
                delegation::revoke(dev, &id)?;
                ui_text!(
                    "Analyst access revoked. In-flight calls can still finish.",
                    "已撤销分析权限。进行中的调用仍可完成。"
                )
                .into()
            }
        }))
    }
}

impl Live {
    pub(super) fn analysts(&mut self, args: &str) -> Result<()> {
        let mission = self
            .thread
            .clone()
            .unwrap_or_else(|| self.workspace.mission());
        let args = args.split_whitespace().collect::<Vec<_>>();
        let words = args.as_slice();
        let usage = ui_text!(
            "Use /agents list, /agents allow AGENT [CALLS] or /agents revoke AGENT",
            "用法 /agents list、/agents allow Agent [次数] 或 /agents revoke Agent"
        );
        if let ["allow", agent, ..] = words {
            ensure!(words.len() <= 3 && LOCAL_AGENTS.contains(agent), usage);
            let calls = words
                .get(2)
                .map_or(Some(1), |n| n.parse::<u32>().ok())
                .filter(|n| (1..=100).contains(n))
                .ok_or_else(|| {
                    anyhow::anyhow!(ui_text!("Choose 1 to 100 calls", "请选择 1 到 100 次调用"))
                })?;
            let adapter = Adapter::configured(self.dev.home(), agent)?;
            ensure!(
                agents::find(
                    &env::var_os("PATH").unwrap_or_default(),
                    adapter.bin.as_os_str()
                )
                .is_some(),
                ui_text!(
                    "Agent CLI missing. Check /setup.",
                    "未找到 Agent CLI，请检查 /setup。"
                )
            );
            let model = adapter.model;
            let label = model
                .as_deref()
                .unwrap_or(ui_text!("CLI default", "CLI 默认模型"));
            let details=vec![
                format!("{mission}   ·   {agent} / {label}"),
                ui_format!("Up to {calls} calls in one hour, including failed calls. May use paid quota.",
                        "一小时内最多调用 {calls} 次，失败也计次。可能消耗付费额度。"),
                ui_text!("Replaces this analyst's local grant for the current mission. No calls start now.",
                        "替换此 Agent 在当前项目中的本机分析授权。现在不会发起调用。").into(),
                ui_text!("A reviewed plan may send its question, linked metrics, file names, checksums and earlier answers. No command execution.",
                        "经审阅的计划可发送问题、相关指标、文件名、校验值及先前回答。此权限不允许运行命令。").into(),
            ];
            self.sheet = Some(Sheet::Confirm(
                ui_text!("Allow a local analyst?", "允许本机分析 Agent 吗？").into(),
                details,
                super::Work::Analyst(Analyst::Allow {
                    mission,
                    agent: agent.to_string(),
                    model,
                    calls,
                }),
            ));
            return Ok(());
        }
        let grants = sundancer_runtime::delegation::list(&self.dev)?;
        let local = grants.as_array().into_iter().flatten().filter(|g| {
            g["peer"] == self.fleet.local && g["mission"] == mission && g["active"] == true
        });
        match words {
            ["list"] => {
                let mut lines = vec![mission.clone()];
                for g in local {
                    let model = g["model"]
                        .as_str()
                        .unwrap_or(ui_text!("CLI default", "CLI 默认模型"));
                    lines.push(ui_format!(
                        "{} / {model}   ·   {}/{} calls left",
                        "{} / {model}   ·   剩余 {}/{} 次调用",
                        g["agent"].as_str().unwrap_or("?"),
                        g["remaining"],
                        g["max_calls"]
                    ));
                }
                if lines.len() == 1 {
                    lines.push(
                        ui_text!("No local analysts enabled.", "暂无已授权的本机分析 Agent。")
                            .into(),
                    );
                }
                lines.push(String::new());
                lines.push(usage.into());
                self.page(ui_text!("Local analysts", "本机分析 Agent"), lines);
            }
            ["revoke", name] => {
                let grant = local
                    .into_iter()
                    .find(|g| g["agent"] == *name)
                    .ok_or_else(|| {
                        anyhow::anyhow!(ui_text!(
                            "No active grant in this mission.",
                            "当前项目中没有有效授权。"
                        ))
                    })?;
                let id = grant["id"]
                    .as_str()
                    .ok_or_else(|| anyhow::anyhow!("invalid grant ID"))?
                    .to_owned();
                self.sheet = Some(Sheet::Confirm(
                    ui_text!("Revoke local analyst access?", "撤销本机分析权限吗？").into(),
                    vec![format!("{mission}   ·   {name}"), id.clone()],
                    super::Work::Analyst(Analyst::Revoke(id)),
                ));
            }
            _ => anyhow::bail!(usage),
        }
        Ok(())
    }
}
