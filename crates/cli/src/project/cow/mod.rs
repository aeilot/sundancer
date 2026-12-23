//! Copy-on-write editing sessions use the existing CI grant, transport and
//! receipt protocol. No process receives the original worktree as its cwd.
pub(crate) mod agent;
mod display;
mod integration;
pub(crate) mod master;
mod prepare;
mod receipts;
mod session;
mod talk;

use super::*;
use clap::ValueEnum;
pub(crate) use display::lines;
use serde::{Deserialize, Serialize};
use session::{Origin, Previous, Resolution, Role, Saved};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::Read,
    process::Stdio,
};
use sundancer_runtime::{Ledger, project::TextFile, strata::Entry};
pub(crate) use talk::Request as Assign;
use talk::{Assignment, Thread};

const RUNNER: &str = "sundancer-cow.py";
const PLAN: &str = "sundancer-cow.json";
const WORKER: &str = concat!(
    include_str!("file_io.py"),
    "\n",
    include_str!("git_workspace.py"),
    "\n",
    include_str!("worker.py")
);
const SESSION: &str = "session.json";
const SESSION_WORKER: &str = concat!(
    include_str!("file_io.py"),
    "\n",
    include_str!("git_workspace.py"),
    "\n",
    include_str!("clients.py"),
    "\n",
    include_str!("worker.py")
);
const MAX_TEXT: usize = 96 * 1024;
type Versions = BTreeMap<String, Option<TextFile>>;

fn fingerprint(value: &impl Serialize) -> Result<String> {
    Ok(ci::digest(&serde_json::to_vec(value)?))
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, ValueEnum)]
#[serde(rename_all = "lowercase")]
enum Mode {
    /// A master supplies an exact command to each worker. No model is selected.
    Central,
    /// Start one explicitly specified coding agent on each worker.
    Agents,
}

#[derive(Args, Clone)]
struct Tool {
    /// Use a local agent client installed on each target, or supply literal argv after --.
    #[arg(long, requires = "goal", conflicts_with = "argv", value_parser=["codex","claude"])]
    agent: Option<String>,
    /// Task for the named client. The provider may charge for this request.
    #[arg(long, requires = "agent")]
    goal: Option<String>,
    /// Program and literal arguments, with no shell expansion.
    #[arg(last = true, value_name = "COMMAND")]
    argv: Vec<String>,
}

impl Tool {
    fn is_empty(&self) -> bool {
        self.agent.is_none() && self.goal.is_none() && self.argv.is_empty()
    }

    fn command(&self, mode: Mode, config: Option<&Config>) -> Result<Vec<String>> {
        let argv = if let (Some(agent), Some(goal)) = (&self.agent, &self.goal) {
            ensure!(mode == Mode::Agents, "--agent requires --mode agents");
            ensure!(
                goal.len() <= 16 * 1024 && !goal.trim().is_empty() && !goal.contains('\0'),
                "provide an agent goal of at most 16 KiB"
            );
            let args: &[&str] = match agent.as_str() {
                "codex" => &[
                    "codex",
                    "exec",
                    "--skip-git-repo-check",
                    "--sandbox",
                    "workspace-write",
                    "-",
                ],
                "claude" => &["claude", "-p", "--permission-mode", "acceptEdits"],
                _ => bail!("unknown coding agent"),
            };
            args.iter().map(|s| (*s).to_owned()).collect()
        } else if !self.argv.is_empty() {
            self.argv.clone()
        } else if mode == Mode::Central
            && let Some(Suite::Command(argv)) = config.map(|c| &c.test)
        {
            argv.clone()
        } else {
            bail!("choose a program after -- or specify an agent and goal")
        };
        Suite::Command(argv.clone()).validate()?;
        Ok(argv)
    }
}

#[derive(Args, Clone)]
struct Edit {
    #[arg(long, default_value = ".", value_name = "DIR")]
    project: PathBuf,
    /// Comma-separated targets. Defaults to the project selection.
    #[arg(long, value_delimiter = ',')]
    on: Vec<String>,
    /// Exercise existing worker delegations for this exact review only.
    #[arg(long)]
    use_delegation: bool,
    /// Coordinate through private Git worktrees and keep verified commits on the controller.
    #[arg(long)]
    git: bool,
    /// Only these exact UTF-8 paths can return changes. Repeat for more.
    #[arg(
        long,
        required_unless_present = "from",
        conflicts_with = "from",
        value_name = "PATH"
    )]
    edit: Vec<String>,
    /// Continue a merged candidate without writing it back. Reuse its edit paths.
    #[arg(long, value_name = "WORKSPACE")]
    from: Option<String>,
    /// Additional worker output to collect separately from the patch.
    #[arg(long, value_name = "NAME")]
    output: Vec<String>,
    #[arg(long, value_enum, default_value = "central")]
    mode: Mode,
    /// Give one device its own client and goal. Repeat for each target.
    #[arg(long, value_name = "@DEVICE=AGENT:GOAL", conflicts_with_all = ["agent", "goal", "argv", "assignments"])]
    assign: Vec<String>,
    /// Read assignments as JSON from a file, or from standard input with -.
    #[arg(long, value_name = "FILE", conflicts_with_all = ["agent", "goal", "argv"])]
    assignments: Option<PathBuf>,
    /// Start a new conversation on these assigned devices instead of continuing.
    #[arg(long, value_delimiter = ',', value_name = "@DEVICE")]
    new_session: Vec<String>,
    #[command(flatten)]
    tool: Tool,
    /// Structured assignments from an MCP client or the built-in Master.
    #[arg(skip)]
    requests: Vec<Assign>,
}

