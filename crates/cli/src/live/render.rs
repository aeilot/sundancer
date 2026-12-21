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

fn overview(a: &Live, width: u16, height: u16, has_chat: bool) -> Vec<Row> {
    let mut lines = Vec::new();
    let s = &a.snapshot;
    if let Some(pending) = s.inbox.first() {
        lines.push(Line::from(vec![
            format!("{} script request(s)   ", s.inbox.len())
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
            format!("{} pairing request(s)   ·   /fleet", s.pending.len()).fg(SUN),
        ));
    }
    if let Some(run) = &s.summary {
        let (state, tint) = if run.pending == 0 {
            if run.complete() {
                ("Complete", MINT)
            } else {
                ("Needs review", SUN)
            }
        } else if s.paused {
            ("Paused", SUN)
        } else if s
            .controller
            .as_deref()
            .is_some_and(|v| !matches!(v, "running" | "starting"))
        {
            ("Controller stopped", SUN)
        } else if s.controller.is_none() {
            ("In progress · last recorded", BLUE)
        } else {
            ("Running", BLUE)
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
            header.push(format!("   {}/{} valid", run.valid, run.tasks).fg(BLUE));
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
                    format!("  +{extra} more")
                } else {
                    String::new()
                };
                lines.push(Line::from(vec![
                    "Output   ".fg(DIM),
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
                format!(
                    "{} retried   {} failed   {} blocked",
                    run.retried, run.failed, run.blocked
                )
                .fg(SUN),
            ));
        }
        if let Some(stage) = &run.retest {
            let label = if stage.winners.is_empty() {
                "Initial sweep"
            } else {
                "Retest"
            };
            lines.push(dim(&format!(
                "{label}   ·   top {} on @{}   ·   {} repeats each",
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
                    "All samples received   ·   keep workers awake".fg(MINT),
                ));
            } else if run
                .retest
                .as_ref()
                .is_some_and(|s| s.winners.is_empty() && queue.received == s.initial)
            {
                lines.push(dim(
                    "First stage received   ·   reconnect for selection and retest",
                ));
            } else {
                lines.push(dim(&format!(
                    "Offline queue   {}/{} received   ·   stay connected",
                    queue.received, run.tasks
                )));
            }
        }
        if !compact {
            lines.push(Line::default());
        }
        if run.devices.len() > 1 {
            let allocation = if run.devices[0].assigned.is_some() {
                "PER DEVICE"
            } else {
                "SHARED QUEUE"
            };
            lines.push(dim(allocation));
            for device in run.devices.iter().take(5) {
                let label = a.fleet.label(&device.device);
                let mut line = Line::from(format!("@{label:<12} ").fg(BLUE));
                if let Some(goal) = device.assigned {
                    let size = usize::from(width.saturating_sub(42)).clamp(4, 22);
                    line.spans.extend(meter(device.valid, goal, size).spans);
                } else {
                    line.spans.push(format!("{} valid", device.valid).bold());
                }
                if device.active > 0 {
                    line.spans
                        .push(format!("   {} active", device.active).fg(SUN));
                } else if width >= 56 {
                    line.spans
                        .push(format!("   {} attempts", device.attempts).fg(DIM));
                }
                lines.push(line);
            }
            if run.devices.len() > 5 {
                lines.push(dim(&format!("+ {} more devices", run.devices.len() - 5)));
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
                format!("{}   {detail}", r["state"].as_str().unwrap_or("")).fg(DIM),
            ]));
        }
        if let Some(problem) = run.problems.first() {
            lines.push(Line::from(
                clean(&format!("{}   {}", problem["task"], problem["reason"])).fg(SUN),
            ));
        }
        if run.pending > 0 && (s.paused || state == "Controller stopped") {
            lines.push(dim("Use /resume to schedule the remaining samples."));
        }
        if run.complete() {
            lines.push(Line::from(vec![
                "/analyze".fg(BLUE).bold(),
                "   Ask about these results".into(),
            ]));
        }
        if run.pending == 0 {
            lines.push(Line::from(vec![
                "/report".fg(BLUE),
                "    Verify result files".fg(DIM),
            ]));
        }
    } else {
        lines.push(Line::from("What would you like to run?".bold()));
        lines.push(dim(
            "Describe a goal to preview a plan, or choose an action.",
        ));
        lines.push(Line::default());
        lines.push(Line::from("Distributed Agent Harness".fg(BLUE).bold()));
        lines.push(Line::from(vec![
            "/setup    ".fg(BLUE).bold(),
            if width >= 51 {
                a.setup.summary()
            } else {
                "Set up local agents".into()
            }
            .into(),
        ]));
        if a.fleet.members.len() <= 1 {
            lines.push(Line::from(vec![
                "/pair     ".fg(BLUE),
                "Connect another device".into(),
            ]));
            lines.push(Line::from(vec![
                "/node     ".fg(BLUE),
                "Start a local worker".into(),
            ]));
        } else {
            lines.push(Line::from(vec![
                "/grants   ".fg(BLUE),
                "Choose an approved program".into(),
            ]));
            lines.push(Line::from(vec![
                "/doctor   ".fg(BLUE),
                "Check device connections".into(),
            ]));
        }
        lines.push(Line::from(vec![
            "/start    ".fg(BLUE),
            "Try a CPU comparison".into(),
        ]));
        lines.push(Line::from(vec![
            "/mcp      ".fg(BLUE),
            "Connect your agent".into(),
        ]));
        lines.push(Line::default());
        lines.push(dim("Review model requests and script starts separately."));
    }
    lines
}

