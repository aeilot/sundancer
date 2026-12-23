//! A single mission chat spans arbitrarily many pipeline runs. The
//! preview and approval are separate even when the same CLI made the plan.
use super::{Adapter, Answer, Compose, Fleet, Live, Quota, Sheet, Work, now_ms, pipelines};
use crate::{agents, chat};
use anyhow::{Context, Result, ensure};
use std::env;
use sundancer_beacon::Device;
use sundancer_runtime::{
    conversation::{self, Conversation, Mode, Options, Trust, Turn, Workspace},
    pipeline,
};

#[derive(PartialEq)]
pub(super) enum Consent {
    Master {
        mission: String,
        agent: String,
        model: Option<String>,
        effort: Option<sundancer_runtime::pilot::Effort>,
        workspace: Option<String>,
        team: bool,
        coding: bool,
        roster: Vec<(String, String)>,
    },
    Analysis {
        run: String,
        agents: Vec<String>,
        previous: bool,
        failure: Option<String>,
    },
}

pub(super) struct Ask {
    pub(super) mission: String,
    agent: String,
    question: String,
    options: Options,
    pub(super) files: conversation::Attachments,
    pub(super) suggestion: Option<conversation::Attachments>,
    roster: Vec<(String, String)>,
    /// The explicitly selected project and coding workspace.
    coding: Option<(Workspace, Option<String>)>,
}

impl Ask {
    fn consent(&self) -> Consent {
        Consent::Master {
            mission: self.mission.clone(),
            agent: self.agent.clone(),
            model: self.options.model.clone(),
            effort: self.options.effort,
            workspace: self.options.workspace.as_ref().map(|w| w.mission()),
            // Chat, Plan and Design send the same context to the same
            // master. Only a separate action can execute a proposal.
            team: self.options.mode == Mode::Team,
            coding: self.coding.is_some(),
            roster: self.roster.clone(),
        }
    }
}

impl Work {
    pub(super) fn send_key(&self, key: char) -> bool {
        match (self, key.to_ascii_lowercase()) {
            (Self::Chat(Action::Ask(ask)), 'r') => ask.suggestion.is_some(),
            (Self::Chat(Action::Ask(ask)), 'a') => ask.files.is_empty() && ask.suggestion.is_none(),
            (Self::Analyze(_, _, _, _, Some(_)), 'l') => true,
            (_, 'y' | 'o') => self.send_scope().is_some(),
            _ => false,
        }
    }

