//! Direct task controls. Resolve the device once and keep its full identity
//! through confirmation, even if a nickname changes in the meantime.
use super::{Answer, Fleet, Work, picker};
use crate::tasks::Action;
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{thread, time::Duration};
use sundancer_beacon::{Device, Dial};
use sundancer_runtime::{harness, plan};
use tokio::sync::mpsc;

pub(super) struct Request {
    device: String,
    action: Action,
    review: bool,
}

impl Request {
    pub(super) fn status(device: &str, mission: &str, task: &str) -> Self {
        Self {
            device: device.into(),
            action: Action::Status {
                mission: mission.into(),
                task: task.into(),
            },
            review: false,
        }
    }
    pub(super) fn list(device: String, mission: Option<String>) -> Self {
        Self {
            device,
            action: Action::List { mission, offset: 0 },
            review: false,
        }
    }

    pub(super) fn parse(fleet: &Fleet, cmd: &str, args: &str) -> Result<Self> {
        let words = shlex::split(args).context(ui_text!("unclosed quote in task command"))?;
        let (name, fields) = words
            .split_first()
            .map_or(("@local", &[][..]), |(n, rest)| (n.as_str(), rest));
        let action = match (cmd, fields) {
            ("/task", [mission, grant, task, args @ ..]) => {
                harness::validate_task(task)?;
                Action::Start {
                    mission: mission.clone(),
                    grant: grant.clone(),
                    task: task.clone(),
                    args: args.to_vec(),
                }
            }
            ("/tasks", [] | [_]) => Action::List {
                mission: fields.first().cloned(),
                offset: 0,
            },
            ("/tasks", [mission, task]) => Action::Status {
                mission: mission.clone(),
                task: task.clone(),
            },
            ("/cancel", [mission, task]) => Action::Cancel {
                mission: mission.clone(),
                task: task.clone(),
            },
            ("/task", _) => bail!(ui_text!("use /task @device MISSION GRANT ID [ARG ...]")),
            ("/cancel", _) => bail!(ui_text!("use /cancel @device MISSION ID")),
            _ => bail!(ui_text!("use /tasks [@device [MISSION [ID]]]")),
        };
        let review = matches!(action, Action::Start { .. } | Action::Cancel { .. });
        Ok(Self {
            device: fleet.resolve(name)?,
            action,
            review,
        })
    }

    pub(super) fn committing(&self) -> bool {
        !self.review && matches!(self.action, Action::Start { .. } | Action::Cancel { .. })
    }

