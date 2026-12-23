//! Slash commands share the CLI's immutable review and verification path.
use super::{Answer, Live, Work};
use crate::project::cow::{Command, lines};
use anyhow::{Context, Result, ensure};
use clap::Parser;
use std::path::Path;
use sundancer_beacon::Device;
use sundancer_runtime::conversation::Workspace;

#[derive(Parser)]
#[command(name = "/cow", disable_version_flag = true)]
struct Slash {
    #[command(flatten)]
    command: Command,
}

pub(super) struct Operation {
    workspace: Workspace,
    command: Command,
}

impl Operation {
    pub fn commits(&self) -> bool {
        self.command.confirms()
    }

    pub async fn run(mut self: Box<Self>, dev: &Device, root: &Path) -> Result<Answer> {
        ensure!(
            self.workspace.path() == root,
            "workspace changed, reopen the project"
        );
        let result = self.command.dispatch(dev, Some(root)).await?;
        let rows = lines(&result);
        if let Some(next) = self.command.followup(&result) {
            self.command = next;
            let title = if result["state"] == "apply_review" {
                ui_text!("Apply this tested diff to the original worktree?")
            } else {
                ui_text!("Share these inputs and request one run per worker?")
            };
            return Ok(Answer::Confirm(title.into(), rows, Work::Cow(self)));
        }
        Ok(Answer::Page(
            ui_text!("Edit private copies and review changes").into(),
            rows,
        ))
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
        })))
    }
}
