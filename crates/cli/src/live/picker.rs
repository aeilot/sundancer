//! Keyboard navigation for actions and existing records. Choosing a row can
//! open a view or fill a draft, but cannot approve a script or a model call.
use super::{
    Compose, Live, Sheet, Work,
    availability::Availability,
    direct, grants, reader,
    render::{clean, preview},
    theme::SELECTED,
};
use crate::ui::{BLUE, DIM, MINT, SUN};
use anyhow::Result;
use crossterm::event::KeyCode::{self, *};
use ratatui::prelude::*;
use sundancer_runtime::{matrix::Runs, plan::Choice};
use unicode_width::UnicodeWidthStr;

pub(super) enum Action {
    Command(&'static str),
    Project(crate::project::registry::Recent),
    CiReview(String),
    Model(&'static str, Option<String>),
    Effort(String),
    Language(super::language::Language),
    Docker(String),
    Trust(sundancer_runtime::conversation::Trust),
    Devices,
    Device(String),
    File(Box<super::files::Entry>),
    MoreFiles(String, u32),
    ReviewPlan(String, String),
    ReviewScript(String),
    Request(String, String),
    LastTask,
    Compose(Compose),
    Run(String),
    Chat(String),
    Pipeline(String),
    Cluster(serde_json::Value),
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
            Action::Details(title, lines) => (
                (*title).into(),
                lines.clone(),
                ui_text!("↑↓ Scroll   Esc Back"),
            ),
            Action::Program(choice) => (
                ui_text!("Program details").into(),
                grants::details(choice),
                if grants::available(choice) {
                    ui_text!("T Draft task  L Tasks  Esc Back")
                } else {
                    ui_text!("A Request  L Tasks  Esc Back")
                },
            ),
            _ => unreachable!("only detail rows open in place"),
        }
    }

