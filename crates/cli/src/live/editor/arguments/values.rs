use super::{Arguments, Index, LOCAL_AGENTS, Live};
use crate::live::{language, theme::Mode};
use sundancer_runtime::{review::SCRIPTS, valid_id};

impl Arguments {
    pub(super) fn history(&mut self, app: &Live, index: Index, source: &'static str) {
        self.info().detail = source;
        for (value, context) in self.saved(app, index.clone()) {
            let detail = match index {
                Index::Jobs => language::state(&context).to_owned(),
                Index::Workflows => format!("{context} · /workflows"),
                _ => context,
            };
            self.add(value, detail);
        }
    }

    pub(super) fn inbox(&mut self, app: &Live) {
        for pending in &app.snapshot.inbox {
            self.add(
                &pending.id,
                format!("{} · @{}", pending.mission, app.fleet.label(&pending.peer)),
            );
        }
    }

    pub(super) fn missions(&mut self, app: &Live) {
        if let Some(m) = &app.thread {
            self.add(m, "/chat");
        }
        if let Some(spec) = &app.snapshot.spec {
            self.add(&spec.mission, "/runs");
        }
        for (m, _) in self.saved(app, Index::Chats) {
            self.add(m, "/chats");
        }
        for (_, m) in self.saved(app, Index::Runs) {
            self.add(m, "/runs");
        }
    }

    pub(super) fn scripts(&mut self) {
        for script in SCRIPTS {
            self.add(script.name, script.executable);
        }
    }

    pub(super) fn programs(&mut self, app: &Live, device: Option<&str>, mission: Option<&str>) {
        for (peer, alias) in &app.fleet.members {
            if device.is_some_and(|d| d != peer) {
                continue;
            }
            let entries = if peer == &app.fleet.local {
                self.saved(app, Index::LocalPrograms)
            } else {
                app.availability
                    .programs(peer)
                    .take(64)
                    .map(|(m, g)| (g.to_owned(), m.to_owned()))
                    .collect()
            };
            for (grant, m) in entries {
                if !valid_id(&m) || !valid_id(&grant) {
                    continue;
                }
                match mission {
                    None => self.add(m, format!("@{alias} · {grant}")),
                    Some(wanted) if m == wanted => self.add(grant, format!("@{alias} · {m}")),
                    _ => {}
                }
            }
        }
    }

    pub(super) fn grants(&mut self, app: &Live, words: &[&str]) {
        self.info().detail = "/grants";
        if let Some(first) = words.first() {
            let mission = first
                .trim_start_matches('@')
                .strip_prefix("mission-")
                .unwrap_or(first);
            let selected: Vec<_> = words[1..]
                .iter()
                .filter(|w| w.starts_with('@') && **w != "@all")
                .collect();
            if selected.is_empty() {
                self.programs(app, None, Some(mission));
            } else {
                for name in selected {
                    if let Ok(id) = app.fleet.resolve(name) {
                        self.programs(app, Some(&id), Some(mission));
                    }
                }
            }
        }
    }

    fn task(&mut self, app: &Live, command: &str, words: &[&str]) {
        let Some((name, args)) = words.split_first() else {
            self.references(&app.editor);
            return;
        };
        self.info().syntax = match (command, args.len()) {
            ("task", 0) => "MISSION GRANT TASK_ID [ARG…]",
            ("task", 1) => "GRANT TASK_ID [ARG…]",
            ("task", 2) => "TASK_ID [ARG…]",
            ("task", _) => "[ARG…]",
            ("tasks", 0) => "[MISSION [TASK_ID]]",
            ("tasks", _) => "[TASK_ID]",
            (_, 0) => "MISSION TASK_ID",
            _ => "TASK_ID",
        };
        let Ok(peer) = app.fleet.resolve(name) else {
            return;
        };
        if matches!(command, "tasks" | "cancel") && args.len() <= 1 {
            for key in app
                .direct
                .iter()
                .chain(app.alerts.following())
                .filter(|a| command == "tasks" || a.active())
                .map(|a| &a.key)
                .chain(app.alerts.finished_tasks().filter(|_| command == "tasks"))
            {
                if peer != key.device {
                    continue;
                }
                if args.is_empty() {
                    self.add(&key.mission, &key.id);
                } else if args[0] == key.mission {
                    self.add(&key.id, &key.mission);
                }
            }
        }
        if command != "cancel" && (args.is_empty() || command == "task" && args.len() == 1) {
            self.programs(app, Some(&peer), args.first().copied());
        }
    }