    // File and log contents are always single-use. Pin only the regular
    // message scope. A new failed attempt gets a fresh offer to share stderr.
    pub(super) fn send_scope(&self) -> Option<Consent> {
        match self {
            Self::Chat(Action::Ask(ask)) if ask.files.is_empty() => Some(ask.consent()),
            Self::Analyze(run, _, agents, prior, log)
                if agents.iter().all(|a| !a.contains('@')) =>
            {
                Some(Consent::Analysis {
                    run: run.clone(),
                    agents: agents.clone(),
                    previous: prior.is_some(),
                    failure: log.as_ref().map(|l| l.attempt().to_owned()),
                })
            }
            _ => None,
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
            Self::Ask(ask) if ask.suggestion.is_some() => {
                ui_text!("R Send + results   Y Text   Esc")
            }
            Self::Ask(ask) if !ask.files.is_empty() => ui_text!("Y Send with files once   Esc"),
            Self::Ask(..) => ui_text!("Y This chat   O Once   Esc Back"),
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
                    mut options,
                    files,
                    suggestion: _,
                    roster,
                    coding,
                } = *ask;
                ensure!(
                    fleet.members.iter().eq(roster.iter().map(|(k, v)| (k, v))),
                    ui_text!("The device list changed. Review your message again.")
                );
                if let Some((project, id)) = &coding {
                    options.coding = Some(
                        Box::pin(crate::project::cow::master::context(
                            dev,
                            project.path(),
                            id.as_deref(),
                        ))
                        .await?,
                    );
                }
                // Coding adds large device calls to this future. Keep each on
                // the heap, since this runs on a small background stack.
                let turn = Box::pin(conversation::submit_attached(
                    dev,
                    &mission,
                    &fleet.members,
                    question,
                    &agent,
                    options,
                    &files,
                ))
                .await?;
                if let Some((project, id)) = &coding
                    && let Some(answer) =
                        Box::pin(super::cow::act(dev, project, id.as_deref(), &turn)).await?
                {
                    return Ok(answer);
                }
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
    if let Some(title) = pipelines::blocked(&preview) {
        return Ok(Answer::Page(
            title.into(),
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

#[derive(clap::Args)]
pub struct Resume {
    /// Select an existing conversation on this controller by its exact name.
    #[arg(value_name = "NAME")]
    name: Option<String>,
    /// Resume the last conversation in this working directory.
    #[arg(long, conflicts_with = "name")]
    last: bool,
}

pub(super) fn fresh_mission() -> String {
    format!("chat-{}", uuid::Uuid::new_v4().simple())
}

impl Live {
    pub(super) fn resume_chat(&mut self, resume: Resume) -> Result<()> {
        let mission = if resume.last {
            self.workspace
                .last_chat()?
                .context("No conversation in this workspace. Use sundancer resume to choose one.")?
        } else if let Some(name) = resume.name {
            name
        } else {
            return self.threads();
        };
        ensure!(
            Conversation::open(self.dev.home(), &mission)?.has_turns()?,
            "No saved conversation by that name. Use sundancer resume to choose one."
        );
        self.open_thread(&format!("@mission-{mission}"))?;
        self.refresh()
    }

    // Leave the run and transcript views without changing any controller,
    // pending review, or workspace permission. Empty chats stay out of history.
    pub(super) fn new_chat(&mut self) -> Result<()> {
        ensure!(
            self.task.is_none(),
            ui_text!("finish the current request first")
        );
        self.fresh_mission = fresh_mission();
        self.current = None;
        self.thread = None;
        self.clear_chat_view();
        self.note(ui_text!("New conversation"));
        self.refresh()
    }

    fn clear_chat_view(&mut self) {
        self.chat = None;
        self.attachments = Default::default();
        self.suggested_run = None;
        self.compose = Compose::Chat;
        self.coding = None;
        self.consent = None;
        self.access_hint = None;
        self.editor.retry = None;
        self.expanded = false;
    }

    pub(super) fn threads(&mut self) -> Result<()> {
        let threads = Conversation::list(self.dev.home())?;
        if threads.is_empty() {
            self.page(
                &format!("Sundancer   ·   {}", ui_text!("Mission chats")),
                vec![ui_text!("Start a conversation with /chat MISSION.").into()],
            );
            return Ok(());
        }
        let last = self.workspace.last_chat()?;
        let title = ui_text!("Mission chats   /   newest first");
        let mut menu = super::picker::Picker::new(format!("Sundancer   ·   {title}"));
        let now = now_ms();
        for t in threads {
            let tag = if t.pending > 0 {
                ui_format!("{} to review", t.pending)
            } else if self.thread.as_ref() == Some(&t.mission) {
                ui_text!("current").into()
            } else if last.as_ref() == Some(&t.mission) {
                "--last".into()
            } else {
                String::new()
            };
            let turns = if t.turns == 1 {
                ui_text!("1 turn").into()
            } else {
                ui_format!("{} turns", t.turns)
            };
            let seconds = now.saturating_sub(t.last_ms).max(0) / 1000;
            let age = match seconds {
                0..60 => ui_format!("{seconds}s", seconds = seconds,),
                60..3600 => ui_format!("{}m", seconds / 60),
                3600..86400 => ui_format!("{}h {}m", seconds / 3600, (seconds % 3600) / 60),
                _ => ui_format!("{}d", seconds / 86400),
            };
            menu.add(
                &t.mission,
                format!("{turns}   ·   {}", ui_format!("{} ago", age)),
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
        if args.is_empty() {
            return self.threads();
        }
        if args == "off" {
            self.current = sundancer_runtime::matrix::Runs::open(self.dev.home())?
                .focus()?
                .0;
            self.thread = None;
            self.fresh_mission = fresh_mission();
            self.note(ui_text!(
                "Mission chat closed. Use /chat MISSION to return."
            ));
        } else {
            let mission = args.trim_start_matches("@mission-").to_owned();
            let db = Conversation::open(self.dev.home(), &mission)?;
            if db.has_turns()? {
                self.workspace.remember_chat(&mission)?;
            }
            self.current = None;
            self.thread = Some(mission.clone());
            self.clear_chat_view();
            self.note(ui_text!(
                "Ask a question or describe work. You review each plan before it runs."
            ));
            return self.restore_coding(&mission);
        }
        self.clear_chat_view();
        Ok(())
    }

    pub(super) fn submit_chat(&mut self, input: String, mode: Mode) -> Result<()> {
        ensure!(
            self.task.is_none(),
            ui_text!("finish the current request first")
        );
        // Add boundaries only to the parser's copy. The original prompt is
        // preserved in the conversation and sent to the selected planner.
        let parsed = chat::separate_selectors(&input);
        let mut missions = parsed
            .split_whitespace()
            .filter_map(|word| word.strip_prefix("@mission-"));
        let mission = missions
            .next()
            .map(str::to_owned)
            .or_else(|| self.thread.clone())
            .or_else(|| self.snapshot.spec.as_ref().map(|s| s.mission.clone()))
            .unwrap_or_else(|| self.fresh_mission.clone());
        ensure!(
            missions.next().is_none() && sundancer_runtime::valid_id(&mission),
            ui_text!("select one valid mission")
        );
        let (names, _) = self.agents(&parsed)?;
        ensure!(
            !names.iter().any(|n| n.contains('@')),
            ui_text!("design uses local CLIs only")
        );
        ensure!(
            mode == Mode::Team
                || names.len() <= 1
                || !parsed.split_whitespace().any(super::local_selector),
            ui_text!("Choose one master or use /team to assign parallel questions.")
        );
        let selected = chat::selected(&self.fleet, &input)?;
        let agent = match names.as_slice() {
            [first, ..]
                if mode == Mode::Team && parsed.split_whitespace().any(super::local_selector) =>
            {
                first.clone()
            }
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
        let effort = crate::models::effort(self.dev.home(), &agent, None)?;
        ensure!(
            mode != Mode::Team || self.attachments.is_empty(),
            "Team mode cannot send files. Use /attach clear first."
        );
        let files = std::mem::take(&mut self.attachments);
        if self.thread.as_ref() != Some(&mission) {
            self.open_thread(&format!("@mission-{mission}"))?;
        }
        self.compose = match mode {
            Mode::Chat | Mode::Team => Compose::Chat,
            Mode::Code => Compose::Code,
            _ => Compose::Plan,
        };
        let coding = if mode == Mode::Code {
            // Another mission named in the message has its own workspaces.
            let id = self
                .coding
                .clone()
                .context(ui_text!("Choose a coding workspace with /cow use first."))?;
            Some((self.workspace.clone(), id))
        } else {
            None
        };
        let workspace = (mode != Mode::Team && self.workspace.trust() != Trust::Restricted)
            .then(|| self.workspace.clone());
        let options = Options {
            mode,
            effort,
            allow_agents: true,
            model: adapter.model,
            workspace,
            selected,
            request: None,
            coding: None,
        };
        let mut suggestion = None;
        if mode != Mode::Team
            && files.is_empty()
            && let Some((run, candidate)) = conversation::Attachments::suggest(&self.dev, &mission)
            && self.suggested_run.as_ref() != Some(&run)
        {
            self.suggested_run = Some(run);
            suggestion = Some(candidate);
        }
        let ask = Box::new(Ask {
            files,
            suggestion,
            mission: mission.clone(),
            agent: agent.clone(),
            question: input.clone(),
            coding,
            options,
            roster: self.fleet.members.clone().into_iter().collect(),
        });
        if ask.files.is_empty()
            && ask.suggestion.is_none()
            && self.consent.as_ref() == Some(&ask.consent())
        {
            return self.dispatch(Work::Chat(Action::Ask(ask)));
        }
        let model = ask
            .options
            .model
            .as_deref()
            .unwrap_or(ui_text!("CLI default"));
        let mut lines=vec![
            format!("{}   ·   {mission}   ·   {agent} / {model}",if mode == Mode::Team {"/team"} else {self.compose.label()}),
            ui_text!("Send recent mission Q&A, device aliases, hardware, grant options and result summaries. May use paid quota.").into(),
        ];
        if !sundancer_runtime::pilot::Effort::levels(&agent).is_empty() {
            let level = effort.map_or(ui_text!("CLI default"), |e| e.as_str());
            lines.insert(
                1,
                format!(
                    "{}   ·   {level}   ·   /effort {agent}",
                    ui_text!("Reasoning effort")
                ),
            );
        }
        if mode == Mode::Code {
            lines.push(self.coding_label());
            lines.push(
                ui_text!("Also sends each coding agent's task, messages, status and last reply.")
                    .into(),
            );
            lines.push(ui_text!("Messages to agents you already approved are delivered at once. New work, tests and write-back open a review.").into());
        }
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
        if mode == Mode::Team {
            lines.push(ui_text!("One planning call. Review parallel questions and local synthesis with /plan. Workers use their configured models. No workspace reads.").into());
        } else if let Some(w) = &ask.options.workspace {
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
        if let Some(files) = &ask.suggestion {
            lines.push(ui_text!("R includes these verified files once. Y omits them.").into());
            lines.extend(self.file_labels(files));
        } else if !ask.files.is_empty() {
            lines.push(ui_text!("Send these files to the provider once").into());
            lines.extend(self.file_labels(&ask.files));
        }
        if mode == Mode::Code && ask.files.is_empty() {
            lines.push(
                ui_text!("Next messages in this scope send on Enter. O sends text once.").into(),
            );
        } else if ask.files.is_empty() {
            lines.push(
                ui_text!(
                    "Next messages in this scope send on Enter. O sends text once. No work starts."
                )
                .into(),
            );
        }
        lines.extend([String::new(), input]);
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
