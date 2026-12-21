//! Real terminal. Only an explicit planner/analysis action may invoke Pilot.
mod actions;
mod availability;
mod clipboard;
mod direct;
mod editor;
mod grants;
mod picker;
mod reader;
mod render;
mod setup;
mod share;
mod theme;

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
    matrix::{self, Runs, Summary},
    pilot::{
        Adapter, now_ms,
        quota::{Availability, Quota},
    },
    plan::Plan,
    workflow,
};
use tokio::sync::Notify;

const AGENTS: [&str; 3] = ["Auto", "Codex", "Claude Code"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Compose {
    Plan,
    Analyze,
    FollowUp,
}

impl Compose {
    fn label(self) -> &'static str {
        match self {
            Self::Plan => "New plan",
            Self::Analyze => "Analyze results",
            Self::FollowUp => "Follow up",
        }
    }
}

enum Work {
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
    ),
    Serve,
    Invite(Option<EndpointId>),
    CopyInvitation(String),
    Join(Invitation, Option<String>, Arc<Notify>),
    Route(String, String),
    Grants,
    PreviewGrant(String),
    ApproveGrant(Box<sundancer_runtime::GrantPreview>),
    RevokeGrant(String),
    Refresh,
    Report(String),
}

enum Answer {
    Confirm(String, Vec<String>, Work),
    Waiting(String, String),
    Message(String),
    Started(String, String),
    Grant(Box<sundancer_runtime::GrantPreview>),
    Plan(Box<Plan>, Vec<String>),
    Page(String, Vec<String>),
    Analysis(Value),
    Task(Value),
    Picker(picker::Picker),
    Invitation(String),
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
    Fleet(Option<String>),
    PairRequest(String),
    Page(String, Vec<String>),
    Reader(reader::Reader, Option<picker::Picker>),
    Picker(picker::Picker),
    Details(picker::Picker),
    Task,
    Invitation(Pairing),
    Agents,
    Setup,
    SetupReview(setup::Request),
    Confirm(String, Vec<String>, Work),
    Plan(Box<Plan>, Vec<String>),
}

impl Sheet {
    fn requires_full_review(&self) -> bool {
        matches!(
            self,
            Self::Confirm(..) | Self::Plan(..) | Self::PairRequest(_) | Self::SetupReview(_)
        )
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
    dev: Device,
    fleet: Fleet,
    editor: Editor,
    compose: Compose,
    current: Option<String>,
    chat: Option<reader::Chat>,
    direct: Option<direct::Activity>,
    availability: availability::Availability,
    setup: setup::Setup,
    snapshot: Snapshot,
    agent: usize,
    selected: usize,
    expanded: bool,
    wide: bool,
    sidebar: bool,
    theme: theme::Theme,
    sheet: Option<Sheet>,
    deferred: VecDeque<Sheet>,
    scroll: usize,
    too_small: bool,
    review_end_visible: bool,
    note: String,
    approving: Option<String>,
    join_wait: Option<JoinWait>,
    error: bool,
    exit_at: Option<Instant>,
    task: Option<mpsc::Receiver<Result<Answer>>>,
    pending_input: Option<String>,
    starting: bool,
    waiting: Option<(String, Instant)>,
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
    for agent in ["codex", "claude"] {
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
        lines.push(format!("{agent}   ·   {state}"));
        for w in quota.windows(pool)? {
            let stale = w.resets_ms.is_some_and(|t| t <= now);
            let left = match (w.used_pct, stale) {
                (Some(p), false) => format!("{:.1}% left", 100. - p),
                _ => "unknown".into(),
            };
            let reset = match w.resets_ms {
                Some(_) if stale => "expired".into(),
                Some(t) => format!("reset in {}m", (t - now + 59_999) / 60_000),
                None => "reset unknown".into(),
            };
            lines.push(format!("  {}  {left}  {reset}", w.window));
        }
    }
    let requests = quota.requests(None)?;
    if requests.attempts > 0 {
        lines.push(format!(
            "{} agent requests   ·   {} with usage   ·   {} without usage   ·   {} unresolved",
            requests.attempts, requests.reported, requests.unreported, requests.unresolved
        ));
        if requests.unreported + requests.unresolved > 0 {
            lines.push("Token totals exclude missing reports. Cost is unknown.".into());
        }
        for item in quota.unresolved()? {
            if let Some((_, peer)) = item.agent.split_once('@') {
                lines.push(format!(
                    "Check   sundancer agent result --from {peer} --id {}",
                    item.id
                ));
            } else {
                lines.push(format!("Unresolved   {}   {}", item.agent, item.id));
            }
        }
    }
    for (name, counts) in quota.by_agent()? {
        lines.push(format!(
            "{}   ·   {} tokens",
            agent_label(&name),
            counts.total()
        ));
        lines.push(format!(
            "  {} in   {} out   {} cached   {} cache writes",
            counts.input, counts.output, counts.cached_input, counts.cache_write
        ));
    }
    Ok((lines, quota.usage(None)?.total(), quota.turns(None)?))
}

impl Live {
    fn new(dev: Device) -> Result<Self> {
        let (current, preference) = Runs::open(dev.home())?.focus()?;
        let agent = match preference.as_str() {
            "codex" => 1,
            "claude" => 2,
            _ => 0,
        };
        let mut app = Self {
            dev,
            fleet: Fleet::default(),
            editor: Editor::default(),
            compose: Compose::Plan,
            current,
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
            sheet: None,
            deferred: VecDeque::new(),
            scroll: 0,
            too_small: false,
            review_end_visible: false,
            note: String::new(),
            approving: None,
            join_wait: None,
            error: false,
            exit_at: None,
            task: None,
            pending_input: None,
            starting: false,
            waiting: None,
        };
        app.refresh()?;
        Ok(app)
    }