    fn model(&mut self, app: &Live, name: &str) {
        let Some(&agent) = LOCAL_AGENTS
            .iter()
            .find(|&&a| a == name.trim_start_matches('@'))
        else {
            return;
        };
        self.info().syntax = "[MODEL_ID|default]";
        if self.models.as_ref().is_none_or(|(key, _)| *key != agent) {
            let rows = crate::models::choices(app.dev.home(), agent)
                .unwrap_or_default()
                .into_iter()
                .map(|choice| (choice.id, choice.detail.to_owned()))
                .collect();
            self.models = Some((agent, rows));
        }
        if let Some((_, choices)) = &self.models {
            self.rows.extend(
                choices
                    .iter()
                    .map(|(id, detail)| super::OptionRow::value(id, detail)),
            );
        }
    }

    fn pipeline(&mut self, app: &Live, args: &[&str]) {
        match args {
            [] => {
                self.add("start", "FILE");
                self.add("read", "ID STAGE FILE");
                self.add("resume", "ID");
                self.add("cancel", "ID");
                self.history(app, Index::Pipelines { active_only: false }, "/activity");
            }
            ["start"] => self.info().syntax = "FILE",
            [op @ ("read" | "resume" | "cancel")] => {
                self.info().syntax = if *op == "read" { "ID STAGE FILE" } else { "ID" };
                self.history(
                    app,
                    Index::Pipelines {
                        active_only: *op != "read",
                    },
                    "/activity",
                );
            }
            ["read", id, rest @ ..] if rest.len() <= 1 && valid_id(id) => {
                self.info().syntax = if rest.is_empty() {
                    "STAGE FILE"
                } else {
                    "FILE"
                };
                for (name, stage) in self.saved(app, Index::Artifacts(id.to_string())) {
                    if rest.is_empty() {
                        self.add(stage, name);
                    } else if stage == rest[0] {
                        self.add(name, stage);
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn values(&mut self, app: &Live, command: &str, words: &[&str]) {
        match (command, words) {
            ("dashboard", []) => {
                self.add("devices", ui_text!("Devices"));
                self.add("activity", ui_text!("Activity"));
                self.add("approvals", ui_text!("Approvals"));
                self.add("system", ui_text!("System"));
            }
            ("project", []) => {
                self.add("remember", ui_text!("Remember this project"));
                self.add("on", ui_text!("Targets"));
                self.add("config", "sundancer.json");
            }
            ("ci", []) => {
                for action in [
                    "status", "resume", "renew", "pending", "review", "approve", "decline",
                ] {
                    self.add(action, ui_text!("Project CI"));
                }
                self.references(&app.editor);
            }
            ("ci", ["review" | "approve" | "decline"]) => {
                for (id, mission) in app.alerts.ci_requests() {
                    self.add(id, mission);
                }
            }
            ("ci", _) | ("project", ["on", ..]) => self.references(&app.editor),
            ("launch", []) => {
                self.history(app, Index::Deliveries, "/sent");
                if self.rows.is_empty() {
                    self.info().detail = if self.saved.iter().any(|(_, rows)| rows.is_none()) {
                        ui_text!("History unavailable · /sent")
                    } else {
                        ui_text!("No deliveries · /send or /design")
                    };
                }
            }
            ("decline", []) => self.inbox(app),
            ("drafts", []) => self.history(app, Index::Drafts, "/draft"),
            ("approve" | "reject", []) => {
                for peer in &app.snapshot.pending {
                    self.add(peer, "/fleet");
                }
            }
            ("watch" | "pause" | "resume" | "status" | "history" | "report", []) => {
                self.history(app, Index::Runs, "/runs");
                self.references(&app.editor);
            }
            ("plan" | "dismiss", []) => {
                if let Some(mission) = &app.thread {
                    for id in app.alerts.plans(mission) {
                        self.add(id, mission);
                    }
                }
            }
            ("revoke", []) => self.history(app, Index::Revocable, "/grants here"),
            ("logs", []) => self.history(app, Index::Jobs, "/jobs"),
            ("logs", [_]) => {
                self.info().syntax = "[--stderr]";
                self.add("--stderr", "stderr");
            }
            ("pipeline", _) => self.pipeline(app, words),
            ("results", []) => {
                self.add("task", "/tasks");
                self.add("run", "RUN_ID");
                self.add("pipeline", "ID");
                self.history(app, Index::Pipelines { active_only: false }, "/activity");
            }
            ("results", ["run"]) => {
                self.info().syntax = "RUN_ID";
                self.history(app, Index::Runs, "/runs");
            }
            ("results", ["pipeline"]) => {
                self.info().syntax = "ID";
                self.history(app, Index::Pipelines { active_only: false }, "/activity");
            }
            ("task" | "tasks" | "cancel", _) => self.task(app, command, words),
            ("chat" | "activity", []) => {
                self.missions(app);
                if command == "chat" {
                    self.add("off", "/chats");
                }
            }
            ("route", [_]) => self.info().syntax = "HOST:PORT",
            ("name", [_]) => self.info().syntax = "NAME",
            ("start" | "doctor" | "request" | "device" | "route" | "name", _) => {
                self.references(&app.editor)
            }
            ("team" | "design" | "matrix" | "analyze" | "followup", []) => {
                self.references(&app.editor)
            }
            ("draft", []) => self.scripts(),
            ("draft", [_]) => {
                self.info().syntax = "[@agent…] GOAL";
                self.references(&app.editor);
            }
            ("agents", []) => {
                self.add("list", "/agents");
                self.add("allow", "AGENT [CALLS]");
                self.add("revoke", "AGENT");
            }
            ("model", []) | ("agents", ["allow" | "revoke"]) => {
                if command == "model" {
                    self.add("auto", "Auto");
                } else {
                    self.info().syntax = if words[0] == "allow" {
                        "AGENT [CALLS]"
                    } else {
                        "AGENT"
                    };
                }
                for (name, label) in LOCAL_AGENTS.into_iter().zip(&crate::live::AGENTS[1..]) {
                    self.add(name, *label);
                }
            }
            ("agents", ["allow", _]) => self.info().syntax = "[CALLS] 1…100",
            ("effort", []) => {
                for agent in ["codex", "claude"] {
                    self.add(agent, ui_text!("Reasoning effort"));
                }
            }
            ("effort", [agent]) => {
                let levels =
                    sundancer_runtime::pilot::Effort::levels(agent.trim_start_matches('@'));
                if !levels.is_empty() {
                    self.add("default", ui_text!("CLI default"));
                    for &level in levels {
                        self.add(level, ui_text!("Reasoning effort"));
                    }
                }
            }
            ("model", [agent]) => self.model(app, agent),
            ("language", []) => {
                for lang in language::CHOICES {
                    self.add(lang.code(), lang.name());
                }
            }
            ("theme", [] | ["save"]) => {
                for (name, description) in Mode::choices() {
                    self.add(name, description);
                }
                if words.is_empty() {
                    self.add("save", "[THEME]");
                    self.add("reset", "/theme");
                } else {
                    self.info().syntax = "[THEME]";
                }
            }
            ("trust", []) => {
                self.add("off", ui_text!("Restricted"));
                self.add("session", ui_text!("This session only"));
                self.add("always", ui_text!("Always trust this directory"));
            }
            ("docker", []) => {
                self.add("image", ui_text!("Fresh · offline"));
                self.add("container", ui_text!("Trusted running container"));
                self.add(
                    "native",
                    ui_text!(
                        "Native process with your file and network permissions. No OS sandbox."
                    ),
                );
            }
            ("docker", ["image" | "container"]) => self.info().syntax = "NAME",
            ("microvm", []) => self.add(
                "off",
                ui_text!("Native process with your file and network permissions. No OS sandbox."),
            ),
            ("storage", []) => self.add("30d", ui_text!("Local storage and retention")),
            ("recovery" | "notifications", []) => {
                self.add("on", ui_text!("Enabled"));
                self.add("off", ui_text!("Disabled"));
            }
            ("update", []) => self.add("check", "GitHub"),
            ("tracking", []) => self.add("off", ui_text!("Stop tracking without cancelling work")),
            ("grants", []) => self.add("here", "/revoke"),
            ("join", []) => self.add("--via", "HOST:PORT INVITATION"),
            ("join", ["--via"]) => self.info().syntax = "HOST:PORT INVITATION",
            ("join", ["--via", _]) => self.info().syntax = "INVITATION",
            _ => {}
        }
    }
}
