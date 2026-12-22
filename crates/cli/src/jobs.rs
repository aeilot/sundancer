use crate::output;
use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};
use std::{env, ffi::OsString, io, path::PathBuf, process::Command};
use sundancer_ignition::{self as ignition, DEFAULT_LOG_BYTES, Job, Spec, Store};

#[derive(Parser)]
#[command(
    name = "sundancer",
    version,
    args_conflicts_with_subcommands = true,
    about = "A distributed agent harness for machines you own"
)]
pub struct Cli {
    /// Start the simulated TUI at 64% progress.
    #[arg(long)]
    pub demo: bool,
    #[command(subcommand)]
    pub command: Option<Action>,
}

#[derive(Subcommand)]
pub enum Action {
    #[command(flatten)]
    Network(Box<crate::net::Network>),
    /// Reopen a local conversation. With no arguments, show the conversation picker.
    Resume(crate::live::Resume),
    /// Preview or install the bundled skill and MCP server for a local agent.
    Setup(crate::integration::Setup),
    /// Inspect local disk usage and recovery counts. Never contact workers or upload a report.
    Diagnostics {
        /// Also write a private JSON report. The destination must not exist.
        #[arg(long, value_name = "FILE")]
        save: Option<PathBuf>,
    },
    /// Inspect disk usage, reclaim finished task caches or configure retention.
    Storage(crate::storage::Command),
    /// Show upgrade instructions for this installation. Use --check to contact GitHub.
    Update(crate::update::Command),
    /// Manage real, trusted native processes on this machine.
    Job(Jobs),
    /// Serve trusted local JSON Lines requests on stdin/stdout. No network listener.
    Worker,
    #[command(hide = true)]
    Supervise(Start),
    #[command(hide = true)]
    ContainerJob {
        home: PathBuf,
        peer: String,
        mission: String,
        attempt: String,
    },
}

#[derive(Args)]
pub struct Jobs {
    /// Print machine-readable records. Logs are always raw bytes.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: JobCommand,
}

#[derive(Subcommand)]
enum JobCommand {
    /// Start a trusted foreground program in the background.
    Start(Start),
    /// List persistent jobs, newest first.
    List,
    /// Inspect a job, its resources and optional application progress.
    Status { id: String },
    /// Wait for a terminal record. Interrupting this command leaves the job running.
    Wait { id: String },
    /// Print state transitions in revision order.
    Events { id: String },
    /// Print retained stdout or stderr, oldest segment first.
    Logs {
        id: String,
        #[arg(long)]
        stderr: bool,
        /// Print at most the last N bytes, including across rotations.
        #[arg(long)]
        tail_bytes: Option<u64>,
    },
    /// Request cancellation of a job's process group.
    Cancel { id: String },
}

#[derive(Args)]
pub struct Start {
    /// Stable idempotency key. Defaults to a new UUID.
    #[arg(long)]
    id: Option<String>,
    /// Maximum runtime in seconds.
    #[arg(long, value_parser=clap::value_parser!(u64).range(1..))]
    timeout: Option<u64>,
    /// Bytes per log segment. Two segments per stream, 4096 to 1073741824 bytes each.
    #[arg(long, default_value_t = DEFAULT_LOG_BYTES)]
    log_bytes: u64,
    /// Working directory for the program. Defaults to the current directory.
    #[arg(long)]
    cwd: Option<PathBuf>,
    /// Program and arguments after --. Runs as the local user without a sandbox.
    #[arg(last = true, required = true, num_args = 1..)]
    argv: Vec<OsString>,
}

impl Start {
    fn spec(self) -> Result<Spec> {
        let cwd = self.cwd.map(std::path::absolute).transpose()?;
        Spec::new(self.id, self.argv, self.timeout)?
            .with_log_bytes(self.log_bytes)?
            .with_cwd(cwd)
    }
}

pub(crate) fn start(store: &Store, spec: Spec) -> Result<Job> {
    start_with_env(store, &spec, &[])
}

/// The supervisor and its payload inherit `env`. Environment variables are not
/// part of the idempotency key.
pub(crate) fn start_with_env(
    store: &Store,
    spec: &Spec,
    env: &[(String, OsString)],
) -> Result<Job> {
    let mut helper = Command::new(env::current_exe()?);
    helper.arg("supervise").arg(format!("--id={}", spec.id));
    if let Some(secs) = spec.timeout_secs {
        helper.arg("--timeout").arg(secs.to_string());
    }
    if let Some(dir) = &spec.cwd {
        helper.arg("--cwd").arg(dir);
    }
    helper.arg("--log-bytes").arg(spec.log_bytes.to_string());
    helper.arg("--").args(&spec.argv);
    helper.envs(env.iter().map(|(k, v)| (k, v)));
    ignition::launch(store, spec, helper)
}

