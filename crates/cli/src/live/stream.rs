//! A pending response has no authority to open a plan, create a grant, or
//! replace the conversation. Only the final, validated decision can do so.
use super::{Work, conversation, render, theme::PANEL};
use crate::ui::{BLUE, MINT};
use ratatui::prelude::*;
use std::time::Instant;
use sundancer_runtime::pilot::progress::{Progress, Reasoning};
use tokio::sync::watch;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub(super) struct Pending {
    rx: watch::Receiver<Progress>,
    summary: watch::Receiver<Reasoning>,
    started: Instant,
    seconds: u64,
}

pub(super) struct Output {
    pub answer: watch::Sender<Progress>,
    pub reasoning: watch::Sender<Reasoning>,
}

impl Pending {
    pub(super) fn new(work: &Work) -> (Option<Self>, Option<Output>) {
        if !matches!(
            work,
            Work::Chat(conversation::Action::Ask(..))
                | Work::Goal(..)
                | Work::Analyze(..)
                | Work::Draft(..)
        ) {
            return (None, None);
        }
        let (tx, rx) = watch::channel(Progress::default());
        let (reasoning, summary) = watch::channel(Reasoning::Idle);
        (
            Some(Self {
                rx,
                summary,
                started: Instant::now(),
                seconds: 0,
            }),
            Some(Output {
                answer: tx,
                reasoning,
            }),
        )
    }

    pub(super) fn changed(&mut self) -> bool {
        let secs = self.started.elapsed().as_secs();
        let changed = self.seconds != secs
            || self.rx.has_changed().unwrap_or(false)
            || self.summary.has_changed().unwrap_or(false);
        self.seconds = secs;
        changed
    }

    pub(super) fn draw(&mut self, f: &mut Frame, body: &mut Rect) {
        if body.height <= 1 {
            return;
        }
        let p = self.rx.borrow_and_update();
        let reasoning = self.summary.borrow_and_update();
        let width = usize::from(body.width);
        let (phase, preview) = if p.agent.is_empty() {
            (ui_text!("Preparing request"), "")
        } else if !p.preview.is_empty() {
            (ui_text!("Draft reply"), p.preview.as_str())
        } else if let Reasoning::Summary(text) = &*reasoning {
            (ui_text!("Reasoning summary"), text.as_str())
        } else if *reasoning == Reasoning::Thinking {
            (ui_text!("Thinking"), "")
        } else if p.receiving {
            (ui_text!("Receiving response"), "")
        } else {
            (ui_text!("Waiting for agent"), "")
        };
        let name = if p.agent.is_empty() {
            "Pilot"
        } else {
            &p.agent
        };
        let header = ui_format!(
            "{name}   ·   {phase}   ·   {}s",
            self.seconds,
            name = name,
            phase = phase,
        );
        let mut lines = Vec::new();
        if !preview.is_empty() {
            for para in preview.split('\n') {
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
