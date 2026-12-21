use crate::{Mention, MentionKind};
use crossterm::event::{KeyCode::*, KeyEvent, KeyModifiers};

const COMMANDS: &[(&str, &str, bool)] = &[
    ("run", "Plan an experiment or rerun a workflow", true),
    (
        "start",
        "Review a first CPU experiment with no model calls",
        false,
    ),
    (
        "doctor",
        "Check device connections and available interpreters",
        false,
    ),
    (
        "design",
        "Draft a script and matrix for selected devices",
        true,
    ),
    ("send", "Share an existing script or draft for review", true),
    ("inbox", "Pending script requests for this device", false),
    (
        "review",
        "Read a request and choose local permissions",
        false,
    ),
    ("decline", "Decline a pending script request", false),
    ("sent", "View recent deliveries", false),
    ("launch", "Resume a delivery and check approvals", true),
    ("control", "Toggle Mission Control", false),
    ("runs", "Recent experiments", false),
    ("watch", "Switch to a run or @mission", true),
    ("status", "Read progress without inference", false),
    ("history", "Reopen this conversation", false),
    ("note", "Save a private note on the current run", true),
    (
        "followup",
        "Review the last answer and ask a different agent",
        true,
    ),
    ("report", "Verify results and compare measurements", false),
    ("pause", "Hold new samples", false),
    ("resume", "Continue this experiment", false),
    ("save", "Save current configuration as a workflow", true),
    ("workflows", "List saved workflows", false),
    ("analyze", "Ask a question about verified results", true),
    ("agents", "Choose the master agent", false),
    ("refresh", "Read Codex limits without inference", false),
    ("usage", "Observed quotas and token usage", false),
    ("fleet", "Devices, identity and pairing requests", false),
    ("node", "Start local worker", false),
    ("pair", "Create a one-time invitation", false),
    ("join", "Paste an invitation", true),
    ("approve", "Approve a pending device", true),
    ("reject", "Decline a pending device", true),
    (
        "route",
        "Verify a private address for a paired device",
        true,
    ),
    ("name", "Give a paired device a short name", true),
    ("grants", "List available programs on paired devices", false),
    (
        "drafts",
        "Review local drafts without calling a model",
        false,
    ),
    ("draft", "Ask a local CLI for a script to review", true),
    ("grant", "Approve a local script for a controller", true),
    ("revoke", "Revoke a script grant on this device", true),
    ("jobs", "Local processes and CPU time", false),
    ("help", "Shortcuts and examples", false),
    ("quit", "Leave jobs running and close", false),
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
    pub mentions: Vec<Mention>,
    pub selected: usize,
    mention: Option<usize>,
    pub menu: Option<String>,
    pub references: Vec<OptionRow>,
}

pub(super) enum Edit {
    Submit(String),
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
        let target = &self.text[start + 1..];
        !target.is_empty()
            && matches!(
                self.text.split_whitespace().next(),
                Some("/start" | "/doctor" | "/run" | "/watch" | "/history" | "/status")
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

    pub fn options(&self) -> Vec<OptionRow> {
        if let Some(query) = self.menu.as_ref() {
            let mut matches: Vec<_> = COMMANDS
                .iter()
                .filter(|(n, ..)| n.starts_with(query))
                .map(|(name, detail, needs_args)| OptionRow {
                    name: name.to_string(),
                    detail: detail.to_string(),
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
        let filter = self.text[start + 1..].to_lowercase();
        let mut refs: Vec<_> = self
            .references
            .iter()
            .filter(|r| {
                if self.text.starts_with("/draft ") {
                    return matches!(r.name.as_str(), "codex" | "claude");
                }
                !r.name.contains('/')
                    || !self.text.starts_with('/')
                    || self.text.starts_with("/analyze ")
                    || self.text.starts_with("/followup ")
            })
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
        self.menu = None;
        self.mention = None;
        self.text.clear();
        self.mentions.clear();
        self.selected = 0;
    }

    pub fn paste(&mut self, value: &str) {
        // Pasting cannot select, confirm, or execute a command.
        if let Some(query) = self.menu.take() {
            self.text = format!("/{query}");
            self.mentions.clear();
        }
        self.mention = None;
        if self.text.trim().is_empty() && value.trim_start().starts_with("sd1.") {
            self.text = "/join ".into();
        }
        for ch in value.chars().filter(|c| !c.is_control()) {
            if self.text.len() >= 16384 {
                break;
            }
            self.text.push(ch);
        }
    }

    pub fn key(&mut self, key: KeyEvent) -> Edit {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                Char('k') => {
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
                Tab | Enter => {
                    let opts = self.options();
                    let Some(row) = opts.get(self.selected) else {
                        return Edit::None;
                    };
                    if let Some(start) = self.mention.take() {
                        self.text.truncate(start + 1);
                        self.text.push_str(&row.name);
                        self.mentions.push(Mention {
                            range: start..self.text.len(),
                            kind: row.kind.expect("reference"),
                        });
                        self.text.push(' ');
                    } else {
                        self.menu = None;
                        if row.needs_args || key.code == Tab {
                            self.clear();
                            self.text = format!("/{} ", row.name);
                        } else {
                            return Edit::Submit(format!("/{}", row.name));
                        }
                    }
                }
                Backspace => {
                    self.selected = 0;
                    if let Some(q) = &mut self.menu {
                        if q.pop().is_none() {
                            self.menu = None;
                        }
                    } else {
                        self.text.pop();
                        if self.mention == Some(self.text.len()) {
                            self.mention = None;
                        }
                    }
                }
                Char(c) if !c.is_control() => {
                    self.selected = 0;
                    if let Some(q) = &mut self.menu {
                        if c.is_whitespace() {
                            self.text = format!("/{q} ");
                            self.mentions.clear();
                            self.menu = None;
                        } else if q.len() < 64 {
                            q.push(c);
                        }
                    } else if self.text.len() < 16384 {
                        self.text.push(c);
                        if c.is_whitespace() {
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
            Backspace => {
                if let Some(last) = self.mentions.last()
                    && (last.range.end == self.text.len()
                        || (last.range.end + 1 == self.text.len() && self.text.ends_with(' ')))
                {
                    self.text.truncate(last.range.start);
                    self.mentions.pop();
                } else {
                    self.text.pop();
                }
            }
            Char('/') if self.text.is_empty() => {
                self.menu = Some(String::new());
                self.selected = 0;
            }
            Char('@')
                if !self.text.ends_with(|c: char| {
                    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')
                }) && !self.text.starts_with("/join ")
                    && self.text.len() < 16384 =>
            {
                self.mention = Some(self.text.len());
                self.selected = 0;
                self.text.push('@');
            }
            Char(c) if !c.is_control() && self.text.len() < 16384 => self.text.push(c),
            Enter if !self.text.trim().is_empty() => return self.submit(),
            _ => {}
        }
        Edit::None
    }
}