fn show(job: &Job, json: bool) -> Result<()> {
    if json {
        println!("{}", serde_json::to_string(job)?);
        return Ok(());
    }
    let id = output::stdout(output::LABEL);
    let state = output::stdout(output::state(&job.state));
    print!(
        "{id}{}{id:#}  {state}{}{state:#}  rev={}",
        job.id, job.state, job.revision
    );
    if let Some(pid) = job.pid {
        print!("  pid={pid}")
    }
    if let Some(code) = job.exit_code {
        let exit = output::stdout(if code == 0 { output::OK } else { output::ERROR });
        print!("  {exit}exit={code}{exit:#}")
    }
    if let Some(sig) = job.signal {
        let signal = output::stdout(output::ERROR);
        print!("  {signal}signal={sig}{signal:#}")
    }
    let metrics = &job.metrics;
    if let Some(ms) = metrics.elapsed_ms {
        print!("  elapsed={ms}ms");
    }
    if let Some(ms) = metrics.cpu_ms {
        print!("  cpu={ms}ms");
    }
    if let Some(bytes) = metrics.rss_bytes {
        print!("  rss={bytes}B");
    }
    if let Some(bytes) = metrics.peak_rss_bytes {
        print!("  peak_rss={bytes}B");
    }
    if let Some(progress) = &metrics.progress {
        print!("  {}", output::field(&progress.to_string()));
    }
    for (stream, bytes) in [
        ("stdout", job.stdout_dropped_bytes),
        ("stderr", job.stderr_dropped_bytes),
    ] {
        if let Some(dropped) = bytes.filter(|n| *n > 0) {
            let warn = output::stdout(output::WARN);
            print!("  {warn}{stream}_dropped={dropped}B{warn:#}");
        }
    }
    if let Some(detail) = &job.detail {
        print!("  {}", output::field(detail))
    }
    println!();
    Ok(())
}

fn jobs(store: &Store, Jobs { json, command }: Jobs) -> Result<()> {
    match command {
        JobCommand::Start(args) => show(&start(store, args.spec()?)?, json)?,
        JobCommand::List => {
            let jobs = store.list()?;
            if json {
                println!("{}", serde_json::to_string(&jobs)?);
            } else {
                for job in jobs {
                    show(&job, false)?;
                }
            }
        }
        JobCommand::Status { id } => show(&store.inspect(&id)?, json)?,
        JobCommand::Wait { id } => show(&store.wait(&id)?, json)?,
        JobCommand::Events { id } => {
            let events = store.events(&id)?;
            if json {
                println!("{}", serde_json::to_string(&events)?);
            } else {
                for event in events {
                    let state = output::stdout(output::state(&event.state));
                    println!(
                        "{}  {state}{}{state:#}  rev={}",
                        event.at_ms, event.state, event.revision
                    );
                }
            }
        }
        JobCommand::Cancel { id } => {
            let job = store.cancel(&id)?;
            if job.active() && !json {
                let warn = output::stdout(output::WARN);
                println!("{id}  {warn}cancellation requested{warn:#}")
            } else {
                show(&job, json)?;
            }
        }
        JobCommand::Logs {
            id,
            stderr,
            tail_bytes,
        } => {
            store.log_tail(&id, stderr, tail_bytes, io::stdout().lock())?;
        }
    }
    Ok(())
}

pub fn home() -> Result<PathBuf> {
    Ok(match env::var_os("SUNDANCER_HOME") {
        Some(path) => PathBuf::from(path),
        None => PathBuf::from(env::var_os("HOME").context("set HOME or SUNDANCER_HOME")?)
            .join(".sundancer"),
    })
}

pub fn execute(action: Action) -> Result<()> {
    let home = home()?;
    match action {
        Action::Resume(selection) => crate::live::run(Some(selection)),
        Action::Setup(setup) => setup.execute(&home),
        Action::Storage(command) => command.execute(&home),
        Action::Update(command) => command.execute(),
        Action::Diagnostics { save } => crate::diagnostics::run(&home, save.as_deref()),
        Action::Network(action) => crate::net::execute(&home, *action),
        Action::ContainerJob {
            home,
            peer,
            mission,
            attempt,
        } => {
            let code = sundancer_runtime::execution::execute(&home, &peer, &mission, &attempt)?;
            // The supervisor records the reviewed program's exit code.
            std::process::exit(code)
        }
        Action::Supervise(start) => ignition::supervise(&Store::open(&home)?, &start.spec()?),
        Action::Worker => crate::worker::serve(
            &Store::open(&home)?,
            io::stdin().lock(),
            io::stdout().lock(),
        ),
        Action::Job(args) => jobs(&Store::open(&home)?, args),
    }
}

#[test]
fn subcommands_and_argument_groups_are_unambiguous() {
    use clap::CommandFactory;
    Cli::command().debug_assert();
}
