//! Derive option names, repeatability and conflicts from the real parsers.
//! Only short labels and application-level constraints belong in the editor.
use super::{Arguments, Live};
use crate::live::{
    actions::Run,
    grants::GrantLine,
    share::{ReviewArgs, SendArgs},
};
use clap::{ArgAction, Command, CommandFactory};
use std::sync::LazyLock;
use sundancer_runtime::recent::Index;

pub(super) struct Flag {
    token: String,
    value: Option<&'static str>,
    repeat: bool,
    conflicts: Vec<String>,
}

fn flags(mut root: Command) -> Vec<Flag> {
    root.build();
    let cmd = root.find_subcommand("add").unwrap_or(&root);
    cmd.get_arguments()
        .filter_map(|a| {
            let name = a.get_long()?;
            // /grant provides the authenticated peer and mission positionally.
            if matches!(name, "help" | "version" | "peer" | "mission") {
                return None;
            }
            let conflicts = cmd
                .get_arg_conflicts_with(a)
                .iter()
                .filter_map(|arg| arg.get_long().map(|s| format!("--{s}")))
                .collect();
            let value = a.get_action().takes_values().then_some(match name {
                "grant" => "GRANT_ID",
                "id" => "ID",
                "draft" => "DRAFT_ID",
                "script" | "interpreter" | "into" => "PATH",
                "language" => "LANGUAGE",
                "expect" | "output" | "run" => "FILE",
                "arg" => "LO..HI | VALUE,…",
                "input" => "AS=@DEVICE/GRANT/OUTPUT/MAX_BYTES",
                "export" => "OUTPUT=@DEVICE",
                "snapshot" => "SNAPSHOT",
                "ttl" | "timeout" => "SECONDS",
                "pool" | "docker-container" => "NAME",
                "docker-image" => "IMAGE",
                "microvm" => "OCI_DIR",
                "attempts" | "per-device" | "top" | "retest" | "copies" | "max-runs" => "N",
                _ => "VALUE",
            });
            Some(Flag {
                token: format!("--{name}"),
                value,
                conflicts,
                repeat: matches!(a.get_action(), ArgAction::Append),
            })
        })
        .collect()
}

pub(super) fn schema(command: &str) -> Option<&'static [Flag]> {
    static RUN: LazyLock<Vec<Flag>> = LazyLock::new(|| flags(Run::command()));
    static GRANT: LazyLock<Vec<Flag>> = LazyLock::new(|| flags(GrantLine::command()));
    static SEND: LazyLock<Vec<Flag>> = LazyLock::new(|| flags(SendArgs::command()));
    static REVIEW: LazyLock<Vec<Flag>> = LazyLock::new(|| flags(ReviewArgs::command()));
    match command {
        "run" => Some(&RUN),
        "send" => Some(&SEND),
        "review" => Some(&REVIEW),
        "grant" => Some(&GRANT),
        _ => None,
    }
}

