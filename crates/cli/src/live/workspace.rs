//! Changing the project never changes process cwd, device identity or the
//! worker's private storage. Operator-selected relative paths use this root.
use super::{Live, Sheet, picker};
use anyhow::{Context, Result, ensure};
use std::path::PathBuf;
use sundancer_runtime::conversation::{Attachments, Trust, Workspace};

impl Live {
    pub(super) fn file_labels(&self, files: &Attachments) -> Vec<String> {
        files
            .labels()
            .into_iter()
            .map(|mut line| {
                for (id, alias) in &self.fleet.members {
                    line = line.replace(&format!("@{id}"), &format!("@{alias}"));
                }
                line
            })
            .collect()
    }

    pub(super) fn attach(&mut self, args: &str) -> Result<()> {
        ensure!(
            self.task.is_none(),
            ui_text!("finish the current request first")
        );
        let words: Vec<_> = args.split_whitespace().collect();
        match words.as_slice() {
            [] => {
                let mut lines = self.file_labels(&self.attachments);
                lines.extend(
                    [
                        "/attach run RUN NAME [TASK]",
                        "/attach share @device SHARE PATH",
                        "/attach clear",
                    ]
                    .map(String::from),
                );
                self.page(
                    ui_text!("Attach verified results or shared text once"),
                    lines,
                );
                return Ok(());
            }
            ["clear"] => self.attachments = Default::default(),
            ["run", run, name] => self.attachments.run(&self.dev, run, name, None)?,
            ["run", run, name, task] => self.attachments.run(&self.dev, run, name, Some(task))?,
            ["share", device, share, path] => {
                self.attachments
                    .share(&self.dev, &self.fleet.resolve(device)?, share, path)?
            }
            _ => anyhow::bail!(
                "/attach run RUN NAME [TASK]   ·   /attach share @device SHARE PATH   ·   /attach clear"
            ),
        }
        if !self.attachments.is_empty() {
            self.compose = super::Compose::Chat;
        }
        self.note(format!(
            "/attach   {}   ·   /attach clear",
            self.attachments.labels().len()
        ));
        Ok(())
    }

    pub(super) fn workspace_label(&self) -> String {
        let folder = self
            .workspace
            .path()
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("/");
        let access = match self.workspace.trust() {
            Trust::Restricted => ui_text!("Restricted"),
            Trust::Session => ui_text!("Read only · session"),
            Trust::Saved => ui_text!("Read only · saved"),
        };
        let runtime = self
            .execution
            .as_ref()
            .map(|t| format!("   ·   {}", t.label()))
            .unwrap_or_default();
        format!("{folder}   ·   {access}   /trust{runtime}")
    }

    pub(super) fn open_workspace(&mut self, arg: &str) -> Result<()> {
        ensure!(
            self.task.is_none(),
            ui_text!("finish the current request first")
        );
        if !arg.is_empty() {
            let path = if arg.starts_with(['"', '\'']) {
                let words = shlex::split(arg).context("use /open PATH")?;
                ensure!(words.len() == 1, "use /open PATH");
                words[0].clone()
            } else {
                arg.to_owned()
            };
            let path = if path == "~" || path.starts_with("~/") {
                PathBuf::from(std::env::var_os("HOME").context("HOME")?)
                    .join(path.trim_start_matches('~').trim_start_matches('/'))
            } else {
                self.workspace.path().join(path)
            };
            let next = Workspace::open(self.dev.home(), &path)?;
            self.use_workspace(next)?;
        }
        self.workspace_menu()
    }

    pub(super) fn use_workspace(&mut self, next: Workspace) -> Result<()> {
        ensure!(
            self.task.is_none(),
            ui_text!("finish the current request first")
        );
        if next.identity() != self.workspace.identity() {
            self.workspace = next;
            self.board = Default::default();
            self.execution = None;
            self.new_chat()?;
        }
        Ok(())
    }

    pub(super) fn workspace_menu(&mut self) -> Result<()> {
        ensure!(
            self.task.is_none(),
            ui_text!("finish the current request first")
        );
        let mut menu = picker::Picker::new(ui_text!("Working directory   /   Read access"));
        menu.add(
            self.workspace.path().display().to_string(),
            ui_text!("Open another directory with /open PATH"),
            "/open",
            picker::Action::Command("/open "),
        );
        for (trust, title, detail) in [
            (
                Trust::Restricted,
                ui_text!("Restricted"),
                ui_text!("Revoke access. Send no workspace files."),
            ),
            (
                Trust::Session,
                ui_text!("Trust for this session"),
                ui_text!("The master may read and send text to its provider. No writes."),
            ),
            (
                Trust::Saved,
                ui_text!("Remember this directory"),
                ui_text!("Allow read-only sharing with the selected master on future visits."),
            ),
        ] {
            menu.add(
                title,
                detail,
                if trust == self.workspace.trust() {
                    "✓"
                } else {
                    ""
                },
                picker::Action::Trust(trust),
            );
        }
        self.sheet = Some(Sheet::Picker(menu));
        Ok(())
    }
    pub(super) fn trust_workspace(&mut self, trust: Trust) -> Result<()> {
        self.workspace.set_trust(trust)?;
        if trust == Trust::Restricted {
            self.attachments = Default::default();
        }
        self.consent = None;
        self.note(self.workspace_label());
        Ok(())
    }
}
