//! Operator actions on a private master conversation. No MCP client may
//! read the transcript, accept a master proposal or impersonate an operator.
use crate::{fleet::Fleet, pipeline};
use anyhow::{Context, Result, ensure};
use clap::Subcommand;
use serde_json::{Value, json};
use sundancer_beacon::Device;
use sundancer_runtime::{
    conversation::{self, Conversation, Turn},
    pilot::{Adapter, LOCAL_AGENTS},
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
        #[arg(long, value_parser=LOCAL_AGENTS)]
        agent: String,
        /// Override the saved local model for this question only.
        #[arg(long)]
        model: Option<String>,
        /// Chat is discussion only. Design proposes a new script for terminal review.
        #[arg(long, value_parser=["chat","plan","design"], default_value="plan")]
        mode: String,
        /// Permit read-only inspection of this directory for up to three model calls.
        #[arg(long)]
        workspace: Option<std::path::PathBuf>,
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

pub(crate) fn selected(fleet: &Fleet, question: &str) -> Result<Vec<String>> {
    let mut names = Vec::new();
    // Aliases contain only portable ID characters. Punctuation and Han
    // characters can touch a selector, while an email address is not one.
    let is_id = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    for (index, _) in question.match_indices('@') {
        if question[..index].ends_with(is_id) {
            continue;
        }
        let tail = &question[index + 1..];
        let len = tail.find(|c| !is_id(c)).unwrap_or(tail.len());
        if len == 0 {
            continue;
        }
        let name = &question[index..index + len + 1];
        if !name.starts_with("@mission-")
            && !LOCAL_AGENTS.contains(&&name[1..])
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    fleet.select(&names)
}

pub(crate) async fn approve(
    dev: &Device,
    mission: &str,
    id: &str,
    allow_agents: bool,
) -> Result<Value> {
    let turn = pending(dev, mission, id)?;
    let plan = turn
        .plan
        .context("review the full source with /plan in the terminal before sharing")?;
    ensure!(plan.id == id && plan.mission == mission, "wrong plan");
    let prepared = pipeline::prepare(dev, plan, allow_agents).await?;
    Conversation::open(dev.home(), mission)?.decide(id, true, allow_agents)?;
    prepared
        .launch(dev)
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
                model,
                mode,
                workspace,
                allow_agents,
                request,
            } => {
                let fleet = Fleet::read(dev)?;
                let selected = selected(&fleet, &question)?;
                let model = match model {
                    Some(id) if id == "default" => None,
                    Some(id) => {
                        sundancer_runtime::pilot::model::validate(&agent, &id)?;
                        Some(id)
                    }
                    None => Adapter::configured(dev.home(), &agent)?.model,
                };
                let mode = match mode.as_str() {
                    "chat" => conversation::Mode::Chat,
                    "design" => conversation::Mode::Design,
                    _ => conversation::Mode::Plan,
                };
                let workspace = workspace
                    .map(|path| -> Result<_> {
                        let mut w = conversation::Workspace::open(dev.home(), &path)?;
                        if w.trust() == conversation::Trust::Restricted {
                            w.set_trust(conversation::Trust::Session)?;
                        }
                        Ok(w)
                    })
                    .transpose()?;
                let options = conversation::Options {
                    mode,
                    allow_agents,
                    request,
                    model,
                    selected,
                    workspace,
                };
                json!(
                    conversation::submit(dev, &mission, &fleet.members, question, &agent, options)
                        .await?
                )
            }
            Self::History { mission, limit } => {
                Conversation::open(dev.home(), &mission)?.timeline(limit)?
            }
            Self::Review { mission, id } => {
                let turn = pending(dev, &mission, &id)?;
                if let Some(draft) = &turn.experiment {
                    let dispatch = draft.prepare(dev, &turn)?;
                    return Ok(
                        json!({"turn":turn,"delivery":dispatch.delivery,"next":"Review source with /plan in Sundancer"}),
                    );
                }
                let plan = turn.plan.as_ref().context("missing plan")?;
                let preview = runtime::preview(dev, plan).await?;
                json!({"turn":turn,"preview":preview})
            }
            Self::Approve {
                mission,
                id,
                allow_agents,
            } => approve(dev, &mission, &id, allow_agents).await?,
            Self::Decline { mission, id } => {
                json!(Conversation::open(dev.home(), &mission)?.decide(&id, false, false)?)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selectors_respect_word_boundaries_and_the_whole_roster() -> Result<()> {
        let f = Fleet {
            local: "self".into(),
            members: [
                ("self".into(), "local".into()),
                ("remote".into(), "arch".into()),
            ]
            .into(),
        };
        for question in [
            "请用@all分工",
            "Run on @all.",
            "@codex @local、@arch，继续",
            "(@local, @arch)",
        ] {
            assert_eq!(selected(&f, question)?, ["self", "remote"]);
        }
        assert!(selected(&f, "explain me@domain.com @gemini @mission-lab")?.is_empty());
        assert!(selected(&f, "@all @arch").is_err());
        assert!(selected(&f, "未知@missing").is_err());
        Ok(())
    }
}
