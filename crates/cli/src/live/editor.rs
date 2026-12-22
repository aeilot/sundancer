use crate::{Mention, MentionKind};
use anyhow::{Result, ensure};
use crossterm::event::{KeyCode, KeyCode::*, KeyEvent, KeyModifiers};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

const MAX_INPUT: usize = 16384;

const COMMANDS: &[(&str, &str, &str, bool)] = &[
    (
        "run",
        "Plan an experiment or rerun a workflow",
        "规划实验或重跑工作流",
        true,
    ),
    (
        "chat",
        "Open a mission conversation or use off to leave",
        "打开项目对话，用 off 退出",
        true,
    ),
    (
        "chats",
        "Switch mission chats and find pending plans",
        "切换对话，查看待审批计划",
        false,
    ),
    (
        "plan",
        "Review a proposal in mission chat",
        "审阅当前对话中的计划",
        false,
    ),
    (
        "dismiss",
        "Decline a pending chat proposal",
        "拒绝待审批的计划",
        false,
    ),
    (
        "task",
        "Review a direct task on one device",
        "在单台设备上审阅任务",
        true,
    ),
    (
        "tasks",
        "Inspect direct tasks and outputs",
        "查看单个任务及其输出",
        false,
    ),
    (
        "alerts",
        "Results and pending approvals across missions",
        "查看各项目的结果和待审批申请",
        false,
    ),
    (
        "activity",
        "Browse pipelines, matrices and tasks",
        "浏览流水线、实验矩阵和单个任务",
        false,
    ),
    (
        "pipeline",
        "Review a graph, follow stages or read results",
        "审阅计划、跟踪各阶段、查看结果",
        true,
    ),
    (
        "cancel",
        "Review cancellation of a direct task",
        "确认取消单个任务",
        true,
    ),
    (
        "mcp",
        "Connect an existing agent over stdio",
        "通过 stdio 接入已有 Agent",
        false,
    ),
    (
        "start",
        "Review a first CPU experiment with no model calls",
        "预览首个 CPU 实验，不调用模型",
        false,
    ),
    (
        "doctor",
        "Check device connections and available interpreters",
        "检查连接和可用的解释器",
        false,
    ),
    (
        "design",
        "Draft a script and matrix for selected devices",
        "为所选设备起草脚本和实验矩阵",
        true,
    ),
    (
        "send",
        "Share an existing script or draft for review",
        "分享本地脚本或草稿，供对方审阅",
        true,
    ),
    (
        "inbox",
        "Pending script requests for this device",
        "查看本机待审的脚本申请",
        false,
    ),
    (
        "review",
        "Read a request and choose local permissions",
        "阅读申请，选择本地授权范围",
        false,
    ),
    (
        "decline",
        "Decline a pending script request",
        "拒绝待审的脚本申请",
        false,
    ),
    (
        "sent",
        "View recent deliveries",
        "查看最近发送的申请",
        false,
    ),
    (
        "launch",
        "Resume a delivery and check approvals",
        "继续检查之前提交的申请",
        true,
    ),
    ("control", "Toggle Mission Control", "切换控制面板", false),
    (
        "theme",
        "Preview a theme or save a default",
        "预览主题或保存为默认",
        false,
    ),
    (
        "language",
        "Interface language / 界面语言",
        "界面语言 / Language",
        false,
    ),
    (
        "runs",
        "Switch runs or read a saved answer",
        "切换实验或查看已保存的回答",
        false,
    ),
    (
        "watch",
        "Switch to a run or @mission",
        "切换到指定实验或 @mission",
        true,
    ),
    (
        "status",
        "Read progress without inference",
        "查看进度，不调用模型",
        false,
    ),
    (
        "history",
        "Read full answers and local notes",
        "阅读完整回答和本地笔记",
        false,
    ),
    (
        "note",
        "Save a private note on the current run",
        "为当前实验保存私密笔记",
        true,
    ),
    (
        "followup",
        "Ask with the last question and summary",
        "带上次问题和摘要追问",
        true,
    ),
    (
        "report",
        "Verify results and compare measurements",
        "校验结果并比较测量数据",
        false,
    ),
    ("pause", "Hold new samples", "暂停调度新样本", false),
    ("resume", "Continue this experiment", "继续本次实验", false),
    (
        "save",
        "Save current configuration as a workflow",
        "将当前配置保存为工作流",
        true,
    ),
    (
        "workflows",
        "List saved workflows",
        "查看已保存的工作流",
        false,
    ),
    (
        "analyze",
        "Ask a question about verified results",
        "针对已校验的结果提问",
        true,
    ),
    (
        "docker",
        "Choose a local container or image",
        "选择本机容器或镜像",
        false,
    ),
    (
        "microvm",
        "Use a local OCI image in BoxLite",
        "在 BoxLite 中使用本地 OCI 镜像",
        true,
    ),
    ("open", "Open a working directory", "打开工作目录", true),
    (
        "trust",
        "Choose read access for this directory",
        "设置此目录的只读访问权限",
        false,
    ),
    (
        "matrix",
        "Propose a matrix using existing grants",
        "用现有授权提议参数矩阵",
        true,
    ),
    (
        "model",
        "Choose or reset a model for a local agent",
        "选择或重置本机 Agent 的模型",
        false,
    ),
    ("agents", "Choose the master agent", "选择主 Agent", false),
    (
        "setup",
        "Set up Codex or Claude Code, including Skill + MCP",
        "配置 Codex 或 Claude Code、Skill 和 MCP",
        false,
    ),
    (
        "refresh",
        "Read Codex limits without inference",
        "查询 Codex 额度，不调用模型",
        false,
    ),
    (
        "usage",
        "Observed quotas and token usage",
        "查看已知额度和 Token 用量",
        false,
    ),
    (
        "request",
        "Request a one-run script grant",
        "申请脚本单次运行权限",
        false,
    ),
    (
        "device",
        "Inspect a paired device, worker and access",
        "查看已配对设备、工作节点和权限",
        false,
    ),
    (
        "fleet",
        "Devices, identity and pairing requests",
        "管理设备、身份和配对申请",
        false,
    ),
    (
        "restart",
        "Review a restart of the local background worker",
        "确认重启本机后台工作节点",
        false,
    ),
    ("node", "Start local worker", "启动本机工作节点", false),
    (
        "pair",
        "Find nearby devices or copy an invitation",
        "查找附近设备或复制邀请",
        false,
    ),
    ("join", "Paste an invitation", "粘贴配对邀请", true),
    ("approve", "Approve a pending device", "批准设备加入", true),
    ("reject", "Decline a pending device", "拒绝设备加入", true),
    (
        "route",
        "Verify a private address for a paired device",
        "为已配对设备验证私有地址",
        true,
    ),
    (
        "name",
        "Give a paired device a short name",
        "设置设备的本地昵称",
        true,
    ),
    (
        "grants",
        "List available programs on paired devices",
        "查看已配对设备上的可用程序",
        false,
    ),
    (
        "drafts",
        "Review local drafts without calling a model",
        "审阅本地草稿，不调用模型",
        false,
    ),
    (
        "draft",
        "Ask a local CLI for a script to review",
        "让本地 CLI 生成待审脚本",
        true,
    ),
    (
        "grant",
        "Approve a local script for a controller",
        "为控制端授权本地脚本",
        true,
    ),
    (
        "revoke",
        "Revoke a script grant on this device",
        "撤销本机的脚本授权",
        true,
    ),
    (
        "results",
        "Browse verified files and download a copy",
        "查看已校验文件，下载副本",
        false,
    ),
    (
        "logs",
        "Read local job output or --stderr",
        "阅读本机作业日志或 --stderr",
        true,
    ),
    (
        "jobs",
        "Local processes and CPU time",
        "查看本机进程和 CPU 时间",
        false,
    ),
    ("help", "Shortcuts and examples", "快捷键和示例", false),
    (
        "quit",
        "Leave jobs running and close",
        "退出界面，保留后台作业",
        false,
    ),
];