#[derive(Args, Clone)]
#[group(required = true, multiple = false)]
struct Choice {
    /// Select one worker's complete version, including a deletion.
    #[arg(long, value_name = "@DEVICE")]
    from: Option<String>,
    /// Keep the live worktree's version.
    #[arg(long)]
    keep: bool,
    /// Use a local UTF-8 file as the proposed content.
    #[arg(long)]
    file: Option<PathBuf>,
    /// Use this exact text as the proposed resolution.
    #[arg(long)]
    text: Option<String>,
    /// Select the verified result of a conflict assignment.
    #[arg(long, value_name = "RESOLVER_ID")]
    delegate: Option<String>,
    /// Remove this file in the candidate.
    #[arg(long)]
    delete: bool,
}

#[derive(Subcommand, Clone)]
enum Action {
    /// Prepare an immutable snapshot and an exact one-run request.
    Run(Edit),
    /// Submit the reviewed request. Reusing its token never starts another run.
    Start {
        id: String,
        #[arg(long)]
        confirm: Option<String>,
    },
    /// Reconcile pending approvals or restart the same controller.
    Resume { id: String },
    /// Inspect the saved review or verify existing results. Never starts work.
    Status { id: String },
    /// List this project's workspaces and the state of each device.
    List {
        #[arg(long, default_value = ".", value_name = "DIR")]
        project: PathBuf,
    },
    /// Send an instruction to one device while its agent is working.
    Tell {
        id: String,
        #[arg(value_name = "@DEVICE")]
        on: String,
        /// Up to 8 KiB of text. Use - to read standard input.
        #[arg(allow_hyphen_values = true)]
        text: String,
        /// Reuse this ID to retry the same message without sending it twice.
        #[arg(long, value_name = "ID")]
        message_id: Option<String>,
    },
    /// Stop accepting messages on one device and let it return its result.
    Finish {
        id: String,
        #[arg(value_name = "@DEVICE")]
        on: String,
    },
    /// Combine verified changes with the current worktree without modifying it.
    Diff { id: String },
    /// Save a resolution in the integration candidate only.
    Resolve {
        id: String,
        path: String,
        #[command(flatten)]
        choice: Choice,
    },
    /// Send only a single conflict to one chosen resolver. It writes resolution.txt.
    Delegate {
        id: String,
        path: String,
        #[arg(long, value_name = "@DEVICE")]
        on: String,
        /// Use this controller's existing approval delegation on that device.
        #[arg(long)]
        use_delegation: bool,
        #[command(flatten)]
        tool: Tool,
    },
    /// Prepare the project's original test against the merged snapshot.
    Test {
        id: String,
        #[arg(long, value_delimiter = ',', default_value = "@local")]
        on: Vec<String>,
        /// Exercise existing worker delegations for this exact test only.
        #[arg(long)]
        use_delegation: bool,
    },
    /// Review or write back a verified candidate. Never stages or commits.
    Apply {
        id: String,
        #[arg(long)]
        confirm: Option<String>,
    },
}

#[derive(Args, Clone)]
pub struct Command {
    /// Use structured JSON and never prompt.
    #[arg(long, global = true)]
    json: bool,
    /// Stop at the local review even on an interactive terminal.
    #[arg(long, global = true)]
    preview: bool,
    #[command(subcommand)]
    action: Action,
}

impl Command {
    pub(crate) fn bind(&mut self, root: &Path) -> Result<()> {
        if let Action::Run(args) = &mut self.action {
            ensure!(
                args.project == Path::new("."),
                "select the project in the terminal first"
            );
            args.project = root.to_owned();
            if let Some(path) = &mut args.assignments {
                ensure!(path != Path::new("-"), "use a file for assignments here");
                *path = root.join(&*path);
            }
        }
        if let Action::List { project } = &mut self.action {
            *project = root.to_owned();
        }
        if let Action::Tell { text, .. } = &self.action {
            ensure!(text != "-", "write the message here");
        }
        if let Action::Resolve { choice, .. } = &mut self.action
            && let Some(path) = &mut choice.file
        {
            *path = root.join(&*path);
        }
        Ok(())
    }