impl Arguments {
    pub(super) fn options(
        &mut self,
        app: &Live,
        command: &str,
        schema: &[Flag],
        words: &[&str],
        fragment: &str,
    ) {
        let mut used: Vec<&Flag> = Vec::new();
        let mut pending = None;
        let mut plain = Vec::new();
        for word in words {
            if pending.take().is_some() {
                continue;
            }
            if *word == "--" {
                return;
            }
            let name = word.split_once('=').map_or(*word, |(name, _)| name);
            if let Some(flag) = schema.iter().find(|flag| flag.token == name) {
                used.push(flag);
                if flag.value.is_some() && !word.contains('=') {
                    pending = Some(flag);
                }
            } else {
                plain.push(*word);
            }
        }
        if pending.is_none()
            && let Some((key, _)) = fragment.split_once('=')
            && let Some(flag) = schema.iter().find(|f| f.token == key && f.value.is_some())
        {
            self.range.start += key.len() + 1;
            pending = Some(flag);
        }
        if let Some(flag) = pending {
            self.info().syntax = flag.value.unwrap_or_default();
            match flag.token.as_str() {
                "--draft" => self.history(app, Index::Drafts, "/drafts"),
                "--language" => self.scripts(),
                "--grant" => self.grants(app, &plain),
                _ => {}
            }
            return;
        }

        let has = |name: &str| used.iter().any(|flag| flag.token == name);
        let workflow = command == "run"
            && !plain.is_empty()
            && self
                .saved(app, Index::Workflows)
                .iter()
                .any(|(name, _)| name == plain[0].trim_start_matches('@'));
        match (command, plain.as_slice()) {
            ("grant" | "send" | "run", []) if !fragment.starts_with('-') => {
                if command == "run" {
                    self.history(app, Index::Workflows, "/workflows");
                    self.programs(app, None, None);
                    self.references(&app.editor);
                } else {
                    self.missions(app);
                }
                return;
            }
            ("grant", [_]) => {
                self.info().syntax = "@controller --script PATH | --draft ID | --snapshot ID";
                self.references(&app.editor);
                return;
            }
            ("review", []) if !fragment.starts_with('-') => {
                self.inbox(app);
                if !self.rows.is_empty() {
                    return;
                }
            }
            ("send" | "run", [_, rest @ ..]) if !workflow => {
                let targets = rest.iter().any(|v| v.starts_with('@'));
                self.info().syntax = match command {
                    "send" if !targets => {
                        "@device…|@all [KEY=VALUES…] [xN] --script PATH|--draft ID"
                    }
                    "send" if !has("--draft") && !has("--script") => "--script PATH | --draft ID",
                    _ => "[KEY=VALUES…] [xN] [--options]",
                };
                if !fragment.starts_with('-') {
                    self.references(&app.editor);
                }
                if command == "send" && !targets && !fragment.starts_with('-') {
                    return;
                }
            }
            ("run", _) => self.info().syntax = "[KEY=VALUES…] [xN] [--options]",
            ("grant", _) if has("--draft") && !has("--interpreter") => {
                self.info().syntax = "--interpreter PATH"
            }
            ("grant", _) if has("--snapshot") && !has("--run") => self.info().syntax = "--run FILE",
            ("grant", _) if !has("--script") && !has("--draft") && !has("--snapshot") => {
                self.info().syntax = "--script PATH | --draft ID | --snapshot ID --run FILE"
            }
            ("grant", _) => self.info().syntax = "[--arg RULE] [--output FILE] [--options]",
            ("review", _) => self.info().syntax = "[--interpreter PATH] [--pool NAME]",
            _ => {}
        }
        let start = self.rows.len();
        for flag in schema {
            if (!flag.repeat && has(&flag.token))
                || used.iter().any(|old| {
                    old.conflicts.contains(&flag.token) || flag.conflicts.contains(&old.token)
                })
                || (workflow && matches!(flag.token.as_str(), "--each" | "--expect"))
                || (command == "send"
                    && matches!(flag.token.as_str(), "--language" | "--output")
                    && !has("--script"))
            {
                continue;
            }
            let detail = match flag.token.as_str() {
                "--top" => "N  ·  --retest N",
                "--retest" => "N  ·  --top N",
                "--draft" if command == "grant" => "DRAFT_ID  ·  --interpreter PATH",
                "--export" if !has("--output") => "OUTPUT=@DEVICE  ·  --output FILE",
                "--snapshot" => "SNAPSHOT  ·  --run FILE",
                "--run" => "FILE  ·  --snapshot ID",
                "--each" => ui_text!("Run every combination on each device"),
                "--offline" => ui_text!("Wait for all workers before disconnecting"),
                _ => flag.value.unwrap_or_default(),
            };
            self.add(&flag.token, detail);
        }
        self.rows[start..].sort_by_key(|row| match row.name.as_str() {
            "--retest" if has("--top") => 0,
            "--top" if has("--retest") => 0,
            "--interpreter" if has("--draft") => 0,
            "--run" if has("--snapshot") => 0,
            "--script" | "--draft" | "--snapshot" | "--each" | "--expect" => 1,
            _ => 2,
        });
    }
}
