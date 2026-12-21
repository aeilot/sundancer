use super::{AGENTS, CopyStatus, Live, Sheet};
use crate::{
    MentionKind,
    ui::{self, BLUE, DIM, MINT, SUN},
};
use ratatui::{
    prelude::*,
    widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap},
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

type Row = Line<'static>;
fn clean(s: &str) -> String {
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

fn conversation(a: &Live, width: u16) -> Vec<Row> {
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
        lines.push(Line::default());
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
        lines.push(Line::from(vec![
            run.mission.clone().bold(),
            format!("   /   {}    ", run.run).fg(DIM),
            state.fg(tint),
        ]));
        lines.push(Line::default());
        lines.push(meter(
            run.valid,
            run.tasks,
            usize::from(width.saturating_sub(16)).min(42),
        ));
        lines.push(dim(&format!(
            "{} attempts   {} retried   {} failed   {} blocked",
            run.attempts, run.retried, run.failed, run.blocked
        )));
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
        lines.push(Line::default());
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
        if run.pending == 0 {
            lines.push(text(
                "Use /report to verify raw files and view the comparison.",
            ));
            lines.push(dim(
                "/save NAME   Reuse this experiment without a model call.",
            ));
        } else if s.paused || state == "Controller stopped" {
            lines.push(dim("Use /resume to schedule the remaining samples."));
        }
        if let Some(prior) = &s.last {
            lines.push(Line::default());
            lines.push(Line::from(
                "Last exchange   ·   /history   ·   /followup".fg(BLUE),
            ));
            lines.push(dim(&prior.question.chars().take(96).collect::<String>()));
            lines.push(text(&prior.summary.chars().take(160).collect::<String>()));
        }
    } else {
        lines.push(Line::from("What would you like to run?".bold()));
        lines.push(Line::default());
        if a.fleet.members.len() <= 1 {
            lines.push(text(
                "Pair another device with /pair or paste an invitation with /join.",
            ));
            lines.push(dim(
                "To try this device alone, enter /node then /start @local.",
            ));
        } else {
            lines.push(text(
                "Try /start for a CPU comparison. Check device connections with /doctor.",
            ));
        }
        lines.push(Line::default());
        lines.push(Line::from("Distributed Agent Harness".fg(BLUE).bold()));
        lines.push(text("/mcp      Connect an agent to this workspace"));
        lines.push(text("/grants   Find approved programs on your devices"));
        lines.push(text(
            "/task     Run one program   ·   /tasks   Check progress",
        ));
        lines.push(Line::default());
        lines.push(text("/send     Share an existing script for review"));
        lines.push(text("/start    Compare devices with the included script"));
        lines.push(dim("Plain text asks Pilot for a plan after confirmation."));
    }
    if !s.pending.is_empty() {
        lines.push(Line::from(
            format!("{} pairing request(s)   ·   /fleet", s.pending.len()).fg(SUN),
        ));
    }
    lines
}

fn control(a: &Live) -> Vec<Row> {
    let mut lines = vec![
        Line::from("Mission Control".fg(SUN).bold()),
        Line::default(),
        dim("FLEET"),
    ];
    for (id, label) in a.fleet.members.iter().take(6) {
        let detail = if *id == a.dev.id().to_string() {
            "local"
        } else {
            "paired"
        };
        lines.push(Line::from(vec![
            format!("@{label:<12} ").fg(BLUE),
            format!("{}  {detail}", &id[..8]).into(),
        ]));
    }
    if let Some(run) = &a.snapshot.summary {
        lines.extend([
            Line::default(),
            dim("EXPERIMENT"),
            text(&run.run),
            meter(run.valid, run.tasks, 15),
            dim(&format!(
                "{} pending   {} blocked",
                run.pending, run.blocked
            )),
        ]);
        if let Some(state) = &a.snapshot.controller {
            lines.push(dim(&format!("Controller   {state}")));
        }
    }
    lines.extend([Line::default(), dim("PILOT")]);
    lines.extend(a.snapshot.resources.iter().take(6).map(|s| text(s)));
    lines.extend([
        Line::default(),
        text(&format!("{} recorded tokens", a.snapshot.tokens)),
        dim(&format!("{} usage records", a.snapshot.turns)),
    ]);
    lines
}

fn suggestions(f: &mut Frame, r: Rect, a: &Live) {
    let opts = a.editor.options();
    let h = (opts.len().clamp(1, 7) as u16).min(r.height);
    let area = Rect::new(r.x, r.bottom() - h, r.width, h);
    f.render_widget(Clear, area);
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
            ]),
        );
    }
}

