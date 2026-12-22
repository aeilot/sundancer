//! A single mission chat spans arbitrarily many pipeline runs. The
//! preview and approval are separate even when the same CLI made the plan.
use super::{Adapter, Answer, Compose, Fleet, Live, Quota, Sheet, Work, now_ms, pipelines};
use crate::{agents, chat};
use anyhow::{Context, Result, ensure};
use std::env;
use sundancer_beacon::Device;
use sundancer_runtime::{
    conversation::{self, Conversation, Mode, Options, Trust, Turn},
    pipeline,
};

#[derive(PartialEq)]
pub(super) struct Consent {
    mission: String,
    agent: String,
    model: Option<String>,
    workspace: Option<String>,
    mode: Mode,
    roster: Vec<(String, String)>,
}

pub(super) struct Ask {
    mission: String,
    agent: String,
    question: String,
    options: Options,
    roster: Vec<(String, String)>,
}

impl Ask {
    pub(super) fn consent(&self) -> Consent {
        Consent {
            mission: self.mission.clone(),
            agent: self.agent.clone(),
            model: self.options.model.clone(),
            workspace: self.options.workspace.as_ref().map(|w| w.mission()),
            mode: self.options.mode,
            roster: self.roster.clone(),
        }
    }
}

pub(super) enum Action {
    Ask(Box<Ask>),
    Review(String, String),
    Approve(String, String),
    Decline(String, String),
}

impl Action {
    pub(super) fn label(&self) -> &'static str {
        match self {
            Self::Ask(..) => ui_text!("Asking the master agent…"),
            Self::Review(..) => ui_text!("Checking grants and devices…"),
            Self::Approve(..) => ui_text!("Starting the reviewed plan…"),
            Self::Decline(..) => ui_text!("Closing the plan…"),
        }
    }
    pub(super) fn hint(&self) -> &'static str {
        match self {
            Self::Ask(..) => ui_text!("Y Send   A This session   Esc Back"),
            Self::Approve(..) => ui_text!("Y Start   Esc Keep for later"),
            Self::Decline(..) => ui_text!("Y Decline plan   Esc Back"),
            Self::Review(..) => ui_text!("Esc Back"),
        }
    }
    pub(super) async fn perform(
        self,
        dev: &Device,
        fleet: &Fleet,
        execution: Option<sundancer_runtime::execution::Target>,
    ) -> Result<Answer> {
        match self {
            Self::Ask(ask) => {
                let Ask {
                    mission,
                    agent,
                    question,
                    options,
                    roster,
                } = *ask;
                ensure!(
                    fleet.members.iter().eq(roster.iter().map(|(k, v)| (k, v))),
                    ui_text!("The device list changed. Review your message again.")
                );
                let turn =
                    conversation::submit(dev, &mission, &fleet.members, question, &agent, options)
                        .await?;
                if turn.plan.is_some() || turn.experiment.is_some() {
                    Ok(Answer::Message(
                        ui_text!("Draft ready   ·   Keep talking, /plan to review or /dismiss")
                            .into(),
                    ))
                } else if let Some(id) = &turn.request_device {
                    Ok(Answer::NeedAccess(mission, id.clone()))
                } else {
                    Ok(Answer::Message(ui_format!(
                        "Master answered   ·   {agent}   ·   no work started",
                        agent = agent,
                    )))
                }
            }
            Self::Review(mission, id) => {
                review(dev, fleet, chat::pending(dev, &mission, &id)?, execution).await
            }
            Self::Approve(mission, id) => {
                chat::approve(dev, &mission, &id, true).await?;
                Ok(Answer::Message(ui_format!(
                    "Plan accepted   ·   /pipeline {id}",
                    id = id,
                )))
            }
            Self::Decline(mission, id) => {
                Conversation::open(dev.home(), &mission)?.decide(&id, false, false)?;
                Ok(Answer::Message(
                    ui_text!("Plan declined. No work started.").into(),
                ))
            }
        }
    }
}

