//! Discover executables on startup without running them. Only an explicit
//! /setup checks CLI status. Every change requires review and confirmation.
use super::{Live, Runs, Sheet};
use crate::{
    agents::{Agent, executable, find},
    integration::Plan,
};
use anyhow::{Result, ensure};
use std::{
    env,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    sync::mpsc,
    thread,
    time::Duration,
};
use sundancer_runtime::pilot::without_api_keys;
use tokio::{io::AsyncReadExt, process::Command, time::timeout};

const AGENTS: [Agent; 2] = [Agent::Codex, Agent::Claude];

impl Agent {
    fn status(self) -> &'static [&'static str] {
        match self {
            Self::Codex => &["login", "status"],
            Self::Claude => &["auth", "status"],
        }
    }

    fn login(self) -> &'static [&'static str] {
        match self {
            Self::Codex => &["login"],
            Self::Claude => &["auth", "login"],
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Status {
    Missing,
    Custom,
    Found,
    Checking,
    Ready,
    SignIn,
    Unverified,
    Failed,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Self::Missing => ui_text!("Missing", "未安装"),
            Self::Custom => ui_text!("Custom CLI", "自定义 CLI"),
            Self::Found => ui_text!("Found", "已检测到"),
            Self::Checking => ui_text!("Checking…", "正在检查…"),
            Self::Ready => ui_text!("Signed in", "已登录"),
            Self::SignIn => ui_text!("Sign in", "请登录"),
            Self::Unverified => ui_text!("Check login", "检查登录状态"),
            Self::Failed => ui_text!("Check failed", "检查失败"),
        }
    }
}

#[derive(Clone)]
struct Tool {
    agent: Agent,
    path: Option<PathBuf>,
    custom: bool,
    status: Status,
    version: Option<String>,
}

impl Tool {
    fn connection_path(&self) -> Option<&Path> {
        if self.custom || self.status == Status::Checking {
            return None;
        }
        self.path.as_deref()
    }

    fn detect(agent: Agent, path: &OsStr, custom: Option<&OsStr>) -> Self {
        let bin = find(path, custom.unwrap_or_else(|| OsStr::new(agent.bin())));
        let status = match (&bin, custom) {
            (None, _) => Status::Missing,
            (_, Some(_)) => Status::Custom,
            _ => Status::Found,
        };
        Self {
            agent,
            path: bin,
            custom: custom.is_some(),
            status,
            version: None,
        }
    }

    async fn probe(&mut self, home: &Path) {
        let Some(path) = &self.path else { return };
        if self.custom {
            return;
        }
        let mut cmd = Command::new(path);
        without_api_keys(&mut cmd)
            .current_dir(home)
            .kill_on_drop(true)
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        // Take a small, printable version number only. Account details and
        // diagnostic text must never be rendered or copied to the chat.
        let version = async {
            let mut child = cmd.arg("--version").stdout(Stdio::piped()).spawn().ok()?;
            let mut out = Vec::new();
            child
                .stdout
                .take()?
                .take(512)
                .read_to_end(&mut out)
                .await
                .ok()?;
            if !child.wait().await.ok()?.success() {
                return None;
            }
            version_number(&out)
        };
        self.version = timeout(Duration::from_secs(4), version)
            .await
            .ok()
            .flatten();
        if self.version.is_none() {
            self.status = Status::Failed;
            return;
        }
        let mut status = Command::new(path);
        without_api_keys(&mut status)
            .args(self.agent.status())
            .current_dir(home)
            .kill_on_drop(true)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        self.status = match timeout(Duration::from_secs(6), status.status()).await {
            Ok(Ok(code)) if code.success() => Status::Ready,
            Ok(Ok(code)) if code.code() == Some(1) => Status::SignIn,
            _ => Status::Unverified,
        };
    }
}

