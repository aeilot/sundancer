//! Keyboard navigation for actions and existing records. Choosing a row can
//! open a view or fill a draft, but cannot approve a script or a model call.
use super::{
    Compose, Live, Sheet, Work,
    availability::Availability,
    direct, grants, reader,
    render::{clean, preview},
    theme::SELECTED,
};
use crate::ui::{BLUE, DIM, MINT, SUN};
use anyhow::Result;
use crossterm::event::KeyCode::{self, *};
use ratatui::prelude::*;
use sundancer_runtime::{matrix::Runs, plan::Choice};
use unicode_width::UnicodeWidthStr;

pub(super) enum Action {
    Command(&'static str),
    Model(&'static str, Option<String>),
    Language(super::language::Language),
    Docker(String),
    Trust(sundancer_runtime::conversation::Trust),
    Devices,
    Device(String),
    File(Box<super::files::Entry>),
    MoreFiles(String, u32),
    ReviewPlan(String, String),
    ReviewScript(String),
    Request(String, String),
    LastTask,
    Compose(Compose),
    Run(String),
    Chat(String),
    Pipeline(String),
    Program(Box<Choice>),
    Tasks(String),
    Task(direct::Request),
    Details(&'static str, Vec<String>),
}

struct Item {
    label: String,
    detail: String,
    tag: String,
    action: Action,
}

pub(super) struct Picker {
    title: String,
    items: Vec<Item>,
    selected: usize,
}

impl Picker {
    pub(super) fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            items: Vec::new(),
            selected: 0,
        }
    }

    pub(super) fn add(
        &mut self,
        label: impl Into<String>,
        detail: impl Into<String>,
        tag: impl Into<String>,
        action: Action,
    ) {
        self.items.push(Item {
            label: label.into(),
            detail: detail.into(),
            tag: tag.into(),
            action,
        });
    }

    fn command(&mut self, label: &str, detail: &str, cmd: &'static str) {
        self.add(label, detail, cmd, Action::Command(cmd));
    }

    pub(super) fn acknowledge(&self, availability: &mut Availability) {
        for item in &self.items {
            if let Action::Program(c) = &item.action {
                availability.read(&c.device, &c.program);
            }
        }
    }

    pub(super) fn program(&self) -> Option<&Choice> {
        match &self.items[self.selected].action {
            Action::Program(choice) => Some(choice),
            _ => None,
        }
    }

    pub(super) fn details(&self) -> (String, Vec<String>, &'static str) {
        match &self.items[self.selected].action {
            Action::Details(title, lines) => (
                (*title).into(),
                lines.clone(),
                ui_text!("↑↓ Scroll   Esc Back", "↑↓ 滚动   Esc 返回"),
            ),
            Action::Program(choice) => (
                ui_text!("Program details", "程序详情").into(),
                grants::details(choice),
                if grants::available(choice) {
                    ui_text!(
                        "T Draft task  L Tasks  Esc Back",
                        "T 起草任务  L 任务  Esc 返回"
                    )
                } else {
                    ui_text!("A Request  L Tasks  Esc Back", "A 申请  L 任务  Esc 返回")
                },
            ),
            _ => unreachable!("only detail rows open in place"),
        }
    }

    pub(super) fn actions(app: &Live) -> Self {
        let mut menu = Self::new(ui_text!("Actions", "操作"));
        if !app.snapshot.pending.is_empty() {
            menu.command(
                ui_text!("Review pairing", "审阅配对"),
                ui_text!("Check the requesting device", "核对申请设备"),
                "/fleet",
            );
        }
        if !app.snapshot.inbox.is_empty() {
            menu.command(
                ui_text!("Review scripts", "审阅脚本"),
                ui_text!("See pending requests", "查看待审申请"),
                "/inbox",
            );
        }
        let grants = app.availability.notice(&app.fleet);
        if grants.is_some() {
            menu.command(
                ui_text!("View new grants", "查看新授权"),
                ui_text!("Inspect newly approved programs", "检查新批准的程序"),
                "/grants",
            );
        }
        if let Some(id) = &app.new_peer {
            menu.add(
                ui_format!("Set up @{}", "设置 @{}", app.fleet.label(id)),
                ui_text!(
                    "Name, check resources and review grants",
                    "命名、检查资源并查看授权"
                ),
                ui_text!("Paired", "已配对"),
                Action::Device(id.clone()),
            );
        }
        if let Some(task) = &app.direct {
            menu.add(
                ui_text!("Last direct task", "上次的单个任务"),
                format!(
                    "@{}   {} / {}",
                    app.fleet.label(task.field("device")),
                    task.field("mission"),
                    task.field("task")
                ),
                task.state(),
                Action::LastTask,
            );
        }
        if app.current.is_some() {
            menu.add(
                ui_text!("Analyze results", "分析结果"),
                ui_text!("Ask about this run", "询问本次实验"),
                "/analyze",
                Action::Compose(Compose::Analyze),
            );
            if app.chat.as_ref().is_some_and(|c| c.has_reply) {
                menu.add(
                    ui_text!("Ask a follow-up", "追问"),
                    ui_text!(
                        "Review the previous answer before sharing",
                        "分享前审阅上次回答"
                    ),
                    "/followup",
                    Action::Compose(Compose::FollowUp),
                );
                menu.command(
                    ui_text!("Read conversation", "阅读对话"),
                    ui_text!("Reopen saved answers locally", "在本机打开已保存回答"),
                    "/history",
                );
            }
            menu.command(
                ui_text!("Verify results", "校验结果"),
                ui_text!("Check files against receipts", "对照回执核对文件"),
                "/report",
            );
            menu.command(
                ui_text!("Switch run", "切换实验"),
                ui_text!("Find a run or a saved answer", "查找实验或保存的回答"),
                "/runs",
            );
            menu.add(
                ui_text!("New plan", "新计划"),
                ui_text!("Describe another goal", "描述另一个目标"),
                ui_text!("New goal", "新目标"),
                Action::Compose(Compose::Plan),
            );
        }
        if app.thread.is_some() {
            menu.command(
                ui_text!("Review master plan", "审阅主 Agent 计划"),
                ui_text!("Open the latest pending proposal", "打开最新待审提案"),
                "/plan",
            );
            menu.command(
                ui_text!("Leave mission chat", "退出项目对话"),
                ui_text!("Return to the run view", "返回实验视图"),
                "/chat off",
            );
        } else {
            menu.command(
                ui_text!("Mission chat", "项目对话"),
                ui_text!(
                    "One master for many devices and tasks",
                    "一个主 Agent 管理多台设备和多个任务"
                ),
                "/chat",
            );
        }
        // A new completion must never change Enter's default action on a run.
        menu.command(
            ui_text!("Notifications", "通知"),
            ui_text!("Results and pending approvals", "结果和待审批申请"),
            "/alerts",
        );
        menu.command(
            ui_text!("Switch mission chat", "切换项目对话"),
            ui_text!(
                "Find a conversation or pending plan",
                "查找对话或待审批计划"
            ),
            "/chats",
        );
        if app.fleet.members.len() <= 1 {
            menu.command(
                ui_text!("Pair a device", "配对设备"),
                ui_text!(
                    "Find nearby devices or copy an invitation",
                    "查找附近设备或复制邀请"
                ),
                "/pair",
            );
            menu.command(
                ui_text!("Start local worker", "启动本机工作节点"),
                ui_text!("Accept authorized work here", "允许本机接受已授权的工作"),
                "/node",
            );
        }
        if grants.is_none() {
            menu.command(
                ui_text!("Approved programs", "已授权程序"),
                ui_text!("Browse permissions and draft a task", "浏览权限并起草任务"),
                "/grants",
            );
        }
        menu.add(
            ui_text!("Direct tasks", "单个任务"),
            ui_text!("Select a device to check its tasks", "选择要查看任务的设备"),
            "/tasks",
            Action::Devices,
        );
        menu.command(
            ui_text!("Result files", "结果文件"),
            ui_text!(
                "Preview and download verified outputs",
                "预览并下载已校验的输出"
            ),
            "/results",
        );
        menu.command(
            ui_text!("Recent activity", "最近动态"),
            ui_text!(
                "Inspect pipelines, matrices and tasks",
                "查看流水线、实验矩阵和单个任务"
            ),
            "/activity",
        );
        menu.command(
            ui_text!("Request access", "申请授权"),
            ui_text!("Prepare one script for review", "准备单个待审脚本"),
            "/request",
        );
        menu.command(
            ui_text!("Device details", "设备详情"),
            ui_text!(
                "Inspect a worker, name it or check access",
                "检查工作节点、命名或查看权限"
            ),
            "/device",
        );
        menu.command(
            ui_text!("Device check", "设备检查"),
            ui_text!("Check connections and interpreters", "检查连接和解释器"),
            "/doctor",
        );
        menu.command(
            ui_text!("Set up agents", "配置 Agent"),
            ui_text!(
                "Set up Codex or Claude Code, including Skill + MCP",
                "设置 Codex 或 Claude Code、Skill 和 MCP"
            ),
            "/setup",
        );
        menu.command(
            ui_text!("Choose agent", "选择 Agent"),
            ui_text!("Select the default local planner", "选择默认本机规划器"),
            "/agents",
        );
        menu.command(
            ui_text!("Usage and quota", "用量和额度"),
            ui_text!("Read recorded model usage", "查看模型用量记录"),
            "/usage",
        );
        menu.command(
            ui_text!("Refresh Codex quota", "刷新 Codex 额度"),
            ui_text!("No model call", "不调用模型"),
            "/refresh",
        );
        if app.fleet.members.len() > 1 {
            menu.command(
                ui_text!("Pair another device", "配对其他设备"),
                ui_text!(
                    "Find nearby devices or copy an invitation",
                    "查找附近设备或复制邀请"
                ),
                "/pair",
            );
        }
        menu.command(
            ui_text!("CPU comparison", "CPU 对比实验"),
            ui_text!("Review the included benchmark", "审阅内置基准测试"),
            "/start",
        );
        menu.command(
            ui_text!("Connect an agent", "接入 Agent"),
            ui_text!("Show local MCP settings", "查看本机 MCP 设置"),
            "/mcp",
        );
        menu.command(
            ui_text!("Appearance", "外观"),
            ui_text!("Change the terminal theme", "更改终端主题"),
            "/theme",
        );
        menu.command(
            "Language / 界面语言",
            ui_text!("English, 简体中文 or Auto", "跟随系统、简体中文或 English"),
            "/language",
        );
        menu.command(
            ui_text!("Help", "帮助"),
            ui_text!("See commands and examples", "查看命令和示例"),
            "/help",
        );
        menu
    }

    pub(super) fn runs(app: &Live) -> Result<Sheet> {
        let runs = Runs::open(app.dev.home())?;
        let mut menu = Self::new(ui_text!("Experiments", "实验"));
        for id in runs.list()?.into_iter().take(100) {
            let s = runs.summary(&id)?;
            let reply = runs.last_reply(&id)?;
            let current = app.current.as_ref() == Some(&id);
            if current {
                menu.selected = menu.items.len();
            }
            let label = if current {
                ui_format!("{}  ·  current", "{}  ·  当前", s.mission)
            } else {
                s.mission
            };
            let state = if s.blocked > 0 {
                ui_format!("{} blocked", "{} 项受阻", s.blocked)
            } else {
                ui_format!("{}/{} valid", "{}/{} 有效", s.valid, s.tasks)
            };
            let tag = reply.map_or_else(
                || "—".into(),
                |r| format!("{} · {}", reader::speaker(&app.fleet, &r.agent), r.kind),
            );
            menu.add(label, format!("{id}   {state}"), tag, Action::Run(id));
        }
        if menu.items.is_empty() {
            return Ok(Sheet::Page(
                menu.title,
                vec![ui_text!("No experiments yet. See /help.", "暂无实验。请查看 /help。").into()],
            ));
        }
        Ok(Sheet::Picker(menu))
    }

    pub(super) fn draw(&self, f: &mut Frame, exiting: bool) {
        let area = f.area();
        let width = (area.width - 4).min(104);
        let x = (area.width - width) / 2;
        let short = width < 78;
        let step = if short { 2 } else { 1 };
        let capacity = usize::from((area.height - 7) / step).max(1);
        let start = (self.selected / capacity) * capacity;
        let title = Rect::new(x, 1, width, 1);
        f.render_widget(
            Line::from(preview(&self.title, usize::from(width) - 9).fg(SUN).bold()),
            title,
        );
        f.render_widget(
            Line::from(format!("{}/{}", self.selected + 1, self.items.len()).fg(DIM))
                .right_aligned(),
            title,
        );
        for y in [2, area.bottom() - 4] {
            f.render_widget(
                Line::from("─".repeat(width.into()).fg(DIM)),
                Rect::new(x, y, width, 1),
            );
        }
        for (i, item) in self.items.iter().enumerate().skip(start).take(capacity) {
            let selected = i == self.selected;
            let y = 3 + (i - start) as u16 * step;
            let r = Rect::new(x, y, width, 1);
            if selected {
                f.buffer_mut()
                    .set_style(Rect::new(x, y, width, step), Style::new().bg(SELECTED));
            }
            let model = matches!(item.action, Action::Model(..));
            let label_width = if short {
                width.saturating_sub(21)
            } else if model {
                width.saturating_sub(26)
            } else {
                25
            };
            let marker = if selected {
                "› ".fg(SUN).bold()
            } else {
                "  ".into()
            };
            let label = preview(&item.label, label_width.into());
            let style = if selected {
                Style::new().fg(SUN).bold()
            } else {
                Style::new().bold()
            };
            f.render_widget(Line::from(vec![marker, Span::styled(label, style)]), r);
            let tag = preview(&item.tag, if short { 18 } else { 23 });
            let color = if matches!(&item.action, Action::Program(c) if !grants::available(c) || c.program.max_runs.is_none())
                || matches!(
                    item.tag.as_str(),
                    "失败"
                        | "已取消"
                        | "受阻"
                        | "已撤销"
                        | "已过期"
                        | "已离开设备组"
                        | "已用完"
                        | "已授权 · 不限次数"
                        | "failed"
                        | "cancelled"
                        | "blocked"
                        | "revoked"
                        | "expired"
                        | "left fleet"
                        | "exhausted"
                        | "issued · uncapped"
                ) {
                SUN
            } else if selected || item.tag == "succeeded" || item.tag == "已完成" {
                MINT
            } else {
                BLUE
            };
            f.render_widget(Line::from(tag.fg(color)).right_aligned(), r);
            if model && !short {
                continue;
            }
            let d = if short {
                Rect::new(x + 2, y + 1, width - 2, 1)
            } else {
                Rect::new(x + 29, y, width - 54, 1)
            };
            let detail = preview(&item.detail, d.width.into());
            f.render_widget(Line::from(detail.fg(DIM)), d);
        }
        let current = &self.items[self.selected];
        let hint = if exiting {
            ui_text!("Press Ctrl+C again to exit", "再按一次 Ctrl+C 退出")
        } else if matches!(current.action, Action::Model(..)) {
            ui_text!(
                "↑↓ Pick   Enter Save   ← Back",
                "↑↓ 选择   Enter 保存   ← 返回"
            )
        } else if matches!(current.action, Action::Run(_)) {
            ui_text!(
                "↑↓ Pick   Enter Open   H History   Esc Back",
                "↑↓ 选择   Enter 打开   H 历史   Esc 返回"
            )
        } else {
            ui_text!(
                "↑↓ Pick   Enter Select   Esc Back",
                "↑↓ 选择   Enter 确定   Esc 返回"
            )
        };
        let hint = if hint.width() > width.into() {
            ui_text!(
                "↑↓ Pick  Enter Open  H History  Esc",
                "↑↓ 选择  Enter 打开  H 历史  Esc"
            )
        } else {
            hint
        };
        f.render_widget(
            Line::from(hint.fg(BLUE)),
            Rect::new(x, area.bottom() - 2, width, 1),
        );
        let description = match &current.action {
            Action::Run(id) => format!("/watch {id}"),
            Action::Chat(mission) => format!("/chat {mission}"),
            Action::Compose(_) => {
                ui_text!("Edit your message before sending", "发送前可编辑消息").into()
            }
            _ => clean(&current.detail),
        };
        f.render_widget(
            Line::from(preview(&description, width.into()).fg(DIM)),
            Rect::new(x, area.bottom() - 3, width, 1),
        );
    }

    pub(super) fn key(mut self, app: &mut Live, key: KeyCode, pressed: bool) -> Result<()> {
        let count = self.items.len();
        match key {
            Esc | Left if matches!(self.items[self.selected].action, Action::Model(..)) => {
                app.sheet = Some(Sheet::Agents);
                return Ok(());
            }
            Esc => return Ok(()),
            Up => self.selected = (self.selected + count - 1) % count,
            Down => self.selected = (self.selected + 1) % count,
            Home => self.selected = 0,
            End => self.selected = count - 1,
            PageUp => self.selected = self.selected.saturating_sub(5),
            PageDown => self.selected = (self.selected + 5).min(count - 1),
            Char('h' | 'H') if pressed => {
                if let Action::Run(id) = &self.items[self.selected].action {
                    app.scroll = 0;
                    let run = id.clone();
                    return app.history(&run, Some(self));
                }
            }
            Enter if pressed => {
                app.scroll = 0;
                app.expanded = false;
                if matches!(
                    self.items[self.selected].action,
                    Action::Details(..) | Action::Program(_)
                ) {
                    app.sheet = Some(Sheet::Details(self));
                    return Ok(());
                }
                match self.items.swap_remove(self.selected).action {
                    Action::LastTask if app.direct.is_some() => app.sheet = Some(Sheet::Task),
                    Action::LastTask => app.note(ui_text!(
                        "Task no longer available. Check /tasks.",
                        "此任务已不可用。请查看 /tasks。"
                    )),
                    Action::Request(id, mission) => app.request_script(&id, &mission)?,
                    Action::ReviewPlan(mission, id) => {
                        app.open_thread(&format!("@mission-{mission}"))?;
                        app.refresh()?;
                        app.plan_action("/plan", &id)?;
                    }
                    Action::ReviewScript(id) => app.share_command("/review", &id)?,
                    Action::File(file) => {
                        app.dispatch(Work::File(super::files::Action::Open(file)))?
                    }
                    Action::MoreFiles(run, offset) => app.sample_files(&run, offset)?,
                    Action::Device(id) => app.open_device(id)?,
                    Action::Language(value) => app.set_language(value)?,
                    Action::Model(name, Some(id)) => app.model(&format!("{name} {id}"))?,
                    Action::Model(name, None) => app.editor.paste(&format!("/model {name} "))?,
                    Action::Docker(input) => app.dispatch(Work::Docker(input))?,
                    Action::Trust(trust) => app.trust_workspace(trust)?,
                    Action::Devices => {
                        let mut devices = Self::new(ui_text!("Direct tasks", "单个任务"));
                        for (id, alias) in &app.fleet.members {
                            devices.add(
                                format!("@{alias}"),
                                &id[..8],
                                if id == &app.fleet.local {
                                    ui_text!("this device", "本机")
                                } else {
                                    "paired"
                                },
                                Action::Tasks(id.clone()),
                            );
                        }
                        app.sheet = Some(Sheet::Picker(devices));
                    }
                    Action::Command(cmd) => {
                        app.submit(cmd.into())?;
                    }
                    Action::Compose(mode) => {
                        app.compose = mode;
                        app.note("");
                    }
                    Action::Run(id) => {
                        app.focus(id)?;
                        app.note("");
                        app.refresh()?;
                    }
                    Action::Chat(mission) => {
                        app.open_thread(&format!("@mission-{mission}"))?;
                        app.refresh()?;
                    }
                    Action::Pipeline(id) => app.open_pipeline(&id)?,
                    Action::Tasks(id) => {
                        app.dispatch(Work::Direct(direct::Request::list(id, None)))?
                    }
                    Action::Task(request) => app.dispatch(Work::Direct(request))?,
                    Action::Details(..) | Action::Program(_) => unreachable!(),
                }
                return Ok(());
            }
            _ => {}
        }
        app.sheet = Some(Sheet::Picker(self));
        Ok(())
    }
}