#[derive(Clone)]
pub(super) struct OptionRow {
    pub name: String,
    pub detail: String,
    pub kind: Option<MentionKind>,
    needs_args: bool,
}

impl OptionRow {
    pub fn reference(
        name: impl Into<String>,
        detail: impl Into<String>,
        kind: MentionKind,
    ) -> Self {
        Self {
            name: name.into(),
            detail: detail.into(),
            kind: Some(kind),
            needs_args: false,
        }
    }
}

#[derive(Default)]
pub(super) struct Editor {
    pub text: String,
    // A UTF-8 byte boundary, shared with highlight ranges and the renderer.
    pub cursor: usize,
    pub retry: Option<String>,
    pub mentions: Vec<Mention>,
    pub selected: usize,
    mention: Option<usize>,
    models: Option<(usize, Vec<OptionRow>)>,
    pub menu: Option<String>,
    pub references: Vec<OptionRow>,
}

pub(super) enum Edit {
    Submit(String),
    Models(String),
    Toggle,
    None,
}

impl Editor {
    pub fn open(&self) -> bool {
        self.mention.is_some() || self.menu.is_some()
    }
    /// A complete trailing target should behave like the same pasted command.
    /// Partial matches and Tab still select a suggestion for further editing.
    pub fn target_ready(&self) -> bool {
        let Some(start) = self.mention else {
            return false;
        };
        let target = &self.text[start + 1..self.cursor];
        self.cursor == self.text.len()
            && !target.is_empty()
            && matches!(
                self.text.split_whitespace().next(),
                Some(
                    "/start"
                        | "/tasks"
                        | "/request"
                        | "/device"
                        | "/doctor"
                        | "/run"
                        | "/watch"
                        | "/history"
                        | "/status"
                        | "/pause"
                        | "/report"
                        | "/resume"
                )
            )
            && self
                .options()
                .get(self.selected)
                .is_none_or(|row| row.name == target)
    }