fn version_number(text: &[u8]) -> Option<String> {
    String::from_utf8_lossy(text)
        .split_ascii_whitespace()
        .map(|s| s.trim_start_matches('v'))
        .find(|s| {
            s.len() <= 24
                && s.split('.').count() == 3
                && s.split('.')
                    .all(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
        })
        .map(str::to_owned)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Manager {
    Brew,
    Npm,
}

impl Manager {
    fn install(self, agent: Agent) -> &'static [&'static str] {
        match (self, agent) {
            (Self::Brew, Agent::Codex) => &["install", "--cask", "codex"],
            (Self::Brew, Agent::Claude) => &["install", "--cask", "claude-code"],
            (Self::Npm, Agent::Codex) => &["install", "--global", "@openai/codex"],
            (Self::Npm, Agent::Claude) => {
                &["install", "--global", "@anthropic-ai/claude-code@latest"]
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Request {
    agent: Agent,
    program: PathBuf,
    args: &'static [&'static str],
    install: bool,
    target: (PathBuf, u64, std::time::SystemTime),
}

impl Request {
    fn new(
        agent: Agent,
        program: &Path,
        args: &'static [&'static str],
        install: bool,
    ) -> Option<Self> {
        let meta = fs::metadata(program).ok()?;
        Some(Self {
            agent,
            program: program.to_owned(),
            args,
            install,
            target: (
                program.canonicalize().ok()?,
                meta.len(),
                meta.modified().ok()?,
            ),
        })
    }

    fn review(&self) -> (String, Vec<String>, &'static str) {
        let (action, impact, hint) = if self.install {
            (
                ui_text!("Install", "安装"),
                ui_text!(
                    "This downloads and installs software globally using your package manager. Package scripts may run.",
                    "将使用包管理器下载并全局安装软件。安装过程中可能运行包内脚本。"
                ),
                ui_text!("Y Install   Esc Back", "Y 安装   Esc 返回"),
            )
        } else {
            (
                ui_text!("Sign in to", "登录"),
                ui_text!(
                    "This opens the agent's own login flow in your terminal or browser. Enter credentials only there.",
                    "将在终端或浏览器中打开 Agent 自己的登录流程。请只在那里输入凭据。"
                ),
                ui_text!("Y Sign in   Esc Back", "Y 登录   Esc 返回"),
            )
        };
        let program = self
            .program
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        (
            format!("{action} {}", self.agent.name()),
            vec![
                format!("{} {}", program, self.args.join(" ")),
                ui_format!("Executable   {}", "可执行文件   {}", self.program.display()),
                String::new(),
                impact.into(),
                ui_text!(
                    "Only on this device. No model request or task will be sent.",
                    "只在本机操作。不会发送模型请求或任务。"
                )
                .into(),
            ],
            hint,
        )
    }
}

pub(super) enum Action {
    Command(Request),
    Connect(Box<Plan>),
}

impl Action {
    pub(super) fn review(&self) -> (String, Vec<String>, &'static str) {
        match self {
            Self::Command(req) => req.review(),
            Self::Connect(plan) => plan.review(),
        }
    }
}

pub(super) struct Setup {
    tools: [Tool; 2],
    manager: Option<(Manager, PathBuf)>,
    pending: Option<mpsc::Receiver<[Tool; 2]>>,
    pub(super) approved: Option<Action>,
    outcome: Option<(Agent, String)>,
}

impl Setup {
    pub(super) fn detect() -> Self {
        let path = env::var_os("PATH").unwrap_or_default();
        let tools = AGENTS
            .map(|agent| Tool::detect(agent, &path, env::var_os(agent.override_key()).as_deref()));
        let manager = if cfg!(target_os = "macos") {
            find(&path, OsStr::new("brew")).map(|bin| (Manager::Brew, bin))
        } else {
            None
        }
        .or_else(|| find(&path, OsStr::new("npm")).map(|bin| (Manager::Npm, bin)));
        Self {
            tools,
            manager,
            pending: None,
            approved: None,
            outcome: None,
        }
    }

    pub(super) fn summary(&self) -> String {
        let [a, b] = &self.tools;
        format!(
            "Codex {}   ·   Claude {}",
            a.status.label(),
            b.status.label()
        )
    }

    pub(super) fn agent_label(&self, index: usize) -> String {
        let tool = &self.tools[index];
        ui_format!(
            "{}   ·   {} on this device",
            "{}   ·   本机状态为 {}",
            tool.agent.name(),
            tool.status.label()
        )
    }

    pub(super) fn checking(&self) -> bool {
        self.pending.is_some()
    }

    fn scan(&mut self, home: &Path) {
        if self.checking() {
            return;
        }
        *self = Self::detect();
        for tool in &mut self.tools {
            if tool.status == Status::Found {
                tool.status = Status::Checking;
            }
        }
        if !self.tools.iter().any(|t| t.status == Status::Checking) {
            return;
        }
        let [mut codex, mut claude] = self.tools.clone();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let home = home.to_owned();
        thread::spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            rt.block_on(async {
                tokio::join!(codex.probe(&home), claude.probe(&home));
            });
            let _ = tx.send([codex, claude]);
        });
    }

    pub(super) fn poll(&mut self) -> bool {
        let Some(rx) = &self.pending else {
            return false;
        };
        match rx.try_recv() {
            Ok(tools) => self.tools = tools,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => {
                for tool in &mut self.tools {
                    if tool.status == Status::Checking {
                        tool.status = Status::Failed;
                    }
                }
            }
        }
        self.pending = None;
        true
    }

    fn request(&self, selected: usize) -> Option<Request> {
        let tool = self.tools.get(selected)?;
        if self.checking() || tool.custom {
            return None;
        }
        let agent = tool.agent;
        match tool.status {
            Status::Missing => {
                let (manager, program) = self.manager.as_ref()?;
                Request::new(agent, program, manager.install(agent), true)
            }
            Status::SignIn | Status::Unverified => {
                Request::new(agent, tool.path.as_deref()?, agent.login(), false)
            }
            _ => None,
        }
    }

    pub(super) fn lines(&self, selected: usize, width: usize) -> Vec<String> {
        let compact = width < 48;
        let mut rows: Vec<String> = self
            .tools
            .iter()
            .map(|tool| {
                let label = format!("{:<11}  {}", tool.agent.name(), tool.status.label());
                match &tool.version {
                    Some(v) if !compact => format!("{label:<29}  {v}"),
                    _ => label,
                }
            })
            .collect();
        let tool = &self.tools[selected];
        let prompt = if self.checking() {
            ui_text!(
                "Checking versions and sign-in status…",
                "正在检查版本和登录状态…"
            )
            .to_owned()
        } else if tool.custom {
            ui_format!(
                "Check {} in your shell. Custom commands are never probed or replaced.",
                "请在终端中检查 {}。不会探测或替换自定义命令。",
                tool.agent.override_key()
            )
        } else if tool.status == Status::Ready && compact {
            ui_text!("Enter   Use as default", "Enter   设为默认").into()
        } else if tool.status == Status::Ready {
            ui_format!(
                "Enter   Use {} as the master agent",
                "Enter   将 {} 设为主 Agent",
                tool.agent.name()
            )
        } else if let Some(req) = self.request(selected) {
            if req.install {
                let manager = if req.args.contains(&"--cask") {
                    "Homebrew"
                } else {
                    "npm"
                };
                if compact {
                    ui_format!(
                        "Enter   Install via {manager}…",
                        "Enter   使用 {manager} 安装…"
                    )
                } else {
                    ui_format!(
                        "Enter   Review installation with {manager}",
                        "Enter   审阅通过 {manager} 安装的操作"
                    )
                }
            } else {
                ui_text!("Enter   Review sign-in", "Enter   审阅登录操作").into()
            }
        } else if tool.status == Status::Missing {
            ui_text!(
                "Install npm with Node.js, then restart Sundancer. Or install the CLI yourself.",
                "请随 Node.js 安装 npm，然后重新启动 Sundancer。也可以自行安装 CLI。"
            )
            .into()
        } else {
            ui_format!(
                "Check {} --version in your shell, then press R.",
                "请在终端中检查 {} --version，再按 R。",
                tool.agent.bin()
            )
        };
        rows.push(String::new());
        if let Some((agent, outcome)) = &self.outcome
            && *agent == tool.agent
        {
            rows.push(outcome.clone());
        }
        rows.push(prompt);
        if tool.connection_path().is_some() {
            rows.push(if compact {
                ui_text!(
                    "I Full   O Read-only   U Remove",
                    "I 完整   O 只读   U 移除"
                )
                .into()
            } else {
                ui_text!(
                    "I   Install Skill + MCP (full)   O   Read-only MCP   U   Remove",
                    "I   安装 Skill + MCP（完整）   O   只读 MCP   U   移除"
                )
                .into()
            });
        }
        if compact && let Some(version) = &tool.version {
            rows.push(ui_format!("Version   {version}", "版本   {version}"));
        }
        if let Some(path) = &tool.path {
            rows.push(ui_format!("CLI   {}", "CLI   {}", path.display()));
        }
        rows.push(String::new());
        rows.push(
            ui_text!(
                "Agents are optional. Local tasks work without either CLI.",
                "Agent 为可选项。未安装这两个 CLI 时也可以运行本地任务。"
            )
            .into(),
        );
        rows.push(
            ui_text!(
                "Login and quota are separate. See /usage for reported limits.",
                "登录状态和额度独立显示。用 /usage 查看已上报的额度。"
            )
            .into(),
        );
        rows
    }
}

impl Live {
    pub(super) fn open_setup(&mut self) -> Result<()> {
        ensure!(
            self.task.is_none(),
            ui_text!(
                "finish the current request before setup",
                "请先等待当前请求完成，再打开设置"
            )
        );
        self.selected = self.agent.saturating_sub(1);
        self.rescan();
        Ok(())
    }

    pub(super) fn rescan(&mut self) {
        self.setup.scan(self.dev.home());
        self.sheet = Some(Sheet::Setup);
        self.scroll = 0;
        self.review_end_visible = false;
    }

    pub(super) fn choose_setup(&mut self) -> Result<()> {
        self.scroll = 0;
        if let Some(request) = self.setup.request(self.selected) {
            self.sheet = Some(Sheet::SetupReview(Action::Command(request)));
        } else if self.setup.tools[self.selected].status == Status::Ready {
            self.select_agent(self.selected + 1)?;
        } else {
            self.sheet = Some(Sheet::Setup);
        }
        Ok(())
    }

    pub(super) fn review_connection(&mut self, read_only: bool, remove: bool) {
        let tool = &self.setup.tools[self.selected];
        self.sheet = Some(Sheet::Setup);
        let Some(program) = tool.connection_path() else {
            return;
        };
        match Plan::new(tool.agent, program, self.dev.home(), read_only)
            .and_then(|plan| if remove { plan.removal() } else { Ok(plan) })
        {
            Ok(plan) => self.sheet = Some(Sheet::SetupReview(Action::Connect(Box::new(plan)))),
            Err(e) => {
                self.setup.outcome = Some((
                    tool.agent,
                    ui_format!("Connection failed. {e}", "连接失败。{e}"),
                ))
            }
        }
    }

    pub(super) fn select_agent(&mut self, index: usize) -> Result<()> {
        Runs::open(self.dev.home())?.select_agent(["auto", "codex", "claude"][index])?;
        self.agent = index;
        self.note(format!("Pilot   ·   {}", super::AGENTS[index]));
        Ok(())
    }

    pub(super) fn finish_setup(&mut self, action: Action) {
        match action {
            Action::Command(req) => self.finish_command(req),
            Action::Connect(plan) => {
                let agent = self.setup.tools[self.selected].agent;
                println!(
                    "{}",
                    ui_format!(
                        "Updating Sundancer settings for {}…",
                        "正在更新 {} 的 Sundancer 设置…",
                        agent.name()
                    )
                );
                let message = match plan.apply() {
                    Ok(()) if plan.removing() => {
                        ui_format!(
                            "Managed installation removed. Restart {}.",
                            "已移除托管安装。请重启 {}。",
                            agent.name()
                        )
                    }
                    Ok(()) => ui_format!(
                        "Skill and MCP ready. Start a new {} session.",
                        "Skill 和 MCP 已就绪。请开始新的 {} 会话。",
                        agent.name()
                    ),
                    Err(e) => ui_format!("Connection failed. {e}", "连接失败。{e}"),
                };
                self.setup.outcome = Some((agent, message));
                self.scroll = 0;
                self.sheet = Some(Sheet::Setup);
            }
        }
    }

    // The vendor owns the terminal during interactive authentication. Do not
    // capture its output, accept credentials in the editor, or use a shell.
    fn finish_command(&mut self, req: Request) {
        let valid =
            self.setup.request(self.selected).as_ref() == Some(&req) && executable(&req.program);
        let result = valid.then(|| -> std::io::Result<_> {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            rt.block_on(async {
                // While raw mode is off, Ctrl+C should cancel the foreground
                // program and return to setup, not kill the whole workspace.
                #[cfg(unix)]
                let _interrupt =
                    tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;
                without_api_keys(&mut Command::new(&req.program))
                    .args(req.args)
                    .current_dir(self.dev.home())
                    .status()
                    .await
            })
        });
        self.rescan();
        let message = match result {
            Some(Ok(status)) if status.success() && req.install => {
                if self.setup.tools[self.selected].path.is_some() {
                    ui_text!(
                        "Installed. Review sign-in separately.",
                        "已安装。请另行确认登录。"
                    )
                } else {
                    ui_text!(
                        "Installed, but not on PATH. Restart from a new shell.",
                        "已安装，但未加入 PATH。请从新终端启动。"
                    )
                }
            }
            Some(Ok(status)) if status.success() => {
                ui_text!("Login command finished.", "登录命令已结束。")
            }
            Some(_) => ui_text!(
                "Command failed or cancelled. Check terminal output and retry.",
                "命令失败或已取消。请检查终端输出后重试。"
            ),
            None => ui_text!(
                "Command changed. Review it again.",
                "命令已变更。请重新审阅。"
            ),
        };
        self.setup.outcome = Some((req.agent, message.into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn version_output_keeps_only_the_number() {
        assert_eq!(
            version_number(b"codex-cli 0.166.0\n").as_deref(),
            Some("0.166.0")
        );
        assert_eq!(
            version_number(b"2.1.5 (Claude Code)\n").as_deref(),
            Some("2.1.5")
        );
        assert_eq!(
            version_number(b"user@example.org \x1b[31m1.2.3 invalid"),
            None
        );
        assert_eq!(version_number(b"42.1.1.3"), None);
    }

    #[tokio::test]
    async fn discover_executables_without_invoking_custom_wrappers() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().as_os_str();
        let bin = dir.path().join("codex");
        fs::write(&bin, "#!/bin/sh\necho called > unexpected\n")?;
        assert_eq!(
            Tool::detect(Agent::Codex, path, None).status,
            Status::Missing
        );
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o700))?;
        assert_eq!(Tool::detect(Agent::Codex, path, None).status, Status::Found);
        let mut custom = Tool::detect(Agent::Codex, path, Some(bin.as_os_str()));
        custom.probe(dir.path()).await;
        assert_eq!(custom.status, Status::Custom);
        assert!(custom.connection_path().is_none());
        assert!(!dir.path().join("unexpected").exists());
        assert!(find(OsStr::new(".:relative"), OsStr::new("codex")).is_none());
        assert!(find(path, OsStr::new("../codex")).is_none());
        Ok(())
    }

    #[test]
    fn requests_are_fixed_to_the_reviewed_program_and_agent() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let bin = dir.path().join("npm");
        fs::write(&bin, "#!/bin/sh\nexit 1\n")?;
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o700))?;
        let mut setup = Setup {
            tools: AGENTS.map(|agent| Tool::detect(agent, dir.path().as_os_str(), None)),
            manager: None,
            pending: None,
            approved: None,
            outcome: None,
        };
        assert!(setup.request(0).is_none());
        setup.manager = Some((Manager::Npm, bin.clone()));
        let request = setup.request(0).unwrap();
        assert_eq!(request.args, ["install", "--global", "@openai/codex"]);
        assert_eq!(
            setup.request(1).unwrap().args,
            ["install", "--global", "@anthropic-ai/claude-code@latest"]
        );
        assert_eq!(
            Manager::Brew.install(Agent::Claude),
            ["install", "--cask", "claude-code"]
        );
        assert_eq!(
            Manager::Brew.install(Agent::Codex),
            ["install", "--cask", "codex"]
        );
        fs::write(&bin, "#!/bin/sh\necho changed\n")?;
        assert_ne!(setup.request(0).as_ref(), Some(&request));
        setup.tools[0].custom = true;
        assert!(setup.request(0).is_none());
        assert_eq!(Agent::Claude.login(), ["auth", "login"]);
        assert_eq!(Agent::Codex.login(), ["login"]);
        Ok(())
    }
}
