use super::{
    AGENTS, Compose, CopyStatus, Live, Sheet, Work, share,
    theme::{CAUTION, INPUT, Mode, PANEL, SELECTED},
};
use crate::{
    MentionKind,
    ui::{self, BLUE, DIM, MINT, SUN},
};
use ratatui::{
    prelude::*,
    widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap},
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

type Row = Line<'static>;
pub(super) fn clean(s: &str) -> String {
    s.chars()
        .map(|c| {
            if sundancer_runtime::review::printable(c) {
                c
            } else {
                ' '
            }
        })
        .collect()
}
fn dim(s: &str) -> Row {
    Line::from(clean(s).fg(DIM))
}
fn text(s: &str) -> Row {
    Line::from(clean(s))
}

/// Previews are bounded in display cells. The reader keeps the full text.
pub(super) fn preview(value: &str, max: usize) -> String {
    let value = clean(value);
    if value.width() <= max {
        return value;
    }
    let mut left = max.saturating_sub(1);
    let mut short = String::new();
    for g in value.graphemes(true) {
        if g.width() > left {
            break;
        }
        short.push_str(g);
        left -= g.width();
    }
    short.push('…');
    short
}
fn row(f: &mut Frame, r: Rect, y: u16, line: Row) {
    if y < r.height {
        f.render_widget(line, Rect::new(r.x, r.y + y, r.width, 1));
    }
}
fn meter(n: usize, max: usize, w: usize) -> Row {
    let v = (n * w).checked_div(max).unwrap_or_default();
    let tint = if n == max { MINT } else { SUN };
    Line::from(vec![
        "━".repeat(v).fg(tint),
        "─".repeat(w.saturating_sub(v)).fg(DIM),
        format!("  {n}/{max}").bold(),
    ])
}

fn agent_name(i: usize) -> &'static str {
    if i == 0 {
        ui_text!("Auto", "自动")
    } else {
        AGENTS[i]
    }
}

fn overview(a: &Live, width: u16, height: u16, has_chat: bool) -> Vec<Row> {
    let mut lines = Vec::new();
    let s = &a.snapshot;
    if let Some(pending) = s.inbox.first() {
        lines.push(Line::from(vec![
            ui_format!("{} script request(s)   ", "{} 个脚本申请   ", s.inbox.len())
                .fg(SUN)
                .bold(),
            format!(
                "@{}   ·   {}   ",
                a.fleet.label(&pending.peer),
                pending.mission
            )
            .fg(BLUE),
            if s.inbox.len() == 1 {
                "/review"
            } else {
                "/inbox"
            }
            .fg(MINT),
        ]));
        if !has_chat {
            lines.push(Line::default());
        }
    }
    if !s.pending.is_empty() {
        lines.push(Line::from(
            ui_format!(
                "{} pairing request(s)   ·   /fleet",
                "{} 个配对申请   ·   /fleet",
                s.pending.len()
            )
            .fg(SUN),
        ));
    }
    if let Some(mission) = &a.thread {
        lines.push(Line::from(vec![
            ui_text!("Mission   ", "项目   ").fg(DIM),
            preview(mission, 24).fg(BLUE).bold(),
            "   ·   /chat off".fg(DIM),
        ]));
        if !has_chat {
            lines.push(Line::default());
            lines.push(Line::from(
                ui_text!(
                    "Ask one agent across your devices",
                    "一个 Agent 协调多台设备"
                )
                .bold(),
            ));
            lines.push(dim(ui_text!(
                "Describe a goal or ask about recent results.",
                "描述目标，或询问最近的结果。"
            )));
            lines.push(dim(ui_text!(
                "Review a proposed plan with /plan. Check work with /activity.",
                "用 /plan 审阅计划，用 /activity 查看进度。"
            )));
        }
        return lines;
    }
    if let Some(run) = &s.summary {
        let (state, tint) = if run.pending == 0 {
            if run.complete() {
                (ui_text!("Complete", "已完成"), MINT)
            } else {
                (ui_text!("Needs review", "需要审阅"), SUN)
            }
        } else if s.paused {
            (ui_text!("Paused", "已暂停"), SUN)
        } else if s
            .controller
            .as_deref()
            .is_some_and(|v| !matches!(v, "running" | "starting"))
        {
            (ui_text!("Controller stopped", "控制端已停止"), SUN)
        } else if s.controller.is_none() {
            (
                ui_text!("In progress · last recorded", "进行中 · 上次记录"),
                BLUE,
            )
        } else {
            (ui_text!("Running", "运行中"), BLUE)
        };
        let compact = height < 13 || width < 62;
        let w = usize::from(width);
        let mut header = vec![
            state.fg(tint).bold(),
            "   ".into(),
            clean(&run.mission).bold(),
            format!(" / {}", clean(&run.run)).fg(DIM),
        ];
        if has_chat && !(a.wide && a.sidebar) {
            header
                .push(ui_format!("   {}/{} valid", "   {}/{} 有效", run.valid, run.tasks).fg(BLUE));
        }
        lines.push(Line::from(header));
        if has_chat && (a.wide && a.sidebar || height < 12) {
            return lines;
        }
        if let Some(spec) = &s.spec {
            if let [target] = spec.targets.as_slice() {
                let device = format!("@{}  ", a.fleet.label(&target.device));
                let mut command = target.grant.clone();
                if run.tasks == 1 {
                    for (_, values) in &spec.params {
                        if let [value] = values.as_slice() {
                            command.push(' ');
                            command.push_str(value);
                        }
                    }
                }
                let command = preview(&command, w.saturating_sub(device.width()));
                lines.push(Line::from(vec![device.fg(BLUE).bold(), command.into()]));
            }
            if let Some(first) = spec.expect.first() {
                let extra = spec.expect.len() - 1;
                let suffix = if extra > 0 {
                    ui_format!("  +{extra} more", "  另有 {extra} 项")
                } else {
                    String::new()
                };
                lines.push(Line::from(vec![
                    ui_text!("Output   ", "输出   ").fg(DIM),
                    preview(first, w.saturating_sub(9 + suffix.width())).into(),
                    suffix.fg(DIM),
                ]));
            }
        }
        if has_chat {
            return lines;
        }
        let mut progress = meter(run.valid, run.tasks, w.saturating_sub(28).clamp(4, 32));
        let unit = if run.attempts == 1 {
            "attempt"
        } else {
            "attempts"
        };
        progress
            .spans
            .push(format!("   {} {unit}", run.attempts).fg(DIM));
        lines.push(progress);
        if run.retried + run.failed + run.blocked > 0 {
            lines.push(Line::from(
                ui_format!(
                    "{} retried   {} failed   {} blocked",
                    "{} 项已重试   {} 项失败   {} 项受阻",
                    run.retried,
                    run.failed,
                    run.blocked
                )
                .fg(SUN),
            ));
        }
        if let Some(stage) = &run.retest {
            let label = if stage.winners.is_empty() {
                ui_text!("Initial sweep", "首轮")
            } else {
                ui_text!("Retest", "复测")
            };
            lines.push(dim(&ui_format!(
                "{label}   ·   top {} on @{}   ·   {} repeats each",
                "{label}   ·   选择前 {} 项，基准 @{}   ·   各重复 {} 次",
                stage.rule.top,
                a.fleet.label(&stage.baseline),
                stage.rule.repeats
            )));
        }
        if let Some(queue) = &run.offline
            && run.pending > 0
        {
            if queue.ready {
                lines.push(Line::from(
                    ui_text!(
                        "All samples received   ·   keep workers awake",
                        "已收到所有样本   ·   请保持工作节点唤醒"
                    )
                    .fg(MINT),
                ));
            } else if run
                .retest
                .as_ref()
                .is_some_and(|s| s.winners.is_empty() && queue.received == s.initial)
            {
                lines.push(dim(ui_text!(
                    "First stage received   ·   reconnect for selection and retest",
                    "已收到第一阶段样本   ·   请重新连接以筛选并复测"
                )));
            } else {
                lines.push(dim(&ui_format!(
                    "Offline queue   {}/{} received   ·   stay connected",
                    "离线队列   已收到 {}/{}   ·   请保持连接",
                    queue.received,
                    run.tasks
                )));
            }
        }
        if !compact {
            lines.push(Line::default());
        }
        if run.devices.len() > 1 {
            let allocation = if run.devices[0].assigned.is_some() {
                ui_text!("PER DEVICE", "每台设备")
            } else {
                ui_text!("SHARED QUEUE", "共享队列")
            };
            lines.push(dim(allocation));
            for device in run.devices.iter().take(5) {
                let label = a.fleet.label(&device.device);
                let mut line = Line::from(format!("@{label:<12} ").fg(BLUE));
                if let Some(goal) = device.assigned {
                    let size = usize::from(width.saturating_sub(42)).clamp(4, 22);
                    line.spans.extend(meter(device.valid, goal, size).spans);
                } else {
                    line.spans
                        .push(ui_format!("{} valid", "{} 有效", device.valid).bold());
                }
                if device.active > 0 {
                    line.spans
                        .push(ui_format!("   {} active", "   {} 活跃", device.active).fg(SUN));
                } else if width >= 56 {
                    line.spans.push(
                        ui_format!("   {} attempts", "   {} 次尝试", device.attempts).fg(DIM),
                    );
                }
                lines.push(line);
            }
            if run.devices.len() > 5 {
                lines.push(dim(&ui_format!(
                    "+ {} more devices",
                    "另有 {} 台设备",
                    run.devices.len() - 5
                )));
            }
            lines.push(Line::default());
        }
        for r in s
            .recent
            .iter()
            .filter(|r| {
                matches!(
                    r["state"].as_str(),
                    Some(
                        "submitting"
                            | "committed"
                            | "accepted"
                            | "queued"
                            | "starting"
                            | "running"
                            | "collecting"
                    )
                )
            })
            .take(5)
        {
            let label = a.fleet.label(r["device"].as_str().unwrap_or(""));
            let detail = r["detail"]
                .as_str()
                .map(clean)
                .or_else(|| {
                    r["progress"]["progress"]
                        .as_f64()
                        .map(|p| format!("{:.0}%", p * 100.))
                })
                .unwrap_or_default();
            lines.push(Line::from(vec![
                format!("@{label:<12} ").fg(BLUE),
                format!("{}  ", r["task"].as_str().unwrap_or("")).into(),
                format!(
                    "{}   {detail}",
                    super::language::state(r["state"].as_str().unwrap_or(""))
                )
                .fg(DIM),
            ]));
        }
        if let Some(problem) = run.problems.first() {
            lines.push(Line::from(
                clean(&format!("{}   {}", problem["task"], problem["reason"])).fg(SUN),
            ));
        }
        if run.pending > 0 && (s.paused || state == "Controller stopped") {
            lines.push(dim(ui_text!(
                "Use /resume to schedule the remaining samples.",
                "输入 /resume 继续调度剩余样本。"
            )));
        }
        if run.complete() {
            lines.push(Line::from(vec![
                "/analyze".fg(BLUE).bold(),
                ui_text!("   Ask about these results", "   询问这些结果").into(),
            ]));
        }
        if run.pending == 0 {
            lines.push(Line::from(vec![
                "/report".fg(BLUE),
                ui_text!("    Verify result files", "    校验结果文件").fg(DIM),
            ]));
        }
    } else {
        lines.push(Line::from(
            ui_text!("What would you like to run?", "想运行什么？").bold(),
        ));
        lines.push(dim(ui_text!(
            "Describe a goal to preview a plan, or choose an action.",
            "描述目标以预览计划，或选择一项操作。"
        )));
        lines.push(Line::default());
        lines.push(Line::from(
            ui_text!("Distributed Agent Harness", "分布式 Agent 平台")
                .fg(BLUE)
                .bold(),
        ));
        lines.push(Line::from(vec![
            "/setup    ".fg(BLUE).bold(),
            if width >= 51 {
                a.setup.summary()
            } else {
                ui_text!("Set up local agents", "配置本地 Agent").into()
            }
            .into(),
        ]));
        lines.push(Line::from(vec![
            "/chat lab ".fg(BLUE),
            ui_text!("One conversation across devices", "在一个对话中协调设备").into(),
        ]));
        if a.fleet.members.len() <= 1 {
            lines.push(Line::from(vec![
                "/pair     ".fg(BLUE),
                ui_text!("Connect another device", "连接另一台设备").into(),
            ]));
            lines.push(Line::from(vec![
                "/node     ".fg(BLUE),
                ui_text!("Start a local worker", "启动本机工作节点").into(),
            ]));
        } else {
            lines.push(Line::from(vec![
                "/grants   ".fg(BLUE),
                ui_text!("Choose an approved program", "选择已授权程序").into(),
            ]));
            lines.push(Line::from(vec![
                "/doctor   ".fg(BLUE),
                ui_text!("Check device connections", "检查设备连接").into(),
            ]));
        }
        lines.push(Line::from(vec![
            "/start    ".fg(BLUE),
            ui_text!("Try a CPU comparison", "尝试 CPU 对比实验").into(),
        ]));
        lines.push(Line::from(vec![
            "/mcp      ".fg(BLUE),
            ui_text!("Connect your agent", "接入你的 Agent").into(),
        ]));
        lines.push(Line::default());
        lines.push(dim(ui_text!(
            "Review model requests and script starts separately.",
            "模型调用和脚本启动需要分别确认。"
        )));
    }
    lines
}