fn control(a: &Live, height: u16) -> Vec<Row> {
    let mut lines = vec![Line::from("Mission Control".fg(SUN).bold())];
    let s = &a.snapshot;
    let tight = height < 21;
    if !tight {
        lines.push(Line::default());
    }
    lines.push(dim("DEVICES"));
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
            _ if local => ("this device".into(), DIM),
            Some((true, 0)) => ("online".into(), MINT),
            Some((true, 1)) => ("online · 1 grant".into(), MINT),
            Some((true, n)) => (format!("online · {n} grants"), MINT),
            Some((false, _)) => ("unreachable".into(), SUN),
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
            lines.push(dim(&format!("  {} valid   {} active", d.valid, d.active)));
        }
    }
    if a.fleet.members.len() > limit {
        lines.push(dim(&format!(
            "+{} more   /fleet",
            a.fleet.members.len() - limit
        )));
    }
    if let Some(task) = &a.direct {
        if !tight {
            lines.push(Line::default());
        }
        let label = a.fleet.label(task.field("device"));
        lines.push(Line::from(vec![
            "DIRECT TASK   ".fg(DIM),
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
        lines.push(dim("CURRENT RUN"));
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
                format!("{} failed   {} blocked", run.failed, run.blocked).fg(SUN),
            ));
        } else if run.pending > 0 {
            lines.push(dim(&format!(
                "{} pending   {} retried",
                run.pending, run.retried
            )));
        }
        if height >= 16
            && let Some(state) = &s.controller
        {
            lines.push(dim(&format!("Controller   {state}")));
        }
    }
    if !tight {
        lines.push(Line::default());
    }
    lines.push(dim("MASTER AGENT"));
    lines.push(Line::from(vec![
        AGENTS[a.agent].fg(MINT).bold(),
        "   /agents".fg(DIM),
    ]));
    for value in s
        .resources
        .iter()
        .filter(|v| {
            v.ends_with("·   unknown")
                || v.ends_with("·   exhausted")
                || v.ends_with("·   available")
        })
        .take(4)
    {
        let color = if value.ends_with("·   exhausted") {
            SUN
        } else if value.ends_with("·   available") {
            MINT
        } else {
            DIM
        };
        lines.push(Line::from(
            preview(&value.replace("·   unknown", "·   no quota data"), 32).fg(color),
        ));
    }
    if s.turns > 0 {
        lines.push(text(&format!("{} recorded tokens", s.tokens)));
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
        row(f, area, 0, dim("  No matches"));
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
    let close = "↑↓ Scroll    Esc Close";
    match sheet {
        Sheet::Fleet(selected) => {
            let mut lines = Vec::new();
            let mut hint = close;
            let pending = &a.snapshot.pending;
            if let Some(peer) = selected
                && let Some(index) = pending.iter().position(|id| id == peer)
            {
                lines.push(format!("Pending   {} / {}", index + 1, pending.len()));
                lines.push(peer.clone());
                if pending.len() > 1 {
                    let start = index.saturating_sub(2).min(pending.len().saturating_sub(5));
                    for id in pending.iter().skip(start).take(5) {
                        let mark = if id == peer { "›" } else { " " };
                        lines.push(format!("{mark} {}…{}", &id[..10], &id[id.len() - 8..]));
                    }
                }
                lines.push(String::new());
                hint = "↑↓ Pick  Enter Review  Esc Close";
            }
            for id in &a.snapshot.joining {
                lines.push(format!("Approved   ·   waiting for {id}"));
            }
            for (id, name) in &a.fleet.members {
                let tag = if *id == a.dev.id().to_string() {
                    "this device"
                } else {
                    "paired"
                };
                let reachability = match a.availability.status(id) {
                    Some((true, _)) => "   ·   online",
                    Some((false, _)) => "   ·   unreachable",
                    None => "",
                };
                lines.extend([
                    format!("@{name:<14}   ·   {tag}{reachability}"),
                    id.clone(),
                    String::new(),
                ]);
            }
            ("Fleet".into(), lines, hint)
        }
        Sheet::PairRequest(peer) => (
            "Review pairing request".into(),
            vec![
                "Compare the full ID with the device asking to join.".into(),
                String::new(),
                peer.clone(),
                String::new(),
                "Approval lets this device join the fleet. It grants no execution rights.".into(),
            ],
            "Y Approve  N Reject  Esc Back",
        ),
        Sheet::Page(title, lines) => (title.clone(), lines.clone(), close),
        Sheet::Task => {
            let (title, lines) = a.direct.as_ref().expect("task selected").page(&a.fleet);
            (title, lines, close)
        }
        Sheet::Reader(..) | Sheet::Picker(_) => unreachable!("full-screen view"),
        Sheet::Details(menu) => menu.details(),
        Sheet::Invitation(pair) => {
            if pair.expired() {
                return (
                    "Pair device".into(),
                    vec!["Invitation expired. Close this panel and run /pair again.".into()],
                    "Esc Close",
                );
            }
            let hint = match pair.copy {
                _ if a.task.is_some() => "Copying…   Esc Close",
                CopyStatus::Ready => "C Copy invitation   Esc Close",
                CopyStatus::Copied => "Copied to clipboard   Esc Close",
                CopyStatus::Unavailable => "C Retry copy   Esc Close",
            };
            let mut lines = vec![
                if matches!(pair.copy, CopyStatus::Unavailable) {
                    "Clipboard unavailable. Select the full invitation below. Enlarge the window if needed.".into()
                } else {
                    "Paste this private invitation in Sundancer on the other device.".into()
                },
                "Single use   ·   valid for 5 minutes".into(),
                String::new(),
                pair.text.clone(),
                String::new(),
                "Check the full device ID before approving in /fleet.".into(),
                format!("Owner   {}", a.dev.id()),
            ];
            if !a.snapshot.pending.is_empty() {
                lines.insert(0, "Request received. Press R to review.".into());
            }
            ("Pair device".into(), lines, hint)
        }
        Sheet::Setup => (
            "Set up local agents".into(),
            a.setup.lines(a.selected, width),
            if width < 48 {
                "↑↓  R Rescan  PgDn  Esc Back"
            } else {
                "↑↓ Pick   Enter Select   R Rescan   Esc Back"
            },
        ),
        Sheet::SetupReview(request) => request.review(),
        Sheet::Agents => {
            let lines = vec![
                "Auto   ·   rank by observed quota and reset time".into(),
                a.setup.agent_label(0),
                a.setup.agent_label(1),
                String::new(),
                "Auto tries each available local CLI once. Pinning one disables handoff.".into(),
                "Name @arch/claude in a goal or /analyze for a remote CLI.".into(),
                "Monitoring and script execution never invoke Pilot.".into(),
            ];
            (
                "Master agent".into(),
                lines,
                if width < 48 {
                    "↑↓ Pick   Enter   S Setup   Esc"
                } else {
                    "↑↓ Choose   Enter Select   S Setup   Esc Cancel"
                },
            )
        }
        Sheet::Confirm(title, lines, work) => (
            title.clone(),
            lines.clone(),
            match work {
                Work::Analyze(..) => "Y Analyze    Esc Cancel    ↑↓ Scroll",
                Work::Goal(..) => "Y Request plan    Esc Cancel",
                Work::Draft(..) | Work::Share(share::Action::Design(..)) => {
                    "Y Request draft    Esc Cancel"
                }
                Work::ApproveGrant(_) => "Y Grant access   Esc Cancel",
                Work::RevokeGrant(_) => "Y Revoke access   Esc Cancel",
                Work::Share(share::Action::Approve(_)) => "Y Approve   Esc Cancel",
                Work::Share(share::Action::Decline(_)) => "Y Decline   Esc Cancel",
                Work::Share(share::Action::Deliver(_)) => "Y Share script   Esc Cancel",
                Work::Direct(request) => request.hint(),
                _ => "Y Confirm    Esc Cancel    ↑↓ Scroll",
            },
        ),
        Sheet::Plan(plan, warnings) => {
            let lines = approval_lines(a, plan, warnings);
            (
                "Review plan".into(),
                lines,
                "Y Start    Esc Cancel    ↑↓ Scroll",
            )
        }
    }
}