fn sheet_lines(a: &Live, sheet: &Sheet) -> (String, Vec<String>, &'static str) {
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
                lines.extend([format!("@{name}   ·   {tag}"), id.clone(), String::new()]);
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
        Sheet::Agents => {
            let lines = vec![
                "Auto   ·   rank by observed quota and reset time".into(),
                "Codex   ·   use only the local Codex CLI".into(),
                "Claude Code   ·   use only the local Claude CLI".into(),
                String::new(),
                "Auto tries each available local CLI once. Pinning one disables handoff.".into(),
                "Name @arch/claude in a goal or /analyze for a remote CLI.".into(),
                "Monitoring and script execution never invoke Pilot.".into(),
            ];
            (
                "Master agent".into(),
                lines,
                "↑↓ Choose    Enter Select    Esc Cancel",
            )
        }
        Sheet::Confirm(title, lines, _) => (
            title.clone(),
            lines.clone(),
            "Y Confirm    Esc Cancel    ↑↓ Scroll",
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

fn modal(f: &mut Frame, area: Rect, a: &Live, sheet: &Sheet) -> (u16, bool) {
    let (title, lines, hint) = sheet_lines(a, sheet);
    // Manual selection across wrapped lines must not pick up borders,
    // indentation or text from the workspace behind the dialog.
    let (w, pad, borders) = if matches!(sheet, Sheet::Invitation(_)) {
        (area.width, 0, Borders::TOP | Borders::BOTTOM)
    } else {
        (area.width.saturating_sub(4).min(94), 3, Borders::ALL)
    };
    let inner = usize::from(w.saturating_sub(2 * pad)).max(1);
    let mut body = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let active = matches!(sheet, Sheet::Agents) && a.selected == i;
        let prefix = if active { "› " } else { "" };
        let mut s = prefix.to_string();
        let mut width = prefix.width();
        for c in clean(line).chars() {
            let n = c.width().unwrap_or(0);
            if width + n > inner {
                body.push(text(&s));
                s.clear();
                width = 0;
            }
            width += n;
            s.push(c);
        }
        body.push(if active {
            Line::from(s.fg(MINT).bold())
        } else {
            text(&s)
        });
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
            .borders(borders)
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(DIM))
            .title(format!("  {}  ", clean(&title)).fg(SUN).bold()),
        panel,
    );
    let skip = usize::from(a.scroll).min(body.len().saturating_sub(r.height as usize));
    let more = body.len() > skip + r.height as usize;
    f.render_widget(Paragraph::new(body).scroll((skip as u16, 0)), r);
    let hint = if more && sheet.requires_full_review() {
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
    row(
        f,
        panel,
        h.saturating_sub(2),
        Line::from(format!("   {hint}").fg(BLUE)),
    );
    (skip as u16, !more)
}

pub(super) fn draw(f: &mut Frame, a: &mut Live) {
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
    let compact = a.expanded && r.width < 96;
    if a.expanded && !compact {
        let x = main.right() - 34;
        for i in 0..main.height {
            row(f, Rect::new(x, main.y, 1, main.height), i, dim("│"));
        }
        f.render_widget(
            Paragraph::new(control(a)),
            Rect::new(x + 2, main.y, 32, main.height),
        );
        main.width -= 36;
    }
    let mut body = main;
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
        let n = body.height.min(3);
        body.height -= n;
        let color = if a.error { SUN } else { MINT };
        f.render_widget(
            Paragraph::new(clean(note).fg(color)).wrap(Wrap { trim: false }),
            Rect::new(main.x, body.bottom(), main.width, n),
        );
    }
    let lines = if compact {
        control(a)
    } else {
        conversation(a, main.width)
    };
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), body);
    if a.editor.open() {
        suggestions(f, main, a);
    }
    row(f, r, footer, dim(&"─".repeat(r.width.into())));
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
            "Describe a goal or type / for commands",
        )
    };
    let label = if a.exit_at.is_some() {
        "Press Ctrl+C again to exit"
    } else if draft.target_ready() {
        "Enter Submit   Tab Complete   Esc Close"
    } else if draft.open() {
        "↑↓ Select   Enter/Tab   Esc Close"
    } else if draft.text.is_empty() && draft.retry.is_some() {
        "↑ Edit failed command   / Menu"
    } else if r.width < 66 {
        "Tab Panel   / Menu   @ Ref   ^C×2"
    } else if a.expanded {
        "Tab Chat   / Commands   @ Mention   Ctrl+C×2 Exit"
    } else {
        "Tab Mission Control   / Commands   @ Mention   Ctrl+C×2 Exit"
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
        (a.scroll, a.review_end_visible) = modal(f, area, a, sheet);
    } else {
        f.set_cursor_position((r.x + 2 + width as u16, footer + 1));
    }
}
