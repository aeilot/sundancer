//! Decisions are made on the reviewer. The worker always reopens the exact
//! pending request and checks its own limits before issuing a grant.
mod ai;
mod automatic;

use crate::fleet::Fleet;
use anyhow::{Result, ensure};
use clap::{Args, Subcommand};
use serde_json::Value;
use sundancer_beacon::{Device, Dial};
use sundancer_runtime::approvals::{self, Action};

#[derive(Args, Clone)]
pub(crate) struct Target {
    /// Worker holding the pending request.
    #[arg(long, default_value = "@local")]
    pub worker: String,
    #[arg(long, value_name = "HOST:PORT")]
    via: Option<String>,
    #[arg(long)]
    no_mdns: bool,
}

impl Target {
    pub async fn request(&self, dev: &Device, action: Action) -> Result<Value> {
        let dial = Dial {
            via: self.via.clone(),
            no_mdns: self.no_mdns,
            ..Default::default()
        };
        approvals::remote(dev, &self.worker, dial, action).await
    }
}

#[derive(Args, Clone)]
pub(crate) struct Scope {
    /// The device submitting the original request.
    #[arg(long)]
    pub controller: String,
    /// Match exactly one mission.
    #[arg(long)]
    pub mission: String,
    /// Total execution budget across approved requests.
    #[arg(long,default_value_t=1,value_parser=clap::value_parser!(u32).range(1..=100_000))]
    pub max_runs: u32,
    /// Maximum seconds per execution.
    #[arg(long,default_value_t=600,value_parser=clap::value_parser!(u64).range(1..=86_400))]
    pub timeout: u64,
}

#[derive(Subcommand, Clone)]
pub(crate) enum Command {
    /// Let a reviewer read source and authorize native execution on this worker.
    /// Naming the controller as reviewer lets it approve its own requests.
    Allow {
        #[arg(long)]
        reviewer: String,
        #[command(flatten)]
        scope: Scope,
        /// Seconds during which the reviewer may issue grants.
        #[arg(long,default_value_t=3600,value_parser=clap::value_parser!(u64).range(1..=86_400))]
        ttl: u64,
    },
    /// Show local delegations, including spent or expired ones.
    List,
    /// Stop new decisions under a local delegation. Existing grants are separate.
    Revoke { id: String },
    /// Show the last 256 decisions made through this inbox on this worker.
    Audit,
    /// List the pending scripts and CI requests you can review.
    Pending(Target),
    /// Inspect a request, including its exact scope and confirmation token.
    Show {
        #[command(flatten)]
        target: Target,
        id: String,
        /// One reviewed CI text file, e.g. project/tests/check.sh.
        #[arg(long)]
        file: Option<String>,
    },
    /// Grant this exact request. Native programs have the worker account's permissions.
    Approve {
        #[command(flatten)]
        target: Target,
        id: String,
        #[arg(long, value_name = "SHA256")]
        confirm: String,
    },
    /// Reject the exact request shown to this reviewer.
    Decline {
        #[command(flatten)]
        target: Target,
        id: String,
        #[arg(long, value_name = "SHA256")]
        confirm: String,
    },
    /// Send scoped request source to a selected model and approve positive decisions.
    /// This may spend quota and authorize native execution. Uncertain cases stay pending.
    Auto {
        #[command(flatten)]
        target: Target,
        #[command(flatten)]
        scope: Scope,
        /// Local reviewer. No fallback or remote model delegation.
        #[arg(long,value_parser=["claude","codex"])]
        agent: String,
        /// Optional specific request, otherwise inspect the matching inbox.
        #[arg(long)]
        id: Option<String>,
        /// Review only this exact CI snapshot. Trust its non-executable .npy inputs by digest.
        #[arg(long)]
        snapshot: Option<String>,
        /// Maximum model requests for this invocation.
        #[arg(long,default_value_t=1,value_parser=clap::value_parser!(u32).range(1..=100))]
        calls: u32,
        /// Poll in the foreground for up to this many seconds. Default is one pass.
        #[arg(long,default_value_t=0,value_parser=clap::value_parser!(u64).range(0..=86_400))]
        watch: u64,
    },
}

impl Command {
    /// Resolve aliases once, including before an interactive preview.
    pub fn resolve(&mut self, dev: &Device) -> Result<()> {
        let fleet = Fleet::read(dev)?;
        let pin = |s: &mut String| -> Result<()> {
            *s = fleet.resolve(s)?;
            Ok(())
        };
        match self {
            Self::Allow {
                reviewer, scope, ..
            } => {
                pin(reviewer)?;
                pin(&mut scope.controller)?;
            }
            Self::Auto { target, scope, .. } => {
                pin(&mut target.worker)?;
                pin(&mut scope.controller)?;
            }
            Self::Pending(target)
            | Self::Show { target, .. }
            | Self::Approve { target, .. }
            | Self::Decline { target, .. } => pin(&mut target.worker)?,
            _ => {}
        }
        Ok(())
    }

    pub async fn execute(mut self, dev: &Device) -> Result<Value> {
        self.resolve(dev)?;
        self.run(dev).await
    }

    pub async fn run(self, dev: &Device) -> Result<Value> {
        match self {
            Self::Allow {
                reviewer,
                scope,
                ttl,
            } => approvals::allow(
                dev,
                &reviewer,
                &scope.controller,
                &scope.mission,
                scope.max_runs,
                scope.timeout,
                ttl,
            ),
            Self::Revoke { id } => approvals::revoke(dev, &id),
            Self::List => approvals::list(dev),
            Self::Audit => approvals::audit(dev),
            Self::Pending(target) => target.request(dev, Action::Pending).await,
            Self::Show { target, id, file } => target.request(dev, Action::Show { id, file }).await,
            Self::Approve {
                target,
                id,
                confirm,
            } => {
                target
                    .request(
                        dev,
                        Action::Approve {
                            id,
                            confirmation: confirm,
                        },
                    )
                    .await
            }
            Self::Decline {
                target,
                id,
                confirm,
            } => {
                target
                    .request(
                        dev,
                        Action::Decline {
                            id,
                            confirmation: confirm,
                        },
                    )
                    .await
            }
            Self::Auto {
                target,
                scope,
                agent,
                id,
                snapshot,
                calls,
                watch,
            } => {
                ensure!(
                    sundancer_runtime::valid_id(&scope.mission),
                    "invalid mission"
                );
                ensure!(
                    snapshot
                        .as_deref()
                        .is_none_or(sundancer_runtime::strata::valid_id),
                    "invalid snapshot"
                );
                let policy = automatic::Policy {
                    target,
                    scope,
                    agent,
                    id,
                    snapshot,
                };
                policy.review(dev, calls, watch).await
            }
        }
    }
}
