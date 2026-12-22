//! Operator actions on a private master conversation. No MCP client may
//! read the transcript, accept a master proposal or impersonate an operator.
use crate::{agents::Agent, fleet::Fleet, pipeline};
use anyhow::{Context, Result, ensure};
use clap::Subcommand;
use serde_json::{Value, json};
use sundancer_beacon::Device;
use sundancer_runtime::{
    conversation::{self, Conversation, Turn},
    pipeline as runtime,
};

#[derive(Subcommand)]
pub enum Command {
    /// List local mission conversations and pending plans without their text.
    List,
    /// Ask one local master. Sends recent mission context. May spend model quota.
    Ask {
        mission: String,
        question: String,
        #[arg(long, value_enum)]
        agent: Agent,
        /// Include granted analysts as proposal options. This never runs a plan.
        #[arg(long)]
        allow_agents: bool,
        /// Repeating this key recovers the stored turn without another inference.
        #[arg(long)]
        request: Option<String>,
    },
    /// Read this controller's private conversation and live branch progress.
    History {
        mission: String,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Check a saved proposal against live workers without executing it.
    Review { mission: String, id: String },
    /// Start the exact saved plan. Never accepts a replacement graph.
    Approve {
        mission: String,
        id: String,
        #[arg(long)]
        allow_agents: bool,
    },
    /// Close a proposal without starting work.
    Decline { mission: String, id: String },
}

pub(crate) async fn ask(
    dev: &Device,
    mission: &str,
    question: String,
    agent: &str,
    allow_agents: bool,
    request: Option<&str>,
) -> Result<Turn> {
    let fleet = Fleet::read(dev)?;
    conversation::ask(
        dev,
        mission,
        &fleet.members,
        question,
        agent,
        allow_agents,
        request,
    )
    .await
}

pub(crate) fn approve(dev: &Device, mission: &str, id: &str, allow_agents: bool) -> Result<Value> {
    let db = Conversation::open(dev.home(), mission)?;
    let turn = db.decide(id, true, allow_agents)?;
    pipeline::start(dev, turn.plan.context("missing plan")?, allow_agents)
        .with_context(|| format!("accepted, repeat approval of {id} to recover this exact launch"))
}

pub(crate) fn pending(dev: &Device, mission: &str, id: &str) -> Result<Turn> {
    let db = Conversation::open(dev.home(), mission)?;
    let turn = if id.is_empty() {
        db.pending()?
    } else {
        db.get(id)?
    };
    ensure!(
        matches!(turn.state.as_str(), "review" | "accepted"),
        "this turn has no active plan"
    );
    Ok(turn)
}

impl Command {
    pub async fn execute(self, dev: &Device) -> Result<Value> {
        Ok(match self {
            Self::List => json!(Conversation::list(dev.home())?),
            Self::Ask {
                mission,
                question,
                agent,
                allow_agents,
                request,
            } => json!(
                ask(
                    dev,
                    &mission,
                    question,
                    agent.bin(),
                    allow_agents,
                    request.as_deref()
                )
                .await?
            ),
            Self::History { mission, limit } => {
                Conversation::open(dev.home(), &mission)?.timeline(limit)?
            }
            Self::Review { mission, id } => {
                let turn = pending(dev, &mission, &id)?;
                let plan = turn.plan.as_ref().context("missing plan")?;
                let preview = runtime::preview(dev, plan).await?;
                json!({"turn":turn,"preview":preview})
            }
            Self::Approve {
                mission,
                id,
                allow_agents,
            } => approve(dev, &mission, &id, allow_agents)?,
            Self::Decline { mission, id } => {
                json!(Conversation::open(dev.home(), &mission)?.decide(&id, false, false)?)
            }
        })
    }
}
