//! The shell and MCP share one set of direct task operations. Only an
//! operator at the shell can choose a local directory for a download.
use crate::{fleet::Fleet, net::Route};
use anyhow::{Context, Result, ensure};
use clap::{Args, Subcommand};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::PathBuf;
use sundancer_beacon::{Device, Dial};
use sundancer_runtime::harness::Harness;

#[derive(Args)]
pub struct Command {
    /// Full device ID, local nickname (e.g. @arch), or @local.
    #[arg(long, default_value = "@local")]
    device: String,
    #[command(flatten)]
    route: Route,
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) enum Action {
    /// Show this worker's capabilities, grants, arguments and budgets.
    #[serde(rename = "list_programs")]
    Programs {
        /// Also list this controller's available analysis grants for a mission.
        #[arg(long)]
        mission: Option<String>,
    },
    /// Start a granted task. Reuse the same ID and arguments after a disconnect.
    #[serde(rename = "start_task")]
    Start {
        #[arg(long)]
        mission: String,
        #[arg(long)]
        grant: String,
        /// Stable task ID, scoped to this controller, worker and mission.
        #[arg(long = "id")]
        task: String,
        /// Positional arguments allowed by the worker's grant.
        #[arg(last = true)]
        #[serde(default)]
        args: Vec<String>,
    },
    /// List recent direct tasks still visible to this controller.
    #[serde(rename = "list_tasks")]
    List {
        #[arg(long)]
        mission: Option<String>,
        #[arg(long, default_value_t = 0)]
        #[serde(default)]
        offset: u32,
    },
    /// Read progress, exit status and available results.
    #[serde(rename = "task_status")]
    Status {
        #[arg(long)]
        mission: String,
        task: String,
    },
    /// Ask the worker to stop a queued or running task.
    #[serde(rename = "cancel_task")]
    Cancel {
        #[arg(long)]
        mission: String,
        task: String,
    },
    /// Read one small, verified output from a finished task.
    #[serde(rename = "read_result")]
    ReadResult {
        #[arg(long)]
        mission: String,
        task: String,
        name: String,
    },
    /// Download a task's outputs, including files too large for inline reads.
    #[serde(skip)]
    Fetch {
        #[arg(long)]
        mission: String,
        task: String,
        #[arg(long)]
        into: PathBuf,
    },
    /// List copied files in a snapshot shared with this controller.
    #[serde(rename = "list_files")]
    Files {
        share: String,
        #[arg(long, default_value_t = 0)]
        #[serde(default)]
        offset: u32,
    },
    /// Read one copied snapshot file using its logical path.
    #[serde(rename = "read_file")]
    ReadFile { share: String, path: String },
}

impl Command {
    pub async fn execute(self, dev: &Device) -> Result<Value> {
        let id = Fleet::read(dev)?.resolve(&self.device)?;
        self.action.execute(dev, &id, self.route.into()).await
    }
}

impl Action {
    pub(crate) async fn execute(self, dev: &Device, id: &str, dial: Dial) -> Result<Value> {
        let worker = Harness::connect(dev, id, dial).await?;
        let result = self.on(&worker).await;
        worker.close().await;
        result
    }

    async fn on(self, worker: &Harness<'_>) -> Result<Value> {
        match self {
            Self::Programs { mission } => {
                let mut data = worker.programs().await?;
                if let Some(mission) = mission {
                    data["analysis"] =
                        json!(sundancer_runtime::conversation::offers(worker, &mission).await?);
                }
                Ok(data)
            }
            Self::List { mission, offset } => worker.tasks(mission.as_deref(), offset).await,
            Self::Start {
                mission,
                grant,
                task,
                args,
            } => worker.start(&mission, &task, &grant, args).await,
            Self::Status { mission, task } => worker.status(&mission, &task).await,
            Self::Cancel { mission, task } => worker.cancel(&mission, &task).await,
            Self::ReadResult {
                mission,
                task,
                name,
            } => worker.read_result(&mission, &task, &name).await,
            Self::Fetch {
                mission,
                task,
                into,
            } => worker.fetch(&mission, &task, &into).await,
            Self::Files { share, offset } => worker.files(&share, offset).await,
            Self::ReadFile { share, path } => worker.read_file(&share, &path).await,
        }
    }
}

pub(crate) async fn call(
    dev: &Device,
    remote: &sundancer_runtime::harness::Connections<'_>,
    name: &str,
    args: &Value,
) -> Result<Value> {
    let mut fields = args
        .as_object()
        .context("expected an object for tool arguments")?
        .clone();
    let fleet = Fleet::read(dev)?;
    if name == "list_devices" {
        ensure!(fields.is_empty(), "list_devices does not take arguments");
        let devices: Vec<_> = fleet.members.iter().map(|(id, label)| {
            json!({"device":id, "alias":format!("@{label}"), "local":*id == fleet.local})
        }).collect();
        return Ok(json!({"controller":fleet.local,"devices":devices}));
    }
    let device = fields.remove("device").context("missing device")?;
    let id = fleet.resolve(device.as_str().context("expected a device name or ID")?)?;
    let via: Option<String> = fields
        .remove("via")
        .map(serde_json::from_value)
        .transpose()?;
    let action: Action = serde_json::from_value(json!({(name):fields}))?;
    let worker = remote.open(&id, via).await?;
    let result = action.on(&worker).await;
    if result.is_ok() {
        worker.release();
    }
    result
}
