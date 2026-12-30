#[macro_use]
mod i18n;
mod agents;
mod approvals;
mod chat;
mod cluster;
mod containers;
mod controller;
mod diagnostics;
mod fleet;
mod integration;
mod jobs;
mod live;
mod local_state;
mod mcp;
mod models;
mod net;
mod node;
mod notifications;
mod output;
mod personal;
mod pipeline;
mod pool;
mod project;
mod recovery;
mod reviews;
mod service;
mod storage;
mod tasks;
mod update;
use clap::Parser;
mod ui;
mod worker;
use crossterm::event::{self, Event, KeyCode::*, KeyEvent, KeyEventKind, KeyModifiers};
use std::{
    io,
    time::{Duration, Instant},
};

const EXAMPLE: &str = "Compare Metal and CUDA inference across 100 runs.";
const AGENTS: [&str; 2] = ["Claude Code", "Codex"];
const EXIT_WINDOW: Duration = Duration::from_secs(2);
const TICK: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, PartialEq, Debug)]
enum View {
    Chat,
    Menu,
    Mention(usize),
    Plan,
    Pair,
    Agents,
    Usage,
    Report,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    Idle,
    Running,
    Paused,
    Done,
}

#[derive(Clone, Copy)]
enum MentionKind {
    Device,
    Agent,
    Mission,
}

struct Mention {
    // Byte offsets in the draft, excluding the automatically inserted space.
    range: std::ops::Range<usize>,
    kind: MentionKind,
}

struct App {
    view: View,
    phase: Phase,
    expanded: bool,
    paired: bool,
    agent: usize,
    selected: usize,
    input: String,
    mentions: Vec<Mention>,
    command_filter: String,
    prompt: String,
    activity: Vec<String>,
    done: u16,
    last: Instant,
    exit_at: Option<Instant>,
}