    pub(super) fn actions(app: &Live) -> Self {
        let mut menu = Self::new(ui_text!("Actions"));
        if !app.snapshot.pending.is_empty() {
            menu.command(
                ui_text!("Review pairing"),
                ui_text!("Check the requesting device"),
                "/fleet",
            );
        }
        if !app.snapshot.inbox.is_empty() {
            menu.command(
                ui_text!("Review scripts"),
                ui_text!("See pending requests"),
                "/inbox",
            );
        }
        let grants = app.availability.notice(&app.fleet);
        if grants.is_some() {
            menu.command(
                ui_text!("View new grants"),
                ui_text!("Inspect newly approved programs"),
                "/grants",
            );
        }
        if let Some(id) = &app.new_peer {
            menu.add(
                ui_format!("Set up @{}", app.fleet.label(id)),
                ui_text!("Name, check resources and review grants"),
                ui_text!("Paired"),
                Action::Device(id.clone()),
            );
        }
        if let Some(task) = &app.direct {
            menu.add(
                ui_text!("Last direct task"),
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
                ui_text!("Analyze results"),
                ui_text!("Ask about this run"),
                "/analyze",
                Action::Compose(Compose::Analyze),
            );
            if app.chat.as_ref().is_some_and(|c| c.has_reply) {
                menu.add(
                    ui_text!("Ask a follow-up"),
                    ui_text!("Review the previous answer before sharing"),
                    "/followup",
                    Action::Compose(Compose::FollowUp),
                );
                menu.command(
                    ui_text!("Read conversation"),
                    ui_text!("Reopen saved answers locally"),
                    "/history",
                );
            }
            menu.command(
                ui_text!("Verify results"),
                ui_text!("Check files against receipts"),
                "/report",
            );
            menu.command(
                ui_text!("Switch run"),
                ui_text!("Find a run or a saved answer"),
                "/runs",
            );
            menu.add(
                ui_text!("New plan"),
                ui_text!("Describe another goal"),
                ui_text!("New goal"),
                Action::Compose(Compose::Plan),
            );
        }
        if app.thread.is_some() {
            menu.command(
                ui_text!("Review master plan"),
                ui_text!("Open the latest pending proposal"),
                "/plan",
            );
            menu.command(
                ui_text!("Leave mission chat"),
                ui_text!("Return to the run view"),
                "/chat off",
            );
        } else {
            menu.command(
                ui_text!("Mission chat"),
                ui_text!("One master for many devices and tasks"),
                "/chat",
            );
        }
        // A new completion must never change Enter's default action on a run.
        menu.command(
            ui_text!("Notifications"),
            ui_text!("Results and pending approvals"),
            "/alerts",
        );
        menu.command(
            ui_text!("New conversation"),
            ui_text!("Keep tasks and history"),
            "/new",
        );
        menu.command(
            ui_text!("Switch mission chat"),
            ui_text!("Find a conversation or pending plan"),
            "/chats",
        );
        if app.fleet.members.len() <= 1 {
            menu.command(
                ui_text!("Pair a device"),
                ui_text!("Find nearby devices or copy an invitation"),
                "/pair",
            );
            menu.command(
                ui_text!("Start local worker"),
                ui_text!("Accept authorized work here"),
                "/node",
            );
        }
        if grants.is_none() {
            menu.command(
                ui_text!("Approved programs"),
                ui_text!("Browse permissions and draft a task"),
                "/grants",
            );
        }
        menu.add(
            ui_text!("Direct tasks"),
            ui_text!("Select a device to check its tasks"),
            "/tasks",
            Action::Devices,
        );
        menu.command(
            ui_text!("Result files"),
            ui_text!("Preview and download verified outputs"),
            "/results",
        );
        menu.command(
            ui_text!("Recent activity"),
            ui_text!("Inspect pipelines, matrices and tasks"),
            "/activity",
        );
        menu.command(
            ui_text!("Request access"),
            ui_text!("Prepare one script for review"),
            "/request",
        );
        menu.command(
            ui_text!("Device details"),
            ui_text!("Inspect a worker, name it or check access"),
            "/device",
        );
        menu.command(
            ui_text!("Device check"),
            ui_text!("Check connections and interpreters"),
            "/doctor",
        );
        menu.command(
            ui_text!("Set up agents"),
            ui_text!("Set up Codex or Claude Code, including Skill + MCP"),
            "/setup",
        );
        menu.command(
            ui_text!("Choose agent"),
            ui_text!("Select the default local planner"),
            "/agents",
        );
        menu.command(
            ui_text!("Usage and quota"),
            ui_text!("Read recorded model usage"),
            "/usage",
        );
        menu.command(
            ui_text!("Refresh Codex quota"),
            ui_text!("No model call"),
            "/refresh",
        );
        if app.fleet.members.len() > 1 {
            menu.command(
                ui_text!("Pair another device"),
                ui_text!("Find nearby devices or copy an invitation"),
                "/pair",
            );
        }
        menu.command(
            ui_text!("Dashboard"),
            ui_text!("Devices, tasks and approvals"),
            "/dashboard",
        );
        menu.command(
            ui_text!("CPU comparison"),
            ui_text!("Review the included benchmark"),
            "/start",
        );
        menu.command(
            ui_text!("Connect an agent"),
            ui_text!("Show local MCP settings"),
            "/mcp",
        );
        menu.command(
            ui_text!("Appearance"),
            ui_text!("Change the terminal theme"),
            "/theme",
        );
        menu.command(
            "Language / 界面语言",
            ui_text!("Choose a language or follow the system"),
            "/language",
        );
        menu.command(
            ui_text!("Help"),
            ui_text!("See commands and examples"),
            "/help",
        );
        menu
    }

