//! One project command over the normal snapshot, grant and pipeline APIs.
//! Only an explicit launch or resume may submit work.
mod config;
pub(crate) mod cow;
mod history;
pub(crate) mod interactive;
pub(crate) mod registry;
mod report;
mod run;
mod view;

use crate::{fleet::Fleet, net::Route, node, output, pipeline};
use anyhow::{Context, Result, bail, ensure};
use clap::{Args, Subcommand};
use config::Config;
pub use config::Init;
use history::{History, Record};
use serde_json::{Value, json};
use std::{
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use sundancer_beacon::{Device, Dial, now_ms, wire};
use sundancer_runtime::{
    pipeline::{Phase, Pipelines, Requirements, Spec, Stage, Target},
    project::{self as ci, Offer, Policy, State, Suite},
    strata::Snapshot,
};

#[derive(Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct Command {
    /// Locate sundancer.json and this worktree's private run history.
    #[arg(long, global = true, default_value = ".", value_name = "DIR")]
    project: PathBuf,
    /// Print machine-readable output even in a terminal.
    #[arg(long, global = true)]
    json: bool,
    /// Override project targets. Use @local,@arch or @all.
    #[arg(long, value_delimiter = ',', value_name = "DEVICES")]
    on: Vec<String>,
    /// Snapshot and show the exact review locally, without sending or running.
    #[arg(long,conflicts_with_all=["confirm","detach","wait"])]
    preview: bool,
    /// Approve this exact local review and request one idempotent run.
    #[arg(long, value_name = "SHA256")]
    confirm: Option<String>,
    /// Ask for fresh approvals, including when a grant expired or ran out.
    #[arg(long)]
    renew: bool,
    /// Wait for worker decisions, reconnecting until the request expires.
    #[arg(long, conflicts_with = "detach")]
    wait: bool,
    /// Return after launching the detached pipeline.
    #[arg(long)]
    detach: bool,
    #[command(subcommand)]
    action: Option<Action>,
}

#[derive(Subcommand)]
enum Action {
    /// Read the last request or verify the most recent run. Never launches work.
    Status,
    /// Continue an approved request or the original run using its saved IDs.
    Resume {
        #[arg(long, conflicts_with = "detach")]
        wait: bool,
        #[arg(long)]
        detach: bool,
    },
    /// Show incoming requests without downloading source.
    Pending,
    /// Pull and inspect an incoming snapshot. No tests or grants.
    Review {
        id: String,
        /// Show one UTF-8 file, for example project/tests/check.sh.
        #[arg(long)]
        file: Option<String>,
        #[command(flatten)]
        route: Route,
    },
    /// Verify and grant just the reviewed source, command and limits here.
    Approve {
        id: String,
        #[arg(long, value_name = "SHA256")]
        confirm: Option<String>,
        #[command(flatten)]
        route: Route,
    },
    /// Refuse a pending request without downloading any files.
    Decline { id: String },
}

fn interactive(machine: bool) -> bool {
    !machine
        && io::stdin().is_terminal()
        && io::stdout().is_terminal()
        && io::stderr().is_terminal()
}

fn confirm(machine: bool, supplied: Option<&str>, review: &Value, question: &str) -> Result<()> {
    if let Some(token) = supplied {
        ensure!(
            review["confirmation"] == token,
            "confirmation does not match this review, check the current files, devices and limits again"
        );
        return Ok(());
    }
    view::print(machine, review)?;
    ensure!(
        interactive(machine),
        "confirmation required, review the output and use --confirm SHA256"
    );
    let mut line = String::new();
    eprint!("{question} [y/N] ");
    io::stderr().flush()?;
    io::stdin().read_line(&mut line)?;
    ensure!(
        matches!(line.trim().to_lowercase().as_str(), "y" | "yes"),
        "cancelled"
    );
    Ok(())
}

async fn inspect(
    dev: &Device,
    id: &str,
    route: Dial,
    file: Option<String>,
) -> Result<(ci::Review, Value)> {
    let review = ci::review(dev, id, route).await?;
    let o = review.request();
    let mut body = view::scope(&o.policy, review.snapshot())?;
    body["state"] = json!("review");
    body["transfer"] = json!(review.transfer);
    body["id"] = json!(id);
    body["controller"] = json!(o.controller);
    body["worker"] = json!(o.worker);
    body["expires_ms"] = json!(o.expires_ms);
    body["confirmation"] = json!(o.confirmation()?);
    body["next"] = json!(format!("sundancer ci approve {id}"));
    if let Some(path) = file {
        let content = ci::read_file(dev, review.snapshot(), &path)?;
        body["source"] = json!({"path":path,"untrusted":true,"content":content});
    }
    Ok((review, body))
}

impl Command {
    pub async fn execute(mut self, dev: &Device) -> Result<()> {
        let machine = self.json || !io::stdout().is_terminal();
        let value = match self.action.take() {
            None => return self.run(dev, machine, false).await,
            Some(Action::Resume { wait, detach }) => {
                self.wait = wait;
                self.detach = detach;
                return self.run(dev, machine, true).await;
            }
            Some(Action::Status) => return run::status(dev, &self.project, machine).await,
            Some(Action::Pending) => json!({"state":"inbox","requests":ci::pending(dev)?}),
            Some(Action::Review { id, file, route }) => {
                inspect(dev, &id, route.into(), file).await?.1
            }
            Some(Action::Approve {
                id,
                confirm: token,
                route,
            }) => {
                let (review, body) = inspect(dev, &id, route.into(), None).await?;
                confirm(
                    machine,
                    token.as_deref(),
                    &body,
                    "Grant this exact configuration on this worker?",
                )?;
                json!(ci::approve(
                    dev,
                    review,
                    body["confirmation"]
                        .as_str()
                        .context("missing confirmation")?
                )?)
            }
            Some(Action::Decline { id }) => {
                ci::decline(dev, &id)?;
                json!({"state":"declined","id":id})
            }
        };
        view::print(machine, &value)
    }
}