    fn submit(&mut self) -> Edit {
        let line = std::mem::take(&mut self.text);
        self.clear();
        Edit::Submit(line.trim().to_owned())
    }

    pub(super) fn open_models(&mut self, agent: &str, choices: Vec<crate::models::Choice>) {
        let mut rows: Vec<_> = choices
            .into_iter()
            .map(|choice| {
                OptionRow::reference(
                    format!("{agent}:{}", choice.id),
                    ui_format!("{} · ← Back", "{} · ← 返回", choice.detail),
                    MentionKind::Agent,
                )
            })
            .collect();
        rows.push(OptionRow::reference(
            format!("{agent}:"),
            ui_text!("Enter a custom ID · ← Back", "手动输入模型名 · ← 返回"),
            MentionKind::Agent,
        ));
        self.models = Some((self.selected, rows));
        self.selected = 0;
    }

    pub fn options(&self) -> Vec<OptionRow> {
        if let Some((_, rows)) = &self.models {
            return rows.clone();
        }
        if let Some(query) = self.menu.as_ref() {
            let mut matches: Vec<_> = COMMANDS
                .iter()
                .filter(|(n, ..)| n.starts_with(query))
                .map(|(name, detail, zh, needs_args)| OptionRow {
                    name: name.to_string(),
                    detail: if super::language::chinese() {
                        *zh
                    } else {
                        *detail
                    }
                    .to_string(),
                    kind: None,
                    needs_args: *needs_args,
                })
                .collect();
            // A fully typed command takes precedence over a plural prefix.
            matches.sort_by_key(|row| row.name != *query);
            return matches;
        }
        let Some(start) = self.mention else {
            return vec![];
        };
        let filter = self.text[start + 1..self.cursor].to_lowercase();
        let context = &self.text[..start];
        let mut refs: Vec<_> = self
            .references
            .iter()
            .filter(|row| allowed_reference(context, row))
            .filter(|r| {
                r.name.to_lowercase().contains(&filter) || r.detail.to_lowercase().contains(&filter)
            })
            .cloned()
            .collect();
        refs.sort_by_key(|r| {
            (
                !r.name.eq_ignore_ascii_case(&filter),
                !r.name.to_lowercase().starts_with(&filter),
                !r.name.to_lowercase().contains(&filter),
            )
        });
        refs
    }

