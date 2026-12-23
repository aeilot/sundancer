//! TUI entry for local and delegated reviews. Every permission change has
//! a separate review sheet. Pin aliases before rendering that sheet.
use super::{Answer, Live, Work, render::clean};
use crate::approvals::{Command, Scope};
use anyhow::{Context, Result, ensure};
use clap::Parser;
use serde_json::Value;
use sundancer_beacon::Device;
use sundancer_runtime::approvals::Action;

#[derive(Parser)]
#[command(name = "/approvals", disable_version_flag = true)]
struct Args {
    #[command(subcommand)]
    command: Command,
}

pub(super) struct Operation {
    command: Command,
    pub confirmed: bool,
    members: Vec<(String, u64)>,
    quick: Option<(String, Option<String>)>,
}

impl Live {
    pub(super) fn approvals(&mut self, args: &str) -> Result<()> {
        let mut words = shlex::split(args).context("/approvals")?;
        let mut quick = None;
        if words.first().is_some_and(|s| s == "auto")
            && words.get(1).is_some_and(|s| s.starts_with('@'))
        {
            let worker = words[1].clone();
            let selected = words
                .get(2)
                .filter(|s| matches!(s.as_str(), "@claude" | "@codex"));
            let index = 2 + usize::from(selected.is_some());
            ensure!(
                words.len() <= index + 1,
                "/approvals auto @worker [@claude|@codex] [ID]"
            );
            let agent = if let Some(name) = selected {
                name[1..].to_string()
            } else {
                let path = std::env::var_os("PATH").unwrap_or_default();
                let preferred = super::AGENTS[self.agent].to_ascii_lowercase();
                ["codex", "claude"]
                    .into_iter()
                    .filter(|name| self.agent == 0 || preferred == *name)
                    .find(|name| {
                        super::Adapter::named(name)
                            .is_ok_and(|a| crate::agents::find(&path, a.bin.as_os_str()).is_some())
                    })
                    .context("choose /approvals auto @worker @claude or @codex")?
                    .into()
            };
            quick = Some((agent, words.get(index).cloned()));
            words = vec![worker];
        }
        if words.is_empty() {
            words.push("pending".into());
        } else if words[0].starts_with('@') {
            let target = words.remove(0);
            ensure!(words.len() <= 1, "/approvals @worker [ID]");
            words.insert(
                0,
                if words.is_empty() {
                    "pending".into()
                } else {
                    "show".into()
                },
            );
            words.extend(["--worker".into(), target]);
        }
        if matches!(words[0].as_str(), "approve" | "decline") {
            // Always obtain a fresh token for the review sheet.
            words.extend(["--confirm".into(), "preview".into()]);
        }
        let mut request = Args::try_parse_from(
            std::iter::once("/approvals").chain(words.iter().map(String::as_str)),
        )?;
        request.command.resolve(&self.dev)?;
        let action = Operation {
            command: request.command,
            confirmed: false,
            members: vec![],
            quick,
        };
        self.dispatch(Work::Approvals(Box::new(action)))
    }
}

fn scope_lines(s: &Scope) -> Vec<String> {
    vec![
        format!("controller   {}", s.controller),
        format!("mission   {}", s.mission),
        format!("max_runs   {}   ·   timeout   {}s", s.max_runs, s.timeout),
        ui_text!("Native process with your file and network permissions. No OS sandbox.").into(),
    ]
}

fn rows(v: &Value) -> Vec<String> {
    let mut lines = vec![];
    let field = |key: &str| v[key].as_str().unwrap_or_default();
    for k in [
        "worker",
        "reviewer",
        "controller",
        "mission",
        "id",
        "state",
        "delegation",
        "interpreter",
        "agent",
    ] {
        if let Some(value) = v[k].as_str() {
            lines.push(format!("{k}   {}", clean(value)));
        }
    }
    if let Some(requests) = v["requests"].as_array() {
        for r in requests {
            lines.push(format!(
                "{}   ·   {}   ·   {}",
                r["kind"], r["mission"], r["id"]
            ));
            lines.push(format!(
                "/approvals auto @{} {}",
                field("worker"),
                r["id"].as_str().unwrap_or_default()
            ));
            lines.push(format!(
                "/approvals @{} {}",
                field("worker"),
                r["id"].as_str().unwrap_or_default()
            ));
        }
        if requests.is_empty() {
            lines.push(ui_text!("No pending approvals.").into());
        }
        lines.push("/approvals @worker [ID]   ·   /approvals list   ·   /approvals audit".into());
    } else if v["offer"].is_object() {
        lines.push(
            ui_text!("Native process with your file and network permissions. No OS sandbox.")
                .into(),
        );
        let mut offer = v["offer"].clone();
        if offer["recipe"].is_object() {
            offer["recipe"].as_object_mut().unwrap().remove("source");
        }
        lines.extend(
            serde_json::to_string_pretty(&offer)
                .unwrap_or_default()
                .lines()
                .map(clean),
        );
        if let Some(files) = v["manifest"]["entries"].as_array() {
            for f in files {
                lines.push(format!("{}   {} B   {}", f["path"], f["size"], f["digest"]));
            }
            lines.push(format!(
                "/approvals show {} --worker @{} --file project/PATH",
                field("id"),
                field("worker")
            ));
        }
        if let Some(source) = v["offer"]["recipe"]["source"]
            .as_str()
            .or_else(|| v["source"]["content"].as_str())
        {
            lines.push(ui_text!("Source preview").into());
            lines.extend(
                source
                    .lines()
                    .enumerate()
                    .map(|(i, l)| format!("{:4} │ {}", i + 1, clean(l))),
            );
        }
        lines.push(format!("SHA-256   {}", field("confirmation")));
        for action in ["approve", "decline"] {
            lines.push(format!(
                "/approvals {action} {} --worker @{}",
                field("id"),
                field("worker")
            ));
        }
    } else {
        lines = serde_json::to_string_pretty(v)
            .unwrap_or_default()
            .lines()
            .map(clean)
            .collect();
    }
    lines
}

