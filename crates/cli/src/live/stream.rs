//! A pending response has no authority to open a plan, create a grant, or
//! replace the conversation. Only the final, validated decision can do so.
use super::{Work, conversation, render, share, theme::PANEL};
use crate::ui::{BLUE, MINT};
use ratatui::prelude::*;
use std::time::Instant;
use sundancer_runtime::pilot::progress::Progress;
use tokio::sync::watch;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub(super) struct Pending {
    rx: watch::Receiver<Progress>,
    started: Instant,
    seconds: u64,
}

impl Pending {
    pub(super) fn new(work: &Work) -> (Option<Self>, Option<watch::Sender<Progress>>) {
        if !matches!(
            work,
            Work::Chat(conversation::Action::Ask(..))
                | Work::Goal(..)
                | Work::Analyze(..)
                | Work::Draft(..)
                | Work::Share(share::Action::Design(..))
        ) {
            return (None, None);
        }
        let (tx, rx) = watch::channel(Progress::default());
        (
            Some(Self {
                rx,
                started: Instant::now(),
                seconds: 0,
            }),
            Some(tx),
        )
    }

    pub(super) fn changed(&mut self) -> bool {
        let secs = self.started.elapsed().as_secs();
        let changed = self.seconds != secs || self.rx.has_changed().unwrap_or(false);
        self.seconds = secs;
        changed
    }

    pub(super) fn draw(&mut self, f: &mut Frame, body: &mut Rect) {
        if body.height <= 1 {
            return;
        }
        let p = self.rx.borrow_and_update();
        let width = usize::from(body.width);
        let phase = if p.agent.is_empty() {
            ui_text!("Preparing request", "正在准备请求")
        } else if !p.preview.is_empty() {
            ui_text!("Draft reply", "回答草稿")
        } else if p.receiving {
            ui_text!("Receiving response", "正在接收回答")
        } else {
            ui_text!("Waiting for agent", "正在等待 Agent")
        };
        let name = if p.agent.is_empty() {
            "Pilot"
        } else {
            &p.agent
        };
        let header = ui_format!(
            "{name}   ·   {phase}   ·   {}s",
            "{name}   ·   {phase}   ·   {} 秒",
            self.seconds
        );
        let mut lines = Vec::new();
        if !p.preview.is_empty() {
            for para in p.preview.split('\n') {
                let mut line = String::new();
                let mut used = 0;
                for c in render::clean(para).graphemes(true) {
                    if used + c.width() > width {
                        lines.push(std::mem::take(&mut line));
                        used = 0;
                    }
                    line.push_str(c);
                    used += c.width();
                }
                lines.push(line);
            }
        }
        let count = lines.len().min(usize::from((body.height / 2).min(6)));
        body.height -= count as u16 + 1;
        let area = Rect::new(body.x, body.bottom(), body.width, 1);
        f.render_widget(
            Line::from(render::preview(&header, width).fg(MINT).bold()).bg(PANEL),
            area,
        );
        for (i, line) in lines[lines.len() - count..].iter().enumerate() {
            f.render_widget(
                Line::from(line.as_str().fg(BLUE)),
                Rect::new(area.x, area.y + 1 + i as u16, area.width, 1),
            );
        }
    }
}