    pub(super) fn hint(&self) -> &'static str {
        match self.action {
            Action::Start { .. } => ui_text!("Y Start task   Esc Cancel"),
            Action::Cancel { .. } => ui_text!("Y Stop task   Esc Back"),
            _ => ui_text!("Esc Back"),
        }
    }

    pub(super) async fn perform(mut self, dev: &Device, fleet: &Fleet) -> Result<Answer> {
        let label = fleet.label(&self.device);
        if self.review {
            self.review = false;
            let mut lines = vec![format!("@{label}   ·   {}", self.device)];
            let title = match &self.action {
                Action::Start {
                    mission,
                    grant,
                    task,
                    args,
                } => {
                    let grants =
                        plan::grants(dev, &self.device, &super::actions::settings(dev, "preview"))
                            .await
                            .with_context(|| {
                                ui_format!(
                                    "Check /device @{label} and /node on the worker.",
                                    label = label,
                                )
                            })?;
                    let program = grants
                        .iter()
                        .find(|g| &g.mission == mission && &g.grant == grant)
                        .context(ui_text!(
                            "no matching grant for this controller, check /grants or use /request"
                        ))?;
                    ensure!(
                        program.admits(args),
                        ui_text!("arguments outside the grant, check /grants")
                    );
                    lines.push(ui_format!(
                        "Mission {mission}   ·   grant {grant}   ·   task {task}",
                        mission = mission,
                        grant = grant,
                        task = task,
                    ));
                    lines.push(ui_format!("Arguments  {}", json!(args)));
                    lines.push(format!("SHA-256  {}", program.digest));
                    lines.push(ui_format!(
                        "Pool {}   ·   timeout {}",
                        program.pool,
                        program
                            .timeout_secs
                            .map_or(ui_text!("unlimited").into(), |n| ui_format!("{n}s", n = n,))
                    ));
                    lines.push(ui_format!(
                        "Outputs  {}",
                        if program.outputs.is_empty() {
                            ui_text!("all portable output names").to_owned()
                        } else {
                            program.outputs.join(", ")
                        }
                    ));
                    if let Some(left) = program.remaining_runs {
                        lines.push(ui_format!(
                            "{left} new attempts left. An identical replay is free.",
                            left = left,
                        ));
                    }
                    lines.push(
                        if program.backend.starts_with("docker-")
                            || program.backend.starts_with("boxlite/")
                        {
                            crate::containers::execution(&program.backend)
                        } else {
                            ui_text!("Runs as the worker account without a sandbox. No model call.")
                                .into()
                        },
                    );
                    ui_text!("Start direct task?")
                }
                Action::Cancel { mission, task } => {
                    lines.push(ui_format!(
                        "Mission {mission}   ·   task {task}",
                        mission = mission,
                        task = task,
                    ));
                    lines.push(
                        ui_text!("Stop this direct task. Completed side effects remain.").into(),
                    );
                    ui_text!("Cancel direct task?")
                }
                _ => unreachable!(),
            };
            return Ok(Answer::Confirm(title.into(), lines, Work::Direct(self)));
        }
        let list = match &self.action {
            Action::List { mission, .. } => Some(mission.clone()),
            _ => None,
        };
        let result = self
            .action
            .execute(dev, &self.device, Default::default())
            .await?;
        if let Some(mission) = list {
            let title = ui_format!("Direct tasks   /   @{label}", label = label,);
            let mut menu = picker::Picker::new(&title);
            let tasks = result["tasks"]
                .as_array()
                .context(ui_text!("missing task list"))?;
            if tasks.is_empty() {
                return Ok(Answer::Page(
                    title,
                    vec![
                        ui_text!(
                            "No visible direct tasks. Use /grants to find an approved program."
                        )
                        .into(),
                    ],
                ));
            }
            for row in tasks {
                let mission = field(row, "mission");
                let task = field(row, "task");
                menu.add(
                    format!("{mission} / {task}"),
                    ui_format!("grant {}", field(row, "grant")),
                    super::language::state(field(row, "state")),
                    picker::Action::Task(Self {
                        device: self.device.clone(),
                        action: Action::Status {
                            mission: mission.into(),
                            task: task.into(),
                        },
                        review: false,
                    }),
                );
            }
            if let Some(offset) = result["next_offset"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
            {
                menu.add(
                    ui_text!("More tasks"),
                    ui_text!("Open the next page"),
                    "→",
                    picker::Action::Task(Self {
                        device: self.device,
                        action: Action::List { mission, offset },
                        review: false,
                    }),
                );
            }
            return Ok(Answer::Picker(menu));
        }
        Ok(Answer::Task(result))
    }
}

/// Follow only the task the operator started or inspected. Replacing the
/// receiver discards stale replies, including those for an old device alias.
pub(super) struct Activity {
    pub(super) receipt: Value,
    updates: Option<mpsc::Receiver<Value>>,
}

