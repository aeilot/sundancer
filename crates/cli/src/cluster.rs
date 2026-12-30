//! CLI and MCP share the node-owned queue. Reader permissions remain local CLI actions.
use anyhow::{Result, bail, ensure};
use clap::{Args, Subcommand};
use serde_json::{Value, json};
use std::path::PathBuf;
use sundancer_beacon::Device;
use sundancer_runtime::{
    cluster::{Spec, collect},
    control,
    harness::Connections,
};

#[derive(Args)]
pub struct Page {
    #[arg(long)]
    mission: String,
    /// Original submitting endpoint ID. Inspect defaults to this device.
    #[arg(long)]
    by: Option<String>,
    #[arg(long, default_value_t = 0)]
    offset: u32,
    #[arg(long, default_value_t = 50)]
    limit: usize,
}

#[derive(Args)]
pub struct Reader {
    /// Local worker grant issued to the job's owner.
    #[arg(long)]
    grant: String,
    /// Exact member ID. The job must also list this voter in readers.
    #[arg(long)]
    reader: String,
}

#[derive(Subcommand)]
pub enum Command {
    /// Persist a script job. Retry the same ID and spec after interrupted submission.
    Submit {
        #[arg(long)]
        id: String,
        /// JSON job specification or - for stdin.
        #[arg(long)]
        file: PathBuf,
    },
    /// List visible jobs in one mission.
    List(Page),
    /// Inspect a page of samples, attempts and verified output metadata.
    Inspect {
        id: String,
        #[command(flatten)]
        page: Page,
    },
    /// Stop scheduling and request cancellation of pending or running attempts.
    Cancel {
        id: String,
        #[arg(long)]
        mission: String,
    },
    /// Read one successful output. With --into, install in an existing directory.
    Fetch {
        id: String,
        #[arg(long)]
        mission: String,
        #[arg(long)]
        by: Option<String>,
        #[arg(long, default_value_t = 0)]
        sample: usize,
        #[arg(long)]
        name: String,
        #[arg(long)]
        into: Option<PathBuf>,
    },
    /// On a worker, allow one named voter to read the grant's shared cluster results.
    AllowRead(Reader),
    /// Remove this worker's permission for a cluster result reader.
    RevokeRead(Reader),
}

impl Command {
    pub async fn execute(self, dev: &Device) -> Result<Value> {
        match self {
            Self::Submit { id, file } => {
                let spec: Spec = crate::pipeline::read_json(&file, "cluster job")?;
                submit(dev, &id, spec).await
            }
            Self::List(page) => query(dev, None, page).await,
            Self::Inspect { id, page } => query(dev, Some(id), page).await,
            Self::Cancel { id, mission } => cancel(dev, &mission, &id).await,
            Self::Fetch {
                id,
                mission,
                by,
                sample,
                name,
                into,
            } => {
                let links = Connections::new(dev, 1);
                let result = collect(
                    &links,
                    &mission,
                    &id,
                    by.as_deref(),
                    sample,
                    &name,
                    into.as_deref(),
                )
                .await;
                links.close().await;
                result
            }
            Self::AllowRead(r) => reader(dev, r, "cluster.allow_read").await,
            Self::RevokeRead(r) => reader(dev, r, "cluster.revoke_read").await,
        }
    }
}

async fn reader(dev: &Device, r: Reader, method: &str) -> Result<Value> {
    control::local(
        dev.home(),
        method,
        json!({"grant":r.grant,"reader":r.reader}),
    )
    .await
}

async fn query(dev: &Device, id: Option<String>, p: Page) -> Result<Value> {
    let method = if id.is_some() {
        "cluster.inspect"
    } else {
        "cluster.list"
    };
    control::local(
        dev.home(),
        method,
        json!({"mission":p.mission,"id":id,"by":p.by,"limit":p.limit,"offset":p.offset}),
    )
    .await
}

async fn submit(dev: &Device, id: &str, spec: Spec) -> Result<Value> {
    ensure!(sundancer_runtime::valid_id(id), "invalid job ID");
    spec.validate()?;
    control::local(dev.home(), "cluster.submit", json!({"id":id,"spec":spec})).await
}

async fn cancel(dev: &Device, mission: &str, id: &str) -> Result<Value> {
    control::local(
        dev.home(),
        "cluster.cancel",
        json!({"mission":mission,"id":id,"by":dev.id().to_string()}),
    )
    .await
}

pub async fn mcp(dev: &Device, links: &Connections<'_>, name: &str, args: &Value) -> Result<Value> {
    let text = |key: &str| {
        args[key]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("missing {key}"))
    };
    match name {
        "submit_cluster_job" => {
            submit(
                dev,
                text("id")?,
                serde_json::from_value(args["spec"].clone())?,
            )
            .await
        }
        "list_cluster_jobs" => control::local(dev.home(), "cluster.list", args.clone()).await,
        "inspect_cluster_job" => control::local(dev.home(), "cluster.inspect", args.clone()).await,
        "cancel_cluster_job" => cancel(dev, text("mission")?, text("id")?).await,
        "read_cluster_result" => {
            collect(
                links,
                text("mission")?,
                text("id")?,
                args["by"].as_str(),
                args["sample"].as_u64().unwrap_or(0) as usize,
                text("name")?,
                None,
            )
            .await
        }
        _ => bail!("unsupported cluster command"),
    }
}
