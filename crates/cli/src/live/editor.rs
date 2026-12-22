use crate::{Mention, MentionKind};
use anyhow::{Result, ensure};
use crossterm::event::{KeyCode, KeyCode::*, KeyEvent, KeyModifiers};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

const MAX_INPUT: usize = 16384;

type Command = (&'static str, fn() -> &'static str, bool);
const COMMANDS: &[Command] = &[
    (
        "run",
        || ui_text!("Plan an experiment or rerun a workflow"),
        true,
    ),
    (
        "chat",
        || ui_text!("Open a mission conversation or use off to leave"),
        true,
    ),
    (
        "chats",
        || ui_text!("Switch mission chats and find pending plans"),
        false,
    ),
    (
        "plan",
        || ui_text!("Review a proposal in mission chat"),
        false,
    ),
    (
        "dismiss",
        || ui_text!("Decline a pending chat proposal"),
        false,
    ),
    (
        "task",
        || ui_text!("Review a direct task on one device"),
        true,
    ),
    (
        "tasks",
        || ui_text!("Inspect direct tasks and outputs"),
        false,
    ),
    (
        "alerts",
        || ui_text!("Results and pending approvals across missions"),
        false,
    ),
    ("diagnostics", || ui_text!("Local diagnostics"), false),
    (
        "tracking",
        || ui_text!("Follow active tasks and approvals"),
        false,
    ),
    (
        "activity",
        || ui_text!("Browse pipelines, matrices and tasks"),
        false,
    ),
    (
        "pipeline",
        || ui_text!("Review a graph, follow stages or read results"),
        true,
    ),
    (
        "cancel",
        || ui_text!("Review cancellation of a direct task"),
        true,
    ),
    (
        "mcp",
        || ui_text!("Connect an existing agent over stdio"),
        false,
    ),
    (
        "start",
        || ui_text!("Review a first CPU experiment with no model calls"),
        false,
    ),
    (
        "doctor",
        || ui_text!("Check device connections and available interpreters"),
        false,
    ),
    (
        "design",
        || ui_text!("Draft a script and matrix for selected devices"),
        true,
    ),
    (
        "send",
        || ui_text!("Share an existing script or draft for review"),
        true,
    ),
    (
        "inbox",
        || ui_text!("Pending script requests for this device"),
        false,
    ),
    (
        "review",
        || ui_text!("Read a request and choose local permissions"),
        false,
    ),
    (
        "decline",
        || ui_text!("Decline a pending script request"),
        false,
    ),
    ("sent", || ui_text!("View recent deliveries"), false),
    (
        "launch",
        || ui_text!("Resume a delivery and check approvals"),
        true,
    ),
    ("control", || ui_text!("Toggle Mission Control"), false),
    (
        "theme",
        || ui_text!("Preview a theme or save a default"),
        false,
    ),
    ("language", || ui_text!("Interface language"), false),
    (
        "runs",
        || ui_text!("Switch runs or read a saved answer"),
        false,
    ),
    ("watch", || ui_text!("Switch to a run or @mission"), true),
    (
        "status",
        || ui_text!("Read progress without inference"),
        false,
    ),
    (
        "history",
        || ui_text!("Read full answers and local notes"),
        false,
    ),
    (
        "note",
        || ui_text!("Save a private note on the current run"),
        true,
    ),
    (
        "followup",
        || ui_text!("Ask with the last question and summary"),
        true,
    ),
    (
        "report",
        || ui_text!("Verify results and compare measurements"),
        false,
    ),
    ("pause", || ui_text!("Hold new samples"), false),
    ("resume", || ui_text!("Continue this experiment"), false),
    (
        "save",
        || ui_text!("Save current configuration as a workflow"),
        true,
    ),
    ("workflows", || ui_text!("List saved workflows"), false),
    (
        "analyze",
        || ui_text!("Ask a question about verified results"),
        true,
    ),
    (
        "docker",
        || ui_text!("Choose a local container or image"),
        false,
    ),
    (
        "microvm",
        || ui_text!("Use a local OCI image in BoxLite"),
        true,
    ),
    ("open", || ui_text!("Open a working directory"), true),
    (
        "trust",
        || ui_text!("Choose read access for this directory"),
        false,
    ),
    (
        "matrix",
        || ui_text!("Propose a matrix using existing grants"),
        true,
    ),
    (
        "model",
        || ui_text!("Choose or reset a model for a local agent"),
        false,
    ),
    ("agents", || ui_text!("Choose the master agent"), false),
    (
        "setup",
        || ui_text!("Set up Codex or Claude Code, including Skill + MCP"),
        false,
    ),
    (
        "refresh",
        || ui_text!("Read Codex limits without inference"),
        false,
    ),
    (
        "usage",
        || ui_text!("Observed quotas and token usage"),
        false,
    ),
    (
        "request",
        || ui_text!("Request a one-run script grant"),
        false,
    ),
    (
        "device",
        || ui_text!("Inspect a paired device, worker and access"),
        false,
    ),
    (
        "fleet",
        || ui_text!("Devices, identity and pairing requests"),
        false,
    ),
    (
        "restart",
        || ui_text!("Review a restart of the local background worker"),
        false,
    ),
    ("node", || ui_text!("Start local worker"), false),
    (
        "pair",
        || ui_text!("Find nearby devices or copy an invitation"),
        false,
    ),
    ("join", || ui_text!("Paste an invitation"), true),
    ("approve", || ui_text!("Approve a pending device"), true),
    ("reject", || ui_text!("Decline a pending device"), true),
    (
        "route",
        || ui_text!("Verify a private address for a paired device"),
        true,
    ),
    (
        "name",
        || ui_text!("Give a paired device a short name"),
        true,
    ),
    (
        "grants",
        || ui_text!("List available programs on paired devices"),
        false,
    ),
    (
        "drafts",
        || ui_text!("Review local drafts without calling a model"),
        false,
    ),
    (
        "draft",
        || ui_text!("Ask a local CLI for a script to review"),
        true,
    ),
    (
        "grant",
        || ui_text!("Approve a local script for a controller"),
        true,
    ),
    (
        "revoke",
        || ui_text!("Revoke a script grant on this device"),
        true,
    ),
    (
        "results",
        || ui_text!("Browse verified files and download a copy"),
        false,
    ),
    (
        "logs",
        || ui_text!("Read local job output or --stderr"),
        true,
    ),
    ("jobs", || ui_text!("Local processes and CPU time"), false),
    ("help", || ui_text!("Shortcuts and examples"), false),
    ("quit", || ui_text!("Leave jobs running and close"), false),
];

