//! Real terminal. Pilot calls require an explicit operator action.
mod actions;
mod alerts;
mod approvals;
mod availability;
mod clipboard;
mod containers;
mod conversation;
mod cow;
mod dashboard;
mod device;
mod diagnostics;
mod direct;
mod editor;
mod files;
mod grants;
mod language;
mod maintenance;
mod models;
mod nearby;
mod picker;
mod pipelines;
mod projects;
mod reader;
mod render;
mod request;
mod setup;
mod share;
mod stream;
mod theme;
mod tracking;
mod workspace;

pub use conversation::Resume;

use crate::{EXIT_WINDOW, MentionKind, controller, fleet::Fleet, jobs};
use anyhow::{Context, Result, bail, ensure};
use crossterm::{
    event::{self, Event, KeyCode::*, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
};
use editor::{Edit, Editor, OptionRow};
use serde_json::Value;
use std::{
    collections::VecDeque,
    io::{self, IsTerminal},
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};
use sundancer_beacon::{Device, EndpointId, Invitation};
use sundancer_ignition::Store;
use sundancer_runtime::{
    activity::follow::Bookmark,
    matrix::{self, Runs, Summary},
    pilot::{
        Adapter, now_ms,
        quota::{Availability, Quota},
    },
    plan::Plan,
    workflow,
};
use tokio::sync::Notify;

fn local_selector(token: &str) -> bool {
    token.strip_prefix('@').is_some_and(|s| {
        sundancer_runtime::pilot::LOCAL_AGENTS
            .contains(&sundancer_runtime::pilot::model::split(s).0)
    })
}

const AGENTS: [&str; 5] = ["Auto", "Codex", "Claude Code", "Gemini CLI", "OpenCode"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Compose {
    Chat,
    Plan,
    Code,
    Analyze,
    FollowUp,
}

impl Compose {
    fn label(self) -> &'static str {
        match self {
            Self::Chat => ui_text!("Chat"),
            Self::Plan => ui_text!("Plan"),
            Self::Code => ui_text!("Code"),
            Self::Analyze => ui_text!("Analyze results"),
            Self::FollowUp => ui_text!("Follow up"),
        }
    }
}

enum Work {
    Diagnostics,
    Storage(u32),
    Ci(Box<projects::Operation>),
    Cow(Box<cow::Operation>),
    Approvals(Box<approvals::Operation>),
    Maintenance(maintenance::Action),
    Docker(String),
    Microvm(String),
    File(files::Action),
    Device(String, String),
    Chat(conversation::Action),
    Pipeline(pipelines::Action),
    Direct(direct::Request),
    Share(share::Action),
    Run(String),
    Start(Box<Plan>),
    Goal(String, Vec<String>),
    Draft(String, String, Vec<String>),
    Drafts(String),
    Analyze(
        String,
        String,
        Vec<String>,
        Option<sundancer_runtime::history::Excerpt>,
        Option<sundancer_runtime::analysis::FailureLog>,
    ),
    Serve,
    Restart(Option<crate::node::Status>),
    Explore,
    CopyNew,
    JoinNearby(sundancer_beacon::Route, i64, Arc<Notify>),
    Invite(Option<EndpointId>),
    CopyInvitation(String),
    Join(Invitation, Option<String>, Arc<Notify>),
    Route(String, String),
    Grants,
    Analyst(models::Analyst),
    PreviewGrant(String),
    ApproveGrant(Box<sundancer_runtime::GrantPreview>),
    RevokeGrant(String),
    Refresh,
    Report(String),
}

enum Answer {
    Environment(Option<sundancer_runtime::execution::Target>),
    File(Box<files::View>),
    Device(Box<device::Profile>),
    Paired(String, String),
    NeedAccess(String, String),
    Pipeline(String),
    Confirm(String, Vec<String>, Work),
    Waiting(String, String),
    Message(String),
    /// A chat now coordinates this running workspace.
    Coding(String, String, Vec<String>),
    Started(String, String),
    Grant(Box<sundancer_runtime::GrantPreview>),
    Plan(Box<Plan>, Vec<String>),
    Page(String, Vec<String>),
    Analysis(Value),
    Task(Value),
    Picker(picker::Picker),
    Invitation(String),
    Nearby {
        manual_only: bool,
    },
    NewCopy(Pairing),
    InvitationCopied(bool),
}

enum CopyStatus {
    Ready,
    Copied,
    Unavailable,
}

struct Pairing {
    text: String,
    expires_ms: i64,
    copy: CopyStatus,
    revealed: bool,
}

struct JoinWait {
    expires_ms: i64,
    stop: Option<Arc<Notify>>,
}

impl Pairing {
    fn expired(&self) -> bool {
        self.expires_ms <= sundancer_beacon::now_ms()
    }
}

enum Sheet {
    File(Box<files::View>),
    Request(Box<request::Form>),
    Device(Box<device::Profile>),
    Dashboard,
    Appearance(theme::Appearance),
    Pipeline(String, Vec<String>),
    Fleet(Option<String>),
    PairRequest(String),
    Page(String, Vec<String>),
    Reader(reader::Reader, Option<picker::Picker>),
    Picker(picker::Picker),
    Details(picker::Picker),
    Task,
    Invitation(Pairing),
    Nearby(Box<nearby::Browser>),
    Agents,
    Setup,
    SetupReview(setup::Action),
    Confirm(String, Vec<String>, Work),
    Plan(Box<Plan>, Vec<String>),
}

impl Sheet {
    fn requires_full_review(&self) -> bool {
        if let Self::Confirm(_, _, Work::Chat(conversation::Action::Approve(..)) | Work::Cow(_)) =
            self
        {
            return false;
        }
        matches!(
            self,
            Self::Confirm(..) | Self::PairRequest(_) | Self::SetupReview(_)
        ) || matches!(self, Self::Nearby(browser) if browser.reviewing())
    }
}

#[derive(Default)]
struct Snapshot {
    spec: Option<matrix::Spec>,
    inbox: Vec<sundancer_runtime::review::Pending>,
    summary: Option<Summary>,
    recent: Vec<Value>,
    paused: bool,
    controller: Option<String>,
    resources: Vec<String>,
    tokens: u64,
    turns: u64,
    pending: Vec<String>,
    joining: Vec<String>,
}

struct Live {
    workspace: sundancer_runtime::conversation::Workspace,
    execution: Option<sundancer_runtime::execution::Target>,
    consent: Option<conversation::Consent>,
    attachments: sundancer_runtime::conversation::Attachments,
    suggested_run: Option<String>,
    dev: Device,
    fleet: Fleet,
    editor: Editor,
    compose: Compose,
    current: Option<String>,
    thread: Option<String>,
    /// The coding workspace the Master may address. None inside means a new one.
    coding: Option<Option<String>>,
    fresh_mission: String,
    chat: Option<reader::Chat>,
    direct: Option<direct::Activity>,
    availability: availability::Availability,
    alerts: alerts::Feed,
    setup: setup::Setup,
    snapshot: Snapshot,
    agent: usize,
    selected: usize,
    expanded: bool,
    wide: bool,
    sidebar: bool,
    theme: theme::Theme,
    language: language::Language,
    sheet: Option<Sheet>,
    deferred: VecDeque<Sheet>,
    scroll: usize,
    too_small: bool,
    review_ready: bool,
    note: String,
    approving: Option<String>,
    new_peer: Option<String>,
    access_hint: Option<(String, String)>,
    stream: Option<stream::Pending>,
    join_wait: Option<JoinWait>,
    error: bool,
    exit_at: Option<Instant>,
    task: Option<mpsc::Receiver<Result<Answer>>>,
    pending_input: Option<String>,
    starting: bool,
    waiting: tracking::Approvals,
    pulse: maintenance::Pulse,
    board: dashboard::Board,
}

fn agent_label(name: &str) -> String {
    if let Some((agent, peer)) = name.split_once('@')
        && peer.parse::<EndpointId>().is_ok()
    {
        return format!("{agent} @{}", &peer[..8]);
    }
    name.to_owned()
}

fn usage(dev: &Device, fleet: &Fleet) -> Result<(Vec<String>, u64, u64)> {
    let quota = Quota::open(dev.home())?;
    let mut lines = Vec::new();
    let now = now_ms();
    let mut pools = Vec::<(String, String)>::new();
    for agent in sundancer_runtime::pilot::LOCAL_AGENTS {
        let pool = Adapter::named(agent)?.pool;
        if let Some((label, _)) = pools.iter_mut().find(|(_, p)| p == &pool) {
            label.push_str(&format!(" / {agent}"));
        } else {
            pools.push((agent.to_owned(), pool));
        }
    }
    for pool in quota.pools()? {
        if !pools.iter().any(|(_, p)| p == &pool) {
            pools.push((reader::speaker(fleet, &pool), pool));
        }
    }
    for (agent, pool) in &pools {
        let state = match quota.availability(pool, now)? {
            Availability::Unknown => "unknown",
            Availability::Exhausted => "exhausted",
            Availability::Available => "available",
        };
        lines.push(format!("{agent}   ·   {}", language::state(state)));
        for w in quota.windows(pool)? {
            let stale = w.resets_ms.is_some_and(|t| t <= now);
            let left = match (w.used_pct, stale) {
                (Some(p), false) => ui_format!("{:.1}% left", 100. - p),
                _ => ui_text!("unknown").into(),
            };
            let reset = match w.resets_ms {
                Some(_) if stale => ui_text!("expired").into(),
                Some(t) => ui_format!("reset in {}m", (t - now + 59_999) / 60_000),
                None => ui_text!("reset unknown").into(),
            };
            lines.push(format!("  {}  {left}  {reset}", w.window));
        }
    }
    let requests = quota.requests(None)?;
    if requests.attempts > 0 {
        lines.push(ui_format!(
            "{} agent requests   ·   {} with usage   ·   {} without usage   ·   {} unresolved",
            requests.attempts,
            requests.reported,
            requests.unreported,
            requests.unresolved
        ));
        if requests.unreported + requests.unresolved > 0 {
            lines.push(ui_text!("Token totals exclude missing reports. Cost is unknown.").into());
        }
        for item in quota.unresolved()? {
            if let Some((_, peer)) = item.agent.split_once('@') {
                lines.push(ui_format!(
                    "Check   sundancer agent result --from {peer} --id {}",
                    item.id,
                    peer = peer,
                ));
            } else {
                lines.push(ui_format!("Unresolved   {}   {}", item.agent, item.id));
            }
        }
    }
    for (name, counts) in quota.by_agent()? {
        lines.push(ui_format!(
            "{}   ·   {} tokens",
            agent_label(&name),
            counts.total()
        ));
        lines.push(ui_format!(
            "  {} in   {} out   {} cached   {} cache writes",
            counts.input,
            counts.output,
            counts.cached_input,
            counts.cache_write
        ));
    }
    Ok((lines, quota.usage(None)?.total(), quota.turns(None)?))
}

impl Live {
    fn new(dev: Device) -> Result<Self> {
        let (_, preference) = Runs::for_display(dev.home())?.focus()?;
        let agent = models::preference(dev.home(), &preference);
        let workspace = sundancer_runtime::conversation::Workspace::open(
            dev.home(),
            &std::env::current_dir()?,
        )?;
        let mut app = Self {
            workspace,
            execution: None,
            consent: None,
            attachments: Default::default(),
            suggested_run: None,
            dev,
            fleet: Fleet::default(),
            editor: Editor::default(),
            compose: Compose::Chat,
            current: None,
            thread: None,
            coding: None,
            fresh_mission: conversation::fresh_mission(),
            alerts: alerts::Feed::default(),
            chat: None,
            direct: None,
            availability: availability::Availability::default(),
            setup: setup::Setup::detect(),
            snapshot: Snapshot::default(),
            agent,
            selected: 0,
            expanded: false,
            wide: false,
            sidebar: true,
            theme: theme::Theme::default(),
            language: language::Language::default(),
            sheet: None,
            deferred: VecDeque::new(),
            scroll: 0,
            too_small: false,
            review_ready: false,
            note: String::new(),
            approving: None,
            new_peer: None,
            access_hint: None,
            stream: None,
            join_wait: None,
            error: false,
            exit_at: None,
            task: None,
            pending_input: None,
            starting: false,
            waiting: tracking::Approvals::default(),
            pulse: maintenance::Pulse::default(),
            board: dashboard::Board::default(),
        };
        app.refresh()?;
        app.restore_tracking();
        Ok(app)
    }

    fn refresh(&mut self) -> Result<()> {
        let runs = Runs::for_display(self.dev.home())?;
        // Beacon consumes an invitation and adds the member in one commit.
        // Read requests first so a join between the two reads can only leave
        // an extra request, never a missing invitation and a stale roster.
        let requests = self.dev.invitation_requests()?;
        let fleet = Fleet::read(&self.dev)?;
        if self.fleet.members != fleet.members {
            self.chat = None;
        }
        self.fleet = fleet;
        self.new_peer = self
            .new_peer
            .take()
            .filter(|id| self.fleet.members.contains_key(id));
        self.access_hint = self.access_hint.take().filter(|(m, id)| {
            self.thread.as_ref() == Some(m) && self.fleet.members.contains_key(id)
        });
        if matches!(&self.sheet, Some(Sheet::Device(p)) if !self.fleet.members.contains_key(&p.peer))
        {
            self.sheet = None;
        }
        if let Some(Sheet::Pipeline(id, lines)) = &mut self.sheet {
            *lines = pipelines::details(&self.dev, &self.fleet, id)?;
        }
        if let Some(direct) = &self.direct
            && !direct.key.current(&self.dev)?
        {
            let _ = Bookmark::Task(direct.key.clone()).forget(&self.dev);
            self.direct = None;
            if matches!(self.sheet, Some(Sheet::Task)) {
                self.sheet = None;
            }
        }
        let missions = runs.missions()?;
        let (resources, tokens, turns) = usage(&self.dev, &self.fleet)?;
        let mut pending = Vec::new();
        let mut joining = Vec::new();
        for (request, approved) in requests {
            if !approved {
                pending.push(request.endpoint);
            } else if !self.fleet.members.contains_key(&request.endpoint) {
                joining.push(request.endpoint);
            }
        }
        // Selection follows the authenticated identity across refreshes.
        match &mut self.sheet {
            Some(Sheet::Fleet(selected))
                if !selected.as_ref().is_some_and(|id| pending.contains(id)) =>
            {
                *selected = pending.first().cloned();
            }
            Some(Sheet::PairRequest(id)) if !pending.contains(id) => {
                self.sheet = None;
                self.note(ui_text!(
                    "Request closed. Use /fleet to review the remaining requests."
                ));
            }
            _ => {}
        }
        if let Some(peer) = &self.approving {
            if self.fleet.members.contains_key(peer) {
                self.paired(peer.clone());
                self.note(ui_text!(
                    "Approved. Device paired. No execution rights granted."
                ));
            } else if !joining.contains(peer) {
                self.note(ui_text!("Invitation closed. Check membership in /fleet."));
            }
        }
        let mut s = Snapshot {
            inbox: sundancer_runtime::review::pending(&self.dev)?,
            resources,
            tokens,
            turns,
            pending,
            joining,
            ..Default::default()
        };
        if let Some(mission) = &self.thread {
            let db = sundancer_runtime::conversation::Conversation::open(self.dev.home(), mission)?;
            let timeline = db.timeline(20)?;
            reader::Chat::mission(&mut self.chat, mission, &timeline, &self.fleet);
            s.recent = sundancer_runtime::pipeline::Pipelines::open(self.dev.home())?
                .list(Some(mission), 5)?;
        } else if let Some(run) = &self.current {
            reader::Chat::refresh(&mut self.chat, &runs, run, &self.fleet)?;
            s.spec = Some(runs.spec(run)?);
            s.summary = Some(runs.summary(run)?);
            s.recent = runs.recent(run)?;
            s.paused = runs.paused(run)?;
            if let Some(id) = runs.supervisor(run)? {
                let store = Store::open(self.dev.home())?;
                s.controller = Some(
                    store
                        .inspect(&id)
                        .map(|j| j.state)
                        .unwrap_or_else(|_| "unknown".into()),
                );
            }
            if s.summary.as_ref().is_some_and(|r| r.pending > 0)
                && !matches!(s.controller.as_deref(), Some("running" | "starting"))
            {
                s.controller = Some(if matrix::controller_active(self.dev.home(), run)? {
                    "running".into()
                } else {
                    "stopped".into()
                });
            }
        }
        let mut refs = Vec::new();
        for (id, name) in &self.fleet.members {
            let role = if id == &self.dev.id().to_string() {
                ui_text!("Device · this machine")
            } else {
                ui_text!("Device · paired")
            };
            refs.push(OptionRow::reference(
                name,
                format!("{role} · {}", &id[..8]),
                MentionKind::Device,
            ));
        }
        refs.push(OptionRow::reference(
            "all",
            ui_text!("All paired devices and this machine"),
            MentionKind::Device,
        ));
        for name in sundancer_runtime::pilot::LOCAL_AGENTS {
            let current = crate::models::label(self.dev.home(), name);
            refs.push(OptionRow::reference(
                name,
                ui_format!("Agent · → Models · {current}", current = current,),
                MentionKind::Agent,
            ));
        }
        for (id, name) in &self.fleet.members {
            if id != &self.dev.id().to_string() {
                for agent in ["codex", "claude"] {
                    refs.push(OptionRow::reference(
                        format!("{name}/{agent}"),
                        ui_text!("Remote CLI · needs a grant for this decision"),
                        MentionKind::Agent,
                    ));
                }
            }
        }
        for (mission, id) in missions {
            refs.push(OptionRow::reference(
                format!("mission-{mission}"),
                ui_format!("Mission · {id}", id = id,),
                MentionKind::Mission,
            ));
        }
        self.editor.references = refs;
        self.alerts
            .tick(&self.dev, &s.inbox, self.direct.as_mut(), false)?;
        self.snapshot = s;
        self.update_arguments(true);
        Ok(())
    }

    fn note(&mut self, text: impl Into<String>) {
        self.approving = None;
        self.note = text.into();
        self.error = false;
    }

    fn failed(&mut self, e: anyhow::Error) {
        self.approving = None;
        self.note = diagnostics::error(&e);
        self.error = true;
    }

    fn run_id(&self, args: &str) -> Result<String> {
        if let Some(mission) = args.strip_prefix("@mission-") {
            let runs = Runs::open(self.dev.home())?;
            for (name, id) in runs.missions()? {
                if name == mission {
                    return Ok(id);
                }
            }
            bail!(ui_format!(
                "no run for mission {mission}",
                mission = mission,
            ));
        }
        if !args.is_empty() {
            Runs::open(self.dev.home())?.spec(args)?;
            return Ok(args.into());
        }
        self.current
            .clone()
            .context(ui_text!("no experiment yet, try /run"))
    }

    fn focus(&mut self, run: String) -> Result<()> {
        Runs::open(self.dev.home())?.select_run(&run)?;
        self.thread = None;
        self.consent = None;
        self.attachments = Default::default();
        self.current = Some(run);
        self.compose = Compose::Plan;
        Ok(())
    }

    fn history(&mut self, args: &str, from: Option<picker::Picker>) -> Result<()> {
        let run = self.run_id(args)?;
        let runs = Runs::open(self.dev.home())?;
        let mission = args.starts_with("@mission-");
        let items = runs.local_history(&run, mission, true)?;
        self.sheet = Some(Sheet::Reader(
            reader::Reader::history(if mission { args } else { &run }, items, &self.fleet),
            from,
        ));
        Ok(())
    }

    fn progress(&mut self, args: &str) -> Result<()> {
        let run = self.run_id(args)?;
        let runs = Runs::open(self.dev.home())?;
        let s = runs.summary(&run)?;
        let mut lines = vec![
            ui_format!(
                "{}   ·   {} / {} valid   ·   {} pending",
                s.mission,
                s.valid,
                s.tasks,
                s.pending
            ),
            ui_format!(
                "{} attempts   ·   {} retried   ·   {} failed   ·   {} blocked",
                s.attempts,
                s.retried,
                s.failed,
                s.blocked
            ),
        ];
        if let Some(q) = s.offline {
            lines.push(ui_format!(
                "{} / {} received by workers",
                q.received,
                s.tasks
            ));
        }
        for d in s.devices {
            lines.push(ui_format!(
                "@{}   {} valid   ·   {} active",
                self.fleet.label(&d.device),
                d.valid,
                d.active
            ));
        }
        for problem in s.problems.iter().take(10) {
            lines.push(format!("{}   {}", problem["task"], problem["reason"]));
        }
        if s.pending > 0 && !matrix::controller_active(self.dev.home(), &run)? {
            lines.push(ui_format!(
                "Controller stopped. Use /resume {run} to reconnect.",
                run = run,
            ));
        }
        lines.push(ui_text!("Last recorded progress   ·   0 model calls").into());
        self.page(&ui_format!("Progress   /   {run}", run = run,), lines);
        Ok(())
    }

    fn page(&mut self, title: &str, lines: Vec<String>) {
        self.sheet = Some(Sheet::Page(title.into(), lines));
        self.scroll = 0;
    }

    fn dispatch(&mut self, work: Work) -> Result<()> {
        ensure!(
            self.task.is_none(),
            ui_text!("finish the current request first")
        );
        if let Work::Share(share::Action::Check(id)) = &work {
            self.waiting.remove(id);
        }
        if let Work::Chat(conversation::Action::Ask(ask)) = &work {
            self.workspace.remember_chat(&ask.mission)?;
            self.access_hint = None;
        }
        let label = match &work {
            Work::File(files::Action::Open(_)) => ui_text!("Verifying file…"),
            Work::File(files::Action::Save(..)) => {
                ui_text!("Downloading and verifying…")
            }
            Work::Device(..) => ui_text!("Checking worker, programs and recent tasks…"),
            Work::Chat(action) => action.label(),
            Work::Pipeline(action) => action.label(),
            Work::Direct(_) => ui_text!("Contacting task worker…"),
            Work::Share(action) => action.label(),
            Work::Goal(..) => ui_text!("Planning with Pilot…"),
            Work::Drafts(_) => ui_text!("Opening local drafts…"),
            Work::Draft(..) => ui_text!("Drafting a local script for review…"),
            Work::Analyze(..) => ui_text!("Analysing verified results…"),
            Work::Restart(None) => {
                ui_text!("Checking the current worker…")
            }
            Work::Restart(Some(_)) => {
                ui_text!("Restarting the local worker…")
            }
            Work::Serve | Work::Explore | Work::Invite(_) => {
                ui_text!("Checking local node…")
            }
            Work::CopyNew => ui_text!("Copying invitation…"),
            Work::JoinNearby(_, expires_ms, stop) => {
                self.join_wait = Some(JoinWait {
                    expires_ms: *expires_ms,
                    stop: Some(stop.clone()),
                });
                ""
            }
            Work::CopyInvitation(_) => ui_text!("Copying invitation…"),
            Work::Route(..) => ui_text!("Checking the private address…"),
            Work::Join(invite, _, stop) => {
                self.join_wait = Some(JoinWait {
                    expires_ms: invite.expires_ms,
                    stop: Some(stop.clone()),
                });
                ""
            }
            Work::Grants | Work::Run(_) => {
                ui_text!("Checking devices and grants…")
            }
            Work::Maintenance(maintenance::Action::Update(true)) => {
                ui_text!("Checking GitHub releases…")
            }
            Work::Approvals(_) => ui_text!("Checking approvals…"),
            Work::Ci(_) => ui_text!("Reading the pinned CI request…"),
            Work::Cow(_) => ui_text!("Checking workspace changes…"),
            Work::Maintenance(_) => ui_text!("Reading settings…"),
            Work::Diagnostics | Work::Storage(_) => {
                ui_text!("Checking local storage and job records…")
            }
            Work::Microvm(_) => ui_text!("Checking BoxLite…"),
            Work::Docker(_) => ui_text!("Checking Docker…"),
            Work::PreviewGrant(_) => ui_text!("Checking the local script…"),
            Work::ApproveGrant(_) | Work::RevokeGrant(_) | Work::Analyst(_) => {
                ui_text!("Saving local permissions…")
            }
            Work::Refresh => ui_text!("Reading Codex limits…"),
            Work::Report(_) => ui_text!("Verifying result files…"),
            Work::Start(_) => ui_text!("Starting background controller…"),
        };
        self.note(label);
        self.starting = matches!(&work, Work::Direct(req) if req.committing())
            || matches!(&work, Work::Pipeline(action) if action.commits())
            || matches!(&work, Work::Ci(action) if action.commits())
            || matches!(&work, Work::Cow(action) if action.commits())
            || matches!(&work, Work::Approvals(action) if action.confirmed)
            || matches!(
                work,
                Work::Start(_)
                    | Work::File(files::Action::Save(..))
                    | Work::Restart(Some(_))
                    | Work::Chat(
                        conversation::Action::Approve(..) | conversation::Action::Decline(..)
                    )
                    | Work::ApproveGrant(_)
                    | Work::Analyst(_)
                    | Work::RevokeGrant(_)
                    | Work::Share(
                        share::Action::Approve(_)
                            | share::Action::Deliver(_)
                            | share::Action::RunLocal(_)
                            | share::Action::Decline(_)
                    )
            );
        let dev = self.dev.clone();
        let fleet = self.fleet.clone();
        let (tx, rx) = mpsc::channel();
        let (pending, output) = stream::Pending::new(&work);
        self.stream = pending;
        let root = self.workspace.path().to_owned();
        let execution = self.execution.clone();
        let locale = language::current();
        thread::spawn(move || {
            language::set(locale);
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(anyhow::Error::from)
                .and_then(|runtime| {
                    let run = actions::perform(&dev, &fleet, work, &root, execution);
                    match output {
                        Some(tx) => runtime.block_on(
                            sundancer_runtime::pilot::progress::observe_with_summaries(
                                tx.answer,
                                tx.reasoning,
                                run,
                            ),
                        ),
                        None => runtime.block_on(run),
                    }
                });
            let _ = tx.send(result);
        });
        self.task = Some(rx);
        Ok(())
    }

    fn idle(&self) -> bool {
        self.sheet.is_none() && self.editor.text.is_empty() && !self.editor.open()
    }

    // A background result must not turn a character in the next command
    // into a clipboard write or an approval, or replace another open panel.
    fn show_deferred(&mut self) -> bool {
        if self.idle()
            && let Some(sheet) = self.deferred.pop_front()
        {
            if let Sheet::Picker(menu) = &sheet {
                menu.acknowledge(&mut self.availability);
            }
            self.scroll = 0;
            self.review_ready = false;
            self.sheet = Some(sheet);
            self.tick_nearby();
            return true;
        }
        false
    }

    fn poll(&mut self) -> Result<bool> {
        self.waiting.poll(&self.dev, &self.fleet);
        let Some(rx) = &self.task else {
            if self.show_deferred() {
                return Ok(true);
            }
            if self.idle()
                && !self.too_small
                && let Some(answer) = self.waiting.ready(&self.dev)
            {
                self.note("");
                self.receive(answer, None)?;
                return Ok(true);
            }
            return Ok(false);
        };
        let result = match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return Ok(false),
            Err(mpsc::TryRecvError::Disconnected) => {
                Err(anyhow::anyhow!(ui_text!("background request stopped")))
            }
            Ok(result) => result,
        };
        self.task = None;
        self.stream = None;
        self.join_wait = None;
        let pending_input = self.pending_input.take();
        self.starting = false;
        self.note("");
        self.receive(result, pending_input)?;
        Ok(true)
    }

    fn receive(&mut self, result: Result<Answer>, pending_input: Option<String>) -> Result<()> {
        match result {
            Ok(Answer::File(view)) => self.deferred.push_back(Sheet::File(view)),
            Ok(Answer::Device(profile)) => {
                if self.dev.member(&profile.peer).is_ok() {
                    self.deferred.push_back(Sheet::Device(profile));
                }
            }
            Ok(Answer::NeedAccess(mission, peer)) => {
                if self.thread.as_ref() == Some(&mission) && self.dev.member(&peer).is_ok() {
                    self.access_hint = Some((mission, peer));
                }
            }
            Ok(Answer::Paired(peer, message)) => {
                self.paired(peer);
                self.note(message);
            }
            Ok(Answer::Pipeline(id)) => {
                let lines = pipelines::details(&self.dev, &self.fleet, &id)?;
                self.deferred.push_back(Sheet::Pipeline(id, lines))
            }
            Ok(Answer::Confirm(title, lines, work)) => {
                if let Work::Chat(conversation::Action::Approve(mission, id)) = &work
                    && id.starts_with("p-")
                    && self.thread.as_ref() != Some(mission)
                    && self.idle()
                {
                    self.open_thread(&format!("@mission-{mission}"))?;
                }
                self.deferred.push_back(Sheet::Confirm(title, lines, work))
            }
            Ok(Answer::Waiting(id, names)) => {
                self.note(ui_format!("Waiting for {names}   ·   use /review there. Esc to stop checking. Resume with /launch {id}",names=names,id=id,));
                if Bookmark::Approval(id.clone()).remember(&self.dev).is_err() {
                    self.note(ui_text!("Tracking is only available in this session."));
                }
                self.waiting.add(id, false);
            }
            Ok(Answer::Started(run, job)) => {
                self.focus(run)?;
                self.note(ui_format!("Controller   {job}   ·   /jobs", job = job,));
            }
            Ok(Answer::Grant(preview)) => self
                .deferred
                .push_back(grants::review(&self.fleet, preview)),
            Ok(Answer::Environment(target)) => {
                let name = target
                    .as_ref()
                    .map(|t| format!("{}   {}", t.name(), t.label()))
                    .unwrap_or_else(|| ui_text!("Native").into());
                let warning = crate::containers::warning(target.as_ref());
                self.execution = target;
                self.note(ui_format!(
                    "New local grants   ·   {name}   ·   {warning}",
                    name = name,
                    warning = warning,
                ));
            }
            Ok(Answer::Message(text)) => self.note(text),
            Ok(Answer::Coding(mission, id, lines)) => {
                if self.thread.as_ref() == Some(&mission) {
                    self.coding = Some(Some(id));
                    self.note(self.coding_label());
                }
                self.deferred.push_back(Sheet::Page(
                    ui_text!("Edit private copies and review changes").into(),
                    lines,
                ));
            }
            Ok(Answer::Page(title, lines)) => self.deferred.push_back(Sheet::Page(title, lines)),
            Ok(Answer::Task(receipt)) => {
                let activity = direct::Activity::watch(&self.dev, receipt)?;
                self.alerts.unwatch(&activity.key);
                if self.idle() {
                    self.scroll = 0;
                    self.sheet = Some(Sheet::Task);
                } else {
                    self.note(ui_format!(
                        "Task {}   ·   Tab for status",
                        activity.field("task")
                    ));
                }
                if let Some(previous) = self.direct.replace(activity)
                    && self
                        .direct
                        .as_ref()
                        .is_none_or(|current| current.key != previous.key)
                {
                    self.alerts.watch(previous);
                }
            }
            Ok(Answer::Picker(picker)) => self.deferred.push_back(Sheet::Picker(picker)),
            Ok(Answer::Analysis(decision)) => {
                let id = decision["run"].as_str().unwrap_or_default();
                if self.current.as_deref() == Some(id) {
                    if self.idle() {
                        self.compose = Compose::Analyze;
                        self.expanded = false;
                    }
                    if let Some(chat) = &mut self.chat {
                        chat.latest();
                    }
                    self.note(reader::receipt(&decision, &self.fleet));
                } else {
                    self.note(ui_format!("Analysis ready   ·   /history {id}", id = id,));
                }
            }
            Ok(Answer::Plan(plan, warnings)) => {
                self.deferred.push_back(Sheet::Plan(plan, warnings))
            }
            Ok(Answer::Nearby { manual_only }) => self
                .deferred
                .push_back(Sheet::Nearby(Box::new(nearby::Browser::new(manual_only)))),
            Ok(Answer::NewCopy(pair)) => self.deferred.push_back(Sheet::Invitation(pair)),
            Ok(Answer::Invitation(text)) => {
                let pair = Pairing {
                    expires_ms: Invitation::decode(&text)?.expires_ms,
                    text,
                    copy: CopyStatus::Ready,
                    revealed: false,
                };
                self.deferred.push_back(Sheet::Invitation(pair));
            }
            Ok(Answer::InvitationCopied(ok)) => {
                // Closing the sheet while the helper runs must not reopen it.
                if let Some(Sheet::Invitation(pair)) = &mut self.sheet {
                    self.scroll = 0;
                    if ok {
                        pair.revealed = false;
                    }
                    pair.copy = if ok {
                        CopyStatus::Copied
                    } else {
                        CopyStatus::Unavailable
                    };
                }
            }
            Err(e) => {
                self.editor.retry = pending_input;
                self.failed(e);
            }
        }
        self.show_deferred();
        self.refresh()
    }

    fn agent_labels(&self, agents: &[String]) -> String {
        agents
            .iter()
            .map(|n| {
                if let Some((agent, id)) = n.split_once('@') {
                    format!("@{}/{} ({})", self.fleet.label(id), agent, &id[..8])
                } else {
                    format!(
                        "{} ({})",
                        sundancer_runtime::pilot::model::split(n).0,
                        crate::models::label(self.dev.home(), n)
                    )
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn agents(&self, goal: &str) -> Result<(Vec<String>, String)> {
        let mut names = Vec::new();
        let mut question = Vec::new();
        for word in goal.split_whitespace() {
            let selected = match word {
                token if local_selector(token) => {
                    let selector = &token[1..];
                    let (name, model) = sundancer_runtime::pilot::model::split(selector);
                    if let Some(id) = model
                        && id != "default"
                    {
                        sundancer_runtime::pilot::model::validate(name, id)?;
                    }
                    ensure!(
                        !names.iter().any(|prior: &String| prior != selector
                            && sundancer_runtime::pilot::model::split(prior).0 == name),
                        ui_text!("Choose one model per agent")
                    );
                    selector.to_owned()
                }
                token if token.starts_with('@') && token.contains('/') => {
                    let (alias, agent) = token.split_once('/').expect("agent selector");
                    ensure!(
                        matches!(agent, "claude" | "codex"),
                        ui_text!("use @device/claude or @device/codex")
                    );
                    let peer = self.fleet.resolve(alias)?;
                    if peer == self.dev.id().to_string() {
                        agent.to_owned()
                    } else {
                        format!("{agent}@{peer}")
                    }
                }
                _ => {
                    question.push(word);
                    continue;
                }
            };
            if !names.contains(&selected) {
                names.push(selected);
            }
        }
        if names.is_empty() {
            names = match self.agent {
                1..=4 => vec![sundancer_runtime::pilot::LOCAL_AGENTS[self.agent - 1].into()],
                _ => vec!["claude".into(), "codex".into()],
            };
        }
        ensure!(
            question
                .iter()
                .any(|s| !s.starts_with('@')
                    || s.chars().any(|c| !c.is_ascii() && c.is_alphanumeric())),
            ui_text!("enter a question or experiment goal")
        );
        ensure!(names.len() <= 8, ui_text!("choose up to 8 agents"));
        Ok((names, question.join(" ")))
    }

    fn submit(&mut self, input: String) -> Result<bool> {
        let retry = editor::retryable(&input);
        let busy = self.task.is_some();
        self.editor.retry = None;
        let result = self.submit_command(input);
        if result.is_err() {
            self.editor.retry = retry;
        } else if !busy && self.task.is_some() {
            self.pending_input = retry;
        }
        result
    }

    fn submit_command(&mut self, input: String) -> Result<bool> {
        let (cmd, args) = input
            .split_once(char::is_whitespace)
            .map(|(a, b)| (a, b.trim()))
            .unwrap_or((&input, ""));
        ensure!(
            cmd == "/join" || !input.contains("sd1."),
            ui_text!("use /join for a private invitation")
        );
        if cmd == "/language" {
            self.change_language(args)?;
            return Ok(false);
        }
        if cmd == "/theme" {
            self.change_theme(args)?;
            return Ok(false);
        }
        self.scroll = 0;
        let plain = input
            .trim_end_matches(['?', '？', '.', '。'])
            .trim()
            .to_ascii_lowercase();
        if self.compose == Compose::Chat
            && let Some(shortcut) = projects::shortcut(&input)
            && self.workspace.path().join("sundancer.json").is_file()
        {
            self.ci(&shortcut)?;
            return Ok(false);
        }
        if matches!(
            plain.as_str(),
            "progress"
                | "status"
                | "how far along are we"
                | "how is it going"
                | "are we done"
                | "what's the status"
                | "show progress"
                | "进度"
                | "进度如何"
                | "进度怎么样"
                | "现在进度怎么样"
                | "当前进度"
                | "查看进度"
                | "现在跑到哪里了"
                | "现在跑到哪了"
                | "跑到哪里了"
                | "跑到哪了"
                | "现在到哪一步了"
                | "跑完了吗"
                | "完成了吗"
        ) {
            if let (Compose::Code, Some(Some(id))) = (self.compose, self.coding.clone()) {
                self.cow(&format!("status {id}"))?;
            } else if let Some(mission) = self.thread.clone() {
                self.pipelines("/activity", &mission)?;
            } else {
                self.progress("")?;
            }
            return Ok(false);
        }
        // Slash commands always retain their original meaning. Changing the
        // composer selects a message scope. Only Enter submits a message.
        let explicit = cmd.starts_with('/') || (cmd.starts_with("@mission-") && args.is_empty());
        // Enter consumes the editor line. A streamed answer can look complete
        // before its turn is recorded. Keep the next prompt in the composer
        // without queuing it or treating it as command history.
        if self.stream.is_some()
            && (!explicit
                || matches!(
                    cmd,
                    "/team" | "/design" | "/matrix" | "/analyze" | "/followup" | "/draft"
                ))
        {
            self.editor.paste(&input)?;
            bail!(ui_text!("finish the current request first"));
        }
        let (cmd, args) = match (explicit, self.compose) {
            (false, Compose::Analyze) => ("/analyze", input.as_str()),
            (false, Compose::FollowUp) => ("/followup", input.as_str()),
            _ => (cmd, args),
        };
        match cmd {
            "/team" => self.submit_chat(args.into(),sundancer_runtime::conversation::Mode::Team)?,
            "/dashboard" => self.dashboard(args)?,
            "/service" => self.maintenance(cmd,args)?,
            "/ci" => self.ci(args)?,
            "/cow" => self.cow(args)?,
            "/approvals" => self.approvals(args)?,
            "/project"=>self.projects(args)?,
            "/new" => {
                ensure!(args.is_empty(), "/new");
                self.new_chat()?;
            }
            "/chat" => self.open_thread(args)?,
            "/chats" => self.threads()?,
            "/alerts" => self.show_alerts()?,
            "/tracking" => self.tracking(args)?,
            "/notifications" | "/update" | "/recovery" => self.maintenance(cmd,args)?,
            "/storage" => {
                let days = if args.is_empty() { 30 } else {
                    crate::storage::days(args).map_err(anyhow::Error::msg)?
                };
                self.dispatch(Work::Storage(days))?;
            }
            "/diagnostics" => {
                ensure!(args.is_empty(), "/diagnostics");
                self.dispatch(Work::Diagnostics)?;
            }
            "/plan" | "/dismiss" => self.plan_action(cmd, args)?,
            "/status" | "/activity" if args.is_empty() && self.thread.is_some() => {
                self.pipelines("/activity", &self.thread.clone().unwrap())?
            }
            "/history" if args.is_empty() && self.thread.is_some() => {
                if let Some(chat) = &mut self.chat {
                    chat.jump(false);
                }
                self.note(ui_text!("Mission chat   ·   PgUp/PgDn Read   ·   End Latest"));
            }
            "/activity" | "/pipeline" => self.pipelines(cmd, args)?,
            "/task" | "/tasks" | "/cancel" => {
                self.dispatch(Work::Direct(direct::Request::parse(&self.fleet, cmd, args)?))?
            }
            "/mcp" => self.page(
                ui_text!("Connect an MCP client"),
                vec![
                    ui_text!("Use this executable as a local stdio server in a trusted client.").into(),
                    ui_format!("Command  {}", std::env::current_exe()?.display()),
                    ui_text!("Arguments  mcp   or   mcp --read-only").into(),
                    format!("SUNDANCER_HOME  {}", self.dev.home().display()),
                    String::new(),
                    ui_text!("Ask the client to call list_devices, then list_programs.").into(),
                    ui_text!("Use /node on a worker, /grants to check access and /tasks @local to inspect work.").into(),
                    ui_text!("Full access can spend grant budget. Both modes can return shared data.").into(),
                ],
            ),
            "/status" => self.progress(args)?,
            "/history" => self.history(args, None)?,
            "/note" => {
                let run = self.run_id("")?;
                Runs::open(self.dev.home())?.note(&run, args)?;
                self.note(ui_text!("Note saved locally. Use /history to read it."));
            }
            "/doctor" | "/start" | "/design" | "/send" | "/review" | "/inbox" | "/decline"
            | "/sent" | "/launch" => self.share_command(cmd, args)?,
            "/quit" => return Ok(!self.starting),
            "/control" => self.toggle_panel(),
            "/help" => self.page(
                "Sundancer",
                language::help()
                    .lines()
                    .map(str::to_owned)
                    .collect(),
            ),
            "/request" => self.request_access(args)?,
            "/device" if args.is_empty() => self.choose_device()?,
            "/device" => self.open_device(self.fleet.resolve(args)?)?,
            "/fleet" => self.sheet = Some(Sheet::Fleet(self.snapshot.pending.first().cloned())),
            "/restart" => {ensure!(args.is_empty(),ui_text!("use /restart on the device itself")); self.dispatch(Work::Restart(None))?;}
            "/node" => self.dispatch(Work::Serve)?,
            "/pair" if args.is_empty() => self.dispatch(Work::Explore)?,
            "/pair" => self.dispatch(Work::Invite(Some(args.parse()?)))?,
            "/route" => {
                let mut fields = args.split_whitespace();
                let name = fields
                    .next()
                    .filter(|p| p.starts_with('@'))
                    .context(ui_text!("use /route @device HOST:PORT"))?;
                let peer = self.fleet.resolve(name)?;
                ensure!(
                    peer != self.fleet.local,
                    ui_text!("select a paired device, not @local")
                );
                let address = fields.next().context(ui_text!("use /route @device HOST:PORT"))?;
                ensure!(fields.next().is_none(), ui_text!("use /route @device HOST:PORT"));
                self.dispatch(Work::Route(peer, address.into()))?;
            }
            "/join" => {
                let (via, invitation) = if let Some(with_via) = args.strip_prefix("--via ") {
                    let (address, invite) = with_via
                        .trim()
                        .split_once(char::is_whitespace)
                        .context(ui_text!("use /join --via HOST:PORT INVITATION"))?;
                    ensure!(
                        !address.contains("sd1."),
                        ui_text!("enter HOST:PORT before the invitation")
                    );
                    (Some(address.to_owned()), invite)
                } else {
                    (None, args)
                };
                let text: String = invitation
                    .chars()
                    .filter(|c| !c.is_whitespace() && *c != '│')
                    .collect();
                let invite = Invitation::decode(&text)?;
                ensure!(invite.owner != self.fleet.local,
                    ui_text!("This invitation belongs to this device. Paste it on the other device."));
                self.sheet = Some(Sheet::Confirm(
                    ui_text!("Join this fleet?").into(),
                    vec![
                        ui_text!("Confirm the owner identity on the other device.").into(),
                        invite.owner.clone(),
                        ui_format!("Your ID   {}", self.dev.id()),
                        via.as_ref().map_or_else(|| ui_text!("Connect directly using the invitation or local discovery.").into(), |v|ui_format!("Private address   {v}   ·   no multicast lookup",v=v,)),
                        ui_text!("The local worker will start after pairing. No script or model is authorized.").into(),
                    ],
                    Work::Join(invite, via, Arc::new(Notify::new())),
                ));
            }
            "/approve" | "/reject" => {
                let pending: Vec<_> = self
                    .snapshot
                    .pending
                    .iter()
                    .filter(|id| id.starts_with(args))
                    .collect();
                ensure!(
                    args.len() >= 8 && pending.len() == 1,
                    ui_text!("verify the ID in /fleet and enter at least its first 8 characters")
                );
                let peer = pending[0].clone();
                self.decide_pairing(peer, cmd == "/approve")?;
            }
            "/name" => {
                self.refresh()?;
                let key = args
                    .split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .trim_start_matches('@');
                if key.len() >= 8 && self.snapshot.joining.iter().any(|id| id.starts_with(key)) {
                    bail!(ui_text!("Approval recorded. Wait for the device to appear as paired in /fleet."));
                }
                self.fleet.rename(&self.dev, args)?;
                if self.new_peer.as_ref() == self.fleet.resolve(key).ok().as_ref(){self.new_peer=None;}
                self.note(ui_text!("Device name updated."));
            }
            "/results"=>self.results(args)?,
            "/logs"=>self.logs(args)?,
            "/jobs" => {
                let mut lines = Vec::new();
                for job in Store::open(self.dev.home())?.list()?.into_iter().take(32) {
                    let cpu = job
                        .metrics
                        .cpu_ms
                        .map(|n| format!("{n} ms CPU"))
                        .unwrap_or_else(|| ui_text!("CPU unknown").into());
                    lines.push(format!("{}   {}   {cpu}", job.id, job.state));
                }
                if lines.is_empty() {
                    lines.push(ui_text!("No local jobs yet.").into());
                }
                self.page(ui_text!("Local jobs"), lines);
            }
            "/grant" => self.dispatch(Work::PreviewGrant(args.into()))?,
            "/revoke" => self.sheet = Some(grants::revoke(&self.dev, &self.fleet, args)?),
            "/grants" if args == "here" => {
                self.sheet = Some(grants::issued(&self.dev, &self.fleet)?)
            }
            "/grants" => self.dispatch(Work::Grants)?,
            "/run" => {
                ensure!(
                    !args.is_empty(),
                    ui_text!("try /run compare mib=1..10 x5 --each --expect benchmark.json")
                );
                self.dispatch(Work::Run(args.into()))?;
            }
            "/workflows" => {
                let mut lines = Vec::new();
                for w in workflow::list(self.dev.home())? {
                    lines.push(ui_format!("/run {}   v{}   ·   {}   ·   {} devices",
                        w.name,
                        w.version,
                        w.spec.mission,
                        w.spec.targets.len()
                    ));
                }
                if lines.is_empty() {
                    lines.push(ui_text!("Use /save NAME while viewing an experiment.").into());
                }
                self.page(ui_text!("Workflows"), lines);
            }
            "/save" => {
                let w = workflow::save(self.dev.home(), args, &self.run_id("")?)?;
                self.note(ui_format!("Saved {} v{}   ·   /run {} to reuse",
                    w.name, w.version, w.name
                ));
            }
            "/runs" => self.sheet = Some(picker::Picker::runs(self)?),
            "/watch" => {
                self.focus(self.run_id(args)?)?;
                self.note("");
            }
            "/pause" => {
                let run = self.run_id(args)?;
                Runs::open(self.dev.home())?.pause(&run, true)?;
                self.note(ui_format!("{run} paused. Active work continues.",run=run,));
            }
            "/resume" => {
                let run = self.run_id(args)?;
                let response = controller::resume(&self.dev, &run)?;
                self.focus(run)?;
                if let Some(n) = response["resuming_collections"].as_u64().filter(|&n| n > 0) {
                    self.note(ui_format!("Collecting existing results for {} completed attempts. These scripts will not run again.", n));
                } else {
                    self.note(match response["state"].as_str() {
                    Some("complete") => ui_text!("All samples are complete."),
                    Some("needs_review") => ui_text!("Nothing to resume. Check /report for missing samples."),
                    _ => ui_text!("Scheduling enabled."),
                    });
                }
            }
            "/report" => self.dispatch(Work::Report(self.run_id(args)?))?,
            "/setup" => {
                ensure!(args.is_empty(), ui_text!("use /setup to check local agents"));
                self.open_setup()?;
            }
            "/microvm" => self.dispatch(Work::Microvm(args.into()))?,
            "/docker" => self.dispatch(Work::Docker(args.into()))?,
            "/attach" => self.attach(args)?,
            "/open" => self.open_workspace(args)?,
            "/trust" => match args {
                "" => self.workspace_menu()?,
                "off" => self.trust_workspace(sundancer_runtime::conversation::Trust::Restricted)?,
                "session" => self.trust_workspace(sundancer_runtime::conversation::Trust::Session)?,
                "always" => self.trust_workspace(sundancer_runtime::conversation::Trust::Saved)?,
                _ => bail!("/trust [off|session|always]"),
            },
            "/model" => self.model(args)?,
            "/effort" => self.effort(args)?,
            "/agents" if !args.is_empty() => self.analysts(args)?,
            "/agents" => {
                self.selected = self.agent;
                self.sheet = Some(Sheet::Agents);
            }
            "/refresh" => self.dispatch(Work::Refresh)?,
            "/usage" => {
                let (mut lines, tokens, turns) = usage(&self.dev, &self.fleet)?;
                lines.push(String::new());
                lines.push(ui_format!("{tokens} recorded tokens   ·   {turns} usage records",tokens=tokens,turns=turns,));
                lines.push(ui_text!("Unknown means no current quota data. The CLI may still be usable.").into());
                lines.push(ui_text!("Use /refresh for a read-only Codex quota update.").into());
                self.page(ui_text!("Usage"), lines);
            }
            "/drafts" => self.dispatch(Work::Drafts(args.into()))?,
            "/draft" => {
                let (language, goal) = args
                    .split_once(char::is_whitespace)
                    .context(ui_text!("use /draft LANGUAGE GOAL"))?;
                ensure!(sundancer_runtime::review::Script::named(language).is_some(), ui_text!("use python, sh, bash, javascript or ruby"));
                let (agents, goal) = self.agents(goal)?;
                ensure!(
                    !agents.iter().any(|n| n.contains('@')),
                    ui_text!("drafting uses local CLIs only")
                );
                self.sheet = Some(Sheet::Confirm(
                    ui_text!("Ask Pilot to draft a script?").into(),
                    vec![
                        goal.clone(),
                        ui_format!("Language   {language}   ·   {}   ·   at most one launch each",
                            self.agent_labels(&agents),language=language,),
                        ui_text!("Send the goal to a local CLI. Token cost unknown.").into(),
                        ui_text!("Review the saved source before granting access. No job will start.").into(),
                    ],
                    Work::Draft(language.into(), goal, agents),
                ));
            }
            "/analyze" | "/followup" => {
                ensure!(!args.is_empty(), ui_text!("use /analyze QUESTION"));
                let id = self.run_id("")?;
                let (mut agents, question) = self.agents(args)?;
                // Freeze local defaults before showing or reusing consent.
                // A second terminal can change the saved model at any time.
                for selector in &mut agents {
                    if !selector.contains('@') {
                        let adapter = Adapter::selected(self.dev.home(), selector)?;
                        *selector = format!("{}:{}", adapter.name, adapter.model.as_deref().unwrap_or("default"));
                    }
                }
                let labels = self.agent_labels(&agents);
                let mut lines = vec![
                    question.clone(),
                    String::new(),
                    ui_format!("Run {id}   ·   {}   ·   at most one launch each", labels,id=id,),
                ];
                if agents.iter().any(|n| n.contains('@')) {
                    lines.push(ui_text!("Remote CLIs get the question, sample counts and verified group statistics including parameters. No raw files.").into());
                }
                if agents.iter().any(|n| !n.contains('@')) {
                    lines.push(ui_text!("Local CLIs get the record and verified measurements or small result files.").into());
                }
                lines.push(ui_text!("Token cost unknown. Running jobs are unaffected.").into());
                let prior = if cmd == "/followup" {
                    let excerpt = Runs::open(self.dev.home())?.excerpt(&id)?;
                    lines.extend([String::new(),
                        ui_text!("Also send this excerpt to the selected CLIs, including any remote candidates.").into(),
                        ui_text!("Review for sensitive data. Private notes are excluded.").into(),
                        ui_format!("Previous question   {}",excerpt.question),
                        ui_format!("Previous summary   {}",excerpt.summary)]);
                    Some(excerpt)
                } else {
                    None
                };
                let log=if agents.iter().all(|a|!a.contains('@')) {
                    sundancer_runtime::analysis::FailureLog::preview(&self.dev,&id).ok().flatten()
                }else{None};
                if let Some(failure)=&log {
                    lines.push(ui_text!("L shares the following local stderr excerpt once. Check for secrets. Y excludes it.").into());
                    lines.extend(failure.excerpt().lines().map(String::from));
                }
                let mut work = Work::Analyze(id, question, agents, prior, log);
                if let Some(scope) = work.send_scope() {
                    if self.consent.as_ref() == Some(&scope) {
                        if let Work::Analyze(_, _, _, _, log) = &mut work {
                            *log = None;
                        }
                        self.dispatch(work)?;
                        self.refresh()?;
                        return Ok(false);
                    }
                    lines.push(ui_text!("Next questions for this run and these models send on Enter without stderr. O sends once.").into());
                }
                self.sheet = Some(Sheet::Confirm(ui_text!("Ask Pilot about this run?").into(),lines,work));
            }
            "/matrix" => {
                let (agents, goal) = self.agents(args)?;
                self.matrix_goal(agents, goal);
            }
            _ if cmd.starts_with('/') => bail!(ui_text!("unknown command, see /help")),
            _ if cmd.starts_with("@mission-") && args.is_empty() => {
                self.focus(self.run_id(cmd)?)?;
                self.note("");
            }
            _ if !input.split_whitespace().any(|word|word.starts_with('@') && word.contains('/') && !local_selector(word)) => {
                let mode = match self.compose {
                    Compose::Plan => sundancer_runtime::conversation::Mode::Plan,
                    Compose::Code => sundancer_runtime::conversation::Mode::Code,
                    _ => sundancer_runtime::conversation::Mode::Chat,
                };
                self.submit_chat(input,mode)?;
            }
            _ => {
                let (agents, input) = self.agents(&input)?;
                self.matrix_goal(agents,input);
            }
        }
        self.refresh()?;
        Ok(false)
    }

    fn matrix_goal(&mut self, agents: Vec<String>, input: String) {
        let mut details = vec![
            input.clone(),
            String::new(),
            ui_format!(
                "Eligible CLIs   {}   ·   at most one attempt each",
                self.agent_labels(&agents)
            ),
            ui_text!("Share the goal and available grant names, parameters and platform details.")
                .into(),
            ui_text!("Token cost unknown. Review the plan before any work starts.").into(),
            ui_text!("Use /run for a script-only experiment.").into(),
        ];
        if agents.iter().any(|agent| agent.contains('@')) {
            details.push(ui_text!("Remote planning needs its own grant. Share only one mission's program choices and output names. No raw files.").into());
        } else {
            details.push(
                ui_text!("Only existing grants can be used. For a new script, choose /design.")
                    .into(),
            );
        }
        self.sheet = Some(Sheet::Confirm(
            ui_text!("Ask Pilot for a plan?").into(),
            details,
            Work::Goal(input, agents),
        ));
    }

    fn decide_pairing(&mut self, peer: String, accept: bool) -> Result<()> {
        self.dev.approve(peer.parse()?, accept)?;
        self.note(if accept {
            ui_text!("Approved. Waiting for the device to join. No execution rights granted.")
        } else {
            ui_text!("Request declined.")
        });
        self.approving = accept.then_some(peer);
        Ok(())
    }

    fn scroll_page(&mut self, key: event::KeyCode) {
        self.scroll = match key {
            Up => self.scroll.saturating_sub(1),
            Down => self.scroll.saturating_add(1),
            PageDown => self.scroll.saturating_add(8),
            PageUp => self.scroll.saturating_sub(8),
            Home => 0,
            End => usize::MAX,
            _ => self.scroll,
        };
    }

    fn key(&mut self, k: KeyEvent) -> Result<bool> {
        let result = self.handle_key(k);
        self.update_arguments(false);
        result
    }

    fn handle_key(&mut self, k: KeyEvent) -> Result<bool> {
        if k.kind == KeyEventKind::Release {
            return Ok(false);
        }
        if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == Char('c') {
            if k.kind != KeyEventKind::Press {
                return Ok(false);
            }
            let now = Instant::now();
            if self.exit_at.is_some_and(|t| t > now) && !self.starting {
                return Ok(true);
            }
            self.exit_at = Some(now + EXIT_WINDOW);
            return Ok(false);
        }
        self.exit_at = None;
        // Only the resize prompt is visible. Keep Ctrl+C available, but
        // never act on a hidden confirmation, invitation or command line.
        if self.too_small {
            return Ok(false);
        }
        if k.code == Esc
            && self.sheet.is_none()
            && !self.editor.open()
            && let Some(wait) = &mut self.join_wait
        {
            if let Some(stop) = wait.stop.take() {
                stop.notify_one();
            }
            return Ok(false);
        }
        if k.code == Esc
            && self.sheet.is_none()
            && !self.editor.open()
            && self.editor.text.is_empty()
            && self.task.is_none()
            && self.waiting.stop(&self.dev)
        {
            self.note(ui_text!(
                "Stopped checking. Use /sent to resume. No job started."
            ));
            return Ok(false);
        }
        if self.sheet.is_none()
            && k.code == F(2)
            && k.kind == KeyEventKind::Press
            && !self.editor.open()
        {
            self.dashboard("")?;
            return Ok(false);
        }
        if let Some(sheet) = self.sheet.take() {
            let pressed = k.kind == KeyEventKind::Press
                && k.modifiers.difference(KeyModifiers::SHIFT).is_empty();
            let reviewed = std::mem::take(&mut self.review_ready);
            if let Sheet::Dashboard = sheet {
                self.board_key(k.code, pressed)?;
                return Ok(false);
            }
            if let Sheet::Appearance(mut menu) = sheet {
                match k.code {
                    Esc => (),
                    Enter if pressed => self.theme.mode = menu.mode(),
                    Char('s' | 'S') if pressed => self.save_theme(menu.mode())?,
                    _ => {
                        menu.navigate(k.code);
                        self.sheet = Some(Sheet::Appearance(menu));
                    }
                }
                return Ok(false);
            }
            if let Sheet::File(mut view) = sheet {
                match k.code {
                    Esc => {
                        self.scroll = 0;
                    }
                    Char('d' | 'D') if pressed => view.entry.confirm(self)?,
                    _ => {
                        match k.code {
                            Char('v' | 'V') if pressed => {
                                view.raw = !view.raw;
                                self.scroll = 0;
                            }
                            Left | Right => view.shift(k.code == Right),
                            _ => self.scroll_page(k.code),
                        }
                        self.sheet = Some(Sheet::File(view));
                    }
                }
                return Ok(false);
            }
            if let Sheet::Request(form) = sheet {
                form.key(
                    self,
                    k.code,
                    pressed,
                    k.modifiers.contains(KeyModifiers::CONTROL) && k.code == Char('u'),
                )?;
                return Ok(false);
            }
            if let Sheet::Device(p) = sheet {
                p.key(self, k.code, pressed)?;
                return Ok(false);
            }
            if let Sheet::Nearby(browser) = sheet {
                self.nearby_key(browser, k.code, pressed, reviewed)?;
                return Ok(false);
            }
            if let Sheet::Picker(menu) = sheet {
                menu.key(self, k.code, pressed)?;
                return Ok(false);
            }
            if k.code == Esc
                && let Sheet::Details(menu) | Sheet::Reader(_, Some(menu)) = sheet
            {
                self.scroll = 0;
                self.sheet = Some(Sheet::Picker(menu));
                return Ok(false);
            }
            if pressed
                && let Sheet::Details(menu) = &sheet
                && let Some(choice) = menu.program()
            {
                match k.code {
                    Char('t' | 'T') if grants::available(choice) => {
                        let (draft, hint) = grants::task_draft(&self.fleet, choice)?;
                        self.editor.paste(&draft)?;
                        self.note(hint);
                        return Ok(false);
                    }
                    Char('a' | 'A') if !grants::available(choice) => {
                        self.request_script(&choice.device, &choice.program.mission)?;
                        return Ok(false);
                    }
                    Char('l' | 'L') => {
                        self.dispatch(Work::Direct(direct::Request::list(
                            choice.device.clone(),
                            Some(choice.program.mission.clone()),
                        )))?;
                        return Ok(false);
                    }
                    _ => {}
                }
            }
            match (&sheet, k.code) {
                (Sheet::Task, Char('v' | 'V'))
                    if pressed
                        && self
                            .direct
                            .as_ref()
                            .is_some_and(|t| t.first_output().is_some()) =>
                {
                    self.task_files()?
                }
                (Sheet::Pipeline(id, _), Char('v' | 'V')) if pressed => {
                    self.stage_files(id, None)?
                }
                (Sheet::PairRequest(peer), Esc) => {
                    self.scroll = 0;
                    self.sheet = Some(Sheet::Fleet(Some(peer.clone())));
                }
                (Sheet::SetupReview(_), Esc) => {
                    self.scroll = 0;
                    self.sheet = Some(Sheet::Setup);
                }
                (_, Esc) => {
                    self.scroll = 0;
                }
                (Sheet::Invitation(_), Char('r' | 'R'))
                    if pressed && !self.snapshot.pending.is_empty() =>
                {
                    self.scroll = 0;
                    self.sheet = Some(match self.snapshot.pending.as_slice() {
                        [peer] => Sheet::PairRequest(peer.clone()),
                        peers => Sheet::Fleet(peers.first().cloned()),
                    });
                }
                (Sheet::Fleet(_), Char('d' | 'D')) if pressed => self.choose_device()?,
                (Sheet::Fleet(Some(peer)), Up | Down) => {
                    let pending = &self.snapshot.pending;
                    let index = pending
                        .iter()
                        .position(|id| id == peer)
                        .context(ui_text!("Request closed. Reopen /fleet."))?;
                    let next =
                        (index + if k.code == Up { pending.len() - 1 } else { 1 }) % pending.len();
                    self.scroll = 0;
                    self.sheet = Some(Sheet::Fleet(Some(pending[next].clone())));
                }
                (Sheet::Fleet(Some(peer)), Enter) if pressed => {
                    self.scroll = 0;
                    self.sheet = Some(Sheet::PairRequest(peer.clone()));
                }
                (Sheet::PairRequest(peer), Char('y' | 'Y' | 'n' | 'N')) if pressed && reviewed => {
                    self.decide_pairing(peer.clone(), matches!(k.code, Char('y' | 'Y')))?;
                    self.refresh()?;
                }
                (Sheet::Agents, Char('s' | 'S')) if pressed => self.open_setup()?,
                (Sheet::Setup, Up | Down) => {
                    self.selected = 1 - self.selected;
                    self.scroll = 0;
                    self.sheet = Some(sheet);
                }
                (Sheet::Setup, Char('r' | 'R')) if pressed => self.rescan(),
                (Sheet::Setup, Enter) if pressed && self.scroll == 0 => self.choose_setup()?,
                (Sheet::Setup, Char(key @ ('i' | 'I' | 'o' | 'O' | 'u' | 'U')))
                    if pressed && self.scroll == 0 =>
                {
                    self.review_connection(matches!(key, 'o' | 'O'), matches!(key, 'u' | 'U'));
                }
                (Sheet::SetupReview(_), Char('y' | 'Y')) if pressed && reviewed => {
                    if let Sheet::SetupReview(request) = sheet {
                        self.setup.approved = Some(request);
                    }
                }
                (Sheet::Agents, Up | Down) => {
                    self.selected = (self.selected
                        + if k.code == Up { AGENTS.len() - 1 } else { 1 })
                        % AGENTS.len();
                    self.sheet = Some(sheet);
                }
                (Sheet::Agents, Right) if self.selected > 0 => self.model_picker(self.selected)?,
                (Sheet::Agents, Enter) if pressed => self.select_agent(self.selected)?,
                (Sheet::Invitation(pair), Char('v' | 'V')) if pressed && !pair.expired() => {
                    let Sheet::Invitation(mut pair) = sheet else {
                        unreachable!()
                    };
                    pair.revealed = !pair.revealed;
                    self.scroll = 0;
                    self.sheet = Some(Sheet::Invitation(pair));
                }
                (Sheet::Invitation(pair), Char('c' | 'C'))
                    if pressed && self.task.is_none() && !pair.expired() =>
                {
                    self.dispatch(Work::CopyInvitation(pair.text.clone()))?;
                    self.sheet = Some(sheet);
                }
                (Sheet::Confirm(_, _, Work::Share(share::Action::Deliver(d))), Char('s' | 'S'))
                    if pressed && reviewed && share::local_draft(d) =>
                {
                    let Sheet::Confirm(_, _, Work::Share(share::Action::Deliver(d))) = sheet else {
                        unreachable!()
                    };
                    self.dispatch(Work::Share(share::Action::RunLocal(d)))?;
                }
                (Sheet::Confirm(_, _, work), Char(key))
                    if pressed && reviewed && work.send_key(key) =>
                {
                    let Sheet::Confirm(_, _, mut work) = sheet else {
                        unreachable!()
                    };
                    let scope = work.send_scope();
                    match &mut work {
                        Work::Chat(conversation::Action::Ask(ask))
                            if key.eq_ignore_ascii_case(&'r') =>
                        {
                            ask.files = ask.suggestion.take().unwrap();
                        }
                        Work::Analyze(_, _, _, _, log) if !key.eq_ignore_ascii_case(&'l') => {
                            *log = None
                        }
                        _ => {}
                    }
                    self.dispatch(work)?;
                    if !key.eq_ignore_ascii_case(&'o') {
                        self.consent = scope;
                    }
                }
                (Sheet::Plan(..) | Sheet::Confirm(..), Char('G' | 'g')) if pressed => {
                    self.scroll = if k.code == Char('G') { usize::MAX } else { 0 };
                    self.sheet = Some(sheet);
                }
                (Sheet::Plan(..) | Sheet::Confirm(..), Char('y' | 'Y')) if pressed && reviewed => {
                    let work = match sheet {
                        Sheet::Plan(plan, _) => Work::Start(plan),
                        Sheet::Confirm(_, _, Work::Analyze(id, q, agents, prior, _)) => {
                            Work::Analyze(id, q, agents, prior, None)
                        }
                        Sheet::Confirm(_, _, w) => w,
                        _ => unreachable!(),
                    };
                    self.dispatch(work)?;
                }
                (
                    Sheet::Page(..)
                    | Sheet::Pipeline(..)
                    | Sheet::Fleet(None)
                    | Sheet::Invitation(_)
                    | Sheet::Reader(..)
                    | Sheet::Task,
                    Enter,
                ) => {}
                _ => {
                    self.scroll_page(k.code);
                    self.sheet = Some(sheet);
                }
            }
            return Ok(false);
        }
        if self.idle()
            && self.task.is_none()
            && k.kind == KeyEventKind::Press
            && k.modifiers.is_empty()
            && let Some(id) = self.new_peer.clone()
        {
            match k.code {
                Enter => {
                    self.open_device(id)?;
                    return Ok(false);
                }
                Esc => {
                    self.new_peer = None;
                    return Ok(false);
                }
                _ => {}
            }
        }
        if self.idle()
            && self.task.is_none()
            && k.kind == KeyEventKind::Press
            && k.modifiers.is_empty()
            && self.access_hint.is_some()
        {
            match k.code {
                Enter => {
                    self.request_access("")?;
                    return Ok(false);
                }
                Esc => {
                    self.access_hint = None;
                    return Ok(false);
                }
                _ => {}
            }
        }
        if matches!(k.code, Down | Enter)
            && k.kind == KeyEventKind::Press
            && k.modifiers.is_empty()
            && self.idle()
        {
            self.sheet = Some(Sheet::Picker(picker::Picker::actions(self)));
            return Ok(false);
        }
        if k.code == BackTab && !self.editor.open() && !self.editor.text.starts_with('/') {
            self.compose = match self.compose {
                Compose::Chat => Compose::Plan,
                Compose::Plan if self.coding.is_some() => Compose::Code,
                Compose::Plan | Compose::Code if self.current.is_some() => Compose::Analyze,
                Compose::Analyze if self.chat.as_ref().is_some_and(|c| c.has_reply) => {
                    Compose::FollowUp
                }
                _ => Compose::Chat,
            };
            self.expanded = false;
            return Ok(false);
        }
        if !self.editor.open()
            && let Some(chat) = &mut self.chat
        {
            match k.code {
                PageUp | PageDown => {
                    chat.page(k.code == PageDown);
                    return Ok(false);
                }
                Home | End if self.editor.text.is_empty() => {
                    chat.jump(k.code == End);
                    return Ok(false);
                }
                _ => {}
            }
        }
        match self.editor.key(k) {
            Edit::Submit(line) => return self.submit(line),
            Edit::Models(name) => {
                let choices = crate::models::choices(self.dev.home(), &name)?;
                self.editor.open_models(&name, choices);
            }
            Edit::Toggle => self.toggle_panel(),
            Edit::None => {}
        }
        Ok(false)
    }

    fn toggle_panel(&mut self) {
        if self.wide {
            self.sidebar = !self.sidebar;
        } else {
            self.expanded = !self.expanded;
        }
    }
}

pub fn run(resume: Option<Resume>) -> Result<()> {
    ensure!(
        io::stdout().is_terminal() && io::stdin().is_terminal(),
        "interactive terminal required. Use sundancer --help for CLI commands."
    );
    let home = jobs::home()?;
    let lang = language::Language::load(&home);
    let mut app = Live::new(Device::open(&home)?)?;
    app.language = lang;
    app.theme = theme::Theme::detect(&home);
    if let Some(selection) = resume {
        app.resume_chat(selection)?;
    }
    let mut terminal = ratatui::init();
    let result = (|| -> Result<()> {
        execute!(io::stdout(), event::EnableBracketedPaste)?;
        let mut refresh = Instant::now();
        let mut dirty = true;
        loop {
            if let Some(request) = app.setup.approved.take() {
                execute!(
                    io::stdout(),
                    event::DisableBracketedPaste,
                    crossterm::cursor::Show
                )?;
                ratatui::try_restore()?;
                println!(
                    "{}",
                    ui_text!("\nSundancer will resume when the command exits.")
                );
                app.finish_setup(request);
                crossterm::terminal::enable_raw_mode()?;
                execute!(
                    io::stdout(),
                    crossterm::terminal::EnterAlternateScreen,
                    event::EnableBracketedPaste
                )?;
                // A fresh buffer repaints everything after the handoff, even
                // in a PTY that cannot answer a cursor-position query.
                terminal =
                    ratatui::Terminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))?;
                dirty = true;
            }
            dirty |= app.setup.poll();
            dirty |= app.background();
            dirty |= app.poll_board();
            dirty |= app.stream.as_mut().is_some_and(stream::Pending::changed);
            let now = Instant::now();
            if app.exit_at.is_some_and(|t| t <= now) {
                app.exit_at = None;
                dirty = true;
            }
            match app.poll() {
                Ok(changed) => dirty |= changed,
                Err(e) => {
                    app.failed(e);
                    dirty = true;
                }
            }
            if now >= refresh {
                if let Err(e) = app.refresh() {
                    app.failed(e);
                }
                app.availability.tick(&app.dev, &app.fleet);
                app.tick_nearby();
                let active = matches!(app.sheet, Some(Sheet::Pipeline(..)))
                    || app.thread.is_some()
                        && app.snapshot.recent.iter().any(|r| {
                            matches!(r["state"].as_str(), Some("running" | "waiting" | "pending"))
                        })
                    || app.snapshot.summary.as_ref().is_some_and(|s| s.pending > 0)
                    || app.direct.as_ref().is_some_and(direct::Activity::active)
                    || app.alerts.active()
                    || !app.waiting.is_empty()
                    || !app.snapshot.joining.is_empty()
                    || app.join_wait.is_some()
                    || matches!(
                        app.sheet,
                        Some(
                            Sheet::Fleet(_)
                                | Sheet::Invitation(_)
                                | Sheet::PairRequest(_)
                                | Sheet::Nearby(_)
                        )
                    );
                refresh = now
                    + if active {
                        Duration::from_secs(1)
                    } else {
                        Duration::from_secs(4)
                    };
                dirty = true;
            }
            if dirty {
                // Theme detection already honors NO_COLOR. An explicit color
                // choice must also override crossterm's cached environment flag.
                // Keep reset sequences enabled when returning to monochrome.
                if app.display_theme().mode != theme::Mode::Mono {
                    crossterm::style::force_color_output(true);
                }
                terminal.draw(|f| render::draw(f, &mut app))?;
                dirty = false;
            }
            let mut timeout = refresh.saturating_duration_since(now);
            if let Some(t) = app.exit_at {
                timeout = timeout.min(t.saturating_duration_since(now));
            }
            if app.task.is_some() || app.setup.checking() {
                timeout = timeout.min(Duration::from_millis(80));
            }
            if !event::poll(timeout)? {
                continue;
            }
            match event::read()? {
                Event::Key(k) => match app.key(k) {
                    Ok(true) => break,
                    Ok(false) => dirty = true,
                    Err(e) => {
                        app.failed(e);
                        dirty = true;
                    }
                },
                Event::Resize(..) => dirty = true,
                Event::Paste(s)
                    if !app.too_small && matches!(app.sheet, Some(Sheet::Request(_))) =>
                {
                    if let Some(Sheet::Request(form)) = &mut app.sheet {
                        form.input(&s);
                    }
                    dirty = true;
                }
                Event::Paste(s) if !app.too_small && app.sheet.is_none() => {
                    if let Err(e) = app.editor.paste(&s) {
                        app.failed(e);
                    }
                    app.update_arguments(false);
                    dirty = true;
                }
                _ => {}
            }
        }
        Ok(())
    })();
    let _ = execute!(io::stdout(), event::DisableBracketedPaste);
    ratatui::restore();
    result
}

#[cfg(test)]
mod tests;
