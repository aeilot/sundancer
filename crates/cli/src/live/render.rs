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
    if i == 0 { ui_text!("Auto") } else { AGENTS[i] }
}

fn overview(a: &Live, width: u16, height: u16, has_chat: bool) -> Vec<Row> {
    let mut lines = Vec::new();
    let s = &a.snapshot;
    if let Some(pending) = s.inbox.first() {
        lines.push(Line::from(vec![
            ui_format!("{} script request(s)   ", s.inbox.len())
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
            ui_format!("{} pairing request(s)   ·   /fleet", s.pending.len()).fg(SUN),
        ));
    }
    if let Some(mission) = &a.thread {
        lines.push(Line::from(vec![
            ui_text!("Mission   ").fg(DIM),
            preview(mission, 24).fg(BLUE).bold(),
            "   ·   /new   /chats".fg(DIM),
        ]));
        if !has_chat {
            lines.push(Line::default());
            lines.push(Line::from(
                ui_text!("Ask one agent across your devices").bold(),
            ));
            lines.push(dim(ui_text!(
                "Describe a goal or ask about recent results."
            )));
            lines.push(dim(ui_text!(
                "Review a proposed plan with /plan. Check work with /activity."
            )));
        }
        return lines;
    }
    if let Some(run) = &s.summary {
        let (state, tint) = if run.pending == 0 {
            if run.complete() {
                (ui_text!("Complete"), MINT)
            } else {
                (ui_text!("Needs review"), SUN)
            }
        } else if s.paused {
            (ui_text!("Paused"), SUN)
        } else if s
            .controller
            .as_deref()
            .is_some_and(|v| !matches!(v, "running" | "starting"))
        {
            (ui_text!("Controller stopped"), SUN)
        } else if s.controller.is_none() {
            (ui_text!("In progress · last recorded"), BLUE)
        } else {
            (ui_text!("Running"), BLUE)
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
            header.push(ui_format!("   {}/{} valid", run.valid, run.tasks).fg(BLUE));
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
                    ui_format!("  +{extra} more", extra = extra,)
                } else {
                    String::new()
                };
                lines.push(Line::from(vec![
                    ui_text!("Output   ").fg(DIM),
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
                    run.retried,
                    run.failed,
                    run.blocked
                )
                .fg(SUN),
            ));
        }
        if let Some(stage) = &run.retest {
            let label = if stage.winners.is_empty() {
                ui_text!("Initial sweep")
            } else {
                ui_text!("Retest")
            };
            lines.push(dim(&ui_format!(
                "{label}   ·   top {} on @{}   ·   {} repeats each",
                stage.rule.top,
                a.fleet.label(&stage.baseline),
                stage.rule.repeats,
                label = label,
            )));
        }
        if let Some(queue) = &run.offline
            && run.pending > 0
        {
            if queue.ready {
                lines.push(Line::from(
                    ui_text!("All samples received   ·   keep workers awake").fg(MINT),
                ));
            } else if run
                .retest
                .as_ref()
                .is_some_and(|s| s.winners.is_empty() && queue.received == s.initial)
            {
                lines.push(dim(ui_text!(
                    "First stage received   ·   reconnect for selection and retest"
                )));
            } else {
                lines.push(dim(&ui_format!(
                    "Offline queue   {}/{} received   ·   stay connected",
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
                ui_text!("PER DEVICE")
            } else {
                ui_text!("SHARED QUEUE")
            };
            lines.push(dim(allocation));
            for device in run.devices.iter().take(5) {
                let label = a.fleet.label(&device.device);
                let mut line = Line::from(format!("@{label:<12} ").fg(BLUE));
                if let Some(goal) = device.assigned {
                    let size = usize::from(width.saturating_sub(42)).clamp(4, 22);
                    line.spans.extend(meter(device.valid, goal, size).spans);
                } else {
                    line.spans.push(ui_format!("{} valid", device.valid).bold());
                }
                if device.active > 0 {
                    line.spans
                        .push(ui_format!("   {} active", device.active).fg(SUN));
                } else if width >= 56 {
                    line.spans
                        .push(ui_format!("   {} attempts", device.attempts).fg(DIM));
                }
                lines.push(line);
            }
            if run.devices.len() > 5 {
                lines.push(dim(&ui_format!("+ {} more devices", run.devices.len() - 5)));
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
        if run.pending > 0 && (s.paused || state == ui_text!("Controller stopped")) {
            lines.push(dim(ui_text!(
                "Use /resume to schedule the remaining samples."
            )));
        }
        if run.complete() {
            lines.push(Line::from(vec![
                "/analyze".fg(BLUE).bold(),
                ui_text!("   Ask about these results").into(),
            ]));
        }
        if run.pending == 0 {
            lines.push(Line::from(vec![
                "/report".fg(BLUE),
                ui_text!("    Verify result files").fg(DIM),
            ]));
        }
    } else {
        lines.push(Line::from(ui_text!("What would you like to run?").bold()));
        lines.push(dim(ui_text!(
            "Describe a goal to preview a plan, or choose an action."
        )));
        lines.push(Line::default());
        lines.push(Line::from(
            ui_text!("Distributed Agent Harness").fg(BLUE).bold(),
        ));
        lines.push(Line::from(vec![
            "/setup    ".fg(BLUE).bold(),
            if width >= 51 {
                a.setup.summary()
            } else {
                ui_text!("Set up local agents").into()
            }
            .into(),
        ]));
        lines.push(Line::from(vec![
            "/chats    ".fg(BLUE),
            ui_text!("Find a conversation or pending plan").into(),
        ]));
        if a.fleet.members.len() <= 1 {
            lines.push(Line::from(vec![
                "/pair     ".fg(BLUE),
                ui_text!("Connect another device").into(),
            ]));
            lines.push(Line::from(vec![
                "/node     ".fg(BLUE),
                ui_text!("Start a local worker").into(),
            ]));
        } else {
            lines.push(Line::from(vec![
                "/grants   ".fg(BLUE),
                ui_text!("Choose an approved program").into(),
            ]));
            lines.push(Line::from(vec![
                "/doctor   ".fg(BLUE),
                ui_text!("Check device connections").into(),
            ]));
        }
        lines.push(Line::from(vec![
            "/start    ".fg(BLUE),
            ui_text!("Try a CPU comparison").into(),
        ]));
        lines.push(Line::from(vec![
            "/mcp      ".fg(BLUE),
            ui_text!("Connect your agent").into(),
        ]));
        lines.push(Line::default());
        lines.push(dim(ui_text!(
            "Review model requests and script starts separately."
        )));
    }
    lines
}

fn control(a: &Live, height: u16) -> Vec<Row> {
    let mut lines = vec![Line::from(vec![
        ui_text!("Mission Control").fg(SUN).bold(),
        "   F2".fg(BLUE),
    ])];
    let s = &a.snapshot;
    let tight = height < 21;
    if !tight {
        lines.push(Line::default());
    }
    lines.push(dim(ui_text!("DEVICES")));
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
            _ if local => (ui_text!("this device").into(), DIM),
            Some((true, 0)) => (ui_text!("online").into(), MINT),
            Some((true, 1)) => (ui_text!("online · 1 grant").into(), MINT),
            Some((true, n)) => (ui_format!("online · {n} grants", n = n,), MINT),
            Some((false, _)) => (ui_text!("unreachable").into(), SUN),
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
                d.valid,
                d.active
            )));
        }
    }
    if a.fleet.members.len() > limit {
        lines.push(dim(&ui_format!(
            "+{} more   /fleet",
            a.fleet.members.len() - limit
        )));
    }
    if let Some(mission) = &a.thread {
        lines.push(Line::default());
        lines.push(Line::from(vec![
            ui_text!("PIPELINES  ").fg(DIM),
            preview(mission, 16).fg(BLUE),
        ]));
        if s.recent.is_empty() {
            lines.push(dim(ui_text!("No work started yet")));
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
        lines.push(dim(ui_text!("/activity   Open details")));
    }
    if let Some(task) = &a.direct {
        if !tight {
            lines.push(Line::default());
        }
        let label = a.fleet.label(task.field("device"));
        lines.push(Line::from(vec![
            ui_text!("DIRECT TASK   ").fg(DIM),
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
        lines.push(dim(ui_text!("CURRENT RUN")));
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
                ui_format!("{} failed   {} blocked", run.failed, run.blocked).fg(SUN),
            ));
        } else if run.pending > 0 {
            lines.push(dim(&ui_format!(
                "{} pending   {} retried",
                run.pending,
                run.retried
            )));
        }
        if height >= 16
            && let Some(state) = &s.controller
        {
            lines.push(dim(&ui_format!("Controller   {state}", state = state,)));
        }
    }
    if !tight {
        lines.push(Line::default());
    }
    lines.push(dim(ui_text!("MASTER AGENT")));
    lines.push(Line::from(vec![
        agent_name(a.agent).fg(MINT).bold(),
        "   /agents".fg(DIM),
    ]));
    for value in s
        .resources
        .iter()
        .filter(|v| {
            v.ends_with(ui_text!("·   unknown"))
                || v.ends_with(ui_text!("·   exhausted"))
                || v.ends_with(ui_text!("·   available"))
        })
        .take(4)
    {
        let color = if value.ends_with(ui_text!("·   exhausted")) {
            SUN
        } else if value.ends_with(ui_text!("·   available")) {
            MINT
        } else {
            DIM
        };
        lines.push(Line::from(
            preview(
                &value.replace(ui_text!("·   unknown"), ui_text!("·   no quota data")),
                32,
            )
            .fg(color),
        ));
    }
    if s.turns > 0 {
        lines.push(text(&ui_format!("{} recorded tokens", s.tokens)));
    }
    lines.push(dim("/usage   /refresh"));
    lines
}

fn suggestions(f: &mut Frame, r: Rect, a: &Live) {
    let opts = a.editor.options();
    let arguments = a.editor.completing_argument();
    let limit = if arguments { 5 } else { 7 };
    let h = (opts.len().clamp(1, limit) as u16).min(r.height);
    let area = Rect::new(r.x, r.bottom() - h, r.width, h);
    f.render_widget(Clear, area);
    f.buffer_mut().set_style(area, Style::new().bg(PANEL));
    if opts.is_empty() {
        row(f, area, 0, dim(ui_text!("  No matches")));
        return;
    }
    let start = (a.editor.selected + 1).saturating_sub(h as usize);
    let column = opts
        .iter()
        .map(|o| o.name.width() + usize::from(o.kind.is_some()))
        .max()
        .unwrap_or(0)
        .clamp(12, (usize::from(r.width) * 3 / 5).clamp(20, 68));
    for (j, option) in opts.iter().enumerate().skip(start).take(h as usize) {
        let active = j == a.editor.selected;
        let color = match option.kind {
            Some(MentionKind::Device) => BLUE,
            Some(MentionKind::Agent) => MINT,
            _ => SUN,
        };
        let prefix = if option.kind.is_some() {
            "@"
        } else if arguments {
            ""
        } else {
            "/"
        };
        let token = preview(
            &format!("{prefix}{}", option.name),
            column + usize::from(prefix == "/"),
        );
        let name = format!("{token:<column$}  ");
        let detail = preview(
            &option.detail,
            (r.width as usize).saturating_sub(name.width() + 2),
        );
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
                    detail.into()
                } else {
                    detail.fg(DIM)
                },
            ])
            .bg(if active { SELECTED } else { PANEL }),
        );
    }
}

