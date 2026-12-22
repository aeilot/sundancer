//! Real terminal. Only an explicit planner/analysis action may invoke Pilot.
mod actions;
mod alerts;
mod availability;
mod clipboard;
mod containers;
mod conversation;
mod device;
mod diagnostics;
mod direct;
mod editor;
mod files;
mod grants;
mod language;
mod models;
mod nearby;
mod picker;
mod pipelines;
mod reader;
mod render;
mod request;
mod setup;
mod share;
mod stream;
mod theme;
mod workspace;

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
    Analyze,
    FollowUp,
}

impl Compose {
    fn label(self) -> &'static str {
        match self {
            Self::Chat => ui_text!("Chat", "对话"),
            Self::Plan => ui_text!("Plan", "方案"),
            Self::Analyze => ui_text!("Analyze results", "分析结果"),
            Self::FollowUp => ui_text!("Follow up", "追问"),
        }
    }
}

enum Work {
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
    Started(String, String),
    Grant(Box<sundancer_runtime::GrantPreview>),
    Plan(Box<Plan>, Vec<String>),
    Page(String, Vec<String>),
    Analysis(Value),
    Task(Value),
    Picker(picker::Picker),
    Invitation(String),
    Nearby { manual_only: bool },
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
        matches!(
            self,
            Self::Confirm(..) | Self::Plan(..) | Self::PairRequest(_) | Self::SetupReview(_)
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
    dev: Device,
    fleet: Fleet,
    editor: Editor,
    compose: Compose,
    current: Option<String>,
    thread: Option<String>,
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
    review_end_visible: bool,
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
                (Some(p), false) => ui_format!("{:.1}% left", "剩余 {:.1}%", 100. - p),
                _ => ui_text!("unknown", "未知").into(),
            };
            let reset = match w.resets_ms {
                Some(_) if stale => ui_text!("expired", "已过期").into(),
                Some(t) => ui_format!("reset in {}m", "{} 分钟后重置", (t - now + 59_999) / 60_000),
                None => ui_text!("reset unknown", "重置时间未知").into(),
            };
            lines.push(format!("  {}  {left}  {reset}", w.window));
        }
    }
    let requests = quota.requests(None)?;
    if requests.attempts > 0 {
        lines.push(ui_format!(
            "{} agent requests   ·   {} with usage   ·   {} without usage   ·   {} unresolved",
            "共 {} 次 Agent 请求   ·   {} 次有用量   ·   {} 次无用量   ·   {} 次状态未明",
            requests.attempts,
            requests.reported,
            requests.unreported,
            requests.unresolved
        ));
        if requests.unreported + requests.unresolved > 0 {
            lines.push(
                ui_text!(
                    "Token totals exclude missing reports. Cost is unknown.",
                    "Token 总数未计入缺失报告。成本未知。"
                )
                .into(),
            );
        }
        for item in quota.unresolved()? {
            if let Some((_, peer)) = item.agent.split_once('@') {
                lines.push(ui_format!(
                    "Check   sundancer agent result --from {peer} --id {}",
                    "检查   sundancer agent result --from {peer} --id {}",
                    item.id
                ));
            } else {
                lines.push(ui_format!(
                    "Unresolved   {}   {}",
                    "状态未明   {}   {}",
                    item.agent,
                    item.id
                ));
            }
        }
    }
    for (name, counts) in quota.by_agent()? {
        lines.push(ui_format!(
            "{}   ·   {} tokens",
            "{}   ·   {} 个 Token",
            agent_label(&name),
            counts.total()
        ));
        lines.push(ui_format!(
            "  {} in   {} out   {} cached   {} cache writes",
            "  输入 {}   输出 {}   已缓存 {}   写入缓存 {}",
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
        let (current, preference) = Runs::open(dev.home())?.focus()?;
        let thread = sundancer_runtime::conversation::Conversation::focus(dev.home())?;
        let current = if thread.is_some() { None } else { current };
        let agent = models::preference(dev.home(), &preference);
        let workspace = sundancer_runtime::conversation::Workspace::open(
            dev.home(),
            &std::env::current_dir()?,
        )?;
        let thread = thread.filter(|m| !m.starts_with("project-") || m == &workspace.mission());
        let mut app = Self {
            workspace,
            execution: None,
            consent: None,
            dev,
            fleet: Fleet::default(),
            editor: Editor::default(),
            compose: Compose::Chat,
            current,
            thread,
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
            review_end_visible: false,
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
            && !self.fleet.members.contains_key(direct.field("device"))
        {
            self.direct = None;
            if matches!(self.sheet, Some(Sheet::Task)) {
                self.sheet = None;
            }
        }
        let missions = runs.missions()?;
        if self.current.is_none() && self.thread.is_none() {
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
                self.note(ui_text!(
                    "Request closed. Use /fleet to review the remaining requests.",
                    "申请已关闭。请用 /fleet 审阅剩余申请。"
                ));
            }
            _ => {}
        }
        if let Some(peer) = &self.approving {
            if self.fleet.members.contains_key(peer) {
                self.paired(peer.clone());
                self.note(ui_text!(
                    "Approved. Device paired. No execution rights granted.",
                    "已批准并完成配对。未授予执行权限。"
                ));
            } else if !joining.contains(peer) {
                self.note(ui_text!(
                    "Invitation closed. Check membership in /fleet.",
                    "邀请已关闭。请在 /fleet 中检查成员。"
                ));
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
                ui_text!("Device · this machine", "设备 · 本机")
            } else {
                ui_text!("Device · paired", "设备 · 已配对")
            };
            refs.push(OptionRow::reference(
                name,
                format!("{role} · {}", &id[..8]),
                MentionKind::Device,
            ));
        }
        refs.push(OptionRow::reference(
            "all",
            ui_text!(
                "All paired devices and this machine",
                "本机和所有已配对的设备"
            ),
            MentionKind::Device,
        ));
        for name in sundancer_runtime::pilot::LOCAL_AGENTS {
            let current = crate::models::label(self.dev.home(), name);
            refs.push(OptionRow::reference(
                name,
                ui_format!("Agent · → Models · {current}", "Agent · → 模型 · {current}"),
                MentionKind::Agent,
            ));
        }
        for (id, name) in &self.fleet.members {
            if id != &self.dev.id().to_string() {
                for agent in ["codex", "claude"] {
                    refs.push(OptionRow::reference(
                        format!("{name}/{agent}"),
                        ui_text!(
                            "Remote CLI · needs a grant for this decision",
                            "远程 CLI · 需要针对此操作的授权"
                        ),
                        MentionKind::Agent,
                    ));
                }
            }
        }
        for (mission, id) in missions {
            refs.push(OptionRow::reference(
                format!("mission-{mission}"),
                ui_format!("Mission · {id}", "项目 · {id}"),
                MentionKind::Mission,
            ));
        }
        self.editor.references = refs;
        self.alerts
            .tick(&self.dev, &s.inbox, self.direct.as_mut(), false)?;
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
                "项目 {mission} 暂无实验"
            ));
        }
        if !args.is_empty() {
            Runs::open(self.dev.home())?.spec(args)?;
            return Ok(args.into());
        }
        self.current.clone().context(ui_text!(
            "no experiment yet, try /run",
            "尚无实验，请尝试 /run"
        ))
    }

    fn focus(&mut self, run: String) -> Result<()> {
        Runs::open(self.dev.home())?.select_run(&run)?;
        sundancer_runtime::conversation::Conversation::select(self.dev.home(), None)?;
        self.thread = None;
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
                "{}   ·   {} / {} 有效   ·   {} 项待处理",
                s.mission,
                s.valid,
                s.tasks,
                s.pending
            ),
            ui_format!(
                "{} attempts   ·   {} retried   ·   {} failed   ·   {} blocked",
                "尝试 {} 次   ·   {} 项已重试   ·   {} 项失败   ·   {} 项受阻",
                s.attempts,
                s.retried,
                s.failed,
                s.blocked
            ),
        ];
        if let Some(q) = s.offline {
            lines.push(ui_format!(
                "{} / {} received by workers",
                "工作节点已接收 {} / {}",
                q.received,
                s.tasks
            ));
        }
        for d in s.devices {
            lines.push(ui_format!(
                "@{}   {} valid   ·   {} active",
                "@{}   {} 有效   ·   {} 活跃",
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
                "控制端已停止。用 /resume {run} 重新连接。"
            ));
        }
        lines.push(
            ui_text!(
                "Last recorded progress   ·   0 model calls",
                "上次记录的进度   ·   不调用模型"
            )
            .into(),
        );
        self.page(
            &ui_format!("Progress   /   {run}", "进度   /   {run}"),
            lines,
        );
        Ok(())
    }

    fn page(&mut self, title: &str, lines: Vec<String>) {
        self.sheet = Some(Sheet::Page(title.into(), lines));
        self.scroll = 0;
    }

    fn dispatch(&mut self, work: Work) -> Result<()> {
        ensure!(
            self.task.is_none(),
            ui_text!("finish the current request first", "请先等待当前请求完成")
        );
        let passive = matches!(&work, Work::Share(share::Action::Check(_, false)));
        let label = match &work {
            Work::File(files::Action::Open(_)) => ui_text!("Verifying file…", "正在校验文件…"),
            Work::File(files::Action::Save(..)) => {
                ui_text!("Downloading and verifying…", "正在下载并校验…")
            }
            Work::Device(..) => ui_text!(
                "Checking worker, programs and recent tasks…",
                "正在检查工作节点、程序和最近任务…"
            ),
            Work::Chat(action) => action.label(),
            Work::Pipeline(action) => action.label(),
            Work::Direct(_) => ui_text!("Contacting task worker…", "正在联系任务所在的工作节点…"),
            Work::Share(action) => action.label(),
            Work::Goal(..) => ui_text!("Planning with Pilot…", "正在使用 Pilot 规划…"),
            Work::Drafts(_) => ui_text!("Opening local drafts…", "正在打开本地草稿…"),
            Work::Draft(..) => ui_text!(
                "Drafting a local script for review…",
                "正在起草本地脚本，稍后请审阅…"
            ),
            Work::Analyze(..) => ui_text!("Analysing verified results…", "正在分析已校验的结果…"),
            Work::Restart(None) => {
                ui_text!("Checking the current worker…", "正在检查当前工作节点…")
            }
            Work::Restart(Some(_)) => {
                ui_text!("Restarting the local worker…", "正在重启本机工作节点…")
            }
            Work::Serve | Work::Explore | Work::Invite(_) => {
                ui_text!("Checking local node…", "正在检查本机节点…")
            }
            Work::CopyNew => ui_text!("Copying invitation…", "正在复制邀请…"),
            Work::JoinNearby(_, expires_ms, stop) => {
                self.join_wait = Some(JoinWait {
                    expires_ms: *expires_ms,
                    stop: Some(stop.clone()),
                });
                ""
            }
            Work::CopyInvitation(_) => ui_text!("Copying invitation…", "正在复制邀请…"),
            Work::Route(..) => ui_text!("Checking the private address…", "正在检查私有地址…"),
            Work::Join(invite, _, stop) => {
                self.join_wait = Some(JoinWait {
                    expires_ms: invite.expires_ms,
                    stop: Some(stop.clone()),
                });
                ""
            }
            Work::Grants | Work::Run(_) => {
                ui_text!("Checking devices and grants…", "正在检查设备和授权…")
            }
            Work::Microvm(_) => ui_text!("Checking BoxLite…", "正在检查 BoxLite…"),
            Work::Docker(_) => ui_text!("Checking Docker…", "正在检查 Docker…"),
            Work::PreviewGrant(_) => ui_text!("Checking the local script…", "正在检查本地脚本…"),
            Work::ApproveGrant(_) | Work::RevokeGrant(_) | Work::Analyst(_) => {
                ui_text!("Saving local permissions…", "正在保存本机权限…")
            }
            Work::Refresh => ui_text!("Reading Codex limits…", "正在读取 Codex 额度…"),
            Work::Report(_) => ui_text!("Verifying result files…", "正在校验结果文件…"),
            Work::Start(_) => ui_text!("Starting background controller…", "正在启动后台控制端…"),
        };
        if !passive {
            self.note(label);
        }
        self.starting = matches!(&work, Work::Direct(req) if req.committing())
            || matches!(&work, Work::Pipeline(action) if action.commits())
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
                            | share::Action::Decline(_)
                    )
            );
        let dev = self.dev.clone();
        let fleet = self.fleet.clone();
        let (tx, rx) = mpsc::channel();
        let (pending, output) = stream::Pending::new(&work);
        self.stream = pending;
        if matches!(work, Work::Chat(conversation::Action::Ask(..))) {
            self.access_hint = None;
        }
        let root = self.workspace.path().to_owned();
        let execution = self.execution.clone();
        let chinese = language::chinese();
        thread::spawn(move || {
            language::set(chinese);
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(anyhow::Error::from)
                .and_then(|runtime| {
                    let run = actions::perform(&dev, &fleet, work, &root, execution);
                    match output {
                        Some(tx) => {
                            runtime.block_on(sundancer_runtime::pilot::progress::observe(tx, run))
                        }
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
            self.review_end_visible = false;
            self.sheet = Some(sheet);
            self.tick_nearby();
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
            Err(mpsc::TryRecvError::Disconnected) => Err(anyhow::anyhow!(ui_text!(
                "background request stopped",
                "后台请求已停止"
            ))),
            Ok(result) => result,
        };
        self.task = None;
        self.stream = None;
        self.join_wait = None;
        let pending_input = self.pending_input.take();
        self.waiting = None;
        self.starting = false;
        self.note("");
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
                self.note(ui_format!("Waiting for {names}   ·   use /review there. Esc to stop checking. Resume with /launch {id}", "正在等待 {names}   ·   请在对方设备上用 /review 审阅。按 Esc 停止检查，用 /launch {id} 继续。"));
                self.waiting = Some((id, Instant::now() + Duration::from_secs(2)));
            }
            Ok(Answer::Started(run, job)) => {
                self.focus(run)?;
                self.note(ui_format!(
                    "Controller   {job}   ·   /jobs",
                    "控制端   {job}   ·   /jobs"
                ));
            }
            Ok(Answer::Grant(preview)) => self
                .deferred
                .push_back(grants::review(&self.fleet, preview)),
            Ok(Answer::Environment(target)) => {
                let name = target
                    .as_ref()
                    .map(|t| format!("{}   {}", t.name(), t.label()))
                    .unwrap_or_else(|| ui_text!("Native", "原生").into());
                let warning = crate::containers::warning(target.as_ref());
                self.execution = target;
                self.note(ui_format!(
                    "New local grants   ·   {name}   ·   {warning}",
                    "新本机授权   ·   {name}   ·   {warning}"
                ));
            }
            Ok(Answer::Message(text)) => self.note(text),
            Ok(Answer::Page(title, lines)) => self.deferred.push_back(Sheet::Page(title, lines)),
            Ok(Answer::Task(receipt)) => {
                let activity = direct::Activity::watch(&self.dev, receipt);
                if self.idle() {
                    self.scroll = 0;
                    self.sheet = Some(Sheet::Task);
                } else {
                    self.note(ui_format!(
                        "Task {}   ·   Tab for status",
                        "任务 {}   ·   按 Tab 查看状态",
                        activity.field("task")
                    ));
                }
                if let Some(previous) = self.direct.replace(activity) {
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
                    self.note(ui_format!(
                        "Analysis ready   ·   /history {id}",
                        "分析完成   ·   /history {id}"
                    ));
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
                        ui_text!("Choose one model per agent", "每个 Agent 请选择一个模型")
                    );
                    selector.to_owned()
                }
                token if token.starts_with('@') && token.contains('/') => {
                    let (alias, agent) = token.split_once('/').expect("agent selector");
                    ensure!(
                        matches!(agent, "claude" | "codex"),
                        ui_text!(
                            "use @device/claude or @device/codex",
                            "请用 @device/claude 或 @device/codex"
                        )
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
            ui_text!(
                "enter a question or experiment goal",
                "请输入问题或实验目标"
            )
        );
        ensure!(
            names.len() <= 8,
            ui_text!("choose up to 8 agents", "最多选择 8 个 Agent")
        );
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
            ui_text!(
                "use /join for a private invitation",
                "请用 /join 输入私密邀请"
            )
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
            if let Some(mission) = self.thread.clone() {
                self.pipelines("/activity", &mission)?;
            } else {
                self.progress("")?;
            }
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
            "/chat" => self.open_thread(args)?,
            "/chats" => self.threads()?,
            "/alerts" => self.show_alerts()?,
            "/plan" | "/dismiss" => self.plan_action(cmd, args)?,
            "/status" | "/activity" if args.is_empty() && self.thread.is_some() => {
                self.pipelines("/activity", &self.thread.clone().unwrap())?
            }
            "/history" if args.is_empty() && self.thread.is_some() => {
                if let Some(chat) = &mut self.chat {
                    chat.jump(false);
                }
                self.note(ui_text!("Mission chat   ·   PgUp/PgDn Read   ·   End Latest", "项目对话   ·   PgUp/PgDn 翻阅   ·   End 最新"));
            }
            "/activity" | "/pipeline" => self.pipelines(cmd, args)?,
            "/task" | "/tasks" | "/cancel" => {
                self.dispatch(Work::Direct(direct::Request::parse(&self.fleet, cmd, args)?))?
            }
            "/mcp" => self.page(
                ui_text!("Connect an MCP client", "连接 MCP 客户端"),
                vec![
                    ui_text!("Use this executable as a local stdio server in a trusted client.", "将本程序作为本地 stdio 服务接入可信客户端。").into(),
                    ui_format!("Command  {}", "命令  {}", std::env::current_exe()?.display()),
                    ui_text!("Arguments  mcp   or   mcp --read-only", "参数  mcp   或   mcp --read-only").into(),
                    format!("SUNDANCER_HOME  {}", self.dev.home().display()),
                    String::new(),
                    ui_text!("Ask the client to call list_devices, then list_programs.", "让客户端先调用 list_devices，再调用 list_programs。").into(),
                    ui_text!("Use /node on a worker, /grants to check access and /tasks @local to inspect work.", "在工作节点上用 /node 启动，用 /grants 查看权限，用 /tasks @local 查看工作。").into(),
                    ui_text!("Full access can spend grant budget. Both modes can return shared data.", "完整访问会消耗授权次数。两种模式均可返回共享数据。").into(),
                ],
            ),
            "/status" => self.progress(args)?,
            "/history" => self.history(args, None)?,
            "/note" => {
                let run = self.run_id("")?;
                Runs::open(self.dev.home())?.note(&run, args)?;
                self.note(ui_text!("Note saved locally. Use /history to read it.", "笔记已保存到本机。用 /history 查看。"));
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
            "/restart" => {ensure!(args.is_empty(),ui_text!("use /restart on the device itself", "请在目标设备本机使用 /restart")); self.dispatch(Work::Restart(None))?;}
            "/node" => self.dispatch(Work::Serve)?,
            "/pair" if args.is_empty() => self.dispatch(Work::Explore)?,
            "/pair" => self.dispatch(Work::Invite(Some(args.parse()?)))?,
            "/route" => {
                let mut fields = args.split_whitespace();
                let name = fields
                    .next()
                    .filter(|p| p.starts_with('@'))
                    .context(ui_text!("use /route @device HOST:PORT", "用法 /route @device HOST:PORT"))?;
                let peer = self.fleet.resolve(name)?;
                ensure!(
                    peer != self.fleet.local,
                    ui_text!("select a paired device, not @local", "请选择已配对的其他设备")
                );
                let address = fields.next().context(ui_text!("use /route @device HOST:PORT", "用法 /route @device HOST:PORT"))?;
                ensure!(fields.next().is_none(), ui_text!("use /route @device HOST:PORT", "用法 /route @device HOST:PORT"));
                self.dispatch(Work::Route(peer, address.into()))?;
            }
            "/join" => {
                let (via, invitation) = if let Some(with_via) = args.strip_prefix("--via ") {
                    let (address, invite) = with_via
                        .trim()
                        .split_once(char::is_whitespace)
                        .context(ui_text!("use /join --via HOST:PORT INVITATION", "用法 /join --via HOST:PORT INVITATION"))?;
                    ensure!(
                        !address.contains("sd1."),
                        ui_text!("enter HOST:PORT before the invitation", "请在邀请前填写 HOST:PORT")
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
                    ui_text!("This invitation belongs to this device. Paste it on the other device.", "这是本机发出的邀请。请粘贴到另一台设备。"));
                self.sheet = Some(Sheet::Confirm(
                    ui_text!("Join this fleet?", "要加入此设备组吗？").into(),
                    vec![
                        ui_text!("Confirm the owner identity on the other device.", "请在另一台设备上核对所有者身份。").into(),
                        invite.owner.clone(),
                        ui_format!("Your ID   {}", "你的 ID   {}", self.dev.id()),
                        via.as_ref().map_or_else(|| ui_text!("Connect directly using the invitation or local discovery.", "使用邀请或局域网发现直接连接。").into(), |v|ui_format!("Private address   {v}   ·   no multicast lookup", "私有地址   {v}   ·   不使用组播查找")),
                        ui_text!("The local worker will start after pairing. No script or model is authorized.", "配对后会启动本机工作节点。不会授予脚本或模型权限。").into(),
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
                    ui_text!("verify the ID in /fleet and enter at least its first 8 characters", "请在 /fleet 中核对 ID，并至少输入前 8 个字符")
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
                    bail!(ui_text!("Approval recorded. Wait for the device to appear as paired in /fleet.", "已记录批准。请等待设备在 /fleet 中显示为已配对。"));
                }
                self.fleet.rename(&self.dev, args)?;
                if self.new_peer.as_ref() == self.fleet.resolve(key).ok().as_ref(){self.new_peer=None;}
                self.note(ui_text!("Device name updated.", "已更新设备名称。"));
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
                        .unwrap_or_else(|| ui_text!("CPU unknown", "CPU 未知").into());
                    lines.push(format!("{}   {}   {cpu}", job.id, job.state));
                }
                if lines.is_empty() {
                    lines.push(ui_text!("No local jobs yet.", "暂无本机作业。").into());
                }
                self.page(ui_text!("Local jobs", "本机作业"), lines);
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
                    ui_text!("try /run compare mib=1..10 x5 --each --expect benchmark.json", "请尝试 /run compare mib=1..10 x5 --each --expect benchmark.json")
                );
                self.dispatch(Work::Run(args.into()))?;
            }
            "/workflows" => {
                let mut lines = Vec::new();
                for w in workflow::list(self.dev.home())? {
                    lines.push(ui_format!("/run {}   v{}   ·   {}   ·   {} devices", "/run {}   v{}   ·   {}   ·   {} 台设备",
                        w.name,
                        w.version,
                        w.spec.mission,
                        w.spec.targets.len()
                    ));
                }
                if lines.is_empty() {
                    lines.push(ui_text!("Use /save NAME while viewing an experiment.", "查看实验时使用 /save NAME。").into());
                }
                self.page(ui_text!("Workflows", "工作流"), lines);
            }
            "/save" => {
                let w = workflow::save(self.dev.home(), args, &self.run_id("")?)?;
                self.note(ui_format!("Saved {} v{}   ·   /run {} to reuse", "已保存 {} v{}   ·   用 /run {} 复用",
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
                self.note(ui_format!("{run} paused. Active work continues.", "{run} 已暂停。当前任务将继续运行。"));
            }
            "/resume" => {
                let run = self.run_id(args)?;
                let response = controller::resume(&self.dev, &run)?;
                self.focus(run)?;
                self.note(match response["state"].as_str() {
                    Some("complete") => ui_text!("All samples are complete.", "所有样本均已完成。"),
                    Some("needs_review") => ui_text!("Nothing to resume. Check /report for missing samples.", "没有可恢复的任务。用 /report 查看缺失的样本。"),
                    _ => ui_text!("Scheduling enabled.", "已启用调度。"),
                });
            }
            "/report" => self.dispatch(Work::Report(self.run_id(args)?))?,
            "/setup" => {
                ensure!(args.is_empty(), ui_text!("use /setup to check local agents", "请用 /setup 检查本机 Agent"));
                self.open_setup()?;
            }
            "/microvm" => self.dispatch(Work::Microvm(args.into()))?,
            "/docker" => self.dispatch(Work::Docker(args.into()))?,
            "/open" => self.open_workspace(args)?,
            "/trust" => match args {
                "" => self.workspace_menu()?,
                "off" => self.trust_workspace(sundancer_runtime::conversation::Trust::Restricted)?,
                "session" => self.trust_workspace(sundancer_runtime::conversation::Trust::Session)?,
                "always" => self.trust_workspace(sundancer_runtime::conversation::Trust::Saved)?,
                _ => bail!("/trust [off|session|always]"),
            },
            "/model" => self.model(args)?,
            "/agents" if !args.is_empty() => self.analysts(args)?,
            "/agents" => {
                self.selected = self.agent;
                self.sheet = Some(Sheet::Agents);
            }
            "/refresh" => self.dispatch(Work::Refresh)?,
            "/usage" => {
                let (mut lines, tokens, turns) = usage(&self.dev, &self.fleet)?;
                lines.push(String::new());
                lines.push(ui_format!("{tokens} recorded tokens   ·   {turns} usage records", "已记录 {tokens} 个 Token   ·   {turns} 条用量记录"
                ));
                lines.push(ui_text!("Unknown means no current quota data. The CLI may still be usable.", "未知表示暂无当前额度数据。CLI 仍可能可用。").into());
                lines.push(ui_text!("Use /refresh for a read-only Codex quota update.", "用 /refresh 只读更新 Codex 额度。").into());
                self.page(ui_text!("Usage", "用量"), lines);
            }
            "/drafts" => self.dispatch(Work::Drafts(args.into()))?,
            "/draft" => {
                let (language, goal) = args
                    .split_once(char::is_whitespace)
                    .context(ui_text!("use /draft LANGUAGE GOAL", "用法为 /draft 语言 目标"))?;
                ensure!(sundancer_runtime::review::Script::named(language).is_some(), ui_text!("use python, sh, bash, javascript or ruby", "请选择 python、sh、bash、javascript 或 ruby"));
                let (agents, goal) = self.agents(goal)?;
                ensure!(
                    !agents.iter().any(|n| n.contains('@')),
                    ui_text!("drafting uses local CLIs only", "生成草稿仅使用本机 CLI")
                );
                self.sheet = Some(Sheet::Confirm(
                    ui_text!("Ask Pilot to draft a script?", "让 Pilot 起草脚本吗？").into(),
                    vec![
                        goal.clone(),
                        ui_format!("Language   {language}   ·   {}   ·   at most one launch each", "脚本语言   {language}   ·   {}   ·   每个最多启动一次",
                            self.agent_labels(&agents)
                        ),
                        ui_text!("Send the goal to a local CLI. Token cost unknown.", "目标将发送至本机 CLI。Token 成本未知。").into(),
                        ui_text!("Review the saved source before granting access. No job will start.", "请在授权前审阅保存的源码。不会启动作业。").into(),
                    ],
                    Work::Draft(language.into(), goal, agents),
                ));
            }
            "/analyze" | "/followup" => {
                ensure!(!args.is_empty(), ui_text!("use /analyze QUESTION", "用法 /analyze QUESTION"));
                let id = self.run_id("")?;
                let (agents, question) = self.agents(args)?;
                let labels = self.agent_labels(&agents);
                let mut lines = vec![
                    question.clone(),
                    String::new(),
                    ui_format!("Run {id}   ·   {}   ·   at most one launch each", "实验 {id}   ·   {}   ·   每个最多启动一次", labels),
                ];
                if agents.iter().any(|n| n.contains('@')) {
                    lines.push(ui_text!("Remote CLIs get the question, sample counts and verified group statistics including parameters. No raw files.", "远程 CLI 将收到问题、样本数和含参数的已校验分组统计信息。不会发送原始文件。").into());
                }
                if agents.iter().any(|n| !n.contains('@')) {
                    lines.push(ui_text!("Local CLIs get the record and verified measurements or small result files.", "本机 CLI 将收到实验记录、已校验的测量值或小型结果文件。").into());
                }
                lines.push(ui_text!("Token cost unknown. Running jobs are unaffected.", "Token 成本未知。不会影响运行中的作业。").into());
                let prior = if cmd == "/followup" {
                    let excerpt = Runs::open(self.dev.home())?.excerpt(&id)?;
                    lines.extend([String::new(),
                        ui_text!("Also send this excerpt to the selected CLIs, including any remote candidates.", "此摘录也将发送给所选 CLI，包括远程候选项。").into(),
                        ui_text!("Review for sensitive data. Private notes are excluded.", "请核对有无敏感信息。私密笔记不会发送。").into(),
                        ui_format!("Previous question   {}", "上次问题   {}",excerpt.question),
                        ui_format!("Previous summary   {}", "上次摘要   {}",excerpt.summary)]);
                    Some(excerpt)
                } else {
                    None
                };
                self.sheet = Some(Sheet::Confirm(
                    ui_text!("Ask Pilot about this run?", "询问 Pilot 关于本次实验的问题吗？").into(),
                    lines,
                    Work::Analyze(id, question, agents, prior),
                ));
            }
            "/matrix" => {
                let (agents, goal) = self.agents(args)?;
                self.matrix_goal(agents, goal);
            }
            _ if cmd.starts_with('/') => bail!(ui_text!("unknown command, see /help", "未知命令，请查看 /help")),
            _ if cmd.starts_with("@mission-") && args.is_empty() => {
                self.focus(self.run_id(cmd)?)?;
                self.note("");
            }
            _ if !input.split_whitespace().any(|word|word.starts_with('@') && word.contains('/') && !local_selector(word)) => {
                let mode = if self.compose == Compose::Plan {
                    sundancer_runtime::conversation::Mode::Plan
                } else { sundancer_runtime::conversation::Mode::Chat };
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
                "可用 CLI   {}   ·   每个最多尝试一次",
                self.agent_labels(&agents)
            ),
            ui_text!(
                "Share the goal and available grant names, parameters and platform details.",
                "将分享目标、可用授权名、参数和平台详情。"
            )
            .into(),
            ui_text!(
                "Token cost unknown. Review the plan before any work starts.",
                "Token 成本未知。开始工作前请先审阅计划。"
            )
            .into(),
            ui_text!(
                "Use /run for a script-only experiment.",
                "只运行脚本实验请用 /run。"
            )
            .into(),
        ];
        if agents.iter().any(|agent| agent.contains('@')) {
            details.push(ui_text!("Remote planning needs its own grant. Share only one mission's program choices and output names. No raw files.", "远程规划需要单独授权。只分享一个项目的程序选项和输出文件名，不发送原始文件。").into());
        } else {
            details.push(
                ui_text!(
                    "Only existing grants can be used. For a new script, choose /design.",
                    "仅使用现有授权。需要新脚本时请选择 /design。"
                )
                .into(),
            );
        }
        self.sheet = Some(Sheet::Confirm(
            ui_text!("Ask Pilot for a plan?", "请求 Pilot 生成计划吗？").into(),
            details,
            Work::Goal(input, agents),
        ));
    }

    fn decide_pairing(&mut self, peer: String, accept: bool) -> Result<()> {
        self.dev.approve(peer.parse()?, accept)?;
        self.note(if accept {
            ui_text!(
                "Approved. Waiting for the device to join. No execution rights granted.",
                "已批准。正在等待设备加入。未授予执行权限。"
            )
        } else {
            ui_text!("Request declined.", "已拒绝申请。")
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
            self.note(ui_text!(
                "Stopped checking. Use /sent to resume. No job started.",
                "已停止检查。用 /sent 继续。未启动作业。"
            ));
            return Ok(false);
        }
        if let Some(sheet) = self.sheet.take() {
            let pressed = k.kind == KeyEventKind::Press
                && k.modifiers.difference(KeyModifiers::SHIFT).is_empty();
            let reviewed = std::mem::take(&mut self.review_end_visible);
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
                    let index = pending.iter().position(|id| id == peer).context(ui_text!(
                        "Request closed. Reopen /fleet.",
                        "申请已关闭。请重新打开 /fleet。"
                    ))?;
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
                (
                    Sheet::Confirm(_, _, Work::Chat(conversation::Action::Ask(_))),
                    Char('a' | 'A'),
                ) if pressed && reviewed => {
                    let Sheet::Confirm(_, _, Work::Chat(conversation::Action::Ask(ask))) = sheet
                    else {
                        unreachable!()
                    };
                    self.consent = Some(ask.consent());
                    self.dispatch(Work::Chat(conversation::Action::Ask(ask)))?;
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
                Compose::Plan if self.current.is_some() => Compose::Analyze,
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

pub fn run() -> Result<()> {
    ensure!(
        io::stdout().is_terminal() && io::stdin().is_terminal(),
        "interactive terminal required. Use sundancer --help for CLI commands."
    );
    let home = jobs::home()?;
    let lang = language::Language::load(&home);
    let mut app = Live::new(Device::open(&home)?)?;
    app.language = lang;
    app.theme = theme::Theme::detect(&home);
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
                    ui_text!(
                        "\nSundancer will resume when the command exits.",
                        "\n命令退出后将返回 Sundancer。"
                    )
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
                    || app.waiting.is_some()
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