impl Operation {
    pub(super) async fn run(mut self: Box<Self>, dev: &Device) -> Result<Answer> {
        if let Some((agent, id)) = self.quick.take() {
            let Command::Pending(target) = self.command else {
                anyhow::bail!("select a worker")
            };
            let inbox = target.request(dev, Action::Pending).await?;
            let mut eligible = inbox["requests"]
                .as_array()
                .context("invalid inbox")?
                .iter()
                .filter(|r| id.as_ref().is_none_or(|id| r["id"] == *id));
            let row = eligible.next().context(ui_text!("No pending approvals."))?;
            ensure!(
                eligible.next().is_none(),
                "multiple requests, select one with /approvals auto @worker @agent ID"
            );
            self.command = Command::Auto {
                target,
                agent,
                id: Some(serde_json::from_value(row["id"].clone())?),
                scope: Scope {
                    controller: serde_json::from_value(row["controller"].clone())?,
                    mission: serde_json::from_value(row["mission"].clone())?,
                    max_runs: serde_json::from_value(row["max_runs"].clone())?,
                    timeout: serde_json::from_value(row["timeout_secs"].clone())?,
                },
                snapshot: None,
                calls: 1,
                watch: 0,
            };
        }
        if self.confirmed {
            for (peer, rev) in &self.members {
                ensure!(
                    dev.member(peer)? == *rev,
                    "membership changed, review again"
                );
            }
        } else {
            let mut pin = |peer: &String| -> Result<()> {
                self.members.push((peer.clone(), dev.member(peer)?));
                Ok(())
            };
            let approve = matches!(self.command, Command::Approve { .. });
            let review = match &mut self.command {
                Command::Allow {
                    reviewer,
                    scope,
                    ttl,
                } => {
                    pin(reviewer)?;
                    pin(&scope.controller)?;
                    let mut lines = scope_lines(scope);
                    lines.push(format!("reviewer   {reviewer}   ·   ttl   {ttl}s"));
                    lines.push(ui_text!("The reviewer can read source and grant native execution. A controller can approve its own requests if selected.").into());
                    Some((ui_text!("Delegate approvals?"), lines))
                }
                Command::Auto {
                    target,
                    scope,
                    agent,
                    id,
                    snapshot,
                    calls,
                    watch,
                } => {
                    ensure!(
                        *watch == 0,
                        "Use sundancer approvals auto --watch SECONDS in a shell"
                    );
                    pin(&target.worker)?;
                    pin(&scope.controller)?;
                    let mut lines = scope_lines(scope);
                    lines.push(format!("worker   {}", target.worker));
                    lines.push(format!("{agent}   ·   calls   {calls}"));
                    if let Some(id) = id {
                        lines.push(format!("id   {id}"));
                    }
                    if let Some(key) = snapshot {
                        lines.push(format!("snapshot   {key}   ·   .npy (SHA-256)"));
                    }
                    lines.push(ui_text!("Send source to this model and automatically approve positive decisions. This can use paid quota.").into());
                    Some((ui_text!("Start automatic review?"), lines))
                }
                Command::Revoke { id } => {
                    Some((ui_text!("Revoke this delegation?"), vec![id.clone()]))
                }
                Command::Approve {
                    target,
                    id,
                    confirm,
                }
                | Command::Decline {
                    target,
                    id,
                    confirm,
                } => {
                    let review = target
                        .request(
                            dev,
                            Action::Show {
                                id: id.clone(),
                                file: None,
                            },
                        )
                        .await?;
                    *confirm = review["confirmation"]
                        .as_str()
                        .context("missing confirmation")?
                        .into();
                    let title = if approve {
                        ui_text!("Approve this request?")
                    } else {
                        ui_text!("Decline this request?")
                    };
                    Some((title, rows(&review)))
                }
                _ => None,
            };
            if let Some((title, details)) = review {
                self.confirmed = true;
                return Ok(Answer::Confirm(
                    title.into(),
                    details,
                    Work::Approvals(self),
                ));
            }
        }
        Ok(Answer::Page(
            ui_text!("Approvals").into(),
            rows(&self.command.run(dev).await?),
        ))
    }
}