#[derive(Clone)]
pub(super) struct OptionRow {
    pub name: String,
    pub detail: String,
    pub kind: Option<MentionKind>,
    needs_args: bool,
}

impl OptionRow {
    pub fn reference(
        name: impl Into<String>,
        detail: impl Into<String>,
        kind: MentionKind,
    ) -> Self {
        Self {
            name: name.into(),
            detail: detail.into(),
            kind: Some(kind),
            needs_args: false,
        }
    }
}

#[derive(Default)]
pub(super) struct Editor {
    pub text: String,
    // A UTF-8 byte boundary, shared with highlight ranges and the renderer.
    pub cursor: usize,
    pub retry: Option<String>,
    pub mentions: Vec<Mention>,
    pub selected: usize,
    mention: Option<usize>,
    models: Option<(usize, Vec<OptionRow>)>,
    pub menu: Option<String>,
    pub references: Vec<OptionRow>,
}

pub(super) enum Edit {
    Submit(String),
    Models(String),
    Toggle,
    None,
}

impl Editor {
    pub fn open(&self) -> bool {
        self.mention.is_some() || self.menu.is_some()
    }
    /// A complete trailing target should behave like the same pasted command.
    /// Partial matches and Tab still select a suggestion for further editing.
    pub fn target_ready(&self) -> bool {
        let Some(start) = self.mention else {
            return false;
        };
        let target = &self.text[start + 1..self.cursor];
        self.cursor == self.text.len()
            && !target.is_empty()
            && matches!(
                self.text.split_whitespace().next(),
                Some(
                    "/start"
                        | "/tasks"
                        | "/request"
                        | "/device"
                        | "/doctor"
                        | "/run"
                        | "/watch"
                        | "/history"
                        | "/status"
                        | "/pause"
                        | "/report"
                        | "/resume"
                )
            )
            && self
                .options()
                .get(self.selected)
                .is_none_or(|row| row.name == target)
    }

    fn submit(&mut self) -> Edit {
        let line = std::mem::take(&mut self.text);
        self.clear();
        Edit::Submit(line.trim().to_owned())
    }

    pub(super) fn open_models(&mut self, agent: &str, choices: Vec<crate::models::Choice>) {
        let mut rows: Vec<_> = choices
            .into_iter()
            .map(|choice| {
                OptionRow::reference(
                    format!("{agent}:{}", choice.id),
                    ui_format!("{} · ← Back", choice.detail),
                    MentionKind::Agent,
                )
            })
            .collect();
        rows.push(OptionRow::reference(
            format!("{agent}:"),
            ui_text!("Enter a custom ID · ← Back"),
            MentionKind::Agent,
        ));
        self.models = Some((self.selected, rows));
        self.selected = 0;
    }

