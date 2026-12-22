//! Non-interactive sample content keeps previews independent of live work.
use super::{BLUE, CAUTION, DIM, INPUT, MINT, Mode, PANEL, PRESETS, PROMPT, SELECTED, SUN, Theme};
use crossterm::event::KeyCode;
use ratatui::prelude::*;
use std::path::Path;

pub(in crate::live) struct Appearance {
    selected: usize,
    saved: Option<Mode>,
}

impl Appearance {
    pub(in crate::live) fn new(current: Mode, home: &Path) -> Self {
        Self {
            selected: PRESETS.iter().position(|p| p.mode == current).unwrap_or(0),
            saved: Mode::saved(home),
        }
    }

    pub(in crate::live) fn mode(&self) -> Mode {
        PRESETS[self.selected].mode
    }

    pub(in crate::live) fn navigate(&mut self, key: KeyCode) {
        use KeyCode::*;
        let count = PRESETS.len();
        self.selected = match key {
            Up => (self.selected + count - 1) % count,
            Down => (self.selected + 1) % count,
            Home => 0,
            End => count - 1,
            PageUp => self.selected.saturating_sub(5),
            PageDown => (self.selected + 5).min(count - 1),
            _ => self.selected,
        };
    }

    pub(in crate::live) fn draw(&self, f: &mut Frame, current: Theme, exiting: bool) {
        let area = f.area();
        let width = (area.width - 4).min(104);
        let side_by_side = width >= 74 && area.height >= 17;
        let height = area.height.min(if side_by_side { 21 } else { 24 });
        let x = (area.width - width) / 2;
        let y = (area.height - height) / 2;
        let line = |row| Rect::new(x, y + row, width, 1);
        let preset = &PRESETS[self.selected];
        let format = if preset.palette.is_none() {
            ui_text!("No color", "无颜色")
        } else if current.indexed {
            ui_text!("256 colors", "256 色")
        } else {
            ui_text!("Truecolor", "真彩色")
        };
        f.render_widget(
            Line::from(
                ui_text!("Appearance   /   Preview", "外观   /   预览")
                    .fg(SUN)
                    .bold(),
            ),
            line(1),
        );
        let count = format!("{}/{}", self.selected + 1, PRESETS.len());
        f.render_widget(Line::from(count.fg(DIM)).right_aligned(), line(1));
        for row in [2, height - 4] {
            f.render_widget(Line::from("─".repeat(width.into()).fg(DIM)), line(row));
        }

        let list_width = if side_by_side { 35 } else { width };
        let capacity = usize::from(height - if side_by_side { 7 } else { 10 });
        let start = self
            .selected
            .saturating_sub(capacity / 2)
            .min(PRESETS.len().saturating_sub(capacity));
        for (i, p) in PRESETS.iter().enumerate().skip(start).take(capacity) {
            let r = Rect::new(x, y + 3 + (i - start) as u16, list_width, 1);
            let selected = i == self.selected;
            if selected {
                f.buffer_mut().set_style(r, Style::new().bg(SELECTED));
            }
            let marker = if selected { "› " } else { "  " };
            let label = format!("{marker}{}", p.name);
            let label = if selected { label.bold() } else { label.into() };
            f.render_widget(Line::from(label), r);
            let tag = match (p.mode == current.mode, Some(p.mode) == self.saved) {
                (true, true) => ui_text!("active · saved ", "当前 · 已保存 "),
                (true, false) => ui_text!("active ", "当前 "),
                (false, true) => ui_text!("saved ", "已保存 "),
                _ => "",
            };
            f.render_widget(Line::from(tag.fg(MINT)).right_aligned(), r);
        }

        if side_by_side {
            let sample = Rect::new(
                x + list_width + 3,
                y + 3,
                width - list_width - 3,
                height - 7,
            );
            let row = |dy| Rect::new(sample.x, sample.y + dy, sample.width, 1);
            f.render_widget(Line::from(preset.name.fg(BLUE).bold()), row(0));
            f.render_widget(Line::from(format.fg(DIM)).right_aligned(), row(0));
            f.render_widget(Line::from(preset.description.fg(DIM)), row(1));
            f.render_widget(question(), row(3));
            f.render_widget(
                Line::from(ui_text!("  Compare both devices.", "  比较两台设备。").bg(PROMPT))
                    .bg(PROMPT),
                row(4),
            );
            f.render_widget(answer(), row(6));
            f.render_widget(grant(), row(8));
            if sample.height >= 13 {
                f.render_widget(
                    Line::from(vec![
                        ui_text!("  ● Online", "  ● 在线").fg(MINT),
                        "    @local   @arch".fg(DIM),
                    ])
                    .bg(PANEL),
                    row(10),
                );
            }
            f.render_widget(
                Line::from(vec![
                    "  › ".fg(BLUE),
                    ui_text!("Ask a follow-up…", "继续追问…").fg(DIM),
                ])
                .bg(INPUT),
                row(sample.height - 1),
            );
        } else {
            f.render_widget(
                Line::from(vec![
                    ui_text!("  › You    ", "  › 你    ").fg(BLUE).bold(),
                    ui_text!("Compare both devices.", "比较两台设备。").into(),
                ])
                .bg(PROMPT),
                line(height - 7),
            );
            f.render_widget(answer(), line(height - 6));
            f.render_widget(grant(), line(height - 5));
        }

        f.render_widget(
            Line::from(format!("/theme {}", preset.slug).fg(BLUE)),
            line(height - 3),
        );
        if !side_by_side {
            f.render_widget(Line::from(format.fg(DIM)).right_aligned(), line(height - 3));
        }
        let keys = if exiting {
            ui_text!("Press Ctrl+C again to exit", "再按一次 Ctrl+C 退出")
        } else if width >= 68 {
            ui_text!(
                "↑↓ Preview   Enter Use this session   S Save default   Esc Cancel",
                "↑↓ 预览   Enter 本次使用   S 保存默认   Esc 取消"
            )
        } else {
            ui_text!(
                "↑↓ Try  Enter Use  S Save  Esc Back",
                "↑↓ 预览  Enter 使用  S 保存  Esc 返回"
            )
        };
        f.render_widget(Line::from(keys.fg(DIM)), line(height - 2));

        let preview = Theme {
            mode: self.mode(),
            ..current
        };
        preview.apply(f.buffer_mut());
        // Each strip shows its own colors, independent of the preview palette.
        if preview.mode != Mode::Mono {
            for (i, p) in PRESETS.iter().enumerate().skip(start).take(capacity) {
                if p.mode == current.mode || Some(p.mode) == self.saved || i == self.selected {
                    continue;
                }
                if let Some(colors) = &p.palette {
                    let strip = [
                        &colors.canvas,
                        &colors.link,
                        &colors.success,
                        &colors.accent,
                    ]
                    .map(|s| "━━".fg(s.color(current.indexed)));
                    let row = Rect::new(x + list_width - 9, y + 3 + (i - start) as u16, 8, 1);
                    f.render_widget(Line::from(Vec::from(strip)), row);
                }
            }
        }
    }
}

fn question() -> Line<'static> {
    Line::from(ui_text!("  › You", "  › 你").fg(BLUE).bold()).bg(PROMPT)
}

fn answer() -> Line<'static> {
    Line::from(vec![
        ui_text!("  Master   ", "  主 Agent   ").fg(SUN).bold(),
        "✓ ".fg(MINT),
        ui_text!("2 results verified", "已校验 2 个结果").into(),
    ])
}

fn grant() -> Line<'static> {
    Line::from(vec![
        ui_text!("  ! Review grant", "  ! 审阅授权").fg(SUN).bold(),
        ui_text!("   3 attempts left", "   还可尝试 3 次").into(),
    ])
    .bg(CAUTION)
}