    pub(super) fn runs(app: &Live) -> Result<Sheet> {
        let runs = Runs::open(app.dev.home())?;
        let mut menu = Self::new(ui_text!("Experiments"));
        for id in runs.list()?.into_iter().take(100) {
            let s = runs.summary(&id)?;
            let reply = runs.last_reply(&id)?;
            let current = app.current.as_ref() == Some(&id);
            if current {
                menu.selected = menu.items.len();
            }
            let label = if current {
                ui_format!("{}  ·  current", s.mission)
            } else {
                s.mission
            };
            let state = if s.blocked > 0 {
                ui_format!("{} blocked", s.blocked)
            } else {
                ui_format!("{}/{} valid", s.valid, s.tasks)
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
                vec![ui_text!("No experiments yet. See /help.").into()],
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
            let model = matches!(item.action, Action::Model(..));
            let label_width = if short {
                width.saturating_sub(21)
            } else if model {
                width.saturating_sub(26)
            } else {
                25
            };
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
            let problem = [
                ui_text!("failed"),
                ui_text!("cancelled"),
                ui_text!("blocked"),
                ui_text!("revoked"),
                ui_text!("expired"),
                ui_text!("left fleet"),
                ui_text!("exhausted"),
            ]
            .contains(&item.tag.as_str())
                || item.tag.ends_with(ui_text!("uncapped"));
            let color = if matches!(&item.action,Action::Program(c) if !grants::available(c) || c.program.max_runs.is_none())
                || problem
            {
                SUN
            } else if selected || item.tag == ui_text!("succeeded") {
                MINT
            } else {
                BLUE
            };
            f.render_widget(Line::from(tag.fg(color)).right_aligned(), r);
            if model && !short {
                continue;
            }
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
            ui_text!("Press Ctrl+C again to exit")
        } else if matches!(current.action, Action::Model(..)) {
            ui_text!("↑↓ Pick   Enter Save   ← Back")
        } else if matches!(current.action, Action::Run(_)) {
            ui_text!("↑↓ Pick   Enter Open   H History   Esc Back")
        } else {
            ui_text!("↑↓ Pick   Enter Select   Esc Back")
        };
        let hint = if hint.width() > width.into() {
            ui_text!("↑↓ Pick  Enter Open  H History  Esc")
        } else {
            hint
        };
        f.render_widget(
            Line::from(hint.fg(BLUE)),
            Rect::new(x, area.bottom() - 2, width, 1),
        );
        let description = match &current.action {
            Action::Cluster(reference) => format!(
                "{}   ·   {}   ·   {}",
                reference["id"].as_str().unwrap_or_default(),
                reference["mission"].as_str().unwrap_or_default(),
                reference["by"].as_str().unwrap_or_default()
            ),
            Action::Run(id) => format!("/watch {id}"),
            Action::Chat(mission) => format!("/chat {mission}"),
            Action::Compose(_) => ui_text!("Edit your message before sending").into(),
            _ => clean(&current.detail),
        };
        f.render_widget(
            Line::from(preview(&description, width.into()).fg(DIM)),
            Rect::new(x, area.bottom() - 3, width, 1),
        );
    }

    pub(super) fn activate(app: &mut Live, action: Action) -> Result<()> {
        match action {
            Action::LastTask if app.direct.is_some() => app.sheet = Some(Sheet::Task),
            Action::LastTask => app.note(ui_text!("Task no longer available. Check /tasks.")),
            Action::Request(id, mission) => app.request_script(&id, &mission)?,
            Action::ReviewPlan(mission, id) => {
                app.open_thread(&format!("@mission-{mission}"))?;
                app.refresh()?;
                app.plan_action("/plan", &id)?;
            }
            Action::ReviewScript(id) => app.share_command("/review", &id)?,
            Action::File(file) => app.dispatch(Work::File(super::files::Action::Open(file)))?,
            Action::MoreFiles(run, offset) => app.sample_files(&run, offset)?,
            Action::Device(id) => app.open_device(id)?,
            Action::Language(value) => app.set_language(value)?,
            Action::Model(name, Some(id)) => app.model(&format!("{name} {id}"))?,
            Action::Model(name, None) => app.editor.paste(&format!("/model {name} "))?,
            Action::Effort(args) => app.effort(&args)?,
            Action::Docker(input) => app.dispatch(Work::Docker(input))?,
            Action::Trust(trust) => app.trust_workspace(trust)?,
            Action::Devices => {
                let mut devices = Self::new(ui_text!("Direct tasks"));
                for (id, alias) in &app.fleet.members {
                    devices.add(
                        format!("@{alias}"),
                        &id[..8],
                        if id == &app.fleet.local {
                            ui_text!("this device")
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
            Action::Chat(mission) => {
                app.open_thread(&format!("@mission-{mission}"))?;
                app.refresh()?;
            }
            Action::Pipeline(id) => app.open_pipeline(&id)?,
            Action::Cluster(reference) => {
                app.dispatch(Work::Pipeline(super::pipelines::Action::Cluster(reference)))?
            }
            Action::Project(saved) => app.open_saved(saved)?,
            Action::CiReview(id) => app.ci(&format!("review {id}"))?,
            Action::Tasks(id) => app.dispatch(Work::Direct(direct::Request::list(id, None)))?,
            Action::Task(request) => app.dispatch(Work::Direct(request))?,
            Action::Details(..) | Action::Program(_) => unreachable!(),
        }
        Ok(())
    }
    pub(super) fn key(mut self, app: &mut Live, key: KeyCode, pressed: bool) -> Result<()> {
        let count = self.items.len();
        match key {
            Esc | Left if matches!(self.items[self.selected].action, Action::Model(..)) => {
                app.sheet = Some(Sheet::Agents);
                return Ok(());
            }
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
                Self::activate(app, self.items.swap_remove(self.selected).action)?;
                return Ok(());
            }
            _ => {}
        }
        app.sheet = Some(Sheet::Picker(self));
        Ok(())
    }
}