fn sheet_lines(a: &Live, sheet: &Sheet, width: usize) -> (String, Vec<String>, &'static str) {
    let close = ui_text!("↑↓ Scroll    Esc Close");
    match sheet {
        Sheet::File(view) => view.lines(width),
        Sheet::Request(form) => form.lines(&a.fleet, width),
        Sheet::Device(profile) => profile.lines(a, width),
        Sheet::Nearby(browser) => browser.lines(&a.fleet.local, width),
        Sheet::Fleet(selected) => {
            let mut lines = Vec::new();
            let mut hint = ui_text!("D Device details   ↑↓ Scroll   Esc");
            let pending = &a.snapshot.pending;
            if let Some(peer) = selected
                && let Some(index) = pending.iter().position(|id| id == peer)
            {
                lines.push(ui_format!("Pending   {} / {}", index + 1, pending.len()));
                lines.push(peer.clone());
                if pending.len() > 1 {
                    let start = index.saturating_sub(2).min(pending.len().saturating_sub(5));
                    for id in pending.iter().skip(start).take(5) {
                        let mark = if id == peer { "›" } else { " " };
                        lines.push(format!("{mark} {}…{}", &id[..10], &id[id.len() - 8..]));
                    }
                }
                lines.push(String::new());
                hint = ui_text!("↑↓ Pick  Enter Review  Esc Close");
            }
            for id in &a.snapshot.joining {
                lines.push(ui_format!("Approved   ·   waiting for {id}", id = id,));
            }
            for (id, name) in &a.fleet.members {
                let tag = if *id == a.dev.id().to_string() {
                    ui_text!("this device")
                } else {
                    "paired"
                };
                let reachability = match a.availability.status(id) {
                    Some((true, _)) => ui_text!("   ·   online"),
                    Some((false, _)) => ui_text!("   ·   unreachable"),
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
            (ui_text!("Fleet").into(), lines, hint)
        }
        Sheet::PairRequest(peer) => (
            ui_text!("Review pairing request").into(),
            vec![
                ui_text!("Compare the full ID with the device asking to join.").into(),
                String::new(),
                peer.clone(),
                String::new(),
                ui_text!(
                    "Approval lets this device join the fleet. It grants no execution rights."
                )
                .into(),
            ],
            ui_text!("Y Approve  N Reject  Esc Back"),
        ),
        Sheet::Page(title, lines) => (title.clone(), lines.clone(), close),
        Sheet::Pipeline(id, lines) => (
            ui_format!("Pipeline   /   {id}", id = id,),
            lines.clone(),
            ui_text!("V Results   ↑↓ Scroll   Esc"),
        ),
        Sheet::Task => {
            let (title, lines) = a.direct.as_ref().expect("task selected").page(&a.fleet);
            let hint = if a
                .direct
                .as_ref()
                .is_some_and(|t| t.first_output().is_some())
            {
                ui_text!("V Results   ↑↓ Scroll   Esc")
            } else {
                close
            };
            (title, lines, hint)
        }
        Sheet::Reader(..) | Sheet::Picker(_) | Sheet::Appearance(_) | Sheet::Dashboard => {
            unreachable!("full-screen view")
        }
        Sheet::Details(menu) => menu.details(),
        Sheet::Invitation(pair) => {
            if pair.expired() {
                return (
                    ui_text!("Pair device").into(),
                    vec![
                        ui_text!("Invitation expired. Close this panel and run /pair again.")
                            .into(),
                    ],
                    ui_text!("Esc Close"),
                );
            }
            let hint = match pair.copy {
                _ if a.task.is_some() => ui_text!("Copying…   Esc Close"),
                CopyStatus::Ready => {
                    ui_text!("C Copy invitation   Esc Close")
                }
                CopyStatus::Copied => ui_text!("Copied to clipboard   Esc Close"),
                CopyStatus::Unavailable => {
                    ui_text!("C Retry copy   Esc Close")
                }
            };
            let mut lines = vec![
                ui_text!("Single use   ·   valid for 5 minutes").into(),
                ui_text!(
                    "Send this invitation privately. Paste it at the other device's empty prompt."
                )
                .into(),
            ];
            if matches!(pair.copy, CopyStatus::Unavailable) {
                lines.push(
                    ui_text!("Clipboard unavailable. Use V to select the text manually.").into(),
                );
            }
            if pair.revealed {
                lines.extend([
                    ui_text!("V Hide text   ·   Select only the invitation below.").into(),
                    String::new(),
                    pair.text.clone(),
                    String::new(),
                ]);
            } else {
                lines.push(ui_text!("V Show text   ·   Invitation hidden").into());
            }
            lines.push(ui_text!("Check the full device ID before approving in /fleet.").into());
            lines.push(ui_format!("Owner   {}", a.dev.id()));
            if !a.snapshot.pending.is_empty() {
                lines.insert(0, ui_text!("Request received. Press R to review.").into());
            }
            (ui_text!("Pair device").into(), lines, hint)
        }
        Sheet::Setup => (
            ui_text!("Set up local agents").into(),
            a.setup.lines(a.selected, width),
            if width < 48 {
                ui_text!("↑↓  R Rescan  PgDn  Esc Back")
            } else {
                ui_text!("↑↓ Pick   Enter Select   R Rescan   Esc Back")
            },
        ),
        Sheet::SetupReview(request) => request.review(),
        Sheet::Agents => {
            let lines = vec![
                ui_text!("Auto   ·   rank by observed quota and reset time").into(),
                a.backend_label(0),
                a.backend_label(1),
                a.backend_label(2),
                a.backend_label(3),
                String::new(),
                ui_text!("Auto uses Codex or Claude. Select Gemini CLI or OpenCode explicitly.")
                    .into(),
                ui_text!("Name @arch/claude in a goal or /analyze for a remote CLI.").into(),
                ui_text!("/model AGENT ID saves a default. @agent:ID applies to one message.")
                    .into(),
                "/agents allow AGENT [CALLS]   ·   /agents list".into(),
            ];
            (
                ui_text!("Master agent").into(),
                lines,
                if width < 48 {
                    ui_text!("↑↓ Pick   Enter   → Models   Esc")
                } else {
                    ui_text!("↑↓ Pick   Enter Select   → Models   S Setup   Esc")
                },
            )
        }
        Sheet::Confirm(title, lines, work) => (
            title.clone(),
            lines.clone(),
            match work {
                Work::Analyze(_, _, _, _, Some(_)) => ui_text!("L With stderr   Y Without   Esc"),
                Work::Analyze(..) if work.send_scope().is_some() => {
                    ui_text!("Y Analyze   O Once   Esc Cancel")
                }
                Work::Analyze(..) => ui_text!("Y Analyze    Esc Cancel    ↑↓ Scroll"),
                Work::Goal(..) => {
                    ui_text!("Y Request plan    Esc Cancel")
                }
                Work::Draft(..) => {
                    ui_text!("Y Request draft    Esc Cancel")
                }
                Work::File(_) => ui_text!("Y Download   Esc Cancel"),
                Work::Restart(_) => ui_text!("Y Restart   Esc Cancel"),
                Work::ApproveGrant(_) => {
                    ui_text!("Y Grant access   Esc Cancel")
                }
                Work::RevokeGrant(_) => {
                    ui_text!("Y Revoke access   Esc Cancel")
                }
                Work::Share(share::Action::Approve(_)) => {
                    ui_text!("Y Approve   Esc Cancel")
                }
                Work::Share(share::Action::Decline(_)) => {
                    ui_text!("Y Decline   Esc Cancel")
                }
                Work::Share(share::Action::Deliver(d)) if share::local_draft(d) => {
                    ui_text!("S Grant + run   Y Grant   Esc")
                }
                Work::Share(share::Action::Deliver(_)) => {
                    ui_text!("Y Share script   Esc Cancel")
                }
                Work::Direct(request) => request.hint(),
                Work::Chat(action) => action.hint(),
                Work::Pipeline(action) => action.hint(),
                _ => ui_text!("Y Confirm    Esc Cancel    ↑↓ Scroll"),
            },
        ),
        Sheet::Plan(plan, warnings) => {
            let lines = approval_lines(a, plan, warnings);
            (
                ui_text!("Review plan").into(),
                lines,
                ui_text!("Y Start   G End   g Top   Esc Cancel"),
            )
        }
    }
}

fn approval_lines(a: &Live, plan: &super::Plan, warnings: &[String]) -> Vec<String> {
    let spec = &plan.spec;
    let mode = if spec.each_target {
        ui_text!("each device")
    } else {
        ui_text!("split across devices")
    };
    let schedule = if plan.replicated { "Raft" } else { "direct" };
    let mut lines = vec![
        ui_format!(
            "{}   /   {}   ·   {} samples   ·   {mode}",
            spec.mission,
            spec.run,
            plan.samples,
            mode = mode,
        ),
        ui_format!(
            "{} repeats   ·   ≤{} executions   ·   {schedule}",
            spec.repeats,
            plan.max_executions,
            schedule = schedule,
        ),
        ui_text!("Execution budget   0 model calls   ·   native tasks have no sandbox").into(),
        ui_format!(
            "Transfer   {}",
            if spec.expect.is_empty() {
                ui_text!("all permitted top-level files").into()
            } else {
                spec.expect.join(", ")
            }
        ),
        ui_format!("Results   {}", plan.settings.into.display()),
    ];
    lines.splice(3..3, warnings.iter().cloned());
    if let Some(rule) = spec.retest {
        let baseline = a.fleet.label(&spec.targets[0].device);
        lines.insert(2, ui_format!("Rank by mean throughput on @{baseline}. Retest the top {} combinations {} times per device.",
            rule.top, rule.repeats,baseline=baseline,));
    }
    for (name, values) in &spec.params {
        lines.push(format!("{name}   {}", values.join(", ")));
    }
    lines.push(String::new());
    for target in &spec.targets {
        let p = &plan.programs[&target.device];
        let timeout = p
            .timeout_secs
            .map(|s| ui_format!("{s}s limit", s = s,))
            .unwrap_or_else(|| ui_text!("no timeout").into());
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
            expiry = expiry,
            limit = limit,
        ));
        if !p.outputs.is_empty() {
            lines.push(ui_format!("  Permitted files   {}", p.outputs.join(", ")));
        }
        if let Some(id) = &p.snapshot {
            lines.push(ui_format!("  Snapshot   {id}", id = id,));
        }
    }
    lines.push(String::new());
    lines.push(ui_format!(
        "Parallel limit   {} total   ·   {} per device",
        plan.settings.concurrency,
        plan.settings.worker_limit(spec)
    ));
    if plan.settings.offline {
        lines.push(
            ui_text!(
                "Offline queue   ·   wait for all workers to acknowledge before disconnecting."
            )
            .into(),
        );
        lines.push(ui_text!("Pause holds new submissions only. Accepted work continues. Retries and collection need the controller.").into());
    }
    if spec.each_target && spec.targets.len() > 1 {
        lines.push(ui_format!(
            "Comparison baseline   @{}",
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
    let starts = |template: &str| {
        template
            .split_once('{')
            .is_some_and(|(prefix, _)| !prefix.is_empty() && line.starts_with(prefix))
    };
    if matches!(sheet, Sheet::Setup) {
        if line.starts_with("Enter") || line.starts_with("I ") {
            return normal.fg(BLUE).bold();
        }
        if line.contains(ui_text!("Signed in"))
            || starts(ui_template!("Skill and MCP ready. Start a new {} session."))
        {
            return normal.fg(MINT);
        }
        if [ui_text!("Missing"), ui_text!("failed"), ui_text!("Sign in")]
            .iter()
            .any(|key| line.contains(key))
        {
            return normal.fg(SUN);
        }
    }
    if matches!(sheet, Sheet::Invitation(_)) {
        return if line.starts_with("V ") || starts(ui_template!("Owner   {}")) {
            normal.fg(BLUE).bold()
        } else if [
            ui_text!("Invitation expired. Close this panel and run /pair again."),
            ui_text!("Clipboard unavailable. Use V to select the text manually."),
        ]
        .iter()
        .any(|key| line.contains(key))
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
    if matches!(sheet, Sheet::Page(title, _) if title == ui_text!("Usage")) {
        if line.ends_with(ui_text!("·   available")) {
            return normal.fg(MINT).bold();
        }
        if line.ends_with(ui_text!("·   unknown")) {
            return normal.fg(DIM);
        }
    }
    let exit_code = starts(ui_template!("Exit code  {code}"));
    let exit_ok = exit_code && line == ui_format!("Exit code  {code}", code = 0);
    let caution = [
        ui_text!(
            "Experimental BoxLite microVM. Fresh Linux guest, offline, 1 vCPU, 256 MiB. Trust the local OCI image."
        ),
        ui_text!("Native process with your file and network permissions. No OS sandbox."),
        ui_text!(
            "Running container. Shares its files, mounts, processes and network. Only use a trusted container."
        ),
        ui_text!("uncapped"),
        ui_text!("unlimited"),
        ui_text!("all portable output names"),
        ui_text!("Runs as the worker account without a sandbox. No model call."),
        ui_text!("Automatic refresh stopped. Check /fleet and /grants."),
        ui_text!("Tracking is only available in this session."),
        ui_text!("expired"),
        ui_text!("exhausted"),
        ui_text!("No attempts left"),
        ui_text!("Insufficient grant budget"),
        ui_text!("No compatible grant for pinned inputs"),
        ui_text!("Some targets are unconfirmed. Check their status below."),
        ui_text!("uncapped attempts"),
        ui_text!("all eligible files"),
        ui_text!("No new attempts. Press A to request a new grant or L to inspect previous tasks."),
        ui_text!("No new attempts available. Check /grants."),
        ui_text!("all eligible top-level output files"),
        ui_text!("Further submissions and downloads stop. Running processes continue."),
        ui_text!("failed"),
        ui_text!("cancelled"),
        ui_text!("revoked"),
        ui_text!("unavailable"),
        ui_text!("denied"),
        ui_text!("unreachable"),
        ui_text!("left fleet"),
        ui_text!("Native tasks have no sandbox. Retries can use any listed target."),
        ui_text!("Execution budget   0 model calls   ·   native tasks have no sandbox"),
        ui_text!("Each worker chooses the runtime. Native scripts run without a sandbox."),
    ];
    if caution.iter().any(|s| line.contains(s))
        || starts(ui_template!("Reconnecting in {}s"))
        || [
            ui_template!("Execution   {backend}   ·   no sandbox"),
            ui_template!("Execution   {}   ·   no sandbox"),
        ]
        .iter()
        .filter_map(|t| t.rsplit_once('}'))
        .any(|(_, suffix)| !suffix.is_empty() && line.ends_with(suffix))
        || (exit_code && !exit_ok)
        || line.starts_with("0 ")
    {
        return normal.fg(SUN).bg(CAUTION).bold();
    }
    if line.trim_start().starts_with("SHA-256") {
        return normal.fg(DIM);
    }
    if line.starts_with('@')
        || [
            ui_template!("Caller @{}   {}"),
            ui_template!("Preferred   @{}   ·   grant {}"),
            ui_template!("Mission {}   ·   grant {}   ·   pool {}"),
            ui_template!("Planner   {agent}   ·   {handoffs}   ·   /usage for recorded tokens"),
            ui_template!("Device   {}"),
            ui_template!("Eligible CLIs   {}   ·   at most one attempt each"),
            ui_template!("Run {id}"),
        ]
        .into_iter()
        .any(starts)
    {
        return normal.fg(BLUE).bold();
    }
    if exit_ok
        || line.starts_with(ui_text!("succeeded"))
        || [
            ui_template!("  Grant   expires in {expiry}m   ·   {limit}"),
            ui_template!("  Permitted files   {}"),
            ui_template!("Transfer   {}"),
            ui_template!("Share   {}"),
            ui_template!("Argument {}   {range}"),
            ui_template!("Arguments  {}"),
            ui_template!("Outputs  {}"),
            ui_template!("Attempts   {}   ·   timeout   {}   ·   {}s remaining"),
        ]
        .into_iter()
        .any(starts)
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
// Launching an already authorized plan only needs a visible preview.
// Permission and model confirmations still require the last line.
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
    let ready = size > 0 && (!sheet.requires_full_review() || skip + size >= rows.len());
    for (i, line) in rows.into_iter().skip(skip).take(size).enumerate() {
        row(f, inside, i as u16 + 1, line);
    }
    let hint = if a.exit_at.is_some() {
        ui_text!("Press Ctrl+C again to exit")
    } else if !ready {
        ui_text!("Read to end   ↓/End   Esc Back")
    } else {
        hint
    };
    row(
        f,
        inside,
        height.saturating_sub(1),
        Line::from(hint.fg(BLUE).bold()),
    );
    (skip, ready)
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
        ui_text!("Press Ctrl+C again to exit").into()
    } else if more && sheet.requires_full_review() {
        if w < 50 {
            ui_text!("Read to end   ↓/End   Esc Back").into()
        } else {
            ui_text!("Read to end   ↓ / PgDn / End    Esc Cancel").into()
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
    (
        skip,
        r.height > 0 && (!sheet.requires_full_review() || !more),
    )
}

pub(super) fn draw(f: &mut Frame, a: &mut Live) {
    let area = f.area();
    a.review_ready = false;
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
                ui_text!("Press Ctrl+C again to exit")
            } else {
                ui_text!("Sundancer   ·   resize to 40 × 14")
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
    if matches!(a.sheet, Some(Sheet::Dashboard)) {
        a.draw_board(f);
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
            if count == 1 {
                ui_text!("1 device").to_owned()
            } else {
                ui_format!("{} devices", count)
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
                a.fleet.label(id)
            )
        } else {
            ui_format!("Enter Set up @{}   Esc Skip", a.fleet.label(id))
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
                seconds = seconds,
            )
        } else {
            ui_text!("Stopping pairing request…").into()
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
            a.fleet.label(id)
        );
        &waiting
    } else if let Some(sheet) = a.deferred.front()
        && a.note.is_empty()
    {
        if matches!(sheet, Sheet::Invitation(_)) {
            ui_text!("Invitation ready. Finish editing or clear the line with Ctrl+U to view it.")
        } else {
            ui_text!("Result ready. Finish editing or clear the line with Ctrl+U to view it.")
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
        (a.scroll, a.review_ready) = inline_review(f, a, sheet, &mut body);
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
    if let Some(hint) = a.editor.hint() {
        let command = format!(" /{} ", hint.name);
        let available = (r.width as usize).saturating_sub(command.width());
        let syntax = preview(hint.syntax, available);
        let (next, rest) = syntax.split_once(' ').unwrap_or((&syntax, ""));
        let mut spans = vec![command.fg(BLUE).bold(), next.to_owned().fg(SUN).bold()];
        if !rest.is_empty() {
            spans.push(format!(" {rest}").fg(DIM));
        }
        let space = available.saturating_sub(syntax.width());
        if !hint.detail.is_empty() && space > 6 {
            let prefix = if syntax.is_empty() { "" } else { "  ·  " };
            spans.push(preview(&format!("{prefix}{}", hint.detail), space).fg(DIM));
        }
        row(f, r, footer, Line::from(spans));
    } else if !a.editor.open() && !a.editor.text.starts_with('/') {
        let mut modes = vec![Compose::Chat, Compose::Plan];
        if a.coding.is_some() {
            modes.push(Compose::Code);
        }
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
                ui_text!("  Shift+Tab Switch  ")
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
                    ui_text!("Ask your master agent")
                }
                Compose::Chat => ui_text!("Ask a question or discuss a goal"),
                Compose::Code => ui_text!("Direct your coding agents"),
                Compose::Analyze => ui_text!("Ask about this run’s results"),
                Compose::FollowUp if r.width < 42 => {
                    ui_text!("Ask with the last answer")
                }
                Compose::FollowUp => ui_text!("Ask with the last answer as context"),
                Compose::Plan if a.thread.is_some() => {
                    ui_text!("Describe or refine your plan")
                }
                Compose::Plan if r.width < 55 => ui_text!("Describe a goal"),
                Compose::Plan => ui_text!("Describe a goal or press ↓ for actions"),
            },
        )
    };
    let label = if a.exit_at.is_some() {
        ui_text!("Press Ctrl+C again to exit")
    } else if draft.enter_completes() {
        ui_text!("Enter/Tab Complete   Esc Hide")
    } else if draft.completing_argument() {
        if r.width < 60 {
            ui_text!("↑↓ Select   Tab Complete   Esc Hide")
        } else {
            ui_text!("↑↓ Select   Tab Complete   Enter Submit   Esc Hide")
        }
    } else if draft.target_ready() {
        ui_text!("Enter Submit   Tab Complete   Esc Close")
    } else if draft.open() {
        ui_text!("↑↓ Select   Enter/Tab   Esc Close")
    } else if !draft.text.is_empty() {
        if r.width < 66 {
            ui_text!("Enter Continue   Ctrl+U Clear")
        } else {
            ui_text!("Enter Continue   Ctrl+U Clear   Tab Panel   Ctrl+C×2 Exit")
        }
    } else if draft.retry.is_some() {
        ui_text!("↑ Edit failed command   / Menu")
    } else if r.width < 66 && compact {
        ui_text!("Tab Chat   ↓ Actions   / Menu")
    } else if r.width < 66 {
        ui_text!("↓ Actions   Tab Panel   / Menu")
    } else if compact {
        ui_text!("Tab Chat   ↓ Actions   / Commands   @ Mention   Ctrl+C×2 Exit")
    } else if a.wide && a.sidebar {
        ui_text!("↓ Actions   Tab Hide panel   / Commands   @ Mention   Ctrl+C×2 Exit")
    } else {
        ui_text!("↓ Actions   Tab Panel   / Commands   @ Mention   Ctrl+C×2 Exit")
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
        (a.scroll, a.review_ready) = modal(f, area, a, sheet);
    } else {
        f.set_cursor_position((r.x + 2 + width as u16, footer + 1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{self, Language};

    #[test]
    fn every_language_marks_permissions_and_distinguishes_exit_codes() {
        let original = i18n::current();
        let page = Sheet::Page(String::new(), vec![]);
        for locale in [
            Language::English,
            Language::Chinese,
            Language::Traditional,
            Language::Japanese,
            Language::Korean,
            Language::Spanish,
        ] {
            i18n::set(locale);
            for text in [
                crate::containers::warning(None).to_owned(),
                crate::containers::execution("native"),
                ui_format!("Exit code  {code}", code = 12),
                ui_text!("uncapped attempts").to_owned(),
            ] {
                assert_eq!(
                    field_style(&page, &text).bg,
                    Some(CAUTION),
                    "{locale:?} / {text}"
                );
            }
            let code = ui_format!("Exit code  {code}", code = 0);
            assert_eq!(field_style(&page, &code).fg, Some(MINT), "{locale:?}");
            let caller = ui_format!("Caller @{}   {}", "arch", "12345678");
            assert_eq!(field_style(&page, &caller).fg, Some(BLUE), "{locale:?}");
        }
        i18n::set(original);
    }
}
