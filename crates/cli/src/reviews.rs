//! Local review for a headless worker. This command has no network handler.
use anyhow::{Result, ensure};
use clap::{Args, Subcommand};
use serde_json::{Value, json};
use std::path::PathBuf;
use sundancer_beacon::{Device, EndpointId};
use sundancer_runtime::{matrix::Settings, review};

#[derive(Subcommand)]
pub enum Command {
    /// List pending requests from current fleet members.
    List,
    /// Inspect the entire source, requested limits and local interpreter.
    Show(Selection),
    /// Approve exactly the scope and runtime printed by "review show".
    Approve {
        #[command(flatten)]
        selection: Selection,
        /// The confirmation fingerprint, including caller and local choices.
        #[arg(long)]
        confirmation: String,
    },
    /// Deny a pending request. No grant is created.
    Decline { id: String },
}

#[derive(Args)]
pub struct Selection {
    id: String,
    #[arg(long)]
    interpreter: Option<PathBuf>,
    #[arg(long)]
    pool: Option<String>,
    #[command(flatten)]
    execution: crate::containers::RuntimeSelection,
}

impl Selection {
    fn load(self, dev: &Device) -> Result<review::Review> {
        review::review_in(
            dev,
            &self.id,
            self.interpreter,
            self.pool,
            self.execution.resolve(None)?,
        )
    }
}

impl Command {
    pub fn execute(self, dev: &Device) -> Result<Value> {
        Ok(match self {
            Self::List => json!(review::pending(dev)?),
            Self::Show(selection) => {
                let req = selection.load(dev)?;
                json!({
                    "warning":crate::containers::warning(req.grant.details().execution.as_ref()),
                    "recipient":dev.id().to_string(),
                    "grant":req.grant.details(),
                    "offer":req.offer,
                    "confirmation":req.confirmation(dev)?,
                })
            }
            Self::Approve {
                selection,
                confirmation,
            } => {
                let req = selection.load(dev)?;
                ensure!(
                    req.confirmation(dev)? == confirmation,
                    "the request or local choices differ from the confirmation. Review again"
                );
                json!(review::approve(dev, req)?)
            }
            Self::Decline { id } => {
                review::decline(dev, &id)?;
                json!({"id":id,"state":"declined"})
            }
        })
    }
}

pub async fn doctor(dev: &Device, device: Option<EndpointId>, no_mdns: bool) -> Result<Value> {
    let ids = if let Some(id) = device {
        dev.member(&id.to_string())?;
        vec![id.to_string()]
    } else {
        dev.roster()?.members.into_keys().collect()
    };
    let mut settings = Settings::for_run(dev, "check");
    settings.no_mdns = no_mdns;
    let mut devices = Vec::new();
    for id in ids {
        let row = match review::inspect(dev, &id, &settings).await {
            Ok(info) => json!({
                "endpoint":id, "available":true,
                "ready_for_review":info["script_review"] == true && info["offline_queue"] == true,
                "capabilities":info
            }),
            Err(e) => json!({"endpoint":id, "available":false, "ready_for_review":false,
                "error":format!("{e:#}"),
                "next": if id == dev.id().to_string() {"Start /node on this device"}
                    else {"Check the remote worker and its saved /route"}
            }),
        };
        devices.push(row);
    }
    Ok(json!({"devices":devices,"model_calls":0}))
}
