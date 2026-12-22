//! A read-only view for the live answer and for local conversation history.
use super::{Fleet, agent_label, render::clean, theme::PROMPT};
use crate::ui::{BLUE, DIM, MINT, SUN};
use anyhow::Result;
use ratatui::prelude::*;
use serde_json::Value;
use sundancer_runtime::{
    history::{AnalysisDetails, Entry},
    matrix::Runs,
    pilot::Usage,
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

struct Block {
    prefix: String,
    body: String,
    style: Style,
}

pub(super) fn speaker(fleet: &Fleet, name: &str) -> String {
    match name.split_once('@') {
        Some((agent, peer)) if fleet.members.contains_key(peer) => {
            format!("@{}/{agent}", fleet.label(peer))
        }
        _ => agent_label(name),
    }
}

pub(super) fn receipt(decision: &Value, fleet: &Fleet) -> String {
    let mut labels = Vec::new();
    let mut total = 0;
    let mut complete = true;
    for step in decision["steps"].as_array().into_iter().flatten() {
        let name = speaker(fleet, step["agent"].as_str().unwrap_or_default());
        let status = step["status"].as_str().unwrap_or_default();
        labels.push(format!("{name} {}", super::language::state(status)));
        if let Ok(usage) = serde_json::from_value::<Usage>(step["usage"].clone()) {
            total += usage.total();
        } else {
            complete = false;
        }
    }
    let count = decision["handoffs"].as_u64().unwrap_or_default();
    let handoffs = super::language::handoffs(count);
    let unit = if complete {
        "tokens"
    } else {
        ui_text!("reported tokens · partial")
    };
    let mut message = ui_format!(
        "{}   ·   {handoffs}   ·   {total} {unit}",
        labels.join(" → "),
        handoffs = handoffs,
        total = total,
        unit = unit,
    );
    for reason in decision["skipped"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        message.push_str(&ui_format!("   ·   Skipped {reason}", reason = reason,));
    }
    message
}

/// Only the focused run is visible. The live transcript never changes the
/// composer, takes keyboard focus, or submits a new model request.
pub(super) struct Chat {
    run: String,
    revision: i64,
    reader: Reader,
    position: usize,
    page_size: usize,
    follow: bool,
    pub(super) has_reply: bool,
}

impl Chat {
    pub(super) fn refresh(
        current: &mut Option<Self>,
        runs: &Runs,
        run: &str,
        fleet: &Fleet,
    ) -> Result<()> {
        let revision = runs.conversation_revision(run)?;
        let same = current.as_ref().filter(|chat| chat.run == run);
        if same.is_some_and(|chat| chat.revision == revision) {
            return Ok(());
        }
        let mut reader = Reader::new(String::new());
        let mut has_reply = false;
        for entry in runs.conversation(run)?.into_iter().rev() {
            let Some(agent) = entry.agent.as_deref().map(|name| speaker(fleet, name)) else {
                continue;
            };
            let completed = entry.status.as_deref() == Some("completed");
            if !reader.blocks.is_empty() {
                reader.add("", "", Style::new());
            }
            if let Some(question) = entry.question {
                reader.question(&question);
                reader.add("", "", Style::new());
            }
            reader.anchor = reader.blocks.len();
            if completed && entry.kind != "plan" {
                has_reply = true;
            }
            match entry.details {
                Some(details) => {
                    reader.add(
                        "",
                        &ui_format!("Analysis   /   {agent}", agent = agent,),
                        Style::new().fg(MINT).bold(),
                    );
                    reader.add("", &entry.text, Style::new().bold());
                    reader.points(details);
                }
                None => {
                    let label = match entry.kind.as_str() {
                        "design" => ui_text!("Design"),
                        "plan" => ui_text!("Plan"),
                        _ => ui_text!("Analysis"),
                    };
                    let color = if completed { MINT } else { SUN };
                    reader.add(
                        "",
                        &format!("{label}   /   {agent}"),
                        Style::new().fg(color).bold(),
                    );
                    if completed && entry.kind == "plan" {
                        let spec = runs.spec(run)?;
                        let targets = spec
                            .targets
                            .iter()
                            .map(|target| {
                                format!("@{} / {}", fleet.label(&target.device), target.grant)
                            })
                            .collect::<Vec<_>>()
                            .join(", ");
                        reader.add("", &targets, Style::new());
                    } else {
                        reader.add("", &entry.text, Style::new());
                    }
                }
            }
        }
        *current = Some(Self {
            run: run.to_owned(),
            revision,
            reader,
            has_reply,
            position: same.map_or(0, |chat| chat.position),
            follow: same.is_none_or(|chat| chat.follow),
            page_size: 1,
        });
        Ok(())
    }

    pub(super) fn mission(
        current: &mut Option<Self>,
        mission: &str,
        timeline: &Value,
        fleet: &Fleet,
    ) {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let key = format!("mission/{mission}");
        let mut h = DefaultHasher::new();
        timeline.hash(&mut h);
        let revision = h.finish() as i64;
        let same = current.as_ref().filter(|c| c.run == key);
        if same.is_some_and(|c| c.revision == revision) {
            return;
        }
        let mut reader = Reader::new(String::new());
        for turn in timeline["turns"].as_array().into_iter().flatten() {
            let field = |k: &str| turn[k].as_str().unwrap_or_default();
            if !reader.blocks.is_empty() {
                reader.add("", "", Style::new());
            }
            reader.question(field("question"));
            reader.anchor = reader.blocks.len();
            reader.heading(&ui_format!("Master   /   {}", field("agent")));
            if let Some(model) = turn["model"].as_str() {
                reader.add("", model, Style::new().fg(DIM));
            }
            if let Some(effort) = turn["effort"].as_str() {
                reader.add(
                    "",
                    &format!("{}   ·   {effort}", ui_text!("Reasoning effort")),
                    Style::new().fg(DIM),
                );
            }
            if let Some(reads) = turn["reads"].as_array() {
                let paths = reads
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("   ");
                reader.add(
                    "",
                    &ui_format!("Read   {paths}", paths = paths,),
                    Style::new().fg(DIM),
                );
            }
            if field("state") == "thinking" {
                reader.add("", ui_text!("Thinking…"), Style::new().fg(DIM));
            }
            let reply = if field("state") == "failed" {
                super::diagnostics::agent_hint(field("answer"))
            } else {
                field("answer")
            };
            for line in reply.lines() {
                reader.add("", line, Style::new().bold());
            }
            if let Some(items) = turn["experiment"]["targets"].as_array() {
                let exp = &turn["experiment"];
                let recipe = &exp["recipe"];
                let split = exp["distribution"] == "split";
                let kind = if split {
                    ui_text!("Split")
                } else {
                    ui_text!("Run on each device")
                };
                let count = items.len();
                let language = recipe["language"].as_str().unwrap_or_default();
                let samples = if split {
                    1
                } else {
                    recipe["params"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|v| v[1].as_array().map_or(0, Vec::len))
                        .product::<usize>()
                        * recipe["repeats"].as_u64().unwrap_or(1) as usize
                };
                reader.add("",&ui_format!("{kind}   ·   {language}   ·   {count} device(s)   ·   {samples} attempt(s) each",kind=kind,language=language,count=count,samples=samples,),Style::new().fg(BLUE).bold());
                for (index, target) in items.iter().enumerate() {
                    let label = fleet.label(target[0].as_str().unwrap_or_default());
                    let args = if split {
                        format!(
                            "{} = {}",
                            recipe["params"][0][0].as_str().unwrap_or_default(),
                            recipe["params"][0][1][index]
                        )
                    } else {
                        recipe["params"].to_string()
                    };
                    reader.add("  ", &format!("@{label}   {args}"), Style::new().fg(MINT));
                }
                reader.add(
                    "  ",
                    &ui_format!("Outputs   {}", recipe["outputs"]),
                    Style::new().fg(DIM),
                );
                if field("state") == "shared" {
                    reader.add(
                        "",
                        &ui_format!(
                            "Sent for review   ·   /launch {}",
                            exp["id"].as_str().unwrap_or_default()
                        ),
                        Style::new().fg(BLUE),
                    );
                }
            }
            if field("state") == "review" {
                for step in turn["plan"]["stages"].as_array().into_iter().flatten() {
                    let targets = step["targets"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|t| {
                            format!(
                                "@{} / {}",
                                fleet.label(t["device"].as_str().unwrap_or_default()),
                                t["agent"]
                                    .as_str()
                                    .or_else(|| t["grant"].as_str())
                                    .unwrap_or_default()
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(" | ");
                    let op = step["analysis"]["question"]
                        .as_str()
                        .map_or_else(|| step["args"].to_string(), str::to_owned);
                    reader.add(
                        "  ",
                        &format!(
                            "{}   {targets}   {op}",
                            step["id"].as_str().unwrap_or_default()
                        ),
                        Style::new().fg(BLUE),
                    );
                }
            }
            let id = field("id");
            match field("state") {
                "review" => reader.add(
                    "",
                    ui_text!("Awaiting approval   ·   /plan   ·   /dismiss"),
                    Style::new().fg(SUN),
                ),
                "accepted" if turn["progress"].is_null() => reader.add(
                    "",
                    &ui_format!("Accepted. Use /plan {id} to recover the launch.", id = id,),
                    Style::new().fg(SUN),
                ),
                "declined" => reader.add(
                    "",
                    ui_text!("Declined   ·   no work started"),
                    Style::new().fg(DIM),
                ),
                _ => {}
            }
            if let Some(id) = turn["request_device"].as_str()
                && fleet.members.contains_key(id)
            {
                reader.add(
                    "",
                    &ui_format!("Request access   ·   /request @{}", fleet.label(id)),
                    Style::new().fg(SUN),
                );
            }
            if turn["plan"].is_null() {
                continue;
            }
            let report = &turn["progress"];
            if let Some(state) = report["state"].as_str() {
                let (label, color) = match state {
                    "succeeded" => (ui_text!("Complete"), MINT),
                    "running" | "waiting" | "pending" if turn["controller_active"] == false => {
                        (ui_text!("Controller stopped"), SUN)
                    }
                    "running" | "waiting" | "pending" => (super::language::state(state), BLUE),
                    _ => (super::language::state(state), SUN),
                };
                reader.add(
                    "",
                    &format!("{label}   ·   /pipeline {id}"),
                    Style::new().fg(color),
                );
                if turn["cancel_requested"] == true {
                    reader.add("", ui_text!("Cancellation requested"), Style::new().fg(SUN));
                }
            } else {
                reader.add("", id, Style::new().fg(DIM));
            }
            for step in report["stages"].as_array().into_iter().flatten() {
                let get = |k: &str| step[k].as_str().unwrap_or_default();
                let device = step["device"]
                    .as_str()
                    .map(|d| format!("@{}", fleet.label(d)))
                    .unwrap_or_default();
                let stage = get("id");
                let state = get("state");
                let color = match state {
                    "succeeded" => MINT,
                    "running" => BLUE,
                    "pending" => DIM,
                    _ => SUN,
                };
                reader.add(
                    "  ",
                    &format!(
                        "{stage}   {device} {}   ·   {}",
                        get("agent"),
                        super::language::state(state)
                    ),
                    Style::new().fg(color),
                );
                if state != "succeeded" {
                    reader.add("    ", get("reason"), Style::new().fg(DIM));
                }
                let bench = &step["benchmark"];
                if let Some(value) = bench["throughput"].as_f64() {
                    reader.add(
                        "    ",
                        &format!("{value:.3} {}", bench["unit"].as_str().unwrap_or_default()),
                        Style::new().bold(),
                    );
                }
                if let Some(answer) = step["answer"]["summary"].as_str() {
                    if field("mode") == "team"
                        && stage == "synthesis"
                        && report["state"] == "succeeded"
                    {
                        reader.add(
                            "",
                            ui_text!("Team conclusion"),
                            Style::new().bold().fg(MINT),
                        );
                        reader.add("  ", answer, Style::new().bold());
                        for detail in ["findings", "next_steps"]
                            .iter()
                            .flat_map(|k| step["answer"][*k].as_array().into_iter().flatten())
                            .filter_map(serde_json::Value::as_str)
                        {
                            reader.add("  · ", detail, Style::new());
                        }
                    } else {
                        reader.add("    ", answer, Style::new().bold());
                    }
                }
                for file in step["artifacts"].as_array().into_iter().flatten() {
                    reader.add(
                        "    ",
                        &ui_format!(
                            "Verified   {}   ·   {} bytes   /results",
                            file["name"].as_str().unwrap_or_default(),
                            file["size"]
                        ),
                        Style::new().fg(DIM),
                    );
                }
            }
        }
        *current = Some(Self {
            run: key,
            revision,
            reader,
            position: same.map_or(0, |c| c.position),
            page_size: 1,
            follow: same.is_none_or(|c| c.follow),
            has_reply: false,
        });
    }

    pub(super) fn page(&mut self, down: bool) {
        let distance = self.page_size.saturating_sub(1).max(1);
        self.position = if down {
            self.position.saturating_add(distance)
        } else {
            self.position.saturating_sub(distance)
        };
        self.follow = false;
    }

    pub(super) fn latest(&mut self) {
        self.follow = true;
    }

    pub(super) fn jump(&mut self, end: bool) {
        self.position = if end { usize::MAX } else { 0 };
        self.follow = false;
    }

    pub(super) fn empty(&self) -> bool {
        self.reader.blocks.is_empty()
    }

    pub(super) fn draw(&mut self, frame: &mut Frame, area: Rect) {
        if area.height == 0 || area.width == 0 {
            return;
        }
        self.reader.reflow(area.width);
        let total = self.reader.lines.len();
        let scrollable = total > usize::from(area.height);
        self.page_size = usize::from(area.height.saturating_sub(u16::from(scrollable)).max(1));
        let last = total.saturating_sub(self.page_size);
        if self.follow {
            // Show the answer from its heading when it exceeds one screen.
            self.position = self.reader.anchor_line.min(last);
        } else {
            self.position = self.position.min(last);
        }
        let end = (self.position + self.page_size).min(total);
        for (i, line) in self.reader.lines[self.position..end].iter().enumerate() {
            frame.render_widget(line, Rect::new(area.x, area.y + i as u16, area.width, 1));
        }
        if scrollable && area.height > 1 {
            let range = format!("{}–{end} / {total}", self.position + 1);
            let hint = if area.width < 56 {
                "PgUp/PgDn"
            } else {
                ui_text!("PgUp/PgDn Scroll    Home/End")
            };
            let bar = Rect::new(area.x, area.bottom() - 1, area.width, 1);
            frame.render_widget(Line::from(hint.fg(DIM)), bar);
            frame.render_widget(Line::from(range.fg(BLUE)).right_aligned(), bar);
        }
    }
}

pub(super) struct Reader {
    title: String,
    blocks: Vec<Block>,
    // Long histories only need to be laid out again when the width changes.
    width: u16,
    lines: Vec<Line<'static>>,
    anchor: usize,
    anchor_line: usize,
}

impl Reader {
    fn new(title: String) -> Self {
        Self {
            title,
            blocks: Vec::new(),
            width: 0,
            lines: Vec::new(),
            anchor: 0,
            anchor_line: 0,
        }
    }

    fn add(&mut self, prefix: &str, body: &str, style: Style) {
        self.blocks.push(Block {
            prefix: prefix.into(),
            body: body.into(),
            style,
        });
    }

    fn heading(&mut self, title: &str) {
        if !self.blocks.is_empty() {
            self.add("", "", Style::new());
        }
        self.add("", title, Style::new().fg(MINT).bold());
    }

    fn question(&mut self, text: &str) {
        self.add(ui_text!(" › You  "), text, Style::new().bg(PROMPT));
    }

    fn points(&mut self, details: AnalysisDetails) {
        for (label, prefix, points) in [
            (ui_text!("Findings"), "•  ", details.findings),
            (ui_text!("Next steps"), "→  ", details.next_steps),
        ] {
            if points.is_empty() {
                continue;
            }
            self.heading(label);
            for point in points {
                self.add(prefix, &point, Style::new());
            }
        }
    }

    pub(super) fn history(scope: &str, entries: Vec<Entry>, fleet: &Fleet) -> Self {
        let mut page = Self::new(ui_format!("Conversation   /   {scope}", scope = scope,));
        for entry in entries {
            let name = entry
                .agent
                .as_deref()
                .map(|name| speaker(fleet, name))
                .unwrap_or_else(|| "you".into());
            if !page.blocks.is_empty() {
                page.add("", "", Style::new());
            }
            let mut title = format!("{name}   ·   {}", entry.kind);
            if entry.run != scope {
                title.push_str(&format!("   ·   {}", entry.run));
            }
            page.add("", &title, Style::new().fg(BLUE).bold());
            if let Some(question) = entry.question {
                page.question(&question);
            }
            if let Some(details) = entry.details {
                page.heading(ui_text!("Summary"));
                page.add("", &entry.text, Style::new().bold());
                page.points(details);
            } else {
                page.add("", &entry.text, Style::new());
            }
        }
        page
    }

    fn reflow(&mut self, width: u16) {
        if width == self.width {
            return;
        }
        self.width = width;
        self.lines.clear();
        for (index, block) in self.blocks.iter().enumerate() {
            if index == self.anchor {
                self.anchor_line = self.lines.len();
            }
            let indent = block.prefix.width();
            let available = usize::from(width).saturating_sub(indent).max(1);
            let mut lead = block.prefix.clone();
            let mut emit = |line: &str| {
                let prefix = std::mem::replace(&mut lead, " ".repeat(indent));
                self.lines.push(
                    Line::from(vec![
                        prefix.fg(BLUE).bold(),
                        line.trim_end().to_owned().into(),
                    ])
                    .style(block.style),
                );
            };
            for raw in block.body.split('\n') {
                let mut line = String::new();
                let mut used = 0;
                for word in clean(raw).split_word_bounds() {
                    let n = word.width();
                    if used > 0 && used + n > available {
                        emit(&line);
                        line.clear();
                        used = 0;
                        if word.trim().is_empty() {
                            continue;
                        }
                    }
                    // One unbroken path, digest or URL can be wider than the reader.
                    for g in word.graphemes(true) {
                        let n = g.width();
                        if used > 0 && used + n > available {
                            emit(&line);
                            line.clear();
                            used = 0;
                        }
                        line.push_str(g);
                        used += n;
                    }
                }
                emit(&line);
            }
        }
    }

    pub(super) fn draw(&mut self, frame: &mut Frame, scroll: &mut usize, exiting: bool) {
        let area = frame.area();
        let width = (area.width - 4).min(104);
        let left = area.x + (area.width - width) / 2;
        self.reflow(width);
        let header = Rect::new(left, area.y + 1, width, 1);
        frame.render_widget(Line::from(clean(&self.title).fg(SUN).bold()), header);
        let rows = usize::from(area.height - 6);
        let total = self.lines.len();
        *scroll = (*scroll).min(total.saturating_sub(rows));
        let end = (*scroll + rows).min(total);
        for (i, line) in self.lines[*scroll..end].iter().enumerate() {
            frame.render_widget(line, Rect::new(left, area.y + 3 + i as u16, width, 1));
        }
        let rule = "─".repeat(usize::from(width));
        for y in [area.y + 2, area.bottom() - 3] {
            frame.render_widget(
                Line::from(rule.as_str().fg(DIM)),
                Rect::new(left, y, width, 1),
            );
        }
        let footer = Rect::new(left, area.bottom() - 2, width, 1);
        let hint = if exiting {
            ui_text!("Press Ctrl+C again to exit")
        } else if width >= 66 {
            ui_text!("↑↓ Scroll    PgUp/PgDn Page    Home/End    Esc Back")
        } else {
            ui_text!("↑↓ Scroll   Esc Back")
        };
        let range = format!("{}–{end} / {total}", *scroll + 1);
        frame.render_widget(Line::from(hint.fg(BLUE)), footer);
        if total > rows && hint.width() + range.width() < width.into() {
            frame.render_widget(Line::from(range.fg(DIM)).right_aligned(), footer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_keep_their_background_while_long_answers_reflow() {
        let mut page = Reader::new("test".into());
        let question = "请核对这个文件中的数据".repeat(12);
        let answer = format!("{}\n{}\u{1b}尾行", "e\u{301}".repeat(90), "a".repeat(240));
        page.question(&question);
        page.anchor = page.blocks.len();
        page.add("", &answer, Style::new());
        for width in [36, 80, 104, 36] {
            page.reflow(width);
            assert!(page.lines.iter().all(|l| l.width() <= width as usize));
            let (prompt, reply) = page.lines.split_at(page.anchor_line);
            assert!(prompt.len() > 1);
            assert!(prompt.iter().all(|l| l.style.bg == Some(PROMPT)));
            assert!(reply.iter().all(|l| l.style.bg.is_none()));
            let content = |lines: &[Line]| {
                lines
                    .iter()
                    .map(|line| line.spans[1].content.as_ref())
                    .collect::<String>()
            };
            assert_eq!(content(prompt), question);
            // A wrap can replace whitespace exactly at the right margin.
            let rendered = content(reply);
            assert!(!rendered.chars().any(char::is_control));
            assert_eq!(
                rendered.replace(' ', ""),
                answer.replace(['\n', '\u{1b}'], "")
            );
            assert!(!reply.iter().any(|l| l.to_string().starts_with('\u{301}')));
        }
    }
}
