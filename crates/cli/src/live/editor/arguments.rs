//! Editing suggestions are deliberately separate from command execution.
//! Parse only the words *before* the cursor and replace just its active token.
//! No provider, device, Docker or working-directory lookup belongs here.
mod flags;
mod values;

use super::{COMMANDS, Editor, OptionRow, allowed_reference, secret_start};
use crate::live::Live;
use std::ops::Range;
use sundancer_runtime::{pilot::LOCAL_AGENTS, recent::Index};

#[derive(Clone, Copy)]
pub(super) enum Signature {
    Bare,
    Optional(&'static str),
    Required(&'static str),
}

#[derive(Clone, Copy)]
pub(in crate::live) struct Hint {
    pub name: &'static str,
    pub syntax: &'static str,
    pub detail: &'static str,
}

impl Hint {
    pub(super) fn for_name(name: &str) -> Option<Self> {
        let &(name, signature, describe) = COMMANDS.iter().find(|entry| entry.0 == name)?;
        Some(Self {
            name,
            syntax: match signature {
                Signature::Bare => "",
                Signature::Optional(s) | Signature::Required(s) => s,
            },
            detail: match name {
                "launch" => "/sent",
                "review" | "decline" => "/inbox",
                "approve" | "reject" => "/fleet",
                "logs" => "/jobs",
                "revoke" => "/grants here",
                "task" => "/grants",
                "cancel" => "/tasks",
                "watch" | "pause" | "resume" | "history" | "status" | "report" => "/runs",
                "plan" | "dismiss" => "/chats",
                "pipeline" | "results" => "/activity",
                "run" => "/grants · /workflows",
                "drafts" => "/draft",
                _ => describe(),
            },
        })
    }
}

type Entries = Vec<(String, String)>;

#[derive(Default)]
pub(super) struct Arguments {
    pub(super) hint: Option<Hint>,
    pub(super) rows: Vec<OptionRow>,
    pub(super) range: Range<usize>,
    pub(super) picked: bool,
    hidden: bool,
    // Drop this cache on submission, refresh or a different command. No
    // database is queried while filtering an already visible set of IDs.
    saved: Vec<(Index, Option<Entries>)>,
    models: Option<(&'static str, Entries)>,
}

impl Arguments {
    pub(super) fn edited(&mut self) {
        self.rows.clear();
        self.hidden = false;
        self.picked = false;
    }

    pub(super) fn dismiss(&mut self) {
        self.edited();
        self.hidden = true;
    }

    fn info(&mut self) -> &mut Hint {
        self.hint.as_mut().expect("active slash command")
    }

    fn add(&mut self, name: impl Into<String>, detail: impl Into<String>) {
        self.rows.push(OptionRow::value(name, detail));
    }

    fn saved(&mut self, app: &Live, index: Index) -> Entries {
        if let Some((_, rows)) = self.saved.iter().find(|(key, _)| *key == index) {
            return rows.clone().unwrap_or_default();
        }
        let rows = index.entries(&app.dev);
        let result = rows.clone().unwrap_or_default();
        // A user can edit a pipeline ID repeatedly in the same draft.
        if self.saved.len() >= 6 {
            self.saved.remove(0);
        }
        self.saved.push((index, rows));
        result
    }

    fn references(&mut self, editor: &Editor) {
        let context = &editor.text[..self.range.start];
        self.rows.extend(
            editor
                .references
                .iter()
                .filter(|r| allowed_reference(context, r))
                .filter(|r| {
                    !context
                        .split_whitespace()
                        .any(|w| w.strip_prefix('@') == Some(&r.name))
                })
                .cloned(),
        );
    }

    fn update(&mut self, app: &Live, refresh: bool) {
        let editor = &app.editor;
        self.rows.clear();
        let line = editor.text.trim_start();
        let heading = line
            .split_whitespace()
            .next()
            .and_then(|name| name.strip_prefix('/'))
            .and_then(Hint::for_name);
        if refresh || heading.map(|h| h.name) != self.hint.map(|h| h.name) {
            self.saved.clear();
            self.models = None;
        }
        self.hint = heading;
        let Some(hint) = heading else { return };
        if hint.syntax.is_empty()
            || self.hidden
            || editor.menu.is_some()
            || editor.mention.is_some()
            || secret_start(&editor.text).is_some()
        {
            return;
        }
        let start = editor.text[..editor.cursor]
            .trim_end_matches(|c: char| !c.is_whitespace())
            .len();
        let end = editor.cursor
            + editor.text[editor.cursor..]
                .find(char::is_whitespace)
                .unwrap_or(editor.text.len() - editor.cursor);
        let before = editor.text[..start].trim_start();
        if !before
            .strip_prefix('/')
            .and_then(|s| s.strip_prefix(hint.name))
            .is_some_and(|args| args.starts_with(char::is_whitespace))
        {
            return;
        }
        self.range = start..end;
        // Do not try to edit inside a quoted value. After a complete quoted
        // path, shlex restores positional alignment for option suggestions.
        if editor.text[start..end].contains(['\'', '"', '\\']) {
            return;
        }
        let Some(tokens) = shlex::split(&before[hint.name.len() + 1..]) else {
            return;
        };
        let words: Vec<_> = tokens.iter().map(String::as_str).collect();
        let fragment = &editor.text[start..editor.cursor];
        if let Some(flags) = flags::schema(hint.name) {
            self.options(app, hint.name, flags, &words, fragment);
        } else {
            self.values(app, hint.name, &words);
        }
        let filter = editor.text[self.range.start..editor.cursor].to_ascii_lowercase();
        let mut seen = std::collections::HashSet::new();
        self.rows.retain(|row| {
            let name = row.name.to_ascii_lowercase();
            let prefix = if row.kind.is_some() { "@" } else { "" };
            let matches = filter.is_empty()
                || name.starts_with(&filter)
                || format!("{prefix}{name}").starts_with(&filter)
                || (!filter.starts_with('-')
                    && !name.starts_with("--")
                    && row.detail.to_ascii_lowercase().contains(&filter));
            matches
                && !row.name.is_empty()
                && !row.name.contains("sd1.")
                && !row.detail.contains("sd1.")
                && row
                    .name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_./:@+".contains(c))
                && seen.insert((prefix, row.name.clone()))
        });
        if !filter.is_empty() {
            self.rows.sort_by_key(|r| {
                (
                    !r.name.eq_ignore_ascii_case(&filter),
                    !r.name.to_ascii_lowercase().starts_with(&filter),
                )
            });
        }
    }
}

impl Live {
    pub(in crate::live) fn update_arguments(&mut self, refresh: bool) {
        let mut args = std::mem::take(&mut self.editor.arguments);
        let selected = if self.editor.menu.is_none() && self.editor.mention.is_none() {
            args.rows.get(self.editor.selected).map(|r| r.name.clone())
        } else {
            None
        };
        args.update(self, refresh);
        if let Some(name) = selected {
            if let Some(position) = args.rows.iter().position(|r| r.name == name) {
                self.editor.selected = position;
            } else {
                self.editor.selected = 0;
                if args.picked {
                    // Never retarget an explicit selection when it expires.
                    args.dismiss();
                }
            }
        } else if self.editor.menu.is_none() && self.editor.mention.is_none() {
            self.editor.selected = 0;
            args.picked = false;
        }
        self.editor.arguments = args;
    }
}
