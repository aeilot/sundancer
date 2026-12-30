//! Owner controls are explicit local CLI actions. They are never registered
//! as model tools. Device names are resolved before talking to the worker.
mod flow;
mod planner;
mod routing;

use crate::{fleet::Fleet, net::Route, node};
use anyhow::{Context, Result, bail, ensure};
use clap::{Args, Subcommand};
use serde_json::{Value, json};
use std::{
    io::{self, Read, Write},
    time::Duration,
};
use sundancer_beacon::{Device, Dial, EndpointId};
use sundancer_runtime::{harness::Harness, personal};

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Planner {
    Codex,
    Claude,
}

impl Planner {
    fn name(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
        }
    }
}

#[derive(Args)]
pub struct Target {
    #[arg(long, default_value = "@local")]
    device: String,
    #[command(flatten)]
    route: Route,
}

#[derive(Subcommand)]
pub enum Command {
    /// Start the local worker if needed. Never replace a running worker.
    Ready,
    /// On the owner, open a five-minute nearby pairing window. Review one ID on stdin.
    Pair,
    /// Pair with this controller if necessary. --trust permits ongoing native
    /// execution as this worker's account, including access to files and network.
    Connect {
        controller: EndpointId,
        #[arg(long)]
        trust: bool,
        #[command(flatten)]
        route: Route,
    },
    /// List controllers allowed to run personal commands on this worker.
    List,
    /// Inspect the same local agent preferences and cached choices as the TUI.
    Preferences {
        #[arg(long, value_enum, default_value = "codex")]
        agent: Planner,
    },
    /// Give a paired device a local nickname, without changing its identity.
    Name { device: EndpointId, name: String },
    /// Withdraw this controller's personal access here. Running processes may continue.
    Revoke { controller: EndpointId },
    /// Execute a shell command from stdin as the worker account. No model call.
    Run {
        #[command(flatten)]
        target: Target,
        /// Stable ID for safe replay after a connection failure.
        #[arg(long)]
        id: String,
        /// Pin the trust relationship observed at review time.
        #[arg(long)]
        epoch: Option<String>,
        /// Absolute directory on the worker. Defaults to the task's output directory.
        #[arg(long)]
        directory: Option<String>,
        /// Additional file in SUNDANCER_OUTPUT_DIR. stdout.txt is always included.
        #[arg(long = "output")]
        outputs: Vec<String>,
        #[arg(long, default_value_t = 86400, value_parser = clap::value_parser!(u64).range(1..=86400))]
        timeout: u64,
    },
    /// Read the last 16 KiB of each stream of your direct task.
    Logs {
        #[command(flatten)]
        target: Target,
        #[arg(long, default_value = personal::MISSION)]
        mission: String,
        id: String,
    },
    /// Send a JSON prompt on stdin and the indicated worker's available choices
    /// to one local agent. Returns an inert proposal. May consume model quota.
    Plan {
        #[command(flatten)]
        target: Target,
        #[arg(long, value_enum, default_value = "codex")]
        agent: Planner,
    },
    /// Ask one local agent to choose from trusted devices. Never executes a step.
    Route {
        #[arg(long, value_enum, default_value = "codex")]
        agent: Planner,
    },
    /// Run a reviewed group of personal commands with one local supervisor.
    #[command(subcommand)]
    Flow(flow::Command),
}

async fn catalog(dev: &Device, device: &str) -> Result<Value> {
    let worker = Harness::connect(dev, device, Dial::default()).await?;
    let result = worker.programs().await;
    worker.close().await;
    result
}

fn trusted(catalog: &Value, device: &str, local: bool, epoch: &str) -> bool {
    catalog["device"] == device
        && catalog["capabilities"]["endpoint"] == device
        && if local {
            epoch == "local"
        } else {
            !epoch.is_empty() && epoch != "local" && catalog["capabilities"]["personal"] == epoch
        }
}

fn input(max: usize) -> Result<String> {
    let mut text = String::new();
    io::stdin().take(max as u64 + 1).read_to_string(&mut text)?;
    ensure!(text.len() <= max, "input too large");
    Ok(text)
}