fn control(a: &Live, height: u16) -> Vec<Row> {
    let mut lines = vec![Line::from(
        ui_text!("Mission Control", "控制面板").fg(SUN).bold(),
    )];
    let s = &a.snapshot;
    let tight = height < 21;
    if !tight {
        lines.push(Line::default());
    }
    lines.push(dim(ui_text!("DEVICES", "设备")));
    let limit = if tight { 3 } else { 5 };
    let mut members: Vec<_> = a.fleet.members.iter().collect();
    members.sort_by_key(|(id, name)| {
        let target = s
            .spec
            .as_ref()
            .is_some_and(|spec| spec.targets.iter().any(|t| t.device == **id));
        (*id != &a.fleet.local, !target, *name)
    });
    for (id, label) in members.into_iter().take(limit) {
        let local = id == &a.fleet.local;
        let progress = s
            .summary
            .as_ref()
            .and_then(|run| run.devices.iter().find(|d| d.device == *id));
        let (detail, color) = match a.availability.status(id) {
            _ if local => (ui_text!("this device", "本机").into(), DIM),
            Some((true, 0)) => (ui_text!("online", "在线").into(), MINT),
            Some((true, 1)) => (ui_text!("online · 1 grant", "在线 · 1 项授权").into(), MINT),
            Some((true, n)) => (ui_format!("online · {n} grants", "在线 · {n} 项授权"), MINT),
            Some((false, _)) => (ui_text!("unreachable", "无法连接").into(), SUN),
            None => ("paired".into(), DIM),
        };
        let device = format!("@{}", preview(label, 12));
        let pad = 14usize.saturating_sub(device.width());
        lines.push(Line::from(vec![
            device.fg(BLUE),
            " ".repeat(pad).into(),
            preview(&detail, 18).fg(color),
        ]));
        if !tight
            && let Some(d) = progress
            && (d.active > 0 || d.valid > 0)
        {
            lines.push(dim(&ui_format!(
                "  {} valid   {} active",
                "  {} 有效   {} 活跃",
                d.valid,
                d.active
            )));
        }
    }
    if a.fleet.members.len() > limit {
        lines.push(dim(&ui_format!(
            "+{} more   /fleet",
            "另有 {} 台   /fleet",
            a.fleet.members.len() - limit
        )));
    }
    if let Some(mission) = &a.thread {
        lines.push(Line::default());
        lines.push(Line::from(vec![
            ui_text!("PIPELINES  ", "流水线  ").fg(DIM),
            preview(mission, 16).fg(BLUE),
        ]));
        if s.recent.is_empty() {
            lines.push(dim(ui_text!("No work started yet", "尚未开始")));
        }
        for p in s.recent.iter().take(if tight { 2 } else { 4 }) {
            let state = p["state"].as_str().unwrap_or_default();
            let color = match state {
                "succeeded" => MINT,
                "running" | "pending" => BLUE,
                _ => SUN,
            };
            let id = preview(p["id"].as_str().unwrap_or_default(), 11);
            lines.push(Line::from(vec![
                format!("{id}  ").bold(),
                format!("{}/{} ", p["completed"], p["stages"]).fg(DIM),
                super::language::state(state).to_owned().fg(color),
            ]));
        }
        lines.push(dim(ui_text!(
            "/activity   Open details",
            "/activity   查看详情"
        )));
    }
    if let Some(task) = &a.direct {
        if !tight {
            lines.push(Line::default());
        }
        let label = a.fleet.label(task.field("device"));
        lines.push(Line::from(vec![
            ui_text!("DIRECT TASK   ", "单个任务   ").fg(DIM),
            format!("@{label}").fg(BLUE),
        ]));
        let title = format!("{} / {}", task.field("mission"), task.field("task"));
        lines.push(Line::from(preview(&title, 32).bold()));
        let color = match task.field("state") {
            _ if task.stale() => SUN,
            "succeeded" => MINT,
            "failed" | "cancelled" => SUN,
            _ => BLUE,
        };
        lines.push(Line::from(preview(&task.state(), 32).fg(color)));
        if let Some(output) = task.first_output() {
            lines.push(Line::from(vec!["→ ".fg(MINT), preview(output, 28).into()]));
        }
    }
    if let Some(run) = &s.summary {
        if !tight {
            lines.push(Line::default());
        }
        lines.push(dim(ui_text!("CURRENT RUN", "当前实验")));
        lines.push(Line::from(vec![
            preview(&run.mission, 12).bold(),
            format!(" / {}", clean(&run.run)).fg(DIM),
        ]));
        lines.push(meter(run.valid, run.tasks, 17));
        if let Some(spec) = &s.spec {
            if let [target] = spec.targets.as_slice() {
                lines.push(Line::from(vec![
                    format!("@{}  ", a.fleet.label(&target.device)).fg(BLUE),
                    clean(&target.grant).into(),
                ]));
            }
            if let Some(output) = spec.expect.first() {
                lines.push(Line::from(vec!["→ ".fg(MINT), preview(output, 28).into()]));
            }
        }
        if run.blocked + run.failed > 0 {
            lines.push(Line::from(
                ui_format!(
                    "{} failed   {} blocked",
                    "{} 项失败   {} 项受阻",
                    run.failed,
                    run.blocked
                )
                .fg(SUN),
            ));
        } else if run.pending > 0 {
            lines.push(dim(&ui_format!(
                "{} pending   {} retried",
                "{} 项待处理   {} 项已重试",
                run.pending,
                run.retried
            )));
        }
        if height >= 16
            && let Some(state) = &s.controller
        {
            lines.push(dim(&ui_format!("Controller   {state}", "控制端   {state}")));
        }
    }
    if !tight {
        lines.push(Line::default());
    }
    lines.push(dim(ui_text!("MASTER AGENT", "主 Agent")));
    lines.push(Line::from(vec![
        agent_name(a.agent).fg(MINT).bold(),
        "   /agents".fg(DIM),
    ]));
    for value in s
        .resources
        .iter()
        .filter(|v| {
            v.ends_with(ui_text!("·   unknown", "·   未知"))
                || v.ends_with(ui_text!("·   exhausted", "·   已用完"))
                || v.ends_with(ui_text!("·   available", "·   可用"))
        })
        .take(4)
    {
        let color = if value.ends_with(ui_text!("·   exhausted", "·   已用完")) {
            SUN
        } else if value.ends_with(ui_text!("·   available", "·   可用")) {
            MINT
        } else {
            DIM
        };
        lines.push(Line::from(
            preview(
                &value.replace(
                    ui_text!("·   unknown", "·   未知"),
                    ui_text!("·   no quota data", "·   暂无额度数据"),
                ),
                32,
            )
            .fg(color),
        ));
    }
    if s.turns > 0 {
        lines.push(text(&ui_format!(
            "{} recorded tokens",
            "已记录 {} 个 Token",
            s.tokens
        )));
    }
    lines.push(dim("/usage   /refresh"));
    lines
}