    fn refresh(&mut self) -> Result<()> {
        let runs = Runs::open(self.dev.home())?;
        let fleet = Fleet::read(&self.dev)?;
        if self.fleet.members != fleet.members {
            self.chat = None;
        }
        self.fleet = fleet;
        if let Some(direct) = &mut self.direct {
            if self.fleet.members.contains_key(direct.field("device")) {
                direct.refresh();
            } else {
                self.direct = None;
                if matches!(self.sheet, Some(Sheet::Task)) {
                    self.sheet = None;
                }
            }
        }
        let missions = runs.missions()?;
        if self.current.is_none() {
            self.current = missions.first().map(|(_, id)| id.clone());
        }
        let (resources, tokens, turns) = usage(&self.dev, &self.fleet)?;
        let mut pending = Vec::new();
        let mut joining = Vec::new();
        for (request, approved) in self.dev.invitation_requests()? {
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
                self.note("Request closed. Use /fleet to review the remaining requests.");
            }
            _ => {}
        }
        if let Some(peer) = &self.approving {
            if self.fleet.members.contains_key(peer) {
                self.note("Approved. Device paired. No execution rights granted.");
            } else if !joining.contains(peer) {
                self.note("Invitation closed. Check membership in /fleet.");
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
        if let Some(run) = &self.current {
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
                "Device · this machine"
            } else {
                "Device · paired"
            };
            refs.push(OptionRow::reference(
                name,
                format!("{role} · {}", &id[..8]),
                MentionKind::Device,
            ));
        }
        refs.push(OptionRow::reference(
            "codex",
            "Agent · Codex",
            MentionKind::Agent,
        ));
        refs.push(OptionRow::reference(
            "claude",
            "Agent · Claude Code",
            MentionKind::Agent,
        ));
        for (id, name) in &self.fleet.members {
            if id != &self.dev.id().to_string() {
                for agent in ["codex", "claude"] {
                    refs.push(OptionRow::reference(
                        format!("{name}/{agent}"),
                        "Remote CLI · needs a grant for this decision",
                        MentionKind::Agent,
                    ));
                }
            }
        }
        for (mission, id) in missions {
            refs.push(OptionRow::reference(
                format!("mission-{mission}"),
                format!("Mission · {id}"),
                MentionKind::Mission,
            ));
        }
        self.editor.references = refs;
        self.snapshot = s;
        Ok(())
    }