impl Activity {
    pub(super) fn watch(dev: &Device, receipt: Value) -> Self {
        let mut activity = Self {
            receipt,
            updates: None,
        };
        if activity.receipt["terminal"] != false {
            return activity;
        }
        let dev = dev.clone();
        let device = activity.field("device").to_owned();
        let mission = activity.field("mission").to_owned();
        let task = activity.field("task").to_owned();
        let (tx, rx) = mpsc::channel(1);
        activity.updates = Some(rx);
        thread::spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            rt.block_on(async move {
                loop {
                    tokio::select! {
                        _ = tx.closed() => break,
                        _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                    }
                    let status = Action::Status {
                        mission: mission.clone(),
                        task: task.clone(),
                    };
                    let dial = Dial {
                        no_mdns: true,
                        ..Default::default()
                    };
                    let Ok(Ok(receipt)) = tokio::time::timeout(
                        Duration::from_secs(5),
                        status.execute(&dev, &device, dial),
                    )
                    .await
                    else {
                        break;
                    };
                    let done = receipt["terminal"] == true;
                    if tx.send(receipt).await.is_err() || done {
                        break;
                    }
                }
            });
        });
        activity
    }

    pub(super) fn refresh(&mut self) -> bool {
        let watching = self.active();
        if let Some(rx) = &mut self.updates {
            match rx.try_recv() {
                Ok(value) => self.receipt = value,
                Err(mpsc::error::TryRecvError::Disconnected) => self.updates = None,
                Err(mpsc::error::TryRecvError::Empty) => {}
            }
        }
        watching && self.receipt["terminal"] == true
    }

    pub(super) fn active(&self) -> bool {
        self.updates.is_some() && self.receipt["terminal"] == false
    }

    pub(super) fn stale(&self) -> bool {
        self.updates.is_none() && self.receipt["terminal"] == false
    }

    pub(super) fn field(&self, key: &str) -> &str {
        field(&self.receipt, key)
    }

    pub(super) fn state(&self) -> String {
        let state = super::language::state(self.field("state"));
        if self.stale() {
            ui_format!("{state}   ·   last known", state = state,)
        } else if let Some(code) = self.receipt["exit_code"].as_i64() {
            ui_format!("{state}   ·   exit {code}", state = state, code = code,)
        } else {
            state.into()
        }
    }

    pub(super) fn first_output(&self) -> Option<&str> {
        self.receipt["artifacts"].get(0)?.get("name")?.as_str()
    }

    pub(super) fn page(&self, fleet: &Fleet) -> (String, Vec<String>) {
        let label = fleet.label(self.field("device"));
        let result = &self.receipt;
        let mut lines = Vec::new();
        let (mission, task) = (field(result, "mission"), field(result, "task"));
        lines.push(ui_format!(
            "{}   ·   {mission} / {task}   ·   grant {}",
            super::language::state(field(result, "state")),
            field(result, "grant"),
            mission = mission,
            task = task,
        ));
        if let Some(code) = result["exit_code"].as_i64() {
            lines.push(ui_format!("Exit code  {code}", code = code,));
        }
        let progress = &result["metrics"]["progress"];
        if !progress.is_null() {
            lines.push(ui_format!("Progress  {progress}", progress = progress,));
        }
        if let Some(items) = result["artifacts"].as_array().filter(|v| !v.is_empty()) {
            lines.extend([String::new(), ui_text!("Results").into()]);
            for item in items {
                lines.push(ui_format!(
                    "{}   ·   {} bytes",
                    field(item, "name"),
                    item["size"]
                ));
            }
            lines.push(String::new());
            lines.push(format!(
                "sundancer task --device @{label} fetch --mission {mission} {task} --into DIR"
            ));
        }
        if result["terminal"] == false {
            lines.push(String::new());
            if self.stale() {
                lines.push(ui_text!("Last known state. Automatic refresh stopped.").into());
            } else {
                lines.push(ui_text!("Following this task in Mission Control.").into());
            }
            lines.push(ui_format!(
                "Refresh with /tasks @{label} {mission} {task}",
                label = label,
                mission = mission,
                task = task,
            ));
            lines.push(ui_format!(
                "Stop with /cancel @{label} {mission} {task}",
                label = label,
                mission = mission,
                task = task,
            ));
        }
        (
            ui_format!("Direct tasks   /   @{label}", label = label,),
            lines,
        )
    }
}

fn field<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("–")
}
