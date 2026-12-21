use super::*;
use ratatui::{
    prelude::*,
    widgets::{Block, BorderType, Clear, Paragraph, Wrap},
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub(crate) const SUN: Color = Color::Rgb(255, 155, 84);
pub(crate) const MINT: Color = Color::Rgb(105, 206, 166);
pub(crate) const BLUE: Color = Color::Rgb(118, 172, 237);
pub(crate) const DIM: Color = Color::Rgb(139, 148, 163);
type Row = Line<'static>;
fn label(s: &str) -> Row {
    Line::from(s.to_owned().fg(DIM))
}
fn space() -> Row {
    Line::default()
}
fn bar(n: u16, max: u16, w: u16) -> Row {
    let v = n * w / max;
    Line::from(vec![
        "━".repeat(v.into()).fg(SUN),
        "─".repeat((w - v).into()).fg(DIM),
        format!("  {n:>2}/{max}").into(),
    ])
}
fn row(f: &mut Frame, r: Rect, y: u16, l: impl Into<Row>) {
    if y < r.height {
        f.render_widget(l.into(), Rect::new(r.x, r.y + y, r.width, 1))
    }
}
fn feed(f: &mut Frame, r: Rect, lines: Vec<Row>) {
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), r)
}
fn control(f: &mut Frame, r: Rect, a: &App) {
    let mut lines = vec![
        "Mission Control".fg(SUN).bold().into(),
        space(),
        label("DEVICES"),
        Line::from(vec![
            "● ".fg(MINT),
            "macbook-air".bold(),
            "   Local".fg(DIM),
        ]),
        label("  Apple M4 · 16 GB"),
        Line::from(vec!["● ".fg(MINT), "arch-desktop".bold(), "  LAN".fg(DIM)]),
        label("  RTX 4060 · 8 GB"),
    ];
    if a.paired {
        lines.push(Line::from(vec![
            "● ".fg(MINT),
            "lab-server".bold(),
            "    Tailscale".fg(DIM),
        ]))
    }
    if r.height < 18 {
        lines.retain(|l| !l.to_string().starts_with("  ") && l.width() > 0);
    }
    if a.phase != Phase::Idle {
        lines.extend([
            space(),
            label("TASKS"),
            "✓  Prepare scripts".fg(MINT).into(),
            format!(
                "{}  Benchmarks   {}/100",
                if a.done == 100 { "✓" } else { "›" },
                a.done
            )
            .into(),
            if a.done == 100 {
                "✓  report.md".fg(MINT).into()
            } else {
                label("○  Compare results")
            },
        ]);
    }
    lines.extend([space(), label("5H REMAINING")]);
    for (name, n) in [("Claude", 62), ("Codex ", 81)] {
        let mut b = bar(n, 100, 11);
        b.spans.insert(0, format!("{name}   ").into());
        *b.spans.last_mut().unwrap() = format!("  {n}%").into();
        lines.push(b);
    }
    if r.height as usize >= lines.len() + 3 {
        lines.extend([space(), label("ACTIVITY")]);
        if a.activity.is_empty() {
            lines.push(label("Waiting for a mission"))
        }
        for s in a.activity.iter().rev().take(3) {
            lines.push(Line::from(vec!["· ".fg(BLUE), s.clone().into()]))
        }
    }
    feed(f, r, lines);
}

fn chat(f: &mut Frame, r: Rect, a: &App) {
    if a.phase == Phase::Idle {
        let mut lines = vec![
            "What shall we work on?".bold().into(),
            space(),
            Line::from(vec![
                "●  ".fg(MINT),
                "macbook-air      ".bold(),
                "M4 · Claude Code".fg(DIM),
            ]),
            Line::from(vec![
                "●  ".fg(MINT),
                "arch-desktop     ".bold(),
                "RTX 4060 · Codex".fg(DIM),
            ]),
        ];
        if a.paired {
            lines.push("●  lab-server       CPU · Tailscale".fg(MINT).into())
        }
        lines.extend([
            space(),
            label("TRY A MISSION"),
            EXAMPLE.into(),
            Line::from(vec![
                "Enter".fg(SUN),
                "  Preview plan     ".fg(DIM),
                "/".fg(SUN),
                "  More actions".fg(DIM),
            ]),
        ]);
        feed(f, r, lines);
        return;
    }
    let (status, tint) = match a.phase {
        Phase::Done => ("Complete", MINT),
        Phase::Paused => ("Paused", BLUE),
        _ => ("Running", SUN),
    };
    let mut lines = vec![
        Line::from(vec![
            "› ".fg(SUN).bold(),
            a.prompt.chars().take(80).collect::<String>().bold(),
        ]),
        space(),
        Line::from(vec![
            "☼  ".fg(SUN),
            "Sundancer".bold(),
            format!("   via {}", AGENTS[a.agent]).fg(DIM),
        ]),
        "   Both devices are using the same benchmark script.".into(),
        space(),
        Line::from(vec![
            "   Inference benchmark".bold(),
            format!("   {status} · {}%", a.done).fg(tint),
        ]),
        space(),
    ];
    for (name, n) in ["Metal", "CUDA "].into_iter().zip(a.counts()) {
        let mut b = bar(n, 50, r.width.saturating_sub(22).min(30));
        b.spans.insert(0, format!("   {name}   ").into());
        lines.push(b);
    }
    lines.push(space());
    lines.push(match a.phase {
        Phase::Done => "   ✓  report.md ready  ·  /report".fg(MINT).into(),
        Phase::Paused => label("   Simulation paused  ·  /resume"),
        _ => label("   Next  Compare results and generate report.md"),
    });
    if r.height >= 18 && a.expanded {
        lines.extend([space(), space(), label("   LATEST SAMPLE   ·   TOKENS/S")]);
        for (name, n) in ["Metal", "CUDA "].into_iter().zip(a.counts()) {
            let mut spark = String::new();
            for j in n.saturating_sub(21)..n {
                spark.push(
                    ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'][((j * 17 + j * j + 3) % 7) as usize],
                );
            }
            let rate = if n == 0 {
                "—".into()
            } else {
                format!(
                    "{:.1}",
                    if name == "Metal" { 42.0 } else { 78.1 } + f32::from(n % 7) * 0.3
                )
            };
            lines.push(Line::from(vec![
                format!("   {name}   ").into(),
                spark.fg(BLUE),
                format!("   {rate}").into(),
            ]));
        }
    }
    feed(f, r, lines);
}