fn suggestions(f: &mut Frame, r: Rect, a: &Live) {
    let opts = a.editor.options();
    let h = (opts.len().clamp(1, 7) as u16).min(r.height);
    let area = Rect::new(r.x, r.bottom() - h, r.width, h);
    f.render_widget(Clear, area);
    f.buffer_mut().set_style(area, Style::new().bg(PANEL));
    if opts.is_empty() {
        row(f, area, 0, dim(ui_text!("  No matches", "  未找到匹配项")));
        return;
    }
    let start = (a.editor.selected + 1).saturating_sub(h as usize);
    for (j, option) in opts.iter().enumerate().skip(start).take(h as usize) {
        let active = j == a.editor.selected;
        let color = match option.kind {
            Some(MentionKind::Device) => BLUE,
            Some(MentionKind::Agent) => MINT,
            _ => SUN,
        };
        let name = if option.kind.is_some() {
            format!("@{:<16}  ", option.name)
        } else {
            format!("/{:<12}  ", option.name)
        };
        row(
            f,
            area,
            (j - start) as u16,
            Line::from(vec![
                if active {
                    "› ".fg(color)
                } else {
                    "  ".into()
                },
                if active {
                    name.fg(color).bold()
                } else {
                    name.into()
                },
                if active {
                    option.detail.clone().into()
                } else {
                    option.detail.clone().fg(DIM)
                },
            ])
            .bg(if active { SELECTED } else { PANEL }),
        );
    }
}