pub(super) async fn review(
    dev: &Device,
    fleet: &Fleet,
    turn: Turn,
    execution: Option<sundancer_runtime::execution::Target>,
) -> Result<Answer> {
    if let Some(draft) = &turn.experiment {
        let dispatch = draft.prepare_on(dev, &turn, execution)?;
        let notes = vec![ui_format!(
            "Drafted by {}   ·   {}",
            turn.agent,
            draft.summary
        )];
        return super::share::dispatch_page(fleet, dispatch, notes);
    }
    let plan = turn.plan.as_ref().context(ui_text!("no proposed plan"))?;
    if turn.state == "accepted"
        && let Some(p) = pipeline::Pipelines::open(dev.home())?.lookup(&plan.id)?
    {
        ensure!(
            &p.spec == plan,
            ui_text!("pipeline ID already belongs to a different plan")
        );
        return Ok(Answer::Pipeline(plan.id.clone()));
    }
    let preview = pipeline::preview(dev, plan).await?;
    if preview["budget"]["status"] == "insufficient" {
        return Ok(Answer::Page(
            ui_text!("Insufficient grant budget").into(),
            pipelines::review(plan, &preview, fleet),
        ));
    }
    let mut lines = vec![turn.question, turn.answer, String::new()];
    lines.extend(pipelines::review(plan, &preview, fleet));
    Ok(Answer::Confirm(
        ui_format!("Review master plan   /   {}", turn.mission),
        lines,
        Work::Chat(Action::Approve(turn.mission, turn.id)),
    ))
}

impl Live {
    pub(super) fn threads(&mut self) -> Result<()> {
        let threads = Conversation::list(self.dev.home())?;
        if threads.is_empty() {
            self.page(
                ui_text!("Mission chats"),
                vec![ui_text!("Start a conversation with /chat MISSION.").into()],
            );
            return Ok(());
        }
        let mut menu = super::picker::Picker::new(ui_text!("Mission chats   /   newest first"));
        for t in threads {
            let tag = if t.pending > 0 {
                ui_format!("{} to review", t.pending)
            } else if self.thread.as_ref() == Some(&t.mission) {
                ui_text!("current").into()
            } else {
                String::new()
            };
            let turns = if t.turns == 1 {
                ui_text!("1 turn").into()
            } else {
                ui_format!("{} turns", t.turns)
            };
            menu.add(
                &t.mission,
                turns,
                tag,
                super::picker::Action::Chat(t.mission.clone()),
            );
        }
        self.sheet = Some(Sheet::Picker(menu));
        Ok(())
    }

    pub(super) fn open_thread(&mut self, args: &str) -> Result<()> {
        ensure!(
            self.task.is_none(),
            ui_text!("finish the current request first")
        );
        let mission = if args.is_empty() {
            self.snapshot
                .spec
                .as_ref()
                .map_or("lab", |s| s.mission.as_str())
        } else {
            args
        };
        if mission == "off" {
            self.current = sundancer_runtime::matrix::Runs::open(self.dev.home())?
                .focus()?
                .0;
            Conversation::select(self.dev.home(), None)?;
            self.thread = None;
            self.note(ui_text!(
                "Mission chat closed. Use /chat MISSION to return."
            ));
        } else {
            let mission = mission.trim_start_matches("@mission-").to_owned();
            Conversation::open(self.dev.home(), &mission)?;
            Conversation::select(self.dev.home(), Some(&mission))?;
            self.current = None;
            self.thread = Some(mission);
            self.note(ui_text!(
                "Ask a question or describe work. You review each plan before it runs."
            ));
        }
        self.chat = None;
        self.compose = Compose::Chat;
        self.consent = None;
        self.expanded = false;
        Ok(())
    }