    pub fn clear(&mut self) {
        self.models = None;
        self.menu = None;
        self.mention = None;
        self.text.clear();
        self.cursor = 0;
        self.mentions.clear();
        self.selected = 0;
    }

    pub fn masked(&self) -> Option<(String, usize)> {
        let start = secret_start(&self.text)?;
        let display = format!("{}••••••••", &self.text[..start]);
        let cursor = if self.cursor > start {
            display.len()
        } else {
            self.cursor
        };
        Some((display, cursor))
    }

    // All edits, including completions and paste, go through one range update.
    // An edit within a completed reference turns it back into plain text.
    fn replace(&mut self, range: Range<usize>, value: &str) {
        let retained = self.text.len() - range.len();
        if value.len() > MAX_INPUT - retained {
            return;
        }
        self.mentions.retain_mut(|m| {
            if m.range.start >= range.end {
                m.range.start = m.range.start - range.len() + value.len();
                m.range.end = m.range.end - range.len() + value.len();
                true
            } else {
                m.range.end <= range.start
            }
        });
        self.cursor = range.start + value.len();
        self.text.replace_range(range, value);
        self.selected = 0;
    }

    fn insert(&mut self, value: &str) {
        self.replace(self.cursor..self.cursor, value);
    }

    fn previous(&self) -> usize {
        if let Some(start) = secret_start(&self.text)
            && self.cursor > start
        {
            return start;
        }
        self.text[..self.cursor]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn next(&self) -> usize {
        if let Some(start) = secret_start(&self.text)
            && self.cursor >= start
        {
            return self.text.len();
        }
        self.cursor
            + self.text[self.cursor..]
                .graphemes(true)
                .next()
                .map_or(0, str::len)
    }

    fn backspace(&mut self) {
        let start = self
            .mentions
            .iter()
            .find(|m| {
                m.range.end == self.cursor
                    || (m.range.end + 1 == self.cursor && self.text[..self.cursor].ends_with(' '))
            })
            .map_or_else(|| self.previous(), |m| m.range.start);
        self.replace(start..self.cursor, "");
    }

    fn edit_menu(&mut self) {
        if let Some(query) = self.menu.take() {
            self.clear();
            self.insert(&format!("/{query}"));
        }
    }

    pub fn paste(&mut self, value: &str) -> Result<()> {
        // Bracketed paste never selects a suggestion, confirms or submits.
        let raw_invite = value.trim_start().starts_with("sd1.");
        let mut lines = value
            .split(['\r', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if lines.next().is_some_and(|s| {
            s.starts_with('/') || self.menu.is_some() || self.text.trim_start().starts_with('/')
        }) && lines.any(|s| {
            let cmd = s.split_whitespace().next().unwrap_or_default();
            COMMANDS
                .iter()
                .any(|(name, ..)| cmd.strip_prefix('/') == Some(*name))
        }) {
            anyhow::bail!(ui_text!(
                "Paste one command at a time. Nothing was submitted.",
                "请一次粘贴一条命令。未提交任何内容。"
            ));
        }
        let mut value = value.replace("\r\n", "\n").replace(['\r', '\n', '\t'], " ");
        value.retain(|c| !c.is_control() && (!raw_invite || !c.is_whitespace()));
        let prefix = if raw_invite && self.text.trim().is_empty() && self.menu.is_none() {
            "/join "
        } else if raw_invite
            && (self.menu.as_deref() == Some("join")
                || (self.cursor == self.text.len()
                    && !self.text.ends_with(char::is_whitespace)
                    && (self.text == "/join" || self.text.starts_with("/join --via "))))
        {
            " "
        } else {
            ""
        };
        let current = self.menu.as_ref().map_or(self.text.len(), |s| s.len() + 1);
        ensure!(
            current + prefix.len() + value.len() <= MAX_INPUT,
            ui_text!(
                "Paste too long. Input unchanged.",
                "粘贴内容太长。已保留原输入。"
            )
        );
        self.edit_menu();
        self.models = None;
        self.mention = None;
        self.insert(&format!("{prefix}{value}"));
        Ok(())
    }

    fn complete(&mut self, key: KeyCode) -> Edit {
        let opts = self.options();
        let Some(row) = opts.get(self.selected) else {
            return Edit::None;
        };
        if let Some(start) = self.mention.take() {
            let end = self.cursor;
            let custom = self.models.take().is_some() && row.name.ends_with(':');
            let suffix = if custom || self.text[end..].starts_with(char::is_whitespace) {
                ""
            } else {
                " "
            };
            let value = format!("@{}{suffix}", row.name);
            if self.text.len() - (end - start) + value.len() <= MAX_INPUT {
                self.replace(start..end, &value);
                let index = self.mentions.partition_point(|m| m.range.start < start);
                self.mentions.insert(
                    index,
                    Mention {
                        range: start..start + 1 + row.name.len(),
                        kind: row.kind.expect("reference"),
                    },
                );
            }
        } else {
            self.menu = None;
            if row.needs_args || key == Tab {
                self.clear();
                self.insert(&format!("/{} ", row.name));
            } else {
                return Edit::Submit(format!("/{}", row.name));
            }
        }
        Edit::None
    }

    pub fn key(&mut self, key: KeyEvent) -> Edit {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                Char('k') => {
                    self.models = None;
                    self.mention = None;
                    self.menu = Some(String::new());
                    self.selected = 0;
                }
                Char('u') if self.menu.is_some() => {
                    self.menu = Some(String::new());
                    self.selected = 0;
                }
                Char('u') => self.clear(),
                _ => {}
            }
            return Edit::None;
        }
        if self.models.is_some() {
            match key.code {
                Left | Esc => {
                    self.selected = self.models.take().expect("active model menu").0;
                    return Edit::None;
                }
                Right => return Edit::None,
                Up | Down | Tab | Enter => {}
                _ => {
                    self.models = None;
                    self.selected = 0;
                }
            }
        } else if key.code == Right
            && self.mention.is_some()
            && let Some(row) = self.options().get(self.selected)
            && matches!(row.kind, Some(MentionKind::Agent))
            && sundancer_runtime::pilot::LOCAL_AGENTS.contains(&row.name.as_str())
        {
            return Edit::Models(row.name.clone());
        }
        if matches!(key.code, Left | Right | Home | End | Delete) {
            if self.text.is_empty() {
                self.edit_menu();
            } else {
                // Ctrl+K may have opened the palette over an existing draft.
                self.menu = None;
            }
            self.mention = None;
        }
        if self.open() {
            match key.code {
                Esc => {
                    self.menu = None;
                    self.mention = None;
                }
                Up | Down => {
                    let count = self.options().len().max(1);
                    self.selected =
                        (self.selected + if key.code == Down { 1 } else { count - 1 }) % count;
                }
                Enter if self.target_ready() => return self.submit(),
                Tab | Enter => return self.complete(key.code),
                Backspace => {
                    self.selected = 0;
                    if let Some(q) = &mut self.menu {
                        if q.pop().is_none() {
                            self.menu = None;
                        }
                    } else {
                        self.backspace();
                        if self.mention.is_some_and(|at| at >= self.cursor) {
                            self.mention = None;
                        }
                    }
                }
                Char(c) if !c.is_control() => {
                    self.selected = 0;
                    if let Some(q) = &mut self.menu {
                        if c.is_whitespace() {
                            self.edit_menu();
                            self.insert(" ");
                        } else if q.len() < 64 {
                            q.push(c);
                        }
                    } else {
                        self.insert(&c.to_string());
                        if c.is_whitespace() || c == ':' {
                            self.mention = None;
                        }
                    }
                }
                _ => {}
            }
            return Edit::None;
        }
        match key.code {
            Tab => return Edit::Toggle,
            Up if self.text.is_empty() => {
                if let Some(line) = self.retry.take() {
                    self.insert(&line);
                }
            }
            Left => self.cursor = self.previous(),
            Right => self.cursor = self.next(),
            Home => self.cursor = 0,
            End => self.cursor = self.text.len(),
            Delete => self.replace(self.cursor..self.next(), ""),
            Backspace => self.backspace(),
            Char('/') if self.text.is_empty() => {
                self.menu = Some(String::new());
                self.selected = 0;
            }
            Char('@')
                if !self.text[..self.cursor].ends_with(|c: char| {
                    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')
                }) && !self.text.trim_start().starts_with("/join ")
                    && !self.text.trim_start().starts_with("/note ")
                    && self.text.len() < MAX_INPUT =>
            {
                self.mention = Some(self.cursor);
                self.insert("@");
            }
            Char(c) if !c.is_control() => self.insert(&c.to_string()),
            Enter if !self.text.trim().is_empty() => return self.submit(),
            _ => {}
        }
        Edit::None
    }
}

// Match the argument accepted by each command. Free-form goals still allow
// all three reference types, including explicit remote agent selection.
fn allowed_reference(before: &str, row: &OptionRow) -> bool {
    let mut words = before.split_whitespace();
    let command = words.next().unwrap_or_default();
    let first = words.next().is_none();
    let device = matches!(row.kind, Some(MentionKind::Device));
    let mission = matches!(row.kind, Some(MentionKind::Mission));
    let local_agent = sundancer_runtime::pilot::LOCAL_AGENTS.contains(&row.name.as_str());
    if device
        && before.split_whitespace().any(|word| {
            word == "@all"
                || row.name == "all"
                    && word.starts_with('@')
                    && !word.starts_with("@mission-")
                    && !super::local_selector(word)
        })
    {
        return false;
    }
    if row.name == "all"
        && command.starts_with('/')
        && !matches!(command, "/start" | "/send" | "/design" | "/doctor" | "/run")
    {
        return false;
    }
    match command {
        "/start" | "/doctor" => {
            device
                && !before
                    .split_whitespace()
                    .any(|word| word.strip_prefix('@') == Some(row.name.as_str()))
        }
        "/send" => !first && device,
        "/route" => first && device && row.name != "local",
        "/request" | "/device" | "/name" | "/task" | "/tasks" | "/cancel" => first && device,
        "/grant" => !first && words.next().is_none() && device,
        "/run" if !first => device,
        "/run" | "/watch" | "/history" | "/status" | "/pause" | "/resume" | "/report" => {
            first && mission
        }
        "/draft" => local_agent,
        "/matrix" => matches!(row.kind, Some(MentionKind::Agent)),
        "/design" => device || mission || local_agent,
        "/analyze" | "/followup" => true,
        _ => !command.starts_with('/'),
    }
}

// Keep the optional routing argument editable. Treat an ambiguous credential
// as opaque, even if pasted into the wrong command.
fn secret_start(text: &str) -> Option<usize> {
    let untrusted = text.find("sd1.");
    let Some(("/join", args)) = text.trim_start().split_once(char::is_whitespace) else {
        return untrusted;
    };
    let args = args.trim_start();
    if "--via".starts_with(args) {
        return None;
    }
    let credential = if let Some(after_flag) = args.strip_prefix("--via ") {
        let via = after_flag.trim_start();
        let host = via.split_whitespace().next().unwrap_or_default();
        if host.contains("sd1.")
            || !host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ".:-_%[]".contains(c))
        {
            via
        } else {
            via[host.len()..].trim_start()
        }
    } else {
        args
    };
    (!credential.is_empty()).then_some(text.len() - credential.len())
}

/// Only the last failed, non-private command is eligible for Up-arrow recovery.
pub(super) fn retryable(line: &str) -> Option<String> {
    let command = line.split_whitespace().next()?;
    (secret_start(line).is_none()
        && matches!(
            command,
            "/run"
                | "/grant"
                | "/start"
                | "/doctor"
                | "/send"
                | "/watch"
                | "/route"
                | "/name"
                | "/review"
                | "/launch"
                | "/save"
                | "/resume"
                | "/pause"
                | "/status"
                | "/report"
                | "/history"
                | "/drafts"
                | "/grants"
                | "/tasks"
                | "/revoke"
        ))
    .then(|| line.to_owned())
}