fn sheet_lines(a: &Live, sheet: &Sheet, width: usize) -> (String, Vec<String>, &'static str) {
    let close = ui_text!("↑↓ Scroll    Esc Close", "↑↓ 滚动    Esc 关闭");
    match sheet {
        Sheet::File(view) => view.lines(width),
        Sheet::Request(form) => form.lines(&a.fleet, width),
        Sheet::Device(profile) => profile.lines(a, width),
        Sheet::Nearby(browser) => browser.lines(&a.fleet.local, width),
        Sheet::Fleet(selected) => {
            let mut lines = Vec::new();
            let mut hint = ui_text!(
                "D Device details   ↑↓ Scroll   Esc",
                "D 设备详情   ↑↓ 滚动   Esc"
            );
            let pending = &a.snapshot.pending;
            if let Some(peer) = selected
                && let Some(index) = pending.iter().position(|id| id == peer)
            {
                lines.push(ui_format!(
                    "Pending   {} / {}",
                    "待审批   {} / {}",
                    index + 1,
                    pending.len()
                ));
                lines.push(peer.clone());
                if pending.len() > 1 {
                    let start = index.saturating_sub(2).min(pending.len().saturating_sub(5));
                    for id in pending.iter().skip(start).take(5) {
                        let mark = if id == peer { "›" } else { " " };
                        lines.push(format!("{mark} {}…{}", &id[..10], &id[id.len() - 8..]));
                    }
                }
                lines.push(String::new());
                hint = ui_text!(
                    "↑↓ Pick  Enter Review  Esc Close",
                    "↑↓ 选择  Enter 审阅  Esc 关闭"
                );
            }
            for id in &a.snapshot.joining {
                lines.push(ui_format!(
                    "Approved   ·   waiting for {id}",
                    "已批准   ·   等待 {id}"
                ));
            }
            for (id, name) in &a.fleet.members {
                let tag = if *id == a.dev.id().to_string() {
                    ui_text!("this device", "本机")
                } else {
                    "paired"
                };
                let reachability = match a.availability.status(id) {
                    Some((true, _)) => ui_text!("   ·   online", "   ·   在线"),
                    Some((false, _)) => ui_text!("   ·   unreachable", "   ·   无法连接"),
                    None => "",
                };
                lines.push(format!("@{name:<14}   ·   {tag}{reachability}"));
                if let Some(details) = a
                    .availability
                    .capabilities(id)
                    .and_then(super::share::hardware)
                {
                    lines.push(details);
                }
                lines.extend([id.clone(), String::new()]);
            }
            (ui_text!("Fleet", "设备列表").into(), lines, hint)
        }
        Sheet::PairRequest(peer) => (
            ui_text!("Review pairing request", "审阅配对申请").into(),
            vec![
                ui_text!(
                    "Compare the full ID with the device asking to join.",
                    "请与申请加入的设备核对完整 ID。"
                )
                .into(),
                String::new(),
                peer.clone(),
                String::new(),
                ui_text!(
                    "Approval lets this device join the fleet. It grants no execution rights.",
                    "批准后该设备可以加入设备组，不会获得执行权限。"
                )
                .into(),
            ],
            ui_text!("Y Approve  N Reject  Esc Back", "Y 批准  N 拒绝  Esc 返回"),
        ),
        Sheet::Page(title, lines) => (title.clone(), lines.clone(), close),
        Sheet::Pipeline(id, lines) => (
            ui_format!("Pipeline   /   {id}", "流水线   /   {id}"),
            lines.clone(),
            ui_text!("V Results   ↑↓ Scroll   Esc", "V 结果   ↑↓ 滚动   Esc"),
        ),
        Sheet::Task => {
            let (title, lines) = a.direct.as_ref().expect("task selected").page(&a.fleet);
            let hint = if a
                .direct
                .as_ref()
                .is_some_and(|t| t.first_output().is_some())
            {
                ui_text!("V Results   ↑↓ Scroll   Esc", "V 结果   ↑↓ 滚动   Esc")
            } else {
                close
            };
            (title, lines, hint)
        }
        Sheet::Reader(..) | Sheet::Picker(_) | Sheet::Appearance(_) => {
            unreachable!("full-screen view")
        }
        Sheet::Details(menu) => menu.details(),
        Sheet::Invitation(pair) => {
            if pair.expired() {
                return (
                    ui_text!("Pair device", "配对设备").into(),
                    vec![
                        ui_text!(
                            "Invitation expired. Close this panel and run /pair again.",
                            "邀请已过期。请关闭面板，重新输入 /pair。"
                        )
                        .into(),
                    ],
                    ui_text!("Esc Close", "Esc 关闭"),
                );
            }
            let hint = match pair.copy {
                _ if a.task.is_some() => ui_text!("Copying…   Esc Close", "正在复制…   Esc 关闭"),
                CopyStatus::Ready => {
                    ui_text!("C Copy invitation   Esc Close", "C 复制邀请   Esc 关闭")
                }
                CopyStatus::Copied => ui_text!(
                    "Copied to clipboard   Esc Close",
                    "已复制到剪贴板   Esc 关闭"
                ),
                CopyStatus::Unavailable => {
                    ui_text!("C Retry copy   Esc Close", "C 重试复制   Esc 关闭")
                }
            };
            let mut lines = vec![
                ui_text!(
                    "Single use   ·   valid for 5 minutes",
                    "仅限一次   ·   5 分钟内有效"
                )
                .into(),
                ui_text!(
                    "Send this invitation privately. Paste it at the other device's empty prompt.",
                    "请私下发送此邀请，粘贴到另一台设备的空输入框。"
                )
                .into(),
            ];
            if matches!(pair.copy, CopyStatus::Unavailable) {
                lines.push(
                    ui_text!(
                        "Clipboard unavailable. Use V to select the text manually.",
                        "剪贴板不可用。按 V 显示内容并手动选择。"
                    )
                    .into(),
                );
            }
            if pair.revealed {
                lines.extend([
                    ui_text!(
                        "V Hide text   ·   Select only the invitation below.",
                        "V 隐藏内容   ·   请仅选择下方邀请。"
                    )
                    .into(),
                    String::new(),
                    pair.text.clone(),
                    String::new(),
                ]);
            } else {
                lines.push(
                    ui_text!(
                        "V Show text   ·   Invitation hidden",
                        "V 显示内容   ·   邀请已隐藏"
                    )
                    .into(),
                );
            }
            lines.push(
                ui_text!(
                    "Check the full device ID before approving in /fleet.",
                    "在 /fleet 批准前请核对完整设备 ID。"
                )
                .into(),
            );
            lines.push(ui_format!("Owner   {}", "所有者   {}", a.dev.id()));
            if !a.snapshot.pending.is_empty() {
                lines.insert(
                    0,
                    ui_text!(
                        "Request received. Press R to review.",
                        "收到申请。按 R 审阅。"
                    )
                    .into(),
                );
            }
            (ui_text!("Pair device", "配对设备").into(), lines, hint)
        }
        Sheet::Setup => (
            ui_text!("Set up local agents", "配置本地 Agent").into(),
            a.setup.lines(a.selected, width),
            if width < 48 {
                ui_text!("↑↓  R Rescan  PgDn  Esc Back", "↑↓  R 重扫  PgDn  Esc 返回")
            } else {
                ui_text!(
                    "↑↓ Pick   Enter Select   R Rescan   Esc Back",
                    "↑↓ 选择   Enter 确定   R 重扫   Esc 返回"
                )
            },
        ),
        Sheet::SetupReview(request) => request.review(),
        Sheet::Agents => {
            let lines = vec![
                ui_text!(
                    "Auto   ·   rank by observed quota and reset time",
                    "自动   ·   根据已知额度和重置时间排序"
                )
                .into(),
                a.backend_label(0),
                a.backend_label(1),
                a.backend_label(2),
                a.backend_label(3),
                String::new(),
                ui_text!(
                    "Auto uses Codex or Claude. Select Gemini CLI or OpenCode explicitly.",
                    "自动模式使用 Codex 或 Claude。可手动选择 Gemini CLI 或 OpenCode。"
                )
                .into(),
                ui_text!(
                    "Name @arch/claude in a goal or /analyze for a remote CLI.",
                    "在目标或 /analyze 中写明 @arch/claude 即可指定远程 CLI。"
                )
                .into(),
                ui_text!(
                    "/model AGENT ID saves a default. @agent:ID applies to one message.",
                    "/model Agent 模型名 会保存默认值。@agent:模型名 只用于本条消息。"
                )
                .into(),
                "/agents allow AGENT [CALLS]   ·   /agents list".into(),
            ];
            (
                ui_text!("Master agent", "主 Agent").into(),
                lines,
                if width < 48 {
                    ui_text!(
                        "↑↓ Pick   Enter   → Models   Esc",
                        "↑↓ 选择   Enter   → 模型   Esc"
                    )
                } else {
                    ui_text!(
                        "↑↓ Pick   Enter Select   → Models   S Setup   Esc",
                        "↑↓ 选择   Enter 确定   → 模型   S 设置   Esc"
                    )
                },
            )
        }
        Sheet::Confirm(title, lines, work) => (
            title.clone(),
            lines.clone(),
            match work {
                Work::Analyze(..) => ui_text!(
                    "Y Analyze    Esc Cancel    ↑↓ Scroll",
                    "Y 分析    Esc 取消    ↑↓ 滚动"
                ),
                Work::Goal(..) => {
                    ui_text!("Y Request plan    Esc Cancel", "Y 请求计划    Esc 取消")
                }
                Work::Draft(..) => {
                    ui_text!("Y Request draft    Esc Cancel", "Y 请求草稿    Esc 取消")
                }
                Work::File(_) => ui_text!("Y Download   Esc Cancel", "Y 下载   Esc 取消"),
                Work::Restart(_) => ui_text!("Y Restart   Esc Cancel", "Y 重启   Esc 取消"),
                Work::ApproveGrant(_) => {
                    ui_text!("Y Grant access   Esc Cancel", "Y 授权   Esc 取消")
                }
                Work::RevokeGrant(_) => {
                    ui_text!("Y Revoke access   Esc Cancel", "Y 撤销授权   Esc 取消")
                }
                Work::Share(share::Action::Approve(_)) => {
                    ui_text!("Y Approve   Esc Cancel", "Y 批准   Esc 取消")
                }
                Work::Share(share::Action::Decline(_)) => {
                    ui_text!("Y Decline   Esc Cancel", "Y 拒绝   Esc 取消")
                }
                Work::Share(share::Action::Deliver(_)) => {
                    ui_text!("Y Share script   Esc Cancel", "Y 分享脚本   Esc 取消")
                }
                Work::Direct(request) => request.hint(),
                Work::Chat(action) => action.hint(),
                Work::Pipeline(action) => action.hint(),
                _ => ui_text!(
                    "Y Confirm    Esc Cancel    ↑↓ Scroll",
                    "Y 确认    Esc 取消    ↑↓ 滚动"
                ),
            },
        ),
        Sheet::Plan(plan, warnings) => {
            let lines = approval_lines(a, plan, warnings);
            (
                ui_text!("Review plan", "审阅计划").into(),
                lines,
                ui_text!(
                    "Y Start    Esc Cancel    ↑↓ Scroll",
                    "Y 启动    Esc 取消    ↑↓ 滚动"
                ),
            )
        }
    }
}