fn suggestions(f: &mut Frame, main: Rect, a: &App) {
    let mention = matches!(a.view, View::Mention(_));
    let options = a.options();
    let height = options.len().max(1) as u16 + 1;
    let panel = Rect::new(main.x, main.bottom() - height, main.width, height);
    f.render_widget(Clear, panel);
    if options.is_empty() {
        row(
            f,
            panel,
            1,
            label(if mention {
                "  No matches"
            } else {
                "  No matching commands"
            }),
        );
    }
    for (i, (cmd, desc)) in options.iter().enumerate() {
        let active = i == a.selected;
        let name = if mention {
            format!("@{cmd:<15}")
        } else {
            format!("/{cmd:<10}")
        };
        row(
            f,
            panel,
            i as u16 + 1,
            Line::from(vec![
                if active { "› ".fg(SUN) } else { "  ".into() },
                if active {
                    name.fg(SUN).bold()
                } else {
                    name.into()
                },
                if active { (*desc).into() } else { desc.fg(DIM) },
            ]),
        );
    }
}

fn modal(f: &mut Frame, area: Rect, a: &App) {
    let (title, lines, hint) = match a.view {
        View::Agents => {
            let opts: Vec<_> = AGENTS
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    format!(
                        "{s}  ·  {}{}",
                        ["Mac", "Arch"][i],
                        if a.agent == i { "   current" } else { "" }
                    )
                })
                .collect();
            let lines = opts
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    if i == a.selected.min(opts.len() - 1) {
                        format!("› {s}").fg(SUN).bold().into()
                    } else {
                        format!("  {s}").into()
                    }
                })
                .collect();
            (
                "Master agent",
                lines,
                "↑ ↓ Select   Enter Choose   Esc Back",
            )
        }
        View::Plan => (
            "Review plan",
            vec![
                "Inference benchmark · simulation".bold().into(),
                space(),
                format!("{} prepares benchmark.py", AGENTS[a.agent]).into(),
                "Mac · Metal    +    Arch · CUDA".into(),
                "50 runs each, then compare two CSVs.".into(),
                space(),
                label("Mock data only · no files or API calls"),
            ],
            "Y Run demo    Esc Edit",
        ),
        View::Pair => (
            "Pair device",
            vec![
                "lab-server   ·   Tailscale".bold().into(),
                label("Simulation · read-only access"),
                space(),
                "           482 931".fg(SUN).bold().into(),
                space(),
                "Confirm matching codes on both devices.".into(),
            ],
            "Y Confirm    Esc Cancel",
        ),
        View::Usage => (
            "Usage · remaining",
            vec![
                label("                 5 hours   Weekly"),
                "Claude Code         62%      42%".into(),
                "Codex               81%      65%".into(),
                space(),
                label("Sample quotas · no account connected"),
                "Real model calls              0".fg(MINT).into(),
            ],
            "Esc Back",
        ),
        View::Report => (
            "report.md · simulated",
            vec![
                "Median throughput · 50 runs per device".into(),
                space(),
                "Metal    42.0 tokens/s".into(),
                "CUDA     78.1 tokens/s".into(),
                space(),
                "CUDA was 1.86× as fast in this sample.".fg(MINT).into(),
                label("No benchmark ran or file was written."),
            ],
            "Esc Back",
        ),
        _ => return,
    };
    let w = area.width.min(52);
    let h = area.height.min(lines.len() as u16 + 6);
    let box_r = Rect::new((area.width - w) / 2, (area.height - h) / 2, w, h);
    f.render_widget(Clear, box_r);
    f.render_widget(
        Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(DIM)
            .title(format!(" {title} ").fg(SUN).bold()),
        box_r,
    );
    let inner = box_r.inner(Margin::new(2, 1));
    for (i, l) in lines.into_iter().enumerate() {
        row(f, inner, i as u16 + 1, l)
    }
    row(f, inner, inner.height - 1, label(hint));
}
pub(crate) fn draft(
    f: &mut Frame,
    r: Rect,
    text: &str,
    cursor: usize,
    mentions: &[Mention],
    hint: &str,
) -> usize {
    let mut input_width = 0;
    let mut offset = cursor;
    let available = usize::from(r.width.saturating_sub(4));
    let left = available - text[cursor..].width().min(available / 3);
    for (i, ch) in text[..cursor].grapheme_indices(true).rev() {
        let w = ch.width();
        if input_width + w > left {
            break;
        }
        offset = i;
        input_width += w;
    }
    let mut spans = vec!["› ".fg(SUN).bold()];
    if text.is_empty() {
        spans.push(hint.fg(DIM));
    } else {
        {
            for mention in mentions {
                let range = &mention.range;
                if range.end <= offset {
                    continue;
                }
                if offset < range.start {
                    spans.push(text[offset..range.start].into());
                }
                let color = match mention.kind {
                    MentionKind::Device => BLUE,
                    MentionKind::Agent => MINT,
                    MentionKind::Mission => SUN,
                };
                spans.push(text[offset.max(range.start)..range.end].fg(color).bold());
                offset = range.end;
            }
        }
        spans.push(text[offset..].into());
    }
    f.render_widget(Line::from(spans), r);

    input_width
}

