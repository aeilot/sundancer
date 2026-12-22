//! Live, read-only overview. Selection follows a stable device or run ID,
//! so a reordered feed cannot turn Enter into a different operation.
use super::{
    Live, Sheet, direct, language,
    picker::{Action, Picker},
    render::preview,
    theme::{INPUT, PANEL, SELECTED},
};
use crate::ui::{BLUE, DIM, MINT, SUN};
use anyhow::{Result, bail};
use crossterm::event::KeyCode::{self, *};
use ratatui::{prelude::*, widgets::Block};
use serde_json::{Value, json};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use sundancer_beacon::Device;
use sundancer_runtime::{activity, control, conversation::Workspace};
use unicode_width::UnicodeWidthStr;

const REFRESH: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Sample {
    local: Value,
    activity: Value,
    project: Value,
    service: Value,
    notifications: Value,
    recovery: Value,
}

impl Sample {
    async fn read(dev: &Device, workspace: &Workspace) -> Self {
        let (local, activity, project) = tokio::join!(
            tokio::time::timeout(
                Duration::from_secs(3),
                control::local(dev.home(), "node.capabilities", json!({}))
            ),
            tokio::time::timeout(Duration::from_secs(12), activity::recent(dev, None, 50)),
            crate::project::interactive::overview(dev, workspace),
        );
        Self {
            local: local.ok().and_then(Result::ok).unwrap_or_default(),
            activity: activity.ok().and_then(Result::ok).unwrap_or_default(),
            project: project.unwrap_or_else(|_| json!({"state":"unavailable"})),
            service: crate::service::status(dev).unwrap_or_default(),
            notifications: crate::notifications::status(dev.home()).unwrap_or_default(),
            recovery: crate::recovery::sweep(dev, false).unwrap_or_default(),
        }
    }
}

#[derive(Default)]
pub(super) struct Board {
    tab: usize,
    anchor: [Option<String>; 4],
    sample: Sample,
    since: Option<Instant>,
    pending: Option<mpsc::Receiver<Result<Sample>>>,
    failed: bool,
}

struct Row {
    key: String,
    title: String,
    detail: String,
    state: String,
    action: Action,
}

fn field(v: &Value) -> &str {
    v.as_str().unwrap_or("—")
}

impl Live {
    pub(super) fn dashboard(&mut self, arg: &str) -> Result<()> {
        self.board.tab = match arg {
            "" => self.board.tab,
            "devices" => 0,
            "activity" => 1,
            "approvals" => 2,
            "system" => 3,
            _ => bail!("/dashboard [devices|activity|approvals|system]"),
        };
        self.sheet = Some(Sheet::Dashboard);
        self.board.since = None;
        self.poll_board();
        Ok(())
    }