impl App {
    fn new(demo: bool) -> Self {
        let mut app = Self {
            view: View::Chat,
            phase: Phase::Idle,
            expanded: false,
            paired: false,
            agent: 0,
            selected: 0,
            input: String::new(),
            mentions: vec![],
            command_filter: String::new(),
            prompt: String::new(),
            activity: vec![],
            done: 0,
            last: Instant::now(),
            exit_at: None,
        };
        if demo {
            app.start();
            app.done = 64;
        }
        app
    }
    fn start(&mut self) {
        self.prompt = if self.input.trim().is_empty() {
            EXAMPLE.into()
        } else {
            std::mem::take(&mut self.input)
        };
        self.input.clear();
        self.mentions.clear();
        self.done = 0;
        self.phase = Phase::Running;
        self.last = Instant::now();
        self.activity = vec![
            format!("{} · script ready", AGENTS[self.agent]),
            "50 runs per device".into(),
        ];
    }
    fn advance(&mut self, n: u16) {
        if self.phase != Phase::Running {
            return;
        }
        self.done = (self.done + n).min(100);
        if self.done == 100 {
            self.phase = Phase::Done;
            if self.view == View::Menu {
                self.selected = 0;
            }
            self.activity
                .push(format!("{} generated report.md", AGENTS[self.agent]));
        }
    }
    fn wait_time(&self) -> Option<Duration> {
        let progress =
            (self.phase == Phase::Running).then(|| TICK.saturating_sub(self.last.elapsed()));
        let exit = self
            .exit_at
            .map(|at| at.saturating_duration_since(Instant::now()));
        progress.into_iter().chain(exit).min()
    }
    fn tick(&mut self) {
        if self.exit_at.is_some_and(|at| Instant::now() >= at) {
            self.exit_at = None;
        }
        if self.phase == Phase::Running && self.last.elapsed() >= TICK {
            let n = (self.last.elapsed().as_secs() / TICK.as_secs()).min(100) as u16;
            self.last += TICK * u32::from(n);
            self.advance(n);
        }
    }
    fn counts(&self) -> [u16; 2] {
        let cuda = (self.done * 3 / 5).min(50);
        [self.done - cuda, cuda]
    }
    fn open_menu(&mut self) {
        self.command_filter.clear();
        self.selected = 0;
        self.view = View::Menu;
    }
    fn references(&self, start: usize) -> Vec<(&'static str, &'static str, MentionKind)> {
        let filter = self.input[start + 1..].to_lowercase();
        let mut refs = vec![
            ("macbook-air", "Device · Apple M4", MentionKind::Device),
            ("arch-desktop", "Device · RTX 4060", MentionKind::Device),
        ];
        if self.paired {
            refs.push(("lab-server", "Device · Tailscale", MentionKind::Device));
        }
        refs.extend([
            ("claude", "Agent · Claude Code", MentionKind::Agent),
            ("codex", "Agent · Codex", MentionKind::Agent),
            ("mission-042", "Mission · Inference", MentionKind::Mission),
            ("mission-038", "Mission · Baseline", MentionKind::Mission),
        ]);
        refs.retain(|(name, desc, _)| {
            name.contains(&filter) || desc.to_lowercase().contains(&filter)
        });
        refs.sort_by_key(|(name, _, _)| (!name.starts_with(&filter), !name.contains(&filter)));
        refs
    }
    fn options(&self) -> Vec<(&'static str, &'static str)> {
        if let View::Mention(start) = self.view {
            return self
                .references(start)
                .into_iter()
                .map(|(name, desc, _)| (name, desc))
                .collect();
        }
        let mut opts = vec![
            ("control", "Toggle Mission Control"),
            ("agents", "Choose master agent"),
            ("usage", "Subscription usage"),
        ];
        if !self.paired {
            opts.push(("pair", "Pair lab-server"))
        }
        match self.phase {
            Phase::Running => {
                opts.extend([("pause", "Pause simulation"), ("finish", "Jump to results")])
            }
            Phase::Paused => opts.push(("resume", "Resume simulation")),
            Phase::Done => opts.push(("report", "Open report")),
            _ => {}
        }
        opts.push(("quit", "Exit prototype"));
        opts.retain(|(cmd, _)| cmd.starts_with(&self.command_filter));
        opts
    }
    fn action(&mut self, cmd: &str) -> bool {
        self.view = View::Chat;
        match cmd {
            "control" => self.expanded = !self.expanded,
            "agents" => {
                self.view = View::Agents;
                self.selected = self.agent;
            }
            "usage" => self.view = View::Usage,
            "pair" if !self.paired => self.view = View::Pair,
            "pause" if self.phase == Phase::Running => self.phase = Phase::Paused,
            "resume" if self.phase == Phase::Paused => {
                self.phase = Phase::Running;
                self.last = Instant::now();
            }
            "finish" if self.phase == Phase::Running => {
                self.advance(100);
                self.view = View::Report;
            }
            "report" if self.phase == Phase::Done => self.view = View::Report,
            "quit" => return true,
            _ => self.open_menu(),
        }
        false
    }
    fn key(&mut self, key: KeyEvent) -> bool {
        if key.kind == KeyEventKind::Release {
            return false;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == Char('c') {
            if key.kind != KeyEventKind::Press {
                return false;
            }
            let now = Instant::now();
            if self.exit_at.is_some_and(|deadline| now < deadline) {
                return true;
            }
            self.exit_at = Some(now + EXIT_WINDOW);
            return false;
        }
        self.exit_at = None;
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                Char('k') if self.view == View::Chat => self.open_menu(),
                Char('u') if self.view == View::Menu => self.open_menu(),
                Char('u') if matches!(self.view, View::Chat | View::Mention(_)) => {
                    self.input.clear();
                    self.mentions.clear();
                    self.view = View::Chat;
                }
                _ => {}
            }
            return false;
        }
        if key.code == Esc {
            self.view = View::Chat;
            return false;
        }
        match self.view {
            View::Menu | View::Mention(_) | View::Agents => {
                let menu = self.view != View::Agents;
                let len = if menu {
                    self.options().len()
                } else {
                    AGENTS.len()
                };
                match key.code {
                    Up if len > 0 => self.selected = (self.selected + len - 1) % len,
                    Down if len > 0 => self.selected = (self.selected + 1) % len,
                    Enter | Tab if let View::Mention(start) = self.view => {
                        if let Some(&(name, _, kind)) = self.references(start).get(self.selected) {
                            self.input.truncate(start + 1);
                            self.input.push_str(name);
                            self.mentions.push(Mention {
                                range: start..self.input.len(),
                                kind,
                            });
                            self.input.push(' ');
                            self.view = View::Chat;
                        }
                    }
                    Backspace if let View::Mention(start) = self.view => {
                        self.input.pop();
                        self.selected = 0;
                        if self.input.len() == start {
                            self.view = View::Chat;
                        }
                    }
                    Char(c) if matches!(self.view, View::Mention(_)) => {
                        if !c.is_control() && self.input.len() < 1024 {
                            self.selected = 0;
                            self.input.push(c);
                            if !c.is_alphanumeric() && c != '-' && c != '_' {
                                self.view = View::Chat;
                            }
                        }
                    }
                    Char(c) if menu && !c.is_control() && self.command_filter.len() < 128 => {
                        self.command_filter.push(c.to_ascii_lowercase());
                        self.selected = 0;
                    }
                    Backspace if menu => {
                        if self.command_filter.pop().is_none() {
                            self.view = View::Chat;
                        }
                        self.selected = 0;
                    }
                    Enter if menu => {
                        if let Some(&(cmd, _)) = self.options().get(self.selected) {
                            return self.action(cmd);
                        }
                    }
                    Enter => {
                        self.agent = self.selected;
                        self.activity
                            .push(format!("Master → {}", AGENTS[self.agent]));
                        self.view = View::Chat;
                    }
                    _ => {}
                }
            }
            View::Chat => match key.code {
                Tab => self.expanded = !self.expanded,
                Char('@')
                    if self.input.len() < 1024
                        && !self.input.ends_with(|c: char| {
                            c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')
                        }) =>
                {
                    self.view = View::Mention(self.input.len());
                    self.input.push('@');
                    self.selected = 0;
                }
                Char('/') if self.input.is_empty() => self.open_menu(),
                Char(c) if !c.is_control() && self.input.len() < 1024 => self.input.push(c),
                Backspace => {
                    if let Some(last) = self.mentions.last()
                        && last.range.end + 1 == self.input.len()
                    {
                        self.input.truncate(last.range.start);
                        self.mentions.pop();
                    } else {
                        self.input.pop();
                    }
                }
                Enter if matches!(self.phase, Phase::Idle | Phase::Done) => self.view = View::Plan,
                Enter => {
                    self.mentions.clear();
                    let cmd = std::mem::take(&mut self.input);
                    match cmd.trim() {
                        "暂停" | "pause" => return self.action("pause"),
                        "继续" | "resume" => return self.action("resume"),
                        "额度" | "usage" => return self.action("usage"),
                        "完成" | "finish" => return self.action("finish"),
                        _ => self.expanded = true,
                    }
                }
                _ => {}
            },
            View::Pair if matches!(key.code, Char('y' | 'Y')) => {
                self.paired = true;
                self.view = View::Chat;
                self.expanded = true;
                self.activity.push("lab-server paired · read only".into());
            }
            View::Plan if matches!(key.code, Char('y' | 'Y')) => {
                self.start();
                self.view = View::Chat;
            }
            _ if key.code == Enter && matches!(self.view, View::Usage | View::Report) => {
                self.view = View::Chat
            }
            _ => {}
        }
        false
    }
}