    fn note(&mut self, text: impl Into<String>) {
        self.approving = None;
        self.note = text.into();
        self.error = false;
    }

    fn failed(&mut self, e: anyhow::Error) {
        self.approving = None;
        self.note = format!("{e:#}");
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
            bail!("no run for mission {mission}");
        }
        if !args.is_empty() {
            Runs::open(self.dev.home())?.spec(args)?;
            return Ok(args.into());
        }
        self.current.clone().context("no experiment yet, try /run")
    }

    fn focus(&mut self, run: String) -> Result<()> {
        Runs::open(self.dev.home())?.select_run(&run)?;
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
            format!(
                "{}   ·   {} / {} valid   ·   {} pending",
                s.mission, s.valid, s.tasks, s.pending
            ),
            format!(
                "{} attempts   ·   {} retried   ·   {} failed   ·   {} blocked",
                s.attempts, s.retried, s.failed, s.blocked
            ),
        ];
        if let Some(q) = s.offline {
            lines.push(format!("{} / {} received by workers", q.received, s.tasks));
        }
        for d in s.devices {
            lines.push(format!(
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
            lines.push(format!(
                "Controller stopped. Use /resume {run} to reconnect."
            ));
        }
        lines.push("Last recorded progress   ·   0 model calls".into());
        self.page(&format!("Progress   /   {run}"), lines);
        Ok(())
    }

    fn page(&mut self, title: &str, lines: Vec<String>) {
        self.sheet = Some(Sheet::Page(title.into(), lines));
        self.scroll = 0;
    }

    fn dispatch(&mut self, work: Work) -> Result<()> {
        ensure!(self.task.is_none(), "finish the current request first");
        let passive = matches!(&work, Work::Share(share::Action::Check(_, false)));
        let label = match &work {
            Work::Direct(_) => "Contacting task worker…",
            Work::Share(action) => action.label(),
            Work::Goal(..) => "Planning with Pilot…",
            Work::Drafts(_) => "Opening local drafts…",
            Work::Draft(..) => "Drafting a local script for review…",
            Work::Analyze(..) => "Analysing verified results…",
            Work::Serve | Work::Invite(_) => "Checking local node…",
            Work::CopyInvitation(_) => "Copying invitation…",
            Work::Route(..) => "Checking the private address…",
            Work::Join(invite, _, stop) => {
                self.join_wait = Some(JoinWait {
                    expires_ms: invite.expires_ms,
                    stop: Some(stop.clone()),
                });
                ""
            }
            Work::Grants | Work::Run(_) => "Checking devices and grants…",
            Work::PreviewGrant(_) => "Checking the local script…",
            Work::ApproveGrant(_) | Work::RevokeGrant(_) => "Saving local permissions…",
            Work::Refresh => "Reading Codex limits…",
            Work::Report(_) => "Verifying result files…",
            Work::Start(_) => "Starting background controller…",
        };
        if !passive {
            self.note(label);
        }
        self.starting = matches!(&work, Work::Direct(req) if req.committing())
            || matches!(
                work,
                Work::Start(_)
                    | Work::ApproveGrant(_)
                    | Work::RevokeGrant(_)
                    | Work::Share(
                        share::Action::Approve(_)
                            | share::Action::Deliver(_)
                            | share::Action::Decline(_)
                    )
            );
        let dev = self.dev.clone();
        let fleet = self.fleet.clone();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(anyhow::Error::from)
                .and_then(|runtime| runtime.block_on(actions::perform(&dev, &fleet, work)));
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
            self.review_end_visible = false;
            self.sheet = Some(sheet);
            return true;
        }
        false
    }