    pub fn options(&self) -> Vec<OptionRow> {
        if let Some((_, rows)) = &self.models {
            return rows.clone();
        }
        if let Some(query) = self.menu.as_ref() {
            let mut matches: Vec<_> = COMMANDS
                .iter()
                .filter(|(n, ..)| n.starts_with(query))
                .map(|(name, detail, needs_args)| OptionRow {
                    name: name.to_string(),
                    detail: detail().to_string(),
                    kind: None,
                    needs_args: *needs_args,
                })
                .collect();
            // A fully typed command takes precedence over a plural prefix.
            matches.sort_by_key(|row| row.name != *query);
            return matches;
        }
        let Some(start) = self.mention else {
            return vec![];
        };
        let filter = self.text[start + 1..self.cursor].to_lowercase();
        let context = &self.text[..start];
        let mut refs: Vec<_> = self
            .references
            .iter()
            .filter(|row| allowed_reference(context, row))
            .filter(|r| {
                r.name.to_lowercase().contains(&filter) || r.detail.to_lowercase().contains(&filter)
            })
            .cloned()
            .collect();
        refs.sort_by_key(|r| {
            (
                !r.name.eq_ignore_ascii_case(&filter),
                !r.name.to_lowercase().starts_with(&filter),
                !r.name.to_lowercase().contains(&filter),
            )
        });
        refs
    }

    pub fn clear(&mut self) {
        self.models = None;
        self.menu = None;
        self.mention = None;
        self.text.clear();
        self.cursor = 0;
        self.mentions.clear();
        self.selected = 0;
    }

    pub fn masked(&self) -> Option<(String, usize)> {
        let start = secret_start(&self.text)?;
        let display = format!("{}••••••••", &self.text[..start]);
        let cursor = if self.cursor > start {
            display.len()
        } else {
            self.cursor
        };
        Some((display, cursor))
    }

    // All edits, including completions and paste, go through one range update.
    // An edit within a completed reference turns it back into plain text.
    fn replace(&mut self, range: Range<usize>, value: &str) {
        let retained = self.text.len() - range.len();
        if value.len() > MAX_INPUT - retained {
            return;
        }
        self.mentions.retain_mut(|m| {
            if m.range.start >= range.end {
                m.range.start = m.range.start - range.len() + value.len();
                m.range.end = m.range.end - range.len() + value.len();
                true
            } else {
                m.range.end <= range.start
            }
        });
        self.cursor = range.start + value.len();
        self.text.replace_range(range, value);
        self.selected = 0;
    }

    fn insert(&mut self, value: &str) {
        self.replace(self.cursor..self.cursor, value);
    }