fn run(demo: bool) -> io::Result<()> {
    let mut app = App::new(demo);
    let mut terminal = ratatui::init();
    let mut dirty = true;
    loop {
        let before = (app.done, app.exit_at);
        app.tick();
        if dirty || (app.done, app.exit_at) != before {
            terminal.draw(|f| ui::draw(f, &app))?;
        }
        dirty = false;
        if let Some(timeout) = app.wait_time()
            && !event::poll(timeout)?
        {
            continue;
        }
        match event::read()? {
            Event::Key(k) => {
                if app.key(k) {
                    break;
                }
                dirty = true;
            }
            Event::Resize(..) => dirty = true,
            _ => {}
        }
    }
    Ok(())
}
fn main() -> std::process::ExitCode {
    match entry() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            output::diagnostic("Error:", &format!("{error:?}"), output::ERROR);
            std::process::ExitCode::FAILURE
        }
    }
}

fn entry() -> anyhow::Result<()> {
    let cli = jobs::Cli::parse();
    if let Some(action) = cli.command {
        return jobs::execute(action);
    }
    if !cli.demo {
        return live::run(None);
    }
    let result = run(true);
    ratatui::restore();
    Ok(result?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};
    fn press(a: &mut App, k: event::KeyCode) {
        assert!(!a.key(k.into()))
    }
    fn type_text(a: &mut App, s: &str) {
        for c in s.chars() {
            press(a, Char(c))
        }
    }
    fn command(a: &mut App, s: &str) {
        type_text(a, s);
        press(a, Enter)
    }
    #[test]
    fn approval_and_progress() {
        let mut a = App::new(false);
        command(&mut a, "比较两个后端");
        assert_eq!(a.view, View::Plan);
        press(&mut a, Esc);
        assert_eq!(a.phase, Phase::Idle);
        press(&mut a, Enter);
        press(&mut a, Char('y'));
        assert_eq!(a.prompt, "比较两个后端");
        a.advance(50);
        command(&mut a, "/pause");
        a.advance(10);
        assert_eq!(a.done, 50);
        command(&mut a, "继续");
        command(&mut a, "/finish");
        assert_eq!(a.counts(), [50, 50]);
        assert_eq!(a.view, View::Report);
    }
    #[test]
    fn pair_and_switch() {
        let mut a = App::new(true);
        command(&mut a, "/pair");
        press(&mut a, Esc);
        assert!(!a.paired);
        command(&mut a, "/pair");
        press(&mut a, Char('y'));
        assert!(a.paired);
        command(&mut a, "/agents");
        press(&mut a, Down);
        press(&mut a, Enter);
        assert_eq!(a.agent, 1);
        assert_eq!(a.done, 64);
        command(&mut a, "/usage");
        assert_eq!(a.view, View::Usage);
    }
    #[test]
    fn command_filter_preserves_draft_and_rejects_unknown_commands() {
        let mut a = App::new(false);
        type_text(&mut a, "未发送的草稿");
        a.key(KeyEvent::new(Char('k'), KeyModifiers::CONTROL));
        type_text(&mut a, "ux");
        press(&mut a, Enter);
        assert_eq!(a.view, View::Menu);
        assert!(a.options().is_empty());
        press(&mut a, Backspace);
        assert_eq!(a.options()[0].0, "usage");
        press(&mut a, Esc);
        assert_eq!(a.input, "未发送的草稿");
    }

    #[test]
    fn commands_stay_above_input() {
        for (w, h) in [(44, 18), (80, 24), (112, 30)] {
            let mut a = App::new(true);
            a.expanded = true;
            let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
            for (key, expected) in [
                ('/', "/quit"),
                ('p', "/pause"),
                ('a', "/pause"),
                ('i', "/pair"),
            ] {
                press(&mut a, Char(key));
                t.draw(|f| ui::draw(f, &a)).unwrap();
                let line = |y| {
                    (0..w)
                        .map(|x| t.backend().buffer()[(x, y)].symbol())
                        .collect::<String>()
                };
                assert!(line(h - 5).contains(expected));
                assert!(line(h - 3).contains(&format!("› /{}", a.command_filter)));
                if w >= 100 {
                    assert!(line(3).contains("Mission Control"));
                }
            }
        }
    }

    #[test]
    fn mention_multiple_targets_inline() {
        let mut a = App::new(false);
        type_text(&mut a, "让@cod");
        press(&mut a, Tab);
        command(&mut a, "在 @arch");
        type_text(&mut a, "对比 @mission");
        press(&mut a, Down);
        press(&mut a, Enter);
        assert_eq!(a.view, View::Chat);
        assert_eq!(a.input, "让@codex 在 @arch-desktop 对比 @mission-038 ");
        assert_eq!(a.phase, Phase::Idle);
        type_text(&mut a, "foo@example.com");
        assert_eq!(a.view, View::Chat);
    }
    #[test]
    fn backspace_removes_only_selected_references_as_units() {
        let mut a = App::new(false);
        command(&mut a, "请在@arch");
        command(&mut a, "@codex");
        type_text(&mut a, "看");
        press(&mut a, Backspace);
        assert_eq!(a.input, "请在@arch-desktop @codex ");
        press(&mut a, Backspace);
        assert_eq!(a.input, "请在@arch-desktop ");
        press(&mut a, Backspace);
        assert_eq!(a.input, "请在");
        type_text(&mut a, "@codex");
        press(&mut a, Esc);
        press(&mut a, Backspace);
        assert_eq!(a.input, "请在@code");
    }

    #[test]
    fn draft_colors_survive_clipping_and_clear() {
        let mut a = App::new(false);
        type_text(&mut a, "在这里测试输入");
        for name in ["@arch", "@codex", "@mission-042"] {
            command(&mut a, name);
        }
        for width in [80, 44] {
            let mut t = Terminal::new(TestBackend::new(width, 24)).unwrap();
            t.draw(|f| ui::draw(f, &a)).unwrap();
            let colors: std::collections::HashSet<_> = (0..width)
                .map(|x| &t.backend().buffer()[(x, 21)])
                .filter(|cell| cell.symbol() == "@")
                .map(|cell| cell.fg)
                .collect();
            assert_eq!(colors.len(), 3);
        }
        a.key(KeyEvent::new(Char('u'), KeyModifiers::CONTROL));
        assert!(a.mentions.is_empty() && a.input.is_empty());
    }

    #[test]
    fn mention_drawer_filters_and_tracks_pairing() {
        let mut a = App::new(true);
        a.expanded = true;
        type_text(&mut a, "@lab");
        assert!(a.options().is_empty());
        press(&mut a, Enter);
        press(&mut a, Esc);
        assert_eq!(a.input, "@lab");
        a.input.clear();
        command(&mut a, "/pair");
        press(&mut a, Char('y'));
        type_text(&mut a, "@lab");
        for (w, h) in [(44, 18), (80, 24), (112, 30)] {
            let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
            t.draw(|f| ui::draw(f, &a)).unwrap();
            let line = |y| {
                (0..w)
                    .map(|x| t.backend().buffer()[(x, y)].symbol())
                    .collect::<String>()
            };
            assert!(line(h - 5).contains("@lab-server"));
            assert!(line(h - 3).contains("› @lab"));
        }
        for _ in 0..4 {
            press(&mut a, Backspace)
        }
        assert_eq!(a.view, View::Chat);
    }
    #[test]
    fn exit_requires_two_consecutive_presses() {
        let mut a = App::new(false);
        type_text(&mut a, "测试 @co");
        let ctrl_c = KeyEvent::new(Char('c'), KeyModifiers::CONTROL);
        assert!(!a.key(ctrl_c));
        assert!(a.wait_time().is_some());
        assert!(!a.key(KeyEvent {
            kind: KeyEventKind::Repeat,
            ..ctrl_c
        }));
        a.exit_at = Some(Instant::now());
        a.tick();
        assert!(a.wait_time().is_none());
        assert!(!a.key(ctrl_c));
        press(&mut a, Char('d'));
        assert_eq!(a.input, "测试 @cod");
        assert!(!a.key(ctrl_c));
        assert!(a.key(ctrl_c));
    }

    #[test]
    fn responsive_views() {
        let mut a = App::new(true);
        a.expanded = true;
        for (w, h) in [(112, 30), (80, 24), (44, 18), (30, 10)] {
            let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
            for view in [
                View::Chat,
                View::Usage,
                View::Report,
                View::Menu,
                View::Plan,
                View::Pair,
                View::Agents,
            ] {
                a.view = view;
                t.draw(|f| ui::draw(f, &a)).unwrap();
                if view == View::Chat && w >= 44 {
                    let s = t
                        .backend()
                        .buffer()
                        .content()
                        .iter()
                        .map(|c| c.symbol())
                        .collect::<String>();
                    assert!(s.contains("Mission Control"));
                    assert_eq!(s.contains("Inference benchmark"), w >= 100);
                }
            }
        }
    }
}
