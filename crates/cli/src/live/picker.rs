//! Keyboard navigation for actions and existing records. Choosing a row can
//! open a view or fill a draft, but cannot approve a script or a model call.
use super::{
    Compose, Live, Sheet, Work,
    availability::Availability,
    direct, grants, reader,
    render::{clean, preview},
    theme::{Mode, SELECTED},
};
use crate::ui::{BLUE, DIM, MINT, SUN};
use anyhow::Result;
use crossterm::event::KeyCode::{self, *};
use ratatui::prelude::*;
use sundancer_runtime::{matrix::Runs, plan::Choice};
use unicode_width::UnicodeWidthStr;

pub(super) enum Action {
    Command(&'static str),
    Devices,
    LastTask,
    Theme(Mode),
    Compose(Compose),
    Run(String),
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
            Action::Details(title, lines) => {
                ((*title).into(), lines.clone(), "↑↓ Scroll   Esc Back")
            }
            Action::Program(choice) => (
                "Program details".into(),
                grants::details(choice),
                if grants::available(choice) {
                    "T Draft task  L Tasks  Esc Back"
                } else {
                    "L Tasks  Esc Back"
                },
            ),
            _ => unreachable!("only detail rows open in place"),
        }
    }

    pub(super) fn appearance(current: Mode) -> Self {
        let mut menu = Self::new("Appearance   /   this session");
        for (mode, name, hint) in [
            (Mode::Dark, "Dark", "Light text on charcoal"),
            (Mode::Light, "Light", "Dark text on white"),
            (
                Mode::Mono,
                "Monochrome",
                "Terminal defaults and reverse video",
            ),
        ] {
            if current == mode {
                menu.selected = menu.items.len();
            }
            menu.add(
                name,
                hint,
                if current == mode { "current" } else { "" },
                Action::Theme(mode),
            );
        }
        menu
    }

    pub(super) fn actions(app: &Live) -> Self {
        let mut menu = Self::new("Actions");
        if !app.snapshot.pending.is_empty() {
            menu.command("Review pairing", "Check the requesting device", "/fleet");
        }
        if !app.snapshot.inbox.is_empty() {
            menu.command("Review scripts", "See pending requests", "/inbox");
        }
        let grants = app.availability.notice(&app.fleet);
        if grants.is_some() {
            menu.command(
                "View new grants",
                "Inspect newly approved programs",
                "/grants",
            );
        }
        if let Some(task) = &app.direct {
            menu.add(
                "Last direct task",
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
                "Analyze results",
                "Ask about this run",
                "/analyze",
                Action::Compose(Compose::Analyze),
            );
            if app.chat.as_ref().is_some_and(|c| c.has_reply) {
                menu.add(
                    "Ask a follow-up",
                    "Review the previous answer before sharing",
                    "/followup",
                    Action::Compose(Compose::FollowUp),
                );
                menu.command(
                    "Read conversation",
                    "Reopen saved answers locally",
                    "/history",
                );
            }
            menu.command("Verify results", "Check files against receipts", "/report");
            menu.command("Switch run", "Find a run or a saved answer", "/runs");
            menu.add(
                "New plan",
                "Describe another goal",
                "New goal",
                Action::Compose(Compose::Plan),
            );
        }
        if app.fleet.members.len() <= 1 {
            menu.command("Pair a device", "Create a private invitation", "/pair");
            menu.command("Start local worker", "Accept authorized work here", "/node");
        }
        if grants.is_none() {
            menu.command(
                "Approved programs",
                "Browse permissions and draft a task",
                "/grants",
            );
        }
        menu.add(
            "Direct tasks",
            "Select a device to check its tasks",
            "/tasks",
            Action::Devices,
        );
        menu.command(
            "Device check",
            "Check connections and interpreters",
            "/doctor",
        );
        menu.command(
            "Set up agents",
            "Check, install or sign in to Codex and Claude Code",
            "/setup",
        );
        menu.command(
            "Choose agent",
            "Select the default local planner",
            "/agents",
        );
        menu.command("Usage and quota", "Read recorded model usage", "/usage");
        menu.command("Refresh Codex quota", "No model call", "/refresh");
        if app.fleet.members.len() > 1 {
            menu.command(
                "Pair another device",
                "Create a private invitation",
                "/pair",
            );
        }
        menu.command("CPU comparison", "Review the included benchmark", "/start");
        menu.command("Connect an agent", "Show local MCP settings", "/mcp");
        menu.command("Appearance", "Change the terminal theme", "/theme");
        menu.command("Help", "See commands and examples", "/help");
        menu
    }

    pub(super) fn runs(app: &Live) -> Result<Sheet> {
        let runs = Runs::open(app.dev.home())?;
        let mut menu = Self::new("Experiments");
        for id in runs.list()?.into_iter().take(100) {
            let s = runs.summary(&id)?;
            let reply = runs.last_reply(&id)?;
            let current = app.current.as_ref() == Some(&id);
            if current {
                menu.selected = menu.items.len();
            }
            let label = if current {
                format!("{}  ·  current", s.mission)
            } else {
                s.mission
            };
            let state = if s.blocked > 0 {
                format!("{} blocked", s.blocked)
            } else {
                format!("{}/{} valid", s.valid, s.tasks)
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
                vec!["No experiments yet. See /help.".into()],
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
            let label_width = if short { width.saturating_sub(21) } else { 25 };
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
                    "failed"
                        | "cancelled"
                        | "blocked"
                        | "revoked"
                        | "expired"
                        | "left fleet"
                        | "exhausted"
                        | "issued · uncapped"
                ) {
                SUN
            } else if selected || item.tag == "succeeded" {
                MINT
            } else {
                BLUE
            };
            f.render_widget(Line::from(tag.fg(color)).right_aligned(), r);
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
            "Press Ctrl+C again to exit"
        } else if matches!(current.action, Action::Run(_)) {
            "↑↓ Pick   Enter Open   H History   Esc Back"
        } else {
            "↑↓ Pick   Enter Select   Esc Back"
        };
        let hint = if hint.width() > width.into() {
            "↑↓ Pick  Enter Open  H History  Esc"
        } else {
            hint
        };
        f.render_widget(
            Line::from(hint.fg(BLUE)),
            Rect::new(x, area.bottom() - 2, width, 1),
        );
        let description = match &current.action {
            Action::Run(id) => format!("/watch {id}"),
            Action::Compose(_) => "Edit your message before sending".into(),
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
                    Action::Theme(mode) => app.theme.mode = mode,
                    Action::LastTask if app.direct.is_some() => app.sheet = Some(Sheet::Task),
                    Action::LastTask => app.note("Task no longer available. Check /tasks."),
                    Action::Devices => {
                        let mut devices = Self::new("Direct tasks");
                        for (id, alias) in &app.fleet.members {
                            devices.add(
                                format!("@{alias}"),
                                &id[..8],
                                if id == &app.fleet.local {
                                    "this device"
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