    pub(super) fn poll_board(&mut self) -> bool {
        if !matches!(self.sheet, Some(Sheet::Dashboard)) {
            return false;
        }
        if let Some(rx) = &self.board.pending {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return false,
                Ok(Ok(mut observation)) => {
                    self.board.failed = observation.activity.is_null();
                    if self.board.failed {
                        observation.activity = self.board.sample.activity.take();
                    }
                    self.board.sample = observation;
                }
                _ => self.board.failed = true,
            }
            self.board.pending = None;
            self.board.since = Some(Instant::now());
            return true;
        }
        if self.board.since.is_some_and(|at| at.elapsed() < REFRESH) {
            return false;
        }
        let (tx, rx) = mpsc::channel();
        self.board.pending = Some(rx);
        let dev = self.dev.clone();
        let workspace = self.workspace.clone();
        thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(anyhow::Error::from)
                .map(|runtime| runtime.block_on(Sample::read(&dev, &workspace)));
            let _ = tx.send(result);
        });
        true
    }

    fn devices(&self) -> Vec<Row> {
        let mut out = Vec::new();
        let me = &self.fleet.local;
        for (id, name) in self
            .fleet
            .members
            .iter()
            .filter(|(id, _)| *id == me)
            .chain(self.fleet.members.iter().filter(|(id, _)| *id != me))
        {
            let here = id == me;
            let caps = if here {
                &self.board.sample.local
            } else {
                self.availability.capabilities(id).unwrap_or(&Value::Null)
            };
            let res = &caps["resources"];
            let state = if caps.is_object() {
                "online"
            } else if here && self.board.since.is_some() {
                "stopped"
            } else {
                match self.availability.status(id) {
                    Some((true, _)) => "online",
                    Some((false, _)) => "offline",
                    None => "unknown",
                }
            };
            let detail = if caps.is_object() {
                let ram = res["memory_mib"]
                    .as_u64()
                    .map_or("—".into(), |n| format!("{:.1}", n as f64 / 1024.0));
                let load = res["load_1m"]
                    .as_f64()
                    .map_or("—".into(), |n| format!("{n:.2}"));
                format!(
                    "{} {}   ·   {} CPU   ·   {} GiB   ·   {}   ·   {}",
                    field(&caps["os"]),
                    field(&caps["arch"]),
                    caps["parallelism"],
                    ram,
                    field(&res["gpu_vendor"]),
                    ui_format!(
                        "Load 1m   {load}   ·   {} running   ·   {} queued",
                        res["running"],
                        res["queued"],
                        load = load
                    )
                )
            } else {
                format!("{}   ·   /device @{name}", &id[..8])
            };
            out.push(Row {
                key: id.clone(),
                title: format!("@{name}"),
                detail,
                state: state.into(),
                action: Action::Device(id.clone()),
            });
        }
        out
    }

    fn work_items(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        let ci = &self.board.sample.project;
        if let Some(state) = ci["state"].as_str().filter(|s| *s != "idle") {
            let id = ci["pipeline"]
                .as_str()
                .or_else(|| ci["id"].as_str())
                .unwrap_or("—");
            let detail = match ci["workers"].as_array() {
                None => "/ci status".to_string(),
                Some(workers) => {
                    let progress = if ci["pipeline"].is_string() {
                        let done = workers.iter().filter(|w| w["verified"] == true).count();
                        ui_format!("{} / {} stages", done, workers.len())
                    } else {
                        let approved = workers.iter().filter(|w| w["state"] == "approved").count();
                        ui_format!("{} / {} approved", approved, workers.len())
                    };
                    format!("/ci status   ·   {progress}")
                }
            };
            rows.push(Row {
                key: format!("project/{id}"),
                title: format!("{}   {id}", ui_text!("Project CI")),
                detail,
                state: state.into(),
                action: Action::Command("/ci status"),
            });
        }
        for item in self.board.sample.activity["items"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let (id, mission, kind, peer) = (
                field(&item["id"]),
                field(&item["mission"]),
                field(&item["kind"]),
                field(&item["device"]),
            );
            if kind == "pipeline" && ci["pipeline"] == id {
                continue;
            }
            let (label, detail, action) = match kind {
                "matrix" => (
                    ui_text!("Matrix"),
                    ui_format!("{} / {} valid", item["completed"], item["tasks"]),
                    Action::Run(id.into()),
                ),
                "pipeline" => (
                    ui_text!("Pipeline"),
                    ui_format!("{} / {} stages", item["completed"], item["stages"]),
                    Action::Pipeline(id.into()),
                ),
                "task" if self.fleet.members.contains_key(peer) => (
                    ui_text!("Task"),
                    format!("@{}", self.fleet.label(peer)),
                    Action::Task(direct::Request::status(peer, mission, id)),
                ),
                _ => continue,
            };
            rows.push(Row {
                key: format!("{kind}/{peer}/{mission}/{id}"),
                title: format!("{label}   {id}"),
                detail: format!("{mission}   ·   {detail}"),
                state: field(&item["state"]).into(),
                action,
            });
        }
        for id in self.board.sample.activity["unavailable"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if self.fleet.members.contains_key(id) {
                rows.push(Row {
                    key: format!("unavailable/{id}"),
                    title: format!("@{}", self.fleet.label(id)),
                    detail: ui_text!("Direct history unavailable").into(),
                    state: "offline".into(),
                    action: Action::Device(id.into()),
                });
            }
        }
        rows
    }

    fn decisions(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        if !self.snapshot.pending.is_empty() {
            rows.push(Row {
                key: "fleet".into(),
                title: ui_text!("Review pairing").into(),
                detail: ui_format!(
                    "{} pairing request(s)   ·   /fleet",
                    self.snapshot.pending.len()
                ),
                state: "pending".into(),
                action: Action::Command("/fleet"),
            });
        }
        for (label, mission, action) in self.alerts.reviews(&self.fleet) {
            rows.push(Row {
                key: format!("{mission}/{label}"),
                title: label,
                detail: mission,
                state: "awaiting approval".into(),
                action,
            });
        }
        rows
    }

    fn settings_rows(&self) -> Vec<Row> {
        let s = &self.board.sample;
        let enabled = |v: &Value| match v.as_bool() {
            Some(true) => ui_text!("Enabled"),
            Some(false) => ui_text!("Disabled"),
            None => "—",
        };
        let mut rows = Vec::new();
        let mut add = |title: &str, detail: &str, state: &str, cmd: &'static str| {
            rows.push(Row {
                key: cmd.into(),
                title: title.into(),
                detail: detail.into(),
                state: state.into(),
                action: Action::Command(cmd),
            })
        };
        add(
            ui_text!("Project workspace"),
            &self.workspace.path().display().to_string(),
            "/project",
            "/project",
        );
        add(
            ui_text!("Login service"),
            field(&s.service["manager"]),
            match s.service["running"].as_bool() {
                Some(true) => "running",
                Some(false) => "stopped",
                _ => "unknown",
            },
            "/service",
        );
        add(
            ui_text!("Controller recovery"),
            "/recovery",
            enabled(&s.recovery["enabled"]),
            "/recovery",
        );
        add(
            ui_text!("Desktop notifications"),
            "/notifications",
            enabled(&s.notifications["enabled"]),
            "/notifications",
        );
        add(
            ui_text!("Local storage and retention"),
            "/storage",
            "30d",
            "/storage",
        );
        add(
            ui_text!("Local diagnostics"),
            "/diagnostics",
            "/diagnostics",
            "/diagnostics",
        );
        add(
            ui_text!("Check for updates"),
            "/update",
            env!("CARGO_PKG_VERSION"),
            "/update",
        );
        rows
    }

    fn dashboard_rows(&self) -> Vec<Row> {
        match self.board.tab {
            0 => self.devices(),
            1 => self.work_items(),
            2 => self.decisions(),
            _ => self.settings_rows(),
        }
    }
    fn index(&self, rows: &[Row]) -> Option<usize> {
        let anchor = self.board.anchor[self.board.tab].as_ref()?;
        rows.iter().position(|r| &r.key == anchor)
    }
    pub(super) fn board_key(&mut self, k: KeyCode, press: bool) -> Result<()> {
        let tab = self.board.tab;
        match k {
            Esc | F(2) => return Ok(()),
            Right | Tab => self.board.tab = (tab + 1) % 4,
            Left | BackTab => self.board.tab = (tab + 3) % 4,
            Char(c @ '1'..='4') => self.board.tab = c as usize - '1' as usize,
            Char('r' | 'R') if press => {
                self.board.since = None;
            }
            Up | Down | PageUp | PageDown | Home | End | Enter => {
                let rows = self.dashboard_rows();
                if !rows.is_empty() {
                    let i = self.index(&rows).unwrap_or(0);
                    let n = rows.len();
                    if k == Enter && press && self.index(&rows).is_some() {
                        self.scroll = 0;
                        self.expanded = false;
                        return Picker::activate(self, rows.into_iter().nth(i).unwrap().action);
                    }
                    let next = match k {
                        Up => (i + n - 1) % n,
                        Down => (i + 1) % n,
                        PageUp => i.saturating_sub(5),
                        PageDown => (i + 5).min(n - 1),
                        Home => 0,
                        End => n - 1,
                        _ => i,
                    };
                    self.board.anchor[tab] = Some(rows[next].key.clone());
                }
            }
            _ => {}
        }
        self.sheet = Some(Sheet::Dashboard);
        Ok(())
    }

    pub(super) fn draw_board(&mut self, f: &mut Frame) {
        let screen = f.area();
        let w = screen.width.min(116);
        let h = screen.height.min(37);
        let frame = Rect::new((screen.width - w) / 2, (screen.height - h) / 2, w, h);
        f.render_widget(Block::default().bg(PANEL), frame);
        let width = w - 4;
        let line = |x, y, n| Rect::new(frame.x + 2 + x, frame.y + y, n, 1);
        let header = if self.board.failed {
            ui_text!("Refresh failed. Showing the last observation.").to_owned()
        } else if w >= 70 {
            format!(
                "{}    ·    {}",
                self.workspace_label(),
                ui_format!(
                    "{} paired   ·   {} waiting",
                    self.fleet.members.len().saturating_sub(1),
                    self.decisions().len()
                )
            )
        } else {
            format!("{}   ·   {}", self.fleet.members.len(), ui_text!("Devices"))
        };
        let title = ui_text!("Dashboard");
        let budget = usize::from(width).saturating_sub(title.width() + 7);
        f.render_widget(
            Line::from(vec![
                "☼  ".fg(SUN),
                title.fg(SUN).bold(),
                "   ".into(),
                preview(&header, budget).fg(DIM),
            ]),
            line(0, 1, width),
        );
        let tabs = [
            ui_text!("Devices"),
            ui_text!("Activity"),
            ui_text!("Approvals"),
            ui_text!("System"),
        ];
        let tab = self.board.tab;
        for (i, name) in tabs.iter().enumerate() {
            let l = i as u16 * width / 4;
            let len = (i as u16 + 1) * width / 4 - l;
            let style = if i == tab {
                Style::new().bg(SELECTED).fg(Color::Black).bold()
            } else {
                Style::new().bg(INPUT).fg(DIM)
            };
            let title = if len >= name.width() as u16 + 3 {
                format!("{} {name}", i + 1)
            } else {
                preview(name, len.into())
            };
            f.render_widget(Line::from(title).centered().style(style), line(l, 3, len));
        }
        let rows = self.dashboard_rows();
        let stride = if h >= 22 { 3 } else { 2 };
        let page = usize::from((h - 8) / stride).max(1);
        let index = self.index(&rows).unwrap_or(0);
        self.board.anchor[tab] = rows.get(index).map(|item| item.key.clone());
        let offset = index
            .saturating_sub(page / 2)
            .min(rows.len().saturating_sub(page));
        if rows.is_empty() {
            let empty = if self.board.pending.is_some() {
                ui_text!("Reading settings…")
            } else if tab == 2 {
                ui_text!("No pending approvals.")
            } else {
                ui_text!("No matching work yet.")
            };
            f.render_widget(Line::from(empty).fg(DIM), line(0, 5, width));
        }
        for (n, row) in rows.iter().skip(offset).take(page).enumerate() {
            let top = 5 + n as u16 * stride;
            let active = n + offset == index;
            let color = match row.state.as_str() {
                "online" | "succeeded" | "approved" | "completed" => MINT,
                "offline" | "failed" | "needs_review" | "awaiting approval" | "blocked"
                | "unavailable" => SUN,
                _ => BLUE,
            };
            let state = preview(language::state(&row.state), usize::from(width / 2));
            let cap = width - state.width() as u16 - 2;
            if active {
                f.render_widget(
                    Block::default().bg(INPUT),
                    Rect::new(frame.x + 1, frame.y + top, w - 2, 2),
                );
            }
            let mark = if active {
                "› ".fg(SUN).bold()
            } else {
                "  ".into()
            };
            let name = preview(&row.title, (cap - 2).into());
            f.render_widget(
                Line::from(vec![
                    mark,
                    if active {
                        name.fg(SELECTED).bold()
                    } else {
                        name.into()
                    },
                ]),
                line(0, top, cap),
            );
            f.render_widget(
                Line::from(state).fg(color).right_aligned(),
                line(cap, top, width - cap),
            );
            f.render_widget(
                Line::from(preview(&row.detail, (width - 2).into())).fg(DIM),
                line(2, top + 1, width - 2),
            );
        }
        let hint = if self.exit_at.is_some() {
            ui_text!("Press Ctrl+C again to exit")
        } else if width >= 82 {
            ui_text!("←→ Tabs   ↑↓ Select   Enter Open   R Refresh   Esc Back")
        } else {
            ui_text!("←→ Tabs   ↑↓ Select   Enter   Esc")
        };
        let page_hint = if width >= 60 && !rows.is_empty() {
            format!(
                "{}/{}{}",
                index + 1,
                rows.len(),
                if self.board.pending.is_some() {
                    " …"
                } else {
                    ""
                }
            )
        } else {
            String::new()
        };
        f.render_widget(
            Line::from(preview(
                hint,
                usize::from(width).saturating_sub(page_hint.width()),
            ))
            .fg(BLUE),
            line(0, h - 2, width),
        );
        f.render_widget(
            Line::from(page_hint).fg(DIM).right_aligned(),
            line(0, h - 2, width),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Language;
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn refresh_keeps_identity_and_never_opens_the_next_row_by_accident() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut app = Live::new(Device::open(&dir.path().join("home"))?)?;
        app.board.tab = 1;
        app.sheet = Some(Sheet::Dashboard);
        let row = |id: &str| json!({"kind":"pipeline","mission":"demo","id":id,"state":"running","completed":1,"stages":2});
        app.board.sample.activity = json!({"items":[row("first"),row("second")]});
        let mut terminal = Terminal::new(TestBackend::new(80, 24))?;
        terminal.draw(|f| app.draw_board(f))?;
        app.board_key(Down, true)?;
        app.board.sample.activity = json!({"items":[row("third"),row("first"),row("second")]});
        assert_eq!(app.index(&app.dashboard_rows()), Some(2));
        app.board.sample.activity = json!({"items":[row("third")]});
        app.board_key(Enter, true)?;
        assert!(matches!(app.sheet, Some(Sheet::Dashboard)));
        Ok(())
    }

    #[test]
    fn dashboard_tabs_keep_drafts_on_small_and_large_screens() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut app = Live::new(Device::open(&dir.path().join("home"))?)?;
        app.editor.paste("unfinished draft")?;
        app.sheet = Some(Sheet::Dashboard);
        let original = language::current();
        for locale in [
            Language::English,
            Language::Chinese,
            Language::Traditional,
            Language::Japanese,
            Language::Korean,
            Language::Spanish,
        ] {
            language::set(locale);
            for (w, h) in [(40, 14), (56, 19), (82, 23), (124, 40)] {
                let mut t = Terminal::new(TestBackend::new(w, h))?;
                for _ in 0..4 {
                    t.draw(|f| super::super::render::draw(f, &mut app))?;
                    let text = t
                        .backend()
                        .buffer()
                        .content
                        .iter()
                        .map(|cell| cell.symbol())
                        .collect::<String>();
                    assert!(
                        text.replace(' ', "").contains(ui_text!("Dashboard"))
                            && text.contains("Esc"),
                        "{text}"
                    );
                    app.board_key(Right, true)?;
                }
            }
        }
        language::set(original);
        app.key(Esc.into())?;
        assert!(app.sheet.is_none() && app.task.is_none());
        assert_eq!(app.editor.text, "unfinished draft");
        Ok(())
    }
}