    fn poll(&mut self) -> Result<bool> {
        let Some(rx) = &self.task else {
            if self.show_deferred() {
                return Ok(true);
            }
            if self.idle()
                && self
                    .waiting
                    .as_ref()
                    .is_some_and(|(_, time)| Instant::now() >= *time)
            {
                let id = self.waiting.as_ref().expect("scheduled check").0.clone();
                self.dispatch(Work::Share(share::Action::Check(id, false)))?;
                return Ok(true);
            }
            return Ok(false);
        };
        // A passive check may complete while someone is typing. Never
        // turn a character from their next command into plan approval.
        if self.waiting.is_some() && (!self.editor.text.is_empty() || self.editor.open()) {
            return Ok(false);
        }
        let result = match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return Ok(false),
            Err(mpsc::TryRecvError::Disconnected) => {
                Err(anyhow::anyhow!("background request stopped"))
            }
            Ok(result) => result,
        };
        self.task = None;
        self.join_wait = None;
        let pending_input = self.pending_input.take();
        self.waiting = None;
        self.starting = false;
        self.note("");
        match result {
            Ok(Answer::Confirm(title, lines, work)) => {
                self.deferred.push_back(Sheet::Confirm(title, lines, work))
            }
            Ok(Answer::Waiting(id, names)) => {
                self.note(format!("Waiting for {names}   ·   use /review there. Esc to stop checking. Resume with /launch {id}"));
                self.waiting = Some((id, Instant::now() + Duration::from_secs(2)));
            }
            Ok(Answer::Started(run, job)) => {
                self.focus(run)?;
                self.note(format!("Controller   {job}   ·   /jobs"));
            }
            Ok(Answer::Grant(preview)) => self
                .deferred
                .push_back(grants::review(&self.fleet, preview)),
            Ok(Answer::Message(text)) => self.note(text),
            Ok(Answer::Page(title, lines)) => self.deferred.push_back(Sheet::Page(title, lines)),
            Ok(Answer::Task(receipt)) => {
                let activity = direct::Activity::watch(&self.dev, receipt);
                if self.idle() {
                    self.scroll = 0;
                    self.sheet = Some(Sheet::Task);
                } else {
                    self.note(format!(
                        "Task {}   ·   Tab for status",
                        activity.field("task")
                    ));
                }
                self.direct = Some(activity);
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
                    self.note(format!("Analysis ready   ·   /history {id}"));
                }
            }
            Ok(Answer::Plan(plan, warnings)) => {
                self.deferred.push_back(Sheet::Plan(plan, warnings))
            }
            Ok(Answer::Invitation(text)) => {
                let pair = Pairing {
                    expires_ms: Invitation::decode(&text)?.expires_ms,
                    text,
                    copy: CopyStatus::Ready,
                };
                self.deferred.push_back(Sheet::Invitation(pair));
            }
            Ok(Answer::InvitationCopied(ok)) => {
                // Closing the sheet while the helper runs must not reopen it.
                if let Some(Sheet::Invitation(pair)) = &mut self.sheet {
                    self.scroll = 0;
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
        self.refresh()?;
        Ok(true)
    }

    fn agent_labels(&self, agents: &[String]) -> String {
        agents
            .iter()
            .map(|n| {
                if let Some((agent, id)) = n.split_once('@') {
                    format!("@{}/{} ({})", self.fleet.label(id), agent, &id[..8])
                } else {
                    n.clone()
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
                "@codex" | "@claude" => word[1..].to_owned(),
                token if token.starts_with('@') && token.contains('/') => {
                    let (alias, agent) = token.split_once('/').expect("agent selector");
                    ensure!(
                        matches!(agent, "claude" | "codex"),
                        "use @device/claude or @device/codex"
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
                1 => vec!["codex".into()],
                2 => vec!["claude".into()],
                _ => vec!["claude".into(), "codex".into()],
            };
        }
        ensure!(
            question.iter().any(|s| !s.starts_with('@')),
            "enter a question or experiment goal"
        );
        ensure!(names.len() <= 8, "choose up to 8 agents");
        Ok((names, question.join(" ")))
    }

    fn stop_checking(&mut self) -> bool {
        if self.waiting.take().is_none() {
            return false;
        }
        // Only a read-only status check can be in flight while waiting.
        self.task = None;
        true
    }

    fn submit(&mut self, input: String) -> Result<bool> {
        let retry = editor::retryable(&input);
        let busy = self.task.is_some() && self.waiting.is_none();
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
            "use /join for a private invitation"
        );
        self.scroll = 0;
        self.stop_checking();
        let plain = input
            .trim_end_matches(['?', '？', '.', '。'])
            .trim()
            .to_ascii_lowercase();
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
            self.progress("")?;
            return Ok(false);
        }
        // Slash commands always retain their original meaning. Changing the
        // composer selects an existing review path, never an automatic send.
        let explicit = cmd.starts_with('/') || (cmd.starts_with("@mission-") && args.is_empty());
        let (cmd, args) = match (explicit, self.compose) {
            (false, Compose::Analyze) => ("/analyze", input.as_str()),
            (false, Compose::FollowUp) => ("/followup", input.as_str()),
            _ => (cmd, args),
        };
        match cmd {
            "/task" | "/tasks" | "/cancel" => {
                self.dispatch(Work::Direct(direct::Request::parse(&self.fleet, cmd, args)?))?
            }
            "/mcp" => self.page(
                "Connect an MCP client",
                vec![
                    "Use this executable as a local stdio server in a trusted client.".into(),
                    format!("Command  {}", std::env::current_exe()?.display()),
                    "Arguments  mcp   or   mcp --read-only".into(),
                    format!("SUNDANCER_HOME  {}", self.dev.home().display()),
                    String::new(),
                    "Ask the client to call list_devices, then list_programs.".into(),
                    "Use /node on a worker, /grants to check access and /tasks @local to inspect work.".into(),
                    "Full access can spend grant budget. Both modes can return shared data.".into(),
                ],
            ),
            "/status" => self.progress(args)?,
            "/history" => self.history(args, None)?,
            "/note" => {
                let run = self.run_id("")?;
                Runs::open(self.dev.home())?.note(&run, args)?;
                self.note("Note saved locally. Use /history to read it.");
            }
            "/doctor" | "/start" | "/design" | "/send" | "/review" | "/inbox" | "/decline"
            | "/sent" | "/launch" => self.share_command(cmd, args)?,
            "/quit" => return Ok(!self.starting),
            "/control" => self.toggle_panel(),
            "/help" => self.page(
                "Sundancer",
                include_str!("help.txt")
                    .lines()
                    .map(str::to_owned)
                    .collect(),
            ),
            "/fleet" => self.sheet = Some(Sheet::Fleet(self.snapshot.pending.first().cloned())),
            "/node" => self.dispatch(Work::Serve)?,
            "/pair" => self.dispatch(Work::Invite(if args.is_empty() {
                None
            } else {
                Some(args.parse()?)
            }))?,
            "/route" => {
                let mut fields = args.split_whitespace();
                let name = fields
                    .next()
                    .filter(|p| p.starts_with('@'))
                    .context("use /route @device HOST:PORT")?;
                let peer = self.fleet.resolve(name)?;
                ensure!(
                    peer != self.fleet.local,
                    "select a paired device, not @local"
                );
                let address = fields.next().context("use /route @device HOST:PORT")?;
                ensure!(fields.next().is_none(), "use /route @device HOST:PORT");
                self.dispatch(Work::Route(peer, address.into()))?;
            }
            "/join" => {
                let (via, invitation) = if let Some(with_via) = args.strip_prefix("--via ") {
                    let (address, invite) = with_via
                        .trim()
                        .split_once(char::is_whitespace)
                        .context("use /join --via HOST:PORT INVITATION")?;
                    ensure!(
                        !address.contains("sd1."),
                        "enter HOST:PORT before the invitation"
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
                self.sheet = Some(Sheet::Confirm(
                    "Join this fleet?".into(),
                    vec![
                        "Confirm the owner identity on the other device.".into(),
                        invite.owner.clone(),
                        format!("Your ID   {}", self.dev.id()),
                        via.as_ref().map_or_else(|| "Connect directly using the invitation or local discovery.".into(), |v|format!("Private address   {v}   ·   no multicast lookup")),
                        "The local worker will start after pairing. No script or model is authorized.".into(),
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
                    "verify the ID in /fleet and enter at least its first 8 characters"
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
                    bail!("Approval recorded. Wait for the device to appear as paired in /fleet.");
                }
                self.fleet.rename(&self.dev, args)?;
                self.note("Device name updated.");
            }
            "/jobs" => {
                let mut lines = Vec::new();
                for job in Store::open(self.dev.home())?.list()?.into_iter().take(32) {
                    let cpu = job
                        .metrics
                        .cpu_ms
                        .map(|n| format!("{n} ms CPU"))
                        .unwrap_or_else(|| "CPU unknown".into());
                    lines.push(format!("{}   {}   {cpu}", job.id, job.state));
                }
                if lines.is_empty() {
                    lines.push("No local jobs yet.".into());
                }
                self.page("Local jobs", lines);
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
                    "try /run compare mib=1..10 x5 --each --expect benchmark.json"
                );
                self.dispatch(Work::Run(args.into()))?;
            }
            "/workflows" => {
                let mut lines = Vec::new();
                for w in workflow::list(self.dev.home())? {
                    lines.push(format!(
                        "/run {}   v{}   ·   {}   ·   {} devices",
                        w.name,
                        w.version,
                        w.spec.mission,
                        w.spec.targets.len()
                    ));
                }
                if lines.is_empty() {
                    lines.push("Use /save NAME while viewing an experiment.".into());
                }
                self.page("Workflows", lines);
            }
            "/save" => {
                let w = workflow::save(self.dev.home(), args, &self.run_id("")?)?;
                self.note(format!(
                    "Saved {} v{}   ·   /run {} to reuse",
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
                self.note(format!("{run} paused. Active work continues."));
            }
            "/resume" => {
                let run = self.run_id(args)?;
                let response = controller::resume(&self.dev, &run)?;
                self.focus(run)?;
                self.note(match response["state"].as_str() {
                    Some("complete") => "All samples are complete.",
                    Some("needs_review") => "Nothing to resume. Check /report for missing samples.",
                    _ => "Scheduling enabled.",
                });
            }
            "/report" => self.dispatch(Work::Report(self.run_id(args)?))?,
            "/setup" => {
                ensure!(args.is_empty(), "use /setup to check local agents");
                self.open_setup()?;
            }
            "/agents" => {
                self.selected = self.agent;
                self.sheet = Some(Sheet::Agents);
            }
            "/theme" if args.is_empty() => {
                self.sheet = Some(Sheet::Picker(picker::Picker::appearance(self.theme.mode)));
            }
            "/theme" => {
                self.theme.mode = theme::Mode::parse(args)
                    .context("use /theme dark, /theme light or /theme mono")?;
            }
            "/refresh" => self.dispatch(Work::Refresh)?,
            "/usage" => {
                let (mut lines, tokens, turns) = usage(&self.dev, &self.fleet)?;
                lines.push(String::new());
                lines.push(format!(
                    "{tokens} recorded tokens   ·   {turns} usage records"
                ));
                lines.push("Unknown means no current quota data. The CLI may still be usable.".into());
                lines.push("Use /refresh for a read-only Codex quota update.".into());
                self.page("Usage", lines);
            }
            "/drafts" => self.dispatch(Work::Drafts(args.into()))?,
            "/draft" => {
                let (language, goal) = args
                    .split_once(char::is_whitespace)
                    .context("use /draft python or /draft sh followed by a goal")?;
                ensure!(matches!(language, "python" | "sh"), "use python or sh");
                let (agents, goal) = self.agents(goal)?;
                ensure!(
                    !agents.iter().any(|n| n.contains('@')),
                    "drafting uses local CLIs only"
                );
                self.sheet = Some(Sheet::Confirm(
                    "Ask Pilot to draft a script?".into(),
                    vec![
                        goal.clone(),
                        format!(
                            "Language   {language}   ·   {}   ·   at most one launch each",
                            self.agent_labels(&agents)
                        ),
                        "Send the goal to a local CLI. Token cost unknown.".into(),
                        "Review the saved source before granting access. No job will start.".into(),
                    ],
                    Work::Draft(language.into(), goal, agents),
                ));
            }
            "/analyze" | "/followup" => {
                ensure!(!args.is_empty(), "use /analyze QUESTION");
                let id = self.run_id("")?;
                let (agents, question) = self.agents(args)?;
                let labels = self.agent_labels(&agents);
                let mut lines = vec![
                    question.clone(),
                    String::new(),
                    format!("Run {id}   ·   {}   ·   at most one launch each", labels),
                ];
                if agents.iter().any(|n| n.contains('@')) {
                    lines.push("Remote CLIs get the question, sample counts and verified group statistics including parameters. No raw files.".into());
                }
                if agents.iter().any(|n| !n.contains('@')) {
                    lines.push("Local CLIs get the record and verified measurements or small result files.".into());
                }
                lines.push("Token cost unknown. Running jobs are unaffected.".into());
                let prior = if cmd == "/followup" {
                    let excerpt = Runs::open(self.dev.home())?.excerpt(&id)?;
                    lines.extend([String::new(),
                        "Also send this excerpt to the selected CLIs, including any remote candidates.".into(),
                        "Review for sensitive data. Private notes are excluded.".into(),
                        format!("Previous question   {}",excerpt.question),
                        format!("Previous summary   {}",excerpt.summary)]);
                    Some(excerpt)
                } else {
                    None
                };
                self.sheet = Some(Sheet::Confirm(
                    "Ask Pilot about this run?".into(),
                    lines,
                    Work::Analyze(id, question, agents, prior),
                ));
            }
            _ if cmd.starts_with('/') => bail!("unknown command, see /help"),
            _ if cmd.starts_with("@mission-") && args.is_empty() => {
                self.focus(self.run_id(cmd)?)?;
                self.note("");
            }
            _ => {
                let (agents, input) = self.agents(&input)?;
                let mut details = vec![
                    input.clone(),
                    String::new(),
                    format!(
                        "Eligible CLIs   {}   ·   at most one attempt each",
                        self.agent_labels(&agents)
                    ),
                    "Share the goal and available grant names, parameters and platform details."
                        .into(),
                    "Token cost unknown. Review the plan before any work starts.".into(),
                    "Use /run for a script-only experiment.".into(),
                ];
                if agents.iter().any(|agent| agent.contains('@')) {
                    details.push("Remote planning needs its own grant. Share only one mission's program choices and output names. No raw files.".into());
                } else {
                    details.push("When no programs are approved, draft a new script using the selected device capabilities. Review before sharing.".into());
                }
                self.sheet = Some(Sheet::Confirm(
                    "Ask Pilot for a plan?".into(),
                    details,
                    Work::Goal(input, agents),
                ));
            }
        }
        self.refresh()?;
        Ok(false)
    }

    fn decide_pairing(&mut self, peer: String, accept: bool) -> Result<()> {
        self.dev.approve(peer.parse()?, accept)?;
        self.note(if accept {
            "Approved. Waiting for the device to join. No execution rights granted."
        } else {
            "Request declined."
        });
        self.approving = accept.then_some(peer);
        Ok(())
    }

    fn key(&mut self, k: KeyEvent) -> Result<bool> {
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
        if k.code == Esc && self.sheet.is_none() && !self.editor.open() && self.stop_checking() {
            self.note("Stopped checking. Use /sent to resume. No job started.");
            return Ok(false);
        }
        if let Some(sheet) = self.sheet.take() {
            let pressed = k.kind == KeyEventKind::Press
                && k.modifiers.difference(KeyModifiers::SHIFT).is_empty();
            let reviewed = std::mem::take(&mut self.review_end_visible);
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
                (Sheet::Fleet(Some(peer)), Up | Down) => {
                    let pending = &self.snapshot.pending;
                    let index = pending
                        .iter()
                        .position(|id| id == peer)
                        .context("Request closed. Reopen /fleet.")?;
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
                (Sheet::SetupReview(_), Char('y' | 'Y')) if pressed && reviewed => {
                    if let Sheet::SetupReview(request) = sheet {
                        self.setup.approved = Some(request);
                    }
                }
                (Sheet::Agents, Up | Down) => {
                    self.selected =
                        (self.selected + if k.code == Up { 2 } else { 1 }) % AGENTS.len();
                    self.sheet = Some(sheet);
                }
                (Sheet::Agents, Enter) => self.select_agent(self.selected)?,
                (Sheet::Invitation(pair), Char('c' | 'C'))
                    if pressed && self.task.is_none() && !pair.expired() =>
                {
                    self.dispatch(Work::CopyInvitation(pair.text.clone()))?;
                    self.sheet = Some(sheet);
                }
                (Sheet::Plan(..) | Sheet::Confirm(..), Char('y' | 'Y')) if pressed && reviewed => {
                    let work = match sheet {
                        Sheet::Plan(plan, _) => Work::Start(plan),
                        Sheet::Confirm(_, _, w) => w,
                        _ => unreachable!(),
                    };
                    self.dispatch(work)?;
                }
                (
                    Sheet::Page(..)
                    | Sheet::Fleet(None)
                    | Sheet::Invitation(_)
                    | Sheet::Reader(..)
                    | Sheet::Task,
                    Enter,
                ) => {}
                _ => {
                    self.scroll = match k.code {
                        Up => self.scroll.saturating_sub(1),
                        Down => self.scroll.saturating_add(1),
                        PageDown => self.scroll.saturating_add(8),
                        PageUp => self.scroll.saturating_sub(8),
                        Home => 0,
                        End => usize::MAX,
                        _ => self.scroll,
                    };
                    self.sheet = Some(sheet);
                }
            }
            return Ok(false);
        }
        if matches!(k.code, Down | Enter)
            && k.kind == KeyEventKind::Press
            && k.modifiers.is_empty()
            && self.idle()
        {
            self.sheet = Some(Sheet::Picker(picker::Picker::actions(self)));
            return Ok(false);
        }
        if k.code == BackTab
            && self.current.is_some()
            && !self.editor.open()
            && !self.editor.text.starts_with('/')
        {
            self.compose = match self.compose {
                Compose::Plan => Compose::Analyze,
                Compose::Analyze if self.chat.as_ref().is_some_and(|c| c.has_reply) => {
                    Compose::FollowUp
                }
                _ => Compose::Plan,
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

pub fn run() -> Result<()> {
    ensure!(
        io::stdout().is_terminal() && io::stdin().is_terminal(),
        "interactive terminal required. Use sundancer --help for CLI commands."
    );
    let home = jobs::home()?;
    let mut app = Live::new(Device::open(&home)?)?;
    app.theme = theme::Theme::detect();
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
                println!("\nSundancer will resume when the command exits.");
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
                let active = app.snapshot.summary.as_ref().is_some_and(|s| s.pending > 0)
                    || app.direct.as_ref().is_some_and(direct::Activity::active)
                    || app.waiting.is_some()
                    || !app.snapshot.joining.is_empty()
                    || app.join_wait.is_some()
                    || matches!(
                        app.sheet,
                        Some(Sheet::Fleet(_) | Sheet::Invitation(_) | Sheet::PairRequest(_))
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
                if app.theme.mode != theme::Mode::Mono {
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
                Event::Paste(s) if !app.too_small && app.sheet.is_none() => {
                    if let Err(e) = app.editor.paste(&s) {
                        app.failed(e);
                    }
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