fn approval_lines(a: &Live, plan: &super::Plan, warnings: &[String]) -> Vec<String> {
    let spec = &plan.spec;
    let mode = if spec.each_target {
        ui_text!("each device", "每台设备各自运行")
    } else {
        ui_text!("split across devices", "在设备间分配")
    };
    let schedule = if plan.replicated { "Raft" } else { "direct" };
    let mut lines = vec![
        ui_format!(
            "{}   /   {}   ·   {} samples   ·   {mode}",
            "{}   /   {}   ·   {} 个样本   ·   {mode}",
            spec.mission,
            spec.run,
            plan.samples
        ),
        ui_format!(
            "{} repeats   ·   ≤{} executions   ·   {schedule}",
            "重复 {} 次   ·   最多执行 {} 次   ·   {schedule}",
            spec.repeats,
            plan.max_executions
        ),
        ui_text!(
            "Execution budget   0 model calls   ·   native tasks have no sandbox",
            "执行预算   不调用模型   ·   原生任务无沙箱"
        )
        .into(),
        ui_format!(
            "Transfer   {}",
            "传输   {}",
            if spec.expect.is_empty() {
                ui_text!("all permitted top-level files", "允许的所有顶层文件").into()
            } else {
                spec.expect.join(", ")
            }
        ),
        ui_format!("Results   {}", "结果   {}", plan.settings.into.display()),
    ];
    lines.splice(3..3, warnings.iter().cloned());
    if let Some(rule) = spec.retest {
        let baseline = a.fleet.label(&spec.targets[0].device);
        lines.insert(2, ui_format!("Rank by mean throughput on @{baseline}. Retest the top {} combinations {} times per device.", "根据 @{baseline} 上的平均吞吐量排序。每台设备复测前 {} 种组合，每种 {} 次。",
            rule.top, rule.repeats
        ));
    }
    for (name, values) in &spec.params {
        lines.push(format!("{name}   {}", values.join(", ")));
    }
    lines.push(String::new());
    for target in &spec.targets {
        let p = &plan.programs[&target.device];
        let timeout = p
            .timeout_secs
            .map(|s| ui_format!("{s}s limit", "限时 {s} 秒"))
            .unwrap_or_else(|| ui_text!("no timeout", "不限时").into());
        lines.push(format!(
            "@{}  {} {}   ·   {}   ·   {timeout}",
            a.fleet.label(&target.device),
            p.os,
            p.arch,
            target.grant
        ));
        if p.backend.starts_with("docker-") || p.backend.starts_with("boxlite/") {
            lines.push(crate::containers::execution(&p.backend));
        }
        lines.push(format!("  SHA-256   {}", p.digest));
        let expiry = p
            .expires_ms
            .saturating_sub(sundancer_beacon::now_ms())
            .max(0)
            / 60_000;
        let limit = super::grants::attempt_budget(p);
        lines.push(ui_format!(
            "  Grant   expires in {expiry}m   ·   {limit}",
            "  授权   {expiry} 分钟后到期   ·   {limit}"
        ));
        if !p.outputs.is_empty() {
            lines.push(ui_format!(
                "  Permitted files   {}",
                "  允许的文件   {}",
                p.outputs.join(", ")
            ));
        }
        if let Some(id) = &p.snapshot {
            lines.push(ui_format!("  Snapshot   {id}", "  快照   {id}"));
        }
    }
    lines.push(String::new());
    lines.push(ui_format!(
        "Parallel limit   {} total   ·   {} per device",
        "并行上限   总计 {}   ·   每台设备 {}",
        plan.settings.concurrency,
        plan.settings.worker_limit(spec)
    ));
    if plan.settings.offline {
        lines.push(
            ui_text!(
                "Offline queue   ·   wait for all workers to acknowledge before disconnecting.",
                "离线队列   ·   断开连接前请等待所有工作节点确认收到。"
            )
            .into(),
        );
        lines.push(ui_text!("Pause holds new submissions only. Accepted work continues. Retries and collection need the controller.", "暂停只影响新提交的任务。已接收的工作会继续执行。重试和收集结果需要控制端在线。").into());
    }
    if spec.each_target && spec.targets.len() > 1 {
        lines.push(ui_format!(
            "Comparison baseline   @{}",
            "比较基准   @{}",
            a.fleet.label(&spec.targets[0].device)
        ));
    }
    for t in &spec.targets {
        lines.push(format!("@{}   {}", a.fleet.label(&t.device), t.device));
    }
    lines
}