pub fn draw(f: &mut Frame, a: &App) {
    let area = f.area();
    let exiting = a.exit_at.is_some();
    let warning = "Press Ctrl+C again to exit";
    if area.width < 44 || area.height < 18 {
        feed(
            f,
            area,
            vec![label(if exiting {
                warning
            } else {
                "Sundancer · resize to 44 × 18 · Ctrl+C twice to exit"
            })],
        );
        return;
    }
    let r = area.inner(Margin::new(if area.width >= 80 { 3 } else { 1 }, 0));
    let wide = r.width >= 94;
    let top = u16::from(r.height > 20);
    let footer = r.height - 4;
    let compact = a.expanded && !wide;
    let title = if r.width >= 63 {
        "☼  Sundancer   /   inference-lab"
    } else {
        "☼  Sundancer"
    };
    row(f, r, top, Line::from(title.fg(SUN).bold()));
    row(
        f,
        r,
        top,
        Line::from(vec![
            "● ".fg(MINT),
            format!("{} online", 2 + u8::from(a.paired)).into(),
            "   MOCK".fg(DIM),
        ])
        .right_aligned(),
    );
    let mut main = Rect::new(r.x, top + 2, r.width, footer - top - 2);
    if a.expanded && wide {
        let cut = r.right() - 34;
        for y in main.y..main.bottom() {
            row(f, Rect::new(cut, y, 1, 1), 0, label("│"))
        }
        control(f, Rect::new(cut + 3, main.y, 31, main.height), a);
        main.width -= 36;
    }
    if compact {
        control(f, main, a)
    } else {
        chat(f, main, a)
    }
    row(f, r, footer, label(&"─".repeat(r.width.into())));
    let hint = if compact {
        "Tab to return to conversation"
    } else {
        match a.phase {
            Phase::Idle => "Describe a mission or try the example",
            Phase::Done => "Enter to preview another mission",
            Phase::Paused => "Try /resume to continue",
            _ => "Try /pause, /usage or /finish",
        }
    };
    let mention = matches!(a.view, View::Mention(_));
    let menu = a.view == View::Menu || mention;
    if menu {
        suggestions(f, main, a);
    }
    let command;
    let text = if a.view == View::Menu {
        command = format!("/{}", a.command_filter);
        &command
    } else {
        &a.input
    };
    let input_width = draft(
        f,
        Rect::new(r.x, r.y + footer + 1, r.width, 1),
        text,
        text.len(),
        if a.view == View::Menu {
            &[]
        } else {
            &a.mentions
        },
        hint,
    );
    let keys = if exiting {
        warning
    } else if mention {
        "↑↓ Select   Enter/Tab Insert   Esc Close"
    } else if menu {
        "↑↓ Select    Enter Run    Esc Close"
    } else if r.width < 65 {
        "Tab Panel  / Menu  @ Ref  ^C×2 Exit"
    } else if a.expanded {
        "Tab Chat   / Commands   @ Mention   Ctrl+C×2 Exit"
    } else {
        "Tab Mission Control   / Commands   @ Mention   Ctrl+C×2 Exit"
    };
    row(
        f,
        r,
        footer + 3,
        if exiting {
            Line::from(keys.fg(SUN).bold())
        } else {
            label(keys)
        },
    );
    if r.width > keys.width() as u16 + 15 {
        row(
            f,
            r,
            footer + 3,
            Line::from(AGENTS[a.agent].fg(BLUE)).right_aligned(),
        )
    }
    if menu || a.view == View::Chat {
        f.set_cursor_position((r.x + 2 + input_width as u16, footer + 1))
    } else {
        modal(f, area, a)
    }
}
