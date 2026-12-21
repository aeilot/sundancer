//! Direct task controls. Resolve the device once and keep its full identity
//! through confirmation, even if a nickname changes in the meantime.
use super::{Answer, Fleet, Work};
use crate::tasks::Action;
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use sundancer_beacon::Device;
use sundancer_runtime::{harness, plan};

pub(super) struct Request {
    device: String,
    action: Action,
    review: bool,
}

impl Request {
    pub(super) fn parse(fleet: &Fleet, cmd: &str, args: &str) -> Result<Self> {
        let words = shlex::split(args).context("unclosed quote in task command")?;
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
            ("/task", _) => bail!("use /task @device MISSION GRANT ID [ARG ...]"),
            ("/cancel", _) => bail!("use /cancel @device MISSION ID"),
            _ => bail!("use /tasks [@device [MISSION [ID]]]"),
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
                            .await?;
                    let program = grants
                        .iter()
                        .find(|g| &g.mission == mission && &g.grant == grant)
                        .context("no matching grant for this controller, check /grants")?;
                    ensure!(
                        program.admits(args),
                        "arguments outside the grant, check /grants"
                    );
                    lines.push(format!(
                        "Mission {mission}   ·   grant {grant}   ·   task {task}"
                    ));
                    lines.push(format!("Arguments  {}", json!(args)));
                    lines.push(format!("SHA-256  {}", program.digest));
                    lines.push(format!(
                        "Pool {}   ·   timeout {}",
                        program.pool,
                        program
                            .timeout_secs
                            .map_or("none".into(), |n| format!("{n}s"))
                    ));
                    lines.push(format!(
                        "Outputs  {}",
                        if program.outputs.is_empty() {
                            "all portable output names".to_owned()
                        } else {
                            program.outputs.join(", ")
                        }
                    ));
                    if let Some(left) = program.remaining_runs {
                        lines.push(format!(
                            "{left} new attempts left. An identical replay is free."
                        ));
                    }
                    lines.push(
                        "Runs as the worker account without a sandbox. No model call.".into(),
                    );
                    "Start direct task?"
                }
                Action::Cancel { mission, task } => {
                    lines.push(format!("Mission {mission}   ·   task {task}"));
                    lines.push("Stop this direct task. Completed side effects remain.".into());
                    "Cancel direct task?"
                }
                _ => unreachable!(),
            };
            return Ok(Answer::Confirm(title.into(), lines, Work::Direct(self)));
        }
        let result = self
            .action
            .execute(dev, &self.device, Default::default())
            .await?;
        Ok(page(&label, &result))
    }
}

fn page(label: &str, result: &Value) -> Answer {
    let mut lines = Vec::new();
    if let Some(tasks) = result["tasks"].as_array() {
        for task in tasks {
            lines.push(format!(
                "{}   ·   {} / {}   ·   grant {}",
                field(task, "state"),
                field(task, "mission"),
                field(task, "task"),
                field(task, "grant")
            ));
        }
        if tasks.is_empty() {
            lines.push("No visible direct tasks. Use /grants to find an approved program.".into());
        }
        if let Some(offset) = result["next_offset"].as_u64() {
            lines.push(format!(
                "More tasks available with sundancer task --device @{label} list --offset {offset}"
            ));
        }
        lines.push(format!("Inspect with /tasks @{label} MISSION ID"));
    } else {
        let (mission, task) = (field(result, "mission"), field(result, "task"));
        lines.push(format!(
            "{}   ·   {mission} / {task}   ·   grant {}",
            field(result, "state"),
            field(result, "grant")
        ));
        if let Some(code) = result["exit_code"].as_i64() {
            lines.push(format!("Exit code  {code}"));
        }
        let progress = &result["metrics"]["progress"];
        if !progress.is_null() {
            lines.push(format!("Progress  {progress}"));
        }
        if let Some(items) = result["artifacts"].as_array().filter(|v| !v.is_empty()) {
            for item in items {
                lines.push(format!(
                    "{}   ·   {} bytes",
                    field(item, "name"),
                    item["size"]
                ));
            }
            lines.push(format!(
                "sundancer task --device @{label} fetch --mission {mission} {task} --into DIR"
            ));
        }
        if result["terminal"] == false {
            lines.push(format!("Refresh with /tasks @{label} {mission} {task}"));
            lines.push(format!("Stop with /cancel @{label} {mission} {task}"));
        }
    }
    Answer::Page(format!("Direct tasks   /   @{label}"), lines)
}

fn field<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("–")
}