fn approval_lines(a: &Live, plan: &super::Plan, warnings: &[String]) -> Vec<String> {
    let spec = &plan.spec;
    let mode = if spec.each_target {
        "each device"
    } else {
        "split across devices"
    };
    let schedule = if plan.replicated { "Raft" } else { "direct" };
    let mut lines = vec![
        format!(
            "{}   /   {}   ·   {} samples   ·   {mode}",
            spec.mission, spec.run, plan.samples
        ),
        format!(
            "{} repeats   ·   ≤{} executions   ·   {schedule}",
            spec.repeats, plan.max_executions
        ),
        "Execution budget   0 model calls   ·   native processes, no sandbox".into(),
        format!(
            "Transfer   {}",
            if spec.expect.is_empty() {
                "all permitted top-level files".into()
            } else {
                spec.expect.join(", ")
            }
        ),
        format!("Results   {}", plan.settings.into.display()),
    ];
    lines.splice(3..3, warnings.iter().cloned());
    if let Some(rule) = spec.retest {
        let baseline = a.fleet.label(&spec.targets[0].device);
        lines.insert(2, format!(
            "Rank by mean throughput on @{baseline}. Retest the top {} combinations {} times per device.",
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
            .map(|s| format!("{s}s limit"))
            .unwrap_or_else(|| "no timeout".into());
        lines.push(format!(
            "@{}  {} {}   ·   {}   ·   {timeout}",
            a.fleet.label(&target.device),
            p.os,
            p.arch,
            target.grant
        ));
        lines.push(format!("  SHA-256   {}", p.digest));
        let expiry = p
            .expires_ms
            .saturating_sub(sundancer_beacon::now_ms())
            .max(0)
            / 60_000;
        let limit = p
            .max_runs
            .map(|n| match p.remaining_runs {
                Some(left) => format!("{left} of {n} attempts left"),
                None => format!("{n} attempts total"),
            })
            .unwrap_or_else(|| "uncapped attempts".into());
        lines.push(format!("  Grant   expires in {expiry}m   ·   {limit}"));
        if !p.outputs.is_empty() {
            lines.push(format!("  Permitted files   {}", p.outputs.join(", ")));
        }
        if let Some(id) = &p.snapshot {
            lines.push(format!("  Snapshot   {id}"));
        }
    }
    lines.push(String::new());
    lines.push(format!(
        "Parallel limit   {} total   ·   {} per device",
        plan.settings.concurrency,
        plan.settings.worker_limit(spec)
    ));
    if plan.settings.offline {
        lines.push(
            "Offline queue   ·   wait for all workers to acknowledge before disconnecting.".into(),
        );
        lines.push("Pause holds new submissions only. Accepted work continues. Retries and collection need the controller.".into());
    }
    if spec.each_target && spec.targets.len() > 1 {
        lines.push(format!(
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
    if matches!(sheet, Sheet::Setup) {
        if line.starts_with("Enter") {
            return normal.fg(BLUE).bold();
        }
        if line.contains("Signed in") {
            return normal.fg(MINT);
        }
        if line.contains("Missing") || line.contains("failed") || line.contains("Sign in") {
            return normal.fg(SUN);
        }
    }
    if matches!(sheet, Sheet::Invitation(_) | Sheet::Agents) {
        return normal;
    }
    if matches!(sheet, Sheet::Fleet(_)) && line.starts_with('›') {
        return normal.bg(SELECTED).bold();
    }
    if matches!(sheet, Sheet::Page(title, _) if title == "Usage") {
        if line.ends_with("·   available") {
            return normal.fg(MINT).bold();
        }
        if line.ends_with("·   unknown") {
            return normal.fg(DIM);
        }
    }
    if [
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

fn modal(f: &mut Frame, area: Rect, a: &Live, sheet: &Sheet) -> (usize, bool) {
    // Manual selection across wrapped lines must not pick up borders,
    // indentation or text from the workspace behind the dialog.
    let (w, pad, borders) = if matches!(sheet, Sheet::Invitation(_)) {
        (area.width, 0, Borders::TOP | Borders::BOTTOM)
    } else {
        (area.width.saturating_sub(4).min(94), 3, Borders::ALL)
    };
    let inner = usize::from(w.saturating_sub(2 * pad)).max(1);
    let (title, lines, hint) = sheet_lines(a, sheet, inner);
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
        } else if matches!(sheet, Sheet::Setup) && i < 2 || matches!(sheet, Sheet::Agents) && i < 3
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
    f.render_widget(Clear, panel);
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
        "Press Ctrl+C again to exit".into()
    } else if more && sheet.requires_full_review() {
        if w < 50 {
            "Read to end   ↓/End   Esc Back".into()
        } else {
            "Read to end   ↓ / PgDn / End    Esc Cancel".into()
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
    workspace(f, a);
    a.theme.apply(f.buffer_mut());
}

fn workspace(f: &mut Frame, a: &mut Live) {
    let area = f.area();
    a.review_end_visible = false;
    a.too_small = area.width < 40 || area.height < 14;
    if a.too_small {
        f.render_widget(
            Paragraph::new(if a.exit_at.is_some() {
                "Press Ctrl+C again to exit"
            } else {
                "Sundancer   ·   resize to 40 × 14"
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
    row(
        f,
        r,
        top,
        Line::from(format!("{count} device{}", if count == 1 { "" } else { "s" }).fg(DIM))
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
    let waiting;
    let note = if let Some(join) = &a.join_wait {
        let ms = join
            .expires_ms
            .saturating_sub(sundancer_beacon::now_ms())
            .max(0);
        let seconds = (ms as u64).div_ceil(1000);
        waiting = if join.stop.is_some() {
            format!("Waiting for the fleet owner   ·   {seconds}s left   ·   Esc Stop waiting")
        } else {
            "Stopping pairing request…".into()
        };
        &waiting
    } else if let Some(sheet) = a.deferred.front()
        && a.note.is_empty()
    {
        if matches!(sheet, Sheet::Invitation(_)) {
            "Invitation ready. Finish editing or clear the line with Ctrl+U to view it."
        } else {
            "Result ready. Finish editing or clear the line with Ctrl+U to view it."
        }
    } else {
        &a.note
    };
    if !note.is_empty() {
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
    if compact {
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
    if a.current.is_some() && !a.editor.open() && !a.editor.text.starts_with('/') {
        let mut modes = vec![Compose::Plan, Compose::Analyze];
        if a.chat.as_ref().is_some_and(|chat| chat.has_reply) {
            modes.push(Compose::FollowUp);
        }
        let mut tabs = Vec::new();
        for mode in modes {
            if mode == a.compose {
                tabs.push(format!(" › {} ", mode.label()).bg(SELECTED).bold());
            } else if r.width >= 66 {
                tabs.push(format!(" {} ", mode.label()).fg(DIM));
            }
        }
        tabs.push(
            if r.width < 42 {
                "  Shift+Tab  "
            } else {
                "  Shift+Tab Switch  "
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
                Compose::Analyze => "Ask about this run’s results",
                Compose::FollowUp if r.width < 42 => "Ask with the last answer",
                Compose::FollowUp => "Ask with the last answer as context",
                Compose::Plan if r.width < 55 => "Describe a goal",
                Compose::Plan => "Describe a goal or press ↓ for actions",
            },
        )
    };
    let label = if a.exit_at.is_some() {
        "Press Ctrl+C again to exit"
    } else if draft.target_ready() {
        "Enter Submit   Tab Complete   Esc Close"
    } else if draft.open() {
        "↑↓ Select   Enter/Tab   Esc Close"
    } else if !draft.text.is_empty() {
        if r.width < 66 {
            "Enter Continue   Ctrl+U Clear"
        } else {
            "Enter Continue   Ctrl+U Clear   Tab Panel   Ctrl+C×2 Exit"
        }
    } else if draft.retry.is_some() {
        "↑ Edit failed command   / Menu"
    } else if r.width < 66 && compact {
        "Tab Chat   ↓ Actions   / Menu"
    } else if r.width < 66 {
        "↓ Actions   Tab Panel   / Menu"
    } else if compact {
        "Tab Chat   ↓ Actions   / Commands   @ Mention   Ctrl+C×2 Exit"
    } else if a.wide && a.sidebar {
        "↓ Actions   Tab Hide panel   / Commands   @ Mention   Ctrl+C×2 Exit"
    } else {
        "↓ Actions   Tab Panel   / Commands   @ Mention   Ctrl+C×2 Exit"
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
            Line::from(AGENTS[a.agent].fg(BLUE)).right_aligned(),
        );
    }
    if let Some(sheet) = &a.sheet {
        f.render_widget(Clear, area);
        (a.scroll, a.review_end_visible) = modal(f, area, a, sheet);
    } else {
        f.set_cursor_position((r.x + 2 + width as u16, footer + 1));
    }
}