fn field_style(sheet: &Sheet, line: &str) -> Style {
    let normal = Style::new();
    if matches!(sheet, Sheet::Setup) {
        if line.starts_with("Enter") || line.starts_with("I ") {
            return normal.fg(BLUE).bold();
        }
        if line.contains("已登录")
            || line.starts_with("Skill 和 MCP 已就绪")
            || line.contains("Signed in")
            || line.starts_with("Skill and MCP ready")
        {
            return normal.fg(MINT);
        }
        if line.contains("未安装")
            || line.contains("失败")
            || line.contains("请登录")
            || line.contains("Missing")
            || line.contains("failed")
            || line.contains("Sign in")
        {
            return normal.fg(SUN);
        }
    }
    if matches!(sheet, Sheet::Invitation(_)) {
        return if line.starts_with("V ")
            || line.starts_with("所有者   ")
            || line.starts_with("Owner   ")
        {
            normal.fg(BLUE).bold()
        } else if line.starts_with("Clipboard unavailable")
            || line.starts_with("剪贴板不可用")
            || line.starts_with("邀请已过期")
            || line.starts_with("Invitation expired")
        {
            normal.fg(SUN).bold()
        } else {
            normal
        };
    }
    if matches!(sheet, Sheet::Agents) {
        return normal;
    }
    if matches!(
        sheet,
        Sheet::Fleet(_) | Sheet::Nearby(_) | Sheet::Device(_) | Sheet::Request(_)
    ) && line.starts_with('›')
    {
        return normal.bg(SELECTED).bold();
    }
    if matches!(sheet, Sheet::Page(title, _) if title == "Usage" || title == "用量") {
        if line.ends_with(ui_text!("·   available", "·   可用")) {
            return normal.fg(MINT).bold();
        }
        if line.ends_with(ui_text!("·   unknown", "·   未知")) {
            return normal.fg(DIM);
        }
    }
    if [
        "无沙箱",
        "没有沙箱",
        "不限制",
        "不限次数",
        "不限时",
        "无限制",
        "所有顶层",
        "所有可用",
        "已用完",
        "已过期",
        "已撤销",
        "无法连接",
        "不可用",
        "无法访问",
        "失败   ",
        "已取消   ",
        "未获授权",
        "没有剩余",
        "unlimited",
        "uncapped",
        "no sandbox",
        "timeout none",
        "timeout   none",
        "Timeout   none",
        "without a sandbox",
        "No OS sandbox",
        "all eligible",
        "all permitted",
        "all portable",
        "exhausted",
        "·   expired",
        "·   revoked",
        "·   unavailable",
        "·   unreachable",
    ]
    .iter()
    .any(|s| line.contains(s))
        || matches!(line, "revoked" | "expired" | "left fleet")
        || line.starts_with("0 new attempts left.")
        || line.starts_with("0 of ")
        || line.starts_with("failed   ")
        || line.starts_with("cancelled   ")
        || (line.starts_with("Exit code  ") && line != "Exit code  0")
        || line.starts_with("Further submissions")
        || line.starts_with("No new attempts")
        || line.starts_with("Last known state")
    {
        return normal.fg(SUN).bg(CAUTION).bold();
    }
    if line.starts_with("  SHA-256") || line.starts_with("SHA-256") {
        return normal.fg(DIM);
    }
    if [
        "调用方 @",
        "项目 ",
        "规划器 ",
        "设备   ",
        "可用 CLI",
        "实验 ",
        "Caller @",
        "@",
        "Mission ",
        "Planner   ",
        "Device   ",
        "Eligible CLIs",
        "Run ",
    ]
    .iter()
    .any(|s| line.starts_with(s))
    {
        return normal.fg(BLUE).bold();
    }
    if [
        "  授权   ",
        "  允许的文件",
        "传输   ",
        "共享   ",
        "参数 ",
        "输出 ",
        "尝试次数 ",
        "退出码  0",
        "已完成   ",
        "  Grant   ",
        "  Permitted files",
        "Transfer   ",
        "Share   ",
        "Argument",
        "Outputs ",
        "Attempts ",
        "Exit code  0",
        "succeeded   ",
    ]
    .iter()
    .any(|s| line.starts_with(s))
    {
        return normal.fg(MINT);
    }
    normal
}

fn review_rows(a: &Live, sheet: &Sheet, lines: &[String], inner: usize) -> Vec<Line<'static>> {
    let mut body = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let active = matches!(sheet, Sheet::Agents | Sheet::Setup) && a.selected == i;
        let style = if active {
            Style::new().bg(SELECTED).bold()
        } else {
            field_style(sheet, line)
        };
        let prefix = if active {
            "› "
        } else if matches!(sheet, Sheet::Setup) && i < 2
            || matches!(sheet, Sheet::Agents) && i < AGENTS.len()
        {
            "  "
        } else {
            ""
        };
        let mut s = prefix.to_string();
        let mut width = prefix.width();
        for c in clean(line).graphemes(true) {
            let n = c.width();
            if width + n > inner {
                body.push(Line::styled(std::mem::take(&mut s), style));
                width = 0;
            }
            width += n;
            s.push_str(c);
        }
        body.push(Line::styled(s, style));
    }
    body
}

// Keep the discussion and the device rail visible while asking for consent.
// The same scroll-to-end guard is used for inline and full-source reviews.
fn inline_review(f: &mut Frame, a: &Live, sheet: &Sheet, body: &mut Rect) -> (usize, bool) {
    let inner = body.width.saturating_sub(2) as usize;
    let (title, lines, hint) = sheet_lines(a, sheet, inner);
    let rows = review_rows(a, sheet, &lines, inner);
    let height = body
        .height
        .min(rows.len().saturating_add(3).min(u16::MAX as usize) as u16);
    body.height -= height;
    let area = Rect::new(body.x, body.bottom(), body.width, height);
    f.render_widget(Block::default().bg(PANEL), area);
    let inside = Rect::new(area.x + 1, area.y, inner as u16, height);
    row(f, inside, 0, Line::from(clean(&title).fg(SUN).bold()));
    let size = height.saturating_sub(3) as usize;
    let skip = a.scroll.min(rows.len().saturating_sub(size));
    let read = size > 0 && skip + size >= rows.len();
    for (i, line) in rows.into_iter().skip(skip).take(size).enumerate() {
        row(f, inside, i as u16 + 1, line);
    }
    let hint = if a.exit_at.is_some() {
        ui_text!("Press Ctrl+C again to exit", "再按一次 Ctrl+C 退出")
    } else if !read {
        ui_text!(
            "Read to end   ↓/End   Esc Back",
            "请读到末尾   ↓/End   Esc 返回"
        )
    } else {
        hint
    };
    row(
        f,
        inside,
        height.saturating_sub(1),
        Line::from(hint.fg(BLUE).bold()),
    );
    (skip, read)
}

fn modal(f: &mut Frame, area: Rect, a: &Live, sheet: &Sheet) -> (usize, bool) {
    let pairing = matches!(
        sheet,
        Sheet::Invitation(_)
            | Sheet::Nearby(_)
            | Sheet::PairRequest(_)
            | Sheet::Confirm(_, _, Work::Join(..))
    );
    let revealed = matches!(sheet, Sheet::Invitation(p) if p.revealed && !p.expired());
    let (w, pad) = if pairing {
        let margin = if area.width >= 68 { 8 } else { 4 };
        let w = area.width.saturating_sub(margin).min(88);
        (w, if w >= 76 { 3 } else { 2 })
    } else {
        (area.width.saturating_sub(4).min(94), 3)
    };
    // Dragging over several rows must select only the token and whitespace.
    // Suppress the workspace and vertical edges only while explicitly revealed.
    let borders = if revealed {
        Borders::TOP | Borders::BOTTOM
    } else {
        Borders::ALL
    };
    let inner = usize::from(w.saturating_sub(2 * pad)).max(1);
    let (title, lines, hint) = sheet_lines(a, sheet, inner);
    let body = review_rows(a, sheet, &lines, inner);
    let h = area
        .height
        .saturating_sub(2)
        .min(body.len().saturating_add(6).min(65535) as u16);
    let panel = Rect::new((area.width - w) / 2, (area.height - h) / 2, w, h);
    let r = Rect::new(
        panel.x + pad,
        panel.y + 2,
        w.saturating_sub(2 * pad),
        h.saturating_sub(5),
    );
    f.render_widget(Clear, if revealed { area } else { panel });
    f.render_widget(
        Block::bordered()
            .bg(PANEL)
            .borders(borders)
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(DIM))
            .title(format!("  {}  ", clean(&title)).fg(SUN).bold()),
        panel,
    );
    let skip = a.scroll.min(body.len().saturating_sub(r.height as usize));
    let more = body.len() > skip + r.height as usize;
    f.render_widget(
        Paragraph::new(
            body.into_iter()
                .skip(skip)
                .take(r.height.into())
                .collect::<Vec<_>>(),
        ),
        r,
    );
    let hint = if a.exit_at.is_some() {
        ui_text!("Press Ctrl+C again to exit", "再按一次 Ctrl+C 退出").into()
    } else if more && sheet.requires_full_review() {
        if w < 50 {
            ui_text!(
                "Read to end   ↓/End   Esc Back",
                "请读到末尾   ↓/End   Esc 返回"
            )
            .into()
        } else {
            ui_text!(
                "Read to end   ↓ / PgDn / End    Esc Cancel",
                "请读到末尾   ↓ / PgDn / End    Esc 取消"
            )
            .into()
        }
    } else if more && hint.width() + 8 <= usize::from(w) {
        format!("{hint}   ↓")
    } else {
        hint.into()
    };
    // Keep both edges of the dialog intact, even at the minimum width.
    let indent = (usize::from(w).saturating_sub(hint.width()) / 2).clamp(1, 3) as u16;
    let footer = Rect::new(panel.x + indent, panel.y, w - 2 * indent, h);
    row(f, footer, h.saturating_sub(2), Line::from(hint.fg(BLUE)));
    (skip, !more)
}

