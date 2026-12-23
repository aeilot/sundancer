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
        /// Override the local master's effort for one question. Use default for the CLI setting.
        #[arg(long)]
        effort: Option<String>,
        /// Chat only discusses. Team requires --allow-agents and proposes parallel analysts.
        #[arg(long, value_parser=["chat","plan","design","team"], default_value="plan")]
        mode: String,
        /// Permit read-only inspection of this directory for up to three model calls.
        #[arg(long)]
        workspace: Option<std::path::PathBuf>,
        /// Include one verified output name from this run. Append :TASK to narrow it.
        #[arg(long, value_name = "RUN:NAME[:TASK]")]
        attach_run: Vec<String>,
        /// Include one copied text file from an explicit snapshot share.
        #[arg(long, value_name = "DEVICE:SHARE:PATH")]
        attach_share: Vec<String>,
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

pub(crate) fn separate_selectors(question: &str) -> String {
    let mut parsed = String::with_capacity(question.len());
    let mut end = 0;
    for (offset, word) in conversation::selectors(question) {
        parsed.push_str(&question[end..offset]);
        parsed.push(' ');
        parsed.push_str(word);
        parsed.push(' ');
        end = offset + word.len();
    }
    parsed.push_str(&question[end..]);
    parsed
}

pub(crate) fn selected(fleet: &Fleet, question: &str) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for (_, word) in conversation::selectors(question) {
        let name = word.split([':', '/']).next().unwrap_or(word);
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
                effort,
                mode,
                workspace,
                attach_run,
                attach_share,
                allow_agents,
                request,
            } => {
                let fleet = Fleet::read(dev)?;
                let selected = selected(&fleet, &question)?;
                let model = model.or_else(|| {
                    if mode != "team" {
                        return None;
                    }
                    conversation::selectors(&question).find_map(|(_, word)| {
                        let (name, id) = sundancer_runtime::pilot::model::split(&word[1..]);
                        id.filter(|_| name == agent).map(str::to_owned)
                    })
                });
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
                    "team" => conversation::Mode::Team,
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
                let mut files = conversation::Attachments::default();
                for entry in attach_run {
                    let parts: Vec<_> = entry.split(':').collect();
                    ensure!(
                        (2..=3).contains(&parts.len()),
                        "use --attach-run RUN:NAME[:TASK]"
                    );
                    files.run(dev, parts[0], parts[1], parts.get(2).copied())?;
                }
                for entry in attach_share {
                    let parts: Vec<_> = entry.splitn(3, ':').collect();
                    ensure!(parts.len() == 3, "use --attach-share DEVICE:SHARE:PATH");
                    files.share(dev, &fleet.resolve(parts[0])?, parts[1], parts[2])?;
                }
                let options = conversation::Options {
                    coding: None,
                    mode,
                    effort: crate::models::effort(dev.home(), &agent, effort.as_deref())?,
                    allow_agents,
                    request,
                    model,
                    selected,
                    workspace,
                };
                json!(
                    conversation::submit_attached(
                        dev,
                        &mission,
                        &fleet.members,
                        question,
                        &agent,
                        options,
                        &files
                    )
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
            "让@codex、@claude和@all一起评审，回信到lab@example.org",
            "用@opencode:vendor/model查看@local、@arch",
            "Run on @all.",
            "@codex @local、@arch，继续",
            "(@local, @arch)",
        ] {
            assert_eq!(selected(&f, question)?, ["self", "remote"]);
        }
        assert!(selected(&f, "explain me@domain.com @gemini @mission-lab")?.is_empty());
        let words = separate_selectors("让@codex、@claude和@all一起评审 foo@bar.com");
        let agents: Vec<_> = words
            .split_whitespace()
            .filter(|w| w.starts_with('@'))
            .collect();
        assert_eq!(agents, ["@codex", "@claude", "@all"]);
        assert!(selected(&f, "@all @arch").is_err());
        assert!(selected(&f, "未知@missing").is_err());
        Ok(())
    }
}