    fn previous(&self) -> usize {
        if let Some(start) = secret_start(&self.text)
            && self.cursor > start
        {
            return start;
        }
        self.text[..self.cursor]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn next(&self) -> usize {
        if let Some(start) = secret_start(&self.text)
            && self.cursor >= start
        {
            return self.text.len();
        }
        self.cursor
            + self.text[self.cursor..]
                .graphemes(true)
                .next()
                .map_or(0, str::len)
    }

    fn backspace(&mut self) {
        let start = self
            .mentions
            .iter()
            .find(|m| {
                m.range.end == self.cursor
                    || (m.range.end + 1 == self.cursor && self.text[..self.cursor].ends_with(' '))
            })
            .map_or_else(|| self.previous(), |m| m.range.start);
        self.replace(start..self.cursor, "");
    }

    fn edit_menu(&mut self) {
        if let Some(query) = self.menu.take() {
            self.clear();
            self.insert(&format!("/{query}"));
        }
    }

    pub fn paste(&mut self, value: &str) -> Result<()> {
        // Bracketed paste never selects a suggestion, confirms or submits.
        let raw_invite = value.trim_start().starts_with("sd1.");
        let mut lines = value
            .split(['\r', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if lines.next().is_some_and(|s| {
            s.starts_with('/') || self.menu.is_some() || self.text.trim_start().starts_with('/')
        }) && lines.any(|s| {
            let cmd = s.split_whitespace().next().unwrap_or_default();
            COMMANDS
                .iter()
                .any(|(name, ..)| cmd.strip_prefix('/') == Some(*name))
        }) {
            anyhow::bail!(ui_text!(
                "Paste one command at a time. Nothing was submitted."
            ));
        }
        let mut value = value.replace("\r\n", "\n").replace(['\r', '\n', '\t'], " ");
        value.retain(|c| !c.is_control() && (!raw_invite || !c.is_whitespace()));
        let prefix = if raw_invite && self.text.trim().is_empty() && self.menu.is_none() {
            "/join "
        } else if raw_invite
            && (self.menu.as_deref() == Some("join")
                || (self.cursor == self.text.len()
                    && !self.text.ends_with(char::is_whitespace)
                    && (self.text == "/join" || self.text.starts_with("/join --via "))))
        {
            " "
        } else {
            ""
        };
        let current = self.menu.as_ref().map_or(self.text.len(), |s| s.len() + 1);
        ensure!(
            current + prefix.len() + value.len() <= MAX_INPUT,
            ui_text!("Paste too long. Input unchanged.")
        );
        self.edit_menu();
        self.models = None;
        self.mention = None;
        self.insert(&format!("{prefix}{value}"));
        Ok(())
    }

    fn complete(&mut self, key: KeyCode) -> Edit {
        let opts = self.options();
        let Some(row) = opts.get(self.selected) else {
            return Edit::None;
        };
        if let Some(start) = self.mention.take() {
            let end = self.cursor;
            let custom = self.models.take().is_some() && row.name.ends_with(':');
            let suffix = if custom || self.text[end..].starts_with(char::is_whitespace) {
                ""
            } else {
                " "
            };
            let value = format!("@{}{suffix}", row.name);
            if self.text.len() - (end - start) + value.len() <= MAX_INPUT {
                self.replace(start..end, &value);
                let index = self.mentions.partition_point(|m| m.range.start < start);
                self.mentions.insert(
                    index,
                    Mention {
                        range: start..start + 1 + row.name.len(),
                        kind: row.kind.expect("reference"),
                    },
                );
            }
        } else {
            self.menu = None;
            if row.needs_args || key == Tab {
                self.clear();
                self.insert(&format!("/{} ", row.name));
            } else {
                return Edit::Submit(format!("/{}", row.name));
            }
        }
        Edit::None
    }

    pub fn key(&mut self, key: KeyEvent) -> Edit {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                Char('k') => {
                    self.models = None;
                    self.mention = None;
                    self.menu = Some(String::new());
                    self.selected = 0;
                }
                Char('u') if self.menu.is_some() => {
                    self.menu = Some(String::new());
                    self.selected = 0;
                }
                Char('u') => self.clear(),
                _ => {}
            }
            return Edit::None;
        }
        if self.models.is_some() {
            match key.code {
                Left | Esc => {
                    self.selected = self.models.take().expect("active model menu").0;
                    return Edit::None;
                }
                Right => return Edit::None,
                Up | Down | Tab | Enter => {}
                _ => {
                    self.models = None;
                    self.selected = 0;
                }
            }
        } else if key.code == Right
            && self.mention.is_some()
            && let Some(row) = self.options().get(self.selected)
            && matches!(row.kind, Some(MentionKind::Agent))
            && sundancer_runtime::pilot::LOCAL_AGENTS.contains(&row.name.as_str())
        {
            return Edit::Models(row.name.clone());
        }
        if matches!(key.code, Left | Right | Home | End | Delete) {
            if self.text.is_empty() {
                self.edit_menu();
            } else {
                // Ctrl+K may have opened the palette over an existing draft.
                self.menu = None;
            }
            self.mention = None;
        }
        if self.open() {
            match key.code {
                Esc => {
                    self.menu = None;
                    self.mention = None;
                }
                Up | Down => {
                    let count = self.options().len().max(1);
                    self.selected =
                        (self.selected + if key.code == Down { 1 } else { count - 1 }) % count;
                }
                Enter if self.target_ready() => return self.submit(),
                Tab | Enter => return self.complete(key.code),
                Backspace => {
                    self.selected = 0;
                    if let Some(q) = &mut self.menu {
                        if q.pop().is_none() {
                            self.menu = None;
                        }
                    } else {
                        self.backspace();
                        if self.mention.is_some_and(|at| at >= self.cursor) {
                            self.mention = None;
                        }
                    }
                }
                Char(c) if !c.is_control() => {
                    self.selected = 0;
                    if let Some(q) = &mut self.menu {
                        if c.is_whitespace() {
                            self.edit_menu();
                            self.insert(" ");
                        } else if q.len() < 64 {
                            q.push(c);
                        }
                    } else {
                        self.insert(&c.to_string());
                        if c.is_whitespace() || c == ':' {
                            self.mention = None;
                        }
                    }
                }
                _ => {}
            }
            return Edit::None;
        }
        match key.code {
            Tab => return Edit::Toggle,
            Up if self.text.is_empty() => {
                if let Some(line) = self.retry.take() {
                    self.insert(&line);
                }
            }
            Left => self.cursor = self.previous(),
            Right => self.cursor = self.next(),
            Home => self.cursor = 0,
            End => self.cursor = self.text.len(),
            Delete => self.replace(self.cursor..self.next(), ""),
            Backspace => self.backspace(),
            Char('/') if self.text.is_empty() => {
                self.menu = Some(String::new());
                self.selected = 0;
            }
            Char('@')
                if !self.text[..self.cursor].ends_with(|c: char| {
                    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')
                }) && !self.text.trim_start().starts_with("/join ")
                    && !self.text.trim_start().starts_with("/note ")
                    && self.text.len() < MAX_INPUT =>
            {
                self.mention = Some(self.cursor);
                self.insert("@");
            }
            Char(c) if !c.is_control() => self.insert(&c.to_string()),
            Enter if !self.text.trim().is_empty() => return self.submit(),
            _ => {}
        }
        Edit::None
    }
}

// Match the argument accepted by each command. Free-form goals still allow
// all three reference types, including explicit remote agent selection.
fn allowed_reference(before: &str, row: &OptionRow) -> bool {
    let mut words = before.split_whitespace();
    let command = words.next().unwrap_or_default();
    let first = words.next().is_none();
    let device = matches!(row.kind, Some(MentionKind::Device));
    let mission = matches!(row.kind, Some(MentionKind::Mission));
    let local_agent = sundancer_runtime::pilot::LOCAL_AGENTS.contains(&row.name.as_str());
    if device
        && before.split_whitespace().any(|word| {
            word == "@all"
                || row.name == "all"
                    && word.starts_with('@')
                    && !word.starts_with("@mission-")
                    && !super::local_selector(word)
        })
    {
        return false;
    }
    if row.name == "all"
        && command.starts_with('/')
        && !matches!(command, "/start" | "/send" | "/design" | "/doctor" | "/run")
    {
        return false;
    }
    match command {
        "/start" | "/doctor" => {
            device
                && !before
                    .split_whitespace()
                    .any(|word| word.strip_prefix('@') == Some(row.name.as_str()))
        }
        "/send" => !first && device,
        "/route" => first && device && row.name != "local",
        "/request" | "/device" | "/name" | "/task" | "/tasks" | "/cancel" => first && device,
        "/grant" => !first && words.next().is_none() && device,
        "/run" if !first => device,
        "/run" | "/watch" | "/history" | "/status" | "/pause" | "/resume" | "/report" => {
            first && mission
        }
        "/draft" => local_agent,
        "/matrix" => matches!(row.kind, Some(MentionKind::Agent)),
        "/design" => device || mission || local_agent,
        "/analyze" | "/followup" => true,
        _ => !command.starts_with('/'),
    }
}

// Keep the optional routing argument editable. Treat an ambiguous credential
// as opaque, even if pasted into the wrong command.
fn secret_start(text: &str) -> Option<usize> {
    let untrusted = text.find("sd1.");
    let Some(("/join", args)) = text.trim_start().split_once(char::is_whitespace) else {
        return untrusted;
    };
    let args = args.trim_start();
    if "--via".starts_with(args) {
        return None;
    }
    let credential = if let Some(after_flag) = args.strip_prefix("--via ") {
        let via = after_flag.trim_start();
        let host = via.split_whitespace().next().unwrap_or_default();
        if host.contains("sd1.")
            || !host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ".:-_%[]".contains(c))
        {
            via
        } else {
            via[host.len()..].trim_start()
        }
    } else {
        args
    };
    (!credential.is_empty()).then_some(text.len() - credential.len())
}

/// Only the last failed, non-private command is eligible for Up-arrow recovery.
pub(super) fn retryable(line: &str) -> Option<String> {
    let command = line.split_whitespace().next()?;
    (secret_start(line).is_none()
        && matches!(
            command,
            "/run"
                | "/grant"
                | "/start"
                | "/doctor"
                | "/send"
                | "/watch"
                | "/route"
                | "/name"
                | "/review"
                | "/launch"
                | "/save"
                | "/resume"
                | "/pause"
                | "/status"
                | "/report"
                | "/history"
                | "/drafts"
                | "/grants"
                | "/tasks"
                | "/revoke"
        ))
    .then(|| line.to_owned())
}