pub(super) fn draw(f: &mut Frame, a: &mut Live) {
    let area = f.area();
    a.review_end_visible = false;
    a.too_small = area.width < 40 || area.height < 14;
    if !a.too_small
        && let Some(Sheet::Appearance(menu)) = &a.sheet
    {
        menu.draw(f, a.theme, a.exit_at.is_some());
        return;
    }
    workspace(f, a);
    a.display_theme().apply(f.buffer_mut());
}

fn workspace(f: &mut Frame, a: &mut Live) {
    let area = f.area();
    if a.too_small {
        f.render_widget(
            Paragraph::new(if a.exit_at.is_some() {
                ui_text!("Press Ctrl+C again to exit", "再按一次 Ctrl+C 退出")
            } else {
                ui_text!(
                    "Sundancer   ·   resize to 40 × 14",
                    "Sundancer   ·   请调至 40 × 14"
                )
            })
            .wrap(Wrap { trim: false }),
            area,
        );
        return;
    }
    if let Some(Sheet::Reader(reader, _)) = &mut a.sheet {
        reader.draw(f, &mut a.scroll, a.exit_at.is_some());
        return;
    }
    if let Some(Sheet::Picker(menu)) = &a.sheet {
        menu.draw(f, a.exit_at.is_some());
        return;
    }
    let r = Rect::new(2, 0, area.width - 4, area.height);
    let top = u16::from(r.height > 19);
    let footer = r.height - 4;
    row(
        f,
        r,
        top,
        Line::from(vec![
            "☼  Sundancer".fg(SUN).bold(),
            if r.width > 62 {
                format!("   /   {}", &a.dev.id().to_string()[..8]).fg(DIM)
            } else {
                "".into()
            },
        ]),
    );
    let count = a.fleet.members.len();
    let offset = if r.width > 62 { 31 } else { 15 };
    if r.width >= 52 {
        let x = Rect::new(r.x + offset, top, r.width.saturating_sub(offset + 14), 1);
        row(
            f,
            x,
            0,
            dim(&preview(&a.workspace_label(), x.width as usize)),
        );
    }
    row(
        f,
        r,
        top,
        Line::from(
            if super::language::chinese() {
                format!("{count} 台设备")
            } else {
                format!("{count} device{}", if count == 1 { "" } else { "s" })
            }
            .fg(DIM),
        )
        .right_aligned(),
    );
    let mut main = Rect::new(r.x, top + 2, r.width, footer - top - 2);
    a.wide = r.width >= 96;
    let compact = !a.wide && a.expanded;
    if a.wide && a.sidebar {
        let x = main.right() - 34;
        let panel = Rect::new(x, main.y - 1, 35, main.height + 1);
        f.buffer_mut().set_style(panel, Style::new().bg(PANEL));
        if a.theme.mode == Mode::Mono {
            for i in 0..main.height {
                row(f, Rect::new(x, main.y, 1, main.height), i, dim("│"));
            }
        }
        f.render_widget(
            Paragraph::new(control(a, main.height)),
            Rect::new(x + 2, main.y, 32, main.height),
        );
        main.width -= 36;
    }
    let mut body = main;
    if let Some(id) = &a.new_peer
        && a.idle()
        && a.task.is_none()
    {
        let msg = if body.width >= 54 {
            ui_format!(
                "Enter   Set up @{}   ·   Name and check   ·   Esc Skip",
                "Enter   设置 @{}   ·   命名并检查   ·   Esc 跳过",
                a.fleet.label(id)
            )
        } else {
            ui_format!(
                "Enter Set up @{}   Esc Skip",
                "Enter 设置 @{}   Esc 跳过",
                a.fleet.label(id)
            )
        };
        row(f, body, 0, Line::from(msg.fg(BLUE).bold()).bg(PANEL));
        body.y += 1;
        body.height -= 1;
    }
    if let Some(message) = a.alerts.notice()
        && body.height >= 8
    {
        let hint = "  /alerts";
        let text = preview(
            &message,
            usize::from(body.width).saturating_sub(hint.width()),
        );
        row(
            f,
            body,
            0,
            Line::from(vec![text.fg(SUN).bold(), hint.fg(BLUE)]).bg(PANEL),
        );
        body.y += 1;
        body.height -= 1;
    }
    if let Some(change) = a.availability.changes(&a.fleet) {
        row(
            f,
            body,
            0,
            Line::from(vec![change.fg(BLUE).bold(), "   /fleet".fg(DIM)]),
        );
        body.y += 1;
        body.height -= 1;
    }
    if let Some(notice) = a.availability.notice(&a.fleet) {
        let hint = "  /grants";
        let message = preview(
            &notice,
            usize::from(body.width).saturating_sub(hint.width()),
        );
        row(
            f,
            body,
            0,
            Line::from(vec![message.fg(SUN).bold(), hint.fg(BLUE)]).bg(CAUTION),
        );
        body.y += 1;
        body.height -= 1;
    }
    if let Some(stream) = &mut a.stream
        && !compact
    {
        stream.draw(f, &mut body);
    }
    let waiting;
    let note = if let Some(join) = &a.join_wait {
        let ms = join
            .expires_ms
            .saturating_sub(sundancer_beacon::now_ms())
            .max(0);
        let seconds = (ms as u64).div_ceil(1000);
        waiting = if join.stop.is_some() {
            ui_format!(
                "Waiting for the fleet owner   ·   {seconds}s left   ·   Esc Stop waiting",
                "等待设备组所有者   ·   剩余 {seconds} 秒   ·   Esc 停止等待"
            )
        } else {
            ui_text!("Stopping pairing request…", "正在停止配对申请…").into()
        };
        &waiting
    } else if a.stream.is_some() && !a.error && !compact {
        ""
    } else if let Some((_, id)) = &a.access_hint
        && a.idle()
        && a.task.is_none()
        && a.new_peer.is_none()
        && !a.error
    {
        waiting = ui_format!(
            "Enter   /request @{}   ·   Script permission needed   ·   Esc Skip",
            "Enter   /request @{}   ·   需要脚本授权   ·   Esc 跳过",
            a.fleet.label(id)
        );
        &waiting
    } else if let Some(sheet) = a.deferred.front()
        && a.note.is_empty()
    {
        if matches!(sheet, Sheet::Invitation(_)) {
            ui_text!(
                "Invitation ready. Finish editing or clear the line with Ctrl+U to view it.",
                "邀请已就绪。请完成编辑，或用 Ctrl+U 清空输入后查看。"
            )
        } else {
            ui_text!(
                "Result ready. Finish editing or clear the line with Ctrl+U to view it.",
                "结果已就绪。请完成编辑，或用 Ctrl+U 清空输入后查看。"
            )
        }
    } else {
        &a.note
    };
    let inline = a.sheet.as_ref().filter(|sheet| {
        matches!(
            sheet,
            Sheet::Confirm(_, _, Work::Chat(_) | Work::Goal(..)) | Sheet::Plan(..)
        )
    });
    if let Some(sheet) = inline {
        (a.scroll, a.review_end_visible) = inline_review(f, a, sheet, &mut body);
    } else if !note.is_empty() {
        let n = body.height.min(if note.width() <= main.width as usize {
            1
        } else {
            3
        });
        body.height -= n;
        let color = if a.error { SUN } else { MINT };
        let mut content = Paragraph::new(clean(note).fg(color)).wrap(Wrap { trim: false });
        if a.error {
            content = content.bg(CAUTION);
        }
        f.render_widget(content, Rect::new(main.x, body.bottom(), main.width, n));
    }
    if body.height == 0 {
        // The inline review occupies the available rows at minimum size.
    } else if compact {
        f.render_widget(Paragraph::new(control(a, body.height)).bg(PANEL), body);
    } else if a.chat.as_ref().is_some_and(|chat| !chat.empty()) {
        let info = overview(a, main.width, body.height, true);
        let mut n = 0;
        for item in info {
            row(f, body, n, item);
            n += 1;
        }
        if body.height > 11 {
            n += 1;
        }
        if let Some(chat) = &mut a.chat {
            chat.draw(
                f,
                Rect::new(
                    body.x,
                    body.y + n,
                    body.width,
                    body.height.saturating_sub(n),
                ),
            );
        }
    } else {
        let lines = overview(a, main.width, body.height, false);
        f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), body);
    }
    if a.editor.open() {
        suggestions(f, main, a);
    }
    let composer = Rect::new(r.x - 1, footer, r.width + 2, 3);
    f.buffer_mut().set_style(composer, Style::new().bg(INPUT));
    if a.theme.mode == Mode::Mono {
        row(f, r, footer, dim(&"─".repeat(r.width.into())));
    }
    if !a.editor.open() && !a.editor.text.starts_with('/') {
        let mut modes = vec![Compose::Chat, Compose::Plan];
        if a.current.is_some() {
            modes.push(Compose::Analyze);
        }
        if a.chat.as_ref().is_some_and(|chat| chat.has_reply) {
            modes.push(Compose::FollowUp);
        }
        let mut tabs = Vec::new();
        let modes_short = modes.len() == 2;
        for mode in modes {
            if mode == a.compose {
                tabs.push(format!(" › {} ", mode.label()).bg(SELECTED).bold());
            } else if r.width >= 80 || (modes_short && r.width >= 46) {
                tabs.push(format!(" {} ", mode.label()).fg(DIM));
            }
        }
        tabs.push(
            if r.width < 42 {
                "  Shift+Tab  "
            } else {
                ui_text!("  Shift+Tab Switch  ", "  Shift+Tab 切换  ")
            }
            .fg(BLUE),
        );
        row(f, r, footer, Line::from(tabs));
    }
    let input = Rect::new(r.x, footer + 1, r.width, 1);
    let draft = &a.editor;
    let width = if let Some(q) = &draft.menu {
        ui::draft(f, input, &format!("/{q}"), q.len() + 1, &[], "")
    } else if let Some((masked, cursor)) = draft.masked() {
        ui::draft(f, input, &masked, cursor, &[], "")
    } else {
        ui::draft(
            f,
            input,
            &draft.text,
            draft.cursor,
            &draft.mentions,
            match a.compose {
                Compose::Chat if a.thread.is_some() || r.width < 55 => {
                    ui_text!("Ask your master agent", "询问主 Agent")
                }
                Compose::Chat => ui_text!(
                    "Ask a question or discuss a goal",
                    "提问，或和主 Agent 讨论目标"
                ),
                Compose::Analyze => ui_text!("Ask about this run’s results", "询问本次实验的结果"),
                Compose::FollowUp if r.width < 42 => {
                    ui_text!("Ask with the last answer", "带上次回答追问")
                }
                Compose::FollowUp => ui_text!(
                    "Ask with the last answer as context",
                    "用上次回答作为上下文追问"
                ),
                Compose::Plan if a.thread.is_some() => {
                    ui_text!("Describe or refine your plan", "描述或调整方案")
                }
                Compose::Plan if r.width < 55 => ui_text!("Describe a goal", "描述目标"),
                Compose::Plan => ui_text!(
                    "Describe a goal or press ↓ for actions",
                    "描述目标，或按 ↓ 选择操作"
                ),
            },
        )
    };
    let label = if a.exit_at.is_some() {
        ui_text!("Press Ctrl+C again to exit", "再按一次 Ctrl+C 退出")
    } else if draft.target_ready() {
        ui_text!(
            "Enter Submit   Tab Complete   Esc Close",
            "Enter 提交   Tab 补全   Esc 关闭"
        )
    } else if draft.open() {
        ui_text!(
            "↑↓ Select   Enter/Tab   Esc Close",
            "↑↓ 选择   Enter/Tab   Esc 关闭"
        )
    } else if !draft.text.is_empty() {
        if r.width < 66 {
            ui_text!("Enter Continue   Ctrl+U Clear", "Enter 继续   Ctrl+U 清空")
        } else {
            ui_text!(
                "Enter Continue   Ctrl+U Clear   Tab Panel   Ctrl+C×2 Exit",
                "Enter 继续   Ctrl+U 清空   Tab 面板   Ctrl+C×2 退出"
            )
        }
    } else if draft.retry.is_some() {
        ui_text!(
            "↑ Edit failed command   / Menu",
            "↑ 编辑失败的命令   / 菜单"
        )
    } else if r.width < 66 && compact {
        ui_text!(
            "Tab Chat   ↓ Actions   / Menu",
            "Tab 对话   ↓ 操作   / 菜单"
        )
    } else if r.width < 66 {
        ui_text!(
            "↓ Actions   Tab Panel   / Menu",
            "↓ 操作   Tab 面板   / 菜单"
        )
    } else if compact {
        ui_text!(
            "Tab Chat   ↓ Actions   / Commands   @ Mention   Ctrl+C×2 Exit",
            "Tab 对话   ↓ 操作   / 命令   @ 引用   Ctrl+C×2 退出"
        )
    } else if a.wide && a.sidebar {
        ui_text!(
            "↓ Actions   Tab Hide panel   / Commands   @ Mention   Ctrl+C×2 Exit",
            "↓ 操作   Tab 隐藏面板   / 命令   @ 引用   Ctrl+C×2 退出"
        )
    } else {
        ui_text!(
            "↓ Actions   Tab Panel   / Commands   @ Mention   Ctrl+C×2 Exit",
            "↓ 操作   Tab 面板   / 命令   @ 引用   Ctrl+C×2 退出"
        )
    };
    row(
        f,
        r,
        footer + 3,
        if a.exit_at.is_some() {
            Line::from(label.fg(SUN).bold())
        } else {
            dim(label)
        },
    );
    if usize::from(r.width) > label.width() + 16 {
        row(
            f,
            r,
            footer + 3,
            Line::from(agent_name(a.agent).fg(BLUE)).right_aligned(),
        );
    }
    if inline.is_some() {
        return;
    }
    if let Some(sheet) = &a.sheet {
        f.render_widget(Clear, area);
        (a.scroll, a.review_end_visible) = modal(f, area, a, sheet);
    } else {
        f.set_cursor_position((r.x + 2 + width as u16, footer + 1));
    }
}