    pub(super) fn submit_chat(&mut self, input: String, mode: Mode) -> Result<()> {
        ensure!(
            self.task.is_none(),
            ui_text!("finish the current request first")
        );
        let mut missions = input
            .split_whitespace()
            .filter_map(|word| word.strip_prefix("@mission-"));
        let mission = missions
            .next()
            .map(str::to_owned)
            .or_else(|| self.thread.clone())
            .or_else(|| self.snapshot.spec.as_ref().map(|s| s.mission.clone()))
            .unwrap_or_else(|| self.workspace.mission());
        ensure!(
            missions.next().is_none() && sundancer_runtime::valid_id(&mission),
            ui_text!("select one valid mission")
        );
        let (names, _) = self.agents(&input)?;
        ensure!(
            !names.iter().any(|n| n.contains('@')),
            ui_text!("design uses local CLIs only")
        );
        ensure!(
            names.len() <= 1 || !input.split_whitespace().any(super::local_selector),
            ui_text!("Choose one master. Use /agents allow for parallel analysts.")
        );
        let selected = chat::selected(&self.fleet, &input)?;
        let agent = match names.as_slice() {
            [name] => name.clone(),
            _ => {
                let path = env::var_os("PATH").unwrap_or_default();
                let mut agents = vec![];
                for name in &names {
                    let a = Adapter::named(name)?;
                    if agents::find(&path, a.bin.as_os_str()).is_some() {
                        agents.push((a.name, a.pool));
                    }
                }
                Quota::open(self.dev.home())?
                    .rank(&agents, true, now_ms())?
                    .into_iter()
                    .next()
                    .context(ui_text!(
                        "no available local master, check /setup and /usage"
                    ))?
                    .0
            }
        };
        let adapter = Adapter::selected(self.dev.home(), &agent)?;
        let agent = adapter.name.clone();
        if self.thread.as_ref() != Some(&mission) {
            self.open_thread(&format!("@mission-{mission}"))?;
        }
        self.compose = if mode == Mode::Chat {
            Compose::Chat
        } else {
            Compose::Plan
        };
        let workspace =
            (self.workspace.trust() != Trust::Restricted).then(|| self.workspace.clone());
        let options = Options {
            mode,
            allow_agents: true,
            model: adapter.model,
            workspace,
            selected,
            request: None,
        };
        let ask = Box::new(Ask {
            mission: mission.clone(),
            agent: agent.clone(),
            question: input.clone(),
            options,
            roster: self.fleet.members.clone().into_iter().collect(),
        });
        if self.consent.as_ref() == Some(&ask.consent()) {
            return self.dispatch(Work::Chat(Action::Ask(ask)));
        }
        self.consent = None;
        let model = ask
            .options
            .model
            .as_deref()
            .unwrap_or(ui_text!("CLI default"));
        let mut lines=vec![
            input, String::new(),
            format!("{}   ·   {mission}   ·   {agent} / {model}",self.compose.label()),
            ui_text!("Send recent mission Q&A, device aliases, hardware, grant options and result summaries. May use paid quota.").into(),
        ];
        if !ask.options.selected.is_empty() {
            let list = ask
                .options
                .selected
                .iter()
                .map(|id| format!("@{}", self.fleet.label(id)))
                .collect::<Vec<_>>()
                .join("  ");
            lines.push(ui_format!("Selected   {list}", list = list,));
        }
        if let Some(w) = &ask.options.workspace {
            lines.push(ui_format!("Read only   ·   {}", w.path().display()));
            lines.push(ui_text!("Up to 3 calls per message. The model can request directory listings and file text. No writes or shell.").into());
        } else {
            lines.push(
                ui_text!(
                    "One call per message. Workspace files are private. Use /trust for read access."
                )
                .into(),
            );
        }
        lines.push(
            ui_text!("A remembers consent for this chat, mode and model. No work starts.").into(),
        );
        self.sheet = Some(Sheet::Confirm(
            ui_text!("Ask the master agent?").into(),
            lines,
            Work::Chat(Action::Ask(ask)),
        ));
        Ok(())
    }

    pub(super) fn plan_action(&mut self, cmd: &str, args: &str) -> Result<()> {
        let mission = self
            .thread
            .clone()
            .context(ui_text!("open /chat MISSION first"))?;
        if cmd == "/plan" {
            self.dispatch(Work::Chat(Action::Review(mission, args.into())))?;
        } else {
            let turn = chat::pending(&self.dev, &mission, args)?;
            ensure!(turn.state == "review", ui_text!("plan already accepted"));
            self.sheet = Some(Sheet::Confirm(
                ui_text!("Decline master plan?").into(),
                vec![turn.question, turn.id.clone()],
                Work::Chat(Action::Decline(mission, turn.id)),
            ));
        }
        Ok(())
    }
}