impl Command {
    pub async fn execute(self, dev: &Device) -> Result<Value> {
        match self {
            Self::Ready => {
                node::ensure_running(dev).await?;
                Ok(json!(node::status(dev).await?))
            }
            Self::List => Ok(json!({"controllers":personal::controllers(dev)?})),
            Self::Preferences { agent } => {
                let home = dev.home();
                let name = agent.name();
                let model = crate::models::settings(home, Some(name), None)?;
                let effort = crate::models::effort_settings(home, Some(name), None)?;
                let choices: Vec<_> = crate::models::choices(home, name)?
                    .into_iter()
                    .map(|choice| choice.id)
                    .collect();
                Ok(json!({
                    "agent":name,
                    "model":model[0]["model"], "source":model[0]["source"], "models":choices,
                    "effort":effort[0]["effort"], "levels":effort[0]["levels"]
                }))
            }
            Self::Name { device, name } => {
                ensure!(device != dev.id(), "choose a paired device");
                let fleet = Fleet::read(dev)?;
                fleet.rename(dev, &format!("{device} {name}"))?;
                Ok(json!({"device":device,"name":name}))
            }
            Self::Revoke { controller } => personal::revoke(dev, &controller.to_string()),
            Self::Pair => pair(dev).await,
            Self::Connect {
                controller,
                trust,
                route,
            } => {
                let id = controller.to_string();
                ensure!(controller != dev.id(), "choose another controller");
                node::ensure_running(dev).await?;
                if trust {
                    let local = sundancer_runtime::control::local(
                        dev.home(),
                        "node.capabilities",
                        json!({}),
                    )
                    .await?;
                    ensure!(
                        local["personal"] == "local",
                        "Update this worker first. Use sundancer node restart for an idle managed worker."
                    );
                }
                if dev.member(&id).is_err() {
                    eprintln!("Confirm this worker on the controller: {}", dev.id());
                    let offer = Dial::from(route).request_nearby(dev, controller).await?;
                    offer.finish().await?;
                }
                if trust {
                    personal::trust(dev, &id)
                } else {
                    Ok(json!({"controller":id,"paired":true}))
                }
            }
            Self::Run {
                target,
                id,
                epoch,
                directory,
                outputs,
                timeout,
            } => {
                let script = input(32 * 1024)?;
                let device = Fleet::read(dev)?.resolve(&target.device)?;
                let local = device == dev.id().to_string();
                if local {
                    node::ensure_running(dev).await?;
                }
                let worker = Harness::connect(dev, &device, target.route.into()).await?;
                let epoch = match epoch {
                    Some(epoch) => epoch,
                    None if local => "local".to_owned(),
                    None => worker.programs().await?["capabilities"]["personal"]
                        .as_str()
                        .context("DENIED: this worker has not trusted this controller")?
                        .into(),
                };
                let result = worker
                    .run_personal(personal::Command {
                        task: id,
                        script,
                        directory,
                        outputs,
                        timeout_secs: timeout,
                        epoch,
                    })
                    .await;
                worker.close().await;
                result
            }
            Self::Logs {
                target,
                mission,
                id,
            } => {
                let device = Fleet::read(dev)?.resolve(&target.device)?;
                let worker = Harness::connect(dev, &device, target.route.into()).await?;
                let result = worker.logs(mission, id).await;
                worker.close().await;
                result
            }
            Self::Plan { target, agent } => {
                let fleet = Fleet::read(dev)?;
                let device = fleet.resolve(&target.device)?;
                let request = serde_json::from_str(&input(64 * 1024)?)?;
                let worker = Harness::connect(dev, &device, target.route.into()).await?;
                let catalog = worker.programs().await?;
                worker.close().await;
                planner::plan(dev, request, fleet.label(&device), catalog, agent).await
            }
            Self::Route { agent } => {
                let request = serde_json::from_str(&input(96 * 1024)?)?;
                routing::propose(dev, agent, request).await
            }
            Self::Flow(command) => command.execute(dev).await,
        }
    }
}

fn emit(message: Value) -> Result<()> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{message}")?;
    Ok(stdout.flush()?)
}

async fn pair(dev: &Device) -> Result<Value> {
    ensure!(
        node::ensure_running(dev).await?.nearby,
        "Update the local worker to pair nearby"
    );
    let window = dev.open_nearby(300)?;
    emit(
        json!({"state":"waiting","controller":dev.id().to_string(),"expires_ms":window.expires_ms}),
    )?;
    let request = loop {
        if let Some(request) = window.requests()?.into_iter().next() {
            break request;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    };
    emit(
        json!({"state":"request","device":request.endpoint,"reply":"type the full device ID to accept"}),
    )?;
    let (tx, mut input) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = tx.send(io::stdin().read_line(&mut line).map(|_| line));
    });
    let accept = loop {
        tokio::select! {
            answer = &mut input => break answer??.trim() == request.endpoint,
            _ = tokio::time::sleep(Duration::from_secs(1)) => {
                ensure!(window.requests()?.contains(&request), "pairing request closed");
            }
        }
    };
    window.decide(&request, accept)?;
    if !accept {
        return Ok(json!({"state":"declined"}));
    }
    for _ in 0..100 {
        if dev.member(&request.endpoint).is_ok() {
            return Ok(json!({"state":"paired","device":request.endpoint}));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    bail!("check the fleet on both machines before trying again")
}