    pub(crate) fn followup(&self, body: &Value) -> Option<Self> {
        if self.preview || matches!(self.action, Action::Status { .. }) {
            return None;
        }
        let id = body["workspace"].as_str()?.to_owned();
        let confirm = Some(body["confirmation"].as_str()?.to_owned());
        let action = match body["state"].as_str()? {
            "preview" => Action::Start { id, confirm },
            "apply_review" => Action::Apply { id, confirm },
            _ => return None,
        };
        Some(Self {
            action,
            json: self.json,
            preview: false,
        })
    }

    /// The assigned edit that this command started, for the chat's record.
    pub(crate) fn started<'a>(&self, body: &'a Value) -> Option<&'a str> {
        (matches!(self.action, Action::Start { .. })
            && body["state"] != "preview"
            && body["role"]["kind"] == "edit"
            && body["assignments"].is_array())
        .then(|| body["workspace"].as_str())
        .flatten()
    }

    pub(crate) fn confirms(&self) -> bool {
        matches!(
            self.action,
            Action::Start {
                confirm: Some(_),
                ..
            } | Action::Apply {
                confirm: Some(_),
                ..
            }
        )
    }

    pub(crate) async fn dispatch(&self, dev: &Device, root: Option<&Path>) -> Result<Value> {
        ensure!(
            !self.preview
                || matches!(
                    self.action,
                    Action::Run(_)
                        | Action::Delegate { .. }
                        | Action::Test { .. }
                        | Action::Apply { confirm: None, .. }
                        | Action::Start { confirm: None, .. }
                ),
            "preview cannot authorize a change"
        );
        if let Action::Run(args) = &self.action {
            return prepare::edit(dev, args)?.preview(dev);
        }
        if let Action::List { project } = &self.action {
            return talk::list(dev, project);
        }
        let id = match &self.action {
            Action::Run(_) | Action::List { .. } => unreachable!(),
            Action::Start { id, .. }
            | Action::Resume { id }
            | Action::Status { id }
            | Action::Tell { id, .. }
            | Action::Finish { id, .. }
            | Action::Diff { id }
            | Action::Resolve { id, .. }
            | Action::Delegate { id, .. }
            | Action::Test { id, .. }
            | Action::Apply { id, .. } => id,
        };
        // Messages take their own lock, so a long start or review on one
        // device cannot hold up an instruction to another.
        let shared = matches!(
            self.action,
            Action::Status { .. } | Action::Tell { .. } | Action::Finish { .. }
        );
        let mut saved = Saved::open(dev, id, !shared)?;
        if let Some(root) = root {
            ensure!(
                root == saved.session.origin.root,
                "open the originating project first"
            );
            saved.session.origin.check_root(dev)?;
        }
        match &self.action {
            Action::Run(_) | Action::List { .. } => unreachable!(),
            Action::Status { .. } => saved.status(dev).await,
            Action::Tell {
                on,
                text,
                message_id,
                ..
            } => {
                let text = talk::input(text)?;
                let id = message_id.clone().unwrap_or_else(talk::message_id);
                saved.tell(dev, on, &id, &text).await
            }
            Action::Finish { on, .. } => saved.finish(dev, on).await,
            Action::Start { confirm, .. } => match confirm {
                None => saved.preview(dev),
                Some(token) => saved.start(dev, Some(token)).await,
            },
            Action::Resume { .. } => saved.start(dev, None).await,
            Action::Diff { .. } => saved.diff(dev),
            Action::Resolve { path, choice, .. } => saved.resolve(dev, path, choice),
            Action::Delegate {
                path,
                on,
                tool,
                use_delegation,
                ..
            } => saved
                .delegate(dev, path, on, tool, *use_delegation)?
                .preview(dev),
            Action::Test {
                on, use_delegation, ..
            } => saved.test(dev, on, *use_delegation)?.preview(dev),
            Action::Apply { confirm, .. } => saved.apply(dev, confirm.as_deref()),
        }
    }

    pub async fn execute(self, dev: &Device) -> Result<()> {
        let machine = self.json || !io::stdout().is_terminal();
        let mut value = self.dispatch(dev, None).await?;
        if !machine
            && interactive(false)
            && let Some(next) = self.followup(&value)
        {
            for line in lines(&value) {
                println!("{line}");
            }
            let question = if value["state"] == "apply_review" {
                "Apply this tested diff to the original worktree?"
            } else {
                "Share these inputs, approve any local stage and request one run?"
            };
            let mut answer = String::new();
            eprint!("{question} [y/N] ");
            io::stderr().flush()?;
            io::stdin().read_line(&mut answer)?;
            ensure!(
                matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes"),
                "cancelled"
            );
            value = next.dispatch(dev, None).await?;
        }
        if machine {
            writeln!(io::stdout().lock(), "{value}")?;
        } else {
            for line in lines(&value) {
                println!("{line}");
            }
        }
        ensure!(
            !matches!(value["state"].as_str(), Some("blocked" | "unconfirmed"))
                && (value["terminal"] != true || value["state"] == "succeeded"),
            "{}",
            if value["state"] == "unconfirmed" {
                "delivery is unconfirmed, repeat the same command and message ID"
            } else {
                "workspace did not pass, inspect worker reports"
            }
        );
        Ok(())
    }
}
