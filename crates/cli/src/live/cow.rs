//! Slash commands share the CLI's immutable review and verification path.
use super::{Answer, Compose, Live, Work};
use crate::project::cow::{Command, lines, master};
use anyhow::{Context, Result, ensure};
use clap::Parser;
use std::path::Path;
use sundancer_beacon::Device;
use sundancer_runtime::conversation::{Conversation, Workspace};

#[derive(Parser)]
#[command(name = "/cow", disable_version_flag = true)]
struct Slash {
    #[command(flatten)]
    command: Command,
}

pub(super) struct Operation {
    workspace: Workspace,
    command: Command,
    /// The chat that coordinates this work, if one is open.
    mission: Option<String>,
}

/// Every answer with a next step passes through the same review.
fn page(rows: Vec<String>) -> Answer {
    Answer::Page(
        ui_text!("Edit private copies and review changes").into(),
        rows,
    )
}

/// Carry out what the Master asked for within the selected workspace.
pub(super) async fn act(
    dev: &Device,
    project: &Workspace,
    selected: Option<&str>,
    turn: &sundancer_runtime::conversation::Turn,
) -> Result<Option<Answer>> {
    let outcome = master::act(dev, project.path(), selected, turn).await?;
    Ok(outcome.map(|outcome| match outcome {
        master::Outcome::Report(body) if body["state"] == "messages" => {
            Answer::Page(ui_text!("Messages to coding agents").into(), lines(&body))
        }
        master::Outcome::Report(body) => page(lines(&body)),
        master::Outcome::Review(command, body) => Box::new(Operation {
            workspace: project.clone(),
            command: *command,
            mission: Some(turn.mission.clone()),
        })
        .confirm(&body),
    }))
}

impl Operation {
    fn confirm(self: Box<Self>, body: &serde_json::Value) -> Answer {
        let title = if body["state"] == "apply_review" {
            ui_text!("Apply this tested diff to the original worktree?")
        } else {
            ui_text!("Share these inputs and request one run per worker?")
        };
        Answer::Confirm(title.into(), lines(body), Work::Cow(self))
    }

    pub fn commits(&self) -> bool {
        self.command.confirms()
    }

    pub async fn run(mut self: Box<Self>, dev: &Device, root: &Path) -> Result<Answer> {
        ensure!(
            self.workspace.path() == root,
            "workspace changed, reopen the project"
        );
        let result = Box::pin(self.command.dispatch(dev, Some(root))).await?;
        if let Some(next) = self.command.followup(&result) {
            self.command = next;
            return Ok(self.confirm(&result));
        }
        if let (Some(mission), Some(id)) = (&self.mission, self.command.started(&result)) {
            Conversation::open(dev.home(), mission)?.link_coding(id)?;
            return Ok(Answer::Coding(mission.clone(), id.into(), lines(&result)));
        }
        Ok(page(lines(&result)))
    }
}

impl Live {
    pub(super) fn cow(&mut self, args: &str) -> Result<()> {
        if args.trim().is_empty() || args.trim() == "help" {
            self.page(
                ui_text!("Edit private copies and review changes"),
                vec![
                    "/cow run --git --on @local,@arch --edit src/file.py -- python3 edit.py".into(),
                    "/cow run --mode agents --edit src/file.py --agent codex --goal 'Fix the test'"
                        .into(),
                    "/cow run --git --mode agents --on @local,@arch --edit src/file.py --assign '@local=codex:Keep FIFO order' --assign '@arch=claude:Reduce swaps'"
                        .into(),
                    "/cow tell ID @arch 'Handle ties too'     /cow finish ID @arch".into(),
                    "/cow run --from ID --mode agents --on @arch --assign '@arch=claude:Check duplicates'"
                        .into(),
                    ui_text!("Ask the master to coordinate one workspace. Shift+Tab leaves Code.")
                        .into(),
                    "/cow list     /cow use ID     /cow use new     /cow use off".into(),
                    "/cow status ID     /cow resume ID     /cow diff ID".into(),
                    "/cow resolve ID PATH --from @arch".into(),
                    "/cow delegate ID PATH --on @arch --agent claude --goal 'Follow conflict.json'"
                        .into(),
                    "/cow resolve ID PATH --delegate RESOLVER_ID".into(),
                    "/cow test ID     /cow apply ID".into(),
                    ui_text!(
                        "Native process with your file and network permissions. No OS sandbox."
                    )
                    .into(),
                ],
            );
            return Ok(());
        }
        let words = shlex::split(args).context("invalid /cow quoting")?;
        if words.first().is_some_and(|w| w == "use") {
            return self.use_coding(&words[1..]);
        }
        let mut command =
            Slash::try_parse_from(std::iter::once("/cow".to_owned()).chain(words))?.command;
        ensure!(
            !command.confirms(),
            "omit --confirm and review the operation here"
        );
        command.bind(self.workspace.path())?;
        self.dispatch(Work::Cow(Box::new(Operation {
            workspace: self.workspace.clone(),
            command,
            mission: self.thread.clone(),
        })))
    }

    /// Selecting a workspace only sets what the Master can see and address.
    fn use_coding(&mut self, words: &[String]) -> Result<()> {
        ensure!(
            self.task.is_none(),
            ui_text!("finish the current request first")
        );
        let id = match words {
            [word] if word == "off" => {
                self.coding = None;
                if self.compose == Compose::Code {
                    self.compose = Compose::Chat;
                }
                self.note(ui_text!(
                    "Coding workspace closed. Its agents keep working."
                ));
                return Ok(());
            }
            [word] if word == "new" => None,
            [id] => Some(id.clone()),
            _ => anyhow::bail!("/cow use ID   ·   /cow use new   ·   /cow use off"),
        };
        master::select(&self.dev, self.workspace.path(), id.as_deref())?;
        let mission = match &self.thread {
            Some(mission) => mission.clone(),
            None => {
                let mission = self.fresh_mission.clone();
                self.open_thread(&format!("@mission-{mission}"))?;
                mission
            }
        };
        if let Some(id) = &id {
            Conversation::open(self.dev.home(), &mission)?.link_coding(id)?;
        }
        self.coding = Some(id);
        self.compose = Compose::Code;
        self.note(self.coding_label());
        Ok(())
    }

    pub(super) fn coding_label(&self) -> String {
        match &self.coding {
            Some(Some(id)) => ui_format!("Coding workspace {id}   ·   Shift+Tab Code", id = id,),
            Some(None) => {
                ui_text!("New coding workspace. Tell the master who should do what.").into()
            }
            None => String::new(),
        }
    }

    /// Reopening a chat restores its one unfinished workspace. With several,
    /// the operator chooses, so no message can go to a guessed recipient.
    pub(super) fn restore_coding(&mut self, mission: &str) -> Result<()> {
        let linked = Conversation::open(self.dev.home(), mission)?.coding()?;
        match master::unfinished(&self.dev, self.workspace.path(), &linked).as_slice() {
            [] => {}
            [id] => {
                self.coding = Some(Some(id.clone()));
                self.note(self.coding_label());
            }
            many => self.note(ui_format!(
                "{} coding workspaces are open   ·   /cow list, then /cow use ID",
                many.len()
            )),
        }
        Ok(())
    }
}
