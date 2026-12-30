use crate::output;
use anyhow::{Context, Result, bail, ensure};
use clap::{Args, Subcommand};
use serde_json::{Value, json};
use std::{
    io::{self, IsTerminal, Read, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};
use sundancer_beacon::{Device, Dial, EndpointId, Invitation, Listener, Session};
use sundancer_runtime::{
    ArgRule, Ledger, NewGrant, Program, Submit, client,
    matrix::{self, Runs},
    strata::{Source, Strata},
    terminal,
};

#[derive(Subcommand)]
pub enum Network {
    /// Inspect live resources and eligible workers across your paired devices.
    Pool(crate::pool::Pool),
    /// Submit, inspect and collect durable multi-machine jobs.
    #[command(subcommand)]
    Cluster(crate::cluster::Command),
    /// Create sundancer.json with a reviewable source list and test suite.
    Init(crate::project::Init),
    /// Remember a physical worktree, its chat and private device preferences.
    #[command(subcommand)]
    Project(crate::project::registry::Command),
    /// Track and recover interrupted controllers. Never approves requests or calls a model.
    #[command(subcommand)]
    Recovery(crate::recovery::Command),
    /// Opt into private, generic desktop notifications for approvals and results.
    #[command(subcommand)]
    Notifications(crate::notifications::Command),
    /// Manage the optional per-user login service. No system-wide changes.
    #[command(subcommand)]
    Service(crate::service::Command),
    /// Run a pinned project revision on approved workers, or inspect CI status.
    Ci(crate::project::Command),
    /// Edit private copies, combine verified changes, test and apply a reviewed diff.
    Cow(crate::project::cow::Command),
    /// Inspect this device or serve trusted peers over direct QUIC.
    #[command(subcommand)]
    Node(Node),
    /// Restart the idle background worker in this workspace.
    Restart,
    /// Manage a private fleet. Membership alone cannot run a task.
    #[command(subcommand)]
    Fleet(Fleet),
    /// Approve what a paired device may run here. Nothing runs without a grant.
    #[command(subcommand)]
    Grant(GrantCmd),
    /// List local Docker images and running containers for grants.
    Docker,
    /// Check the local BoxLite environment and optionally verify a Linux OCI layout.
    Microvm {
        #[arg(value_name = "OCI_DIR")]
        image: Option<PathBuf>,
    },
    /// Read or decide an incoming script request on this device.
    #[command(subcommand)]
    Review(crate::reviews::Command),
    /// Delegate a bounded inbox or review pending native scripts and CI on a named worker.
    #[command(subcommand)]
    Approvals(crate::approvals::Command),
    /// Check workers and interpreters without launching a script or model.
    Doctor {
        /// Limit the check to this full device ID. By default check the whole fleet.
        #[arg(long)]
        device: Option<EndpointId>,
        #[arg(long)]
        no_mdns: bool,
    },
    /// Run or inspect a single granted task without a matrix or model.
    Task(crate::tasks::Command),
    /// Connect a personal device, plan with Codex or Claude, or run a command.
    #[command(subcommand)]
    Personal(crate::personal::Command),
    /// One private master conversation per mission, with reviewed plans and live results.
    #[command(subcommand)]
    Chat(crate::chat::Command),
    /// Show local models or save a model ID for one agent. Use default to reset.
    Model {
        #[arg(value_parser=sundancer_runtime::pilot::LOCAL_AGENTS)]
        agent: Option<String>,
        #[arg(requires = "agent")]
        id: Option<String>,
    },
    /// Inspect or save reasoning effort for local master conversations.
    Effort {
        #[arg(value_parser=["codex","claude"])]
        agent: Option<String>,
        #[arg(requires = "agent", value_name="LEVEL", value_parser=["default","low","medium","high","xhigh","max"])]
        level: Option<String>,
    },
    /// Schedule a dependency graph on explicitly authorized workers.
    #[command(subcommand)]
    Pipeline(crate::pipeline::Command),
    /// Recent cluster jobs, pipelines, matrices and granted direct tasks.
    Activity {
        #[arg(long)]
        mission: Option<String>,
        #[arg(long, default_value_t = 25)]
        limit: usize,
        /// Page local Matrix and Pipeline runs by creation time.
        #[arg(long)]
        history: bool,
        /// Include runs created at or after this Unix timestamp in milliseconds.
        #[arg(long, requires = "history")]
        since_ms: Option<u64>,
        /// Exclude runs created at or after this Unix timestamp in milliseconds.
        #[arg(long, requires = "history")]
        until_ms: Option<u64>,
        #[arg(long, requires = "history")]
        cursor: Option<String>,
    },
    /// Contact a paired device using its full EndpointId.
    Remote(Remote),
    /// Pin inputs by content; record large data in place.
    #[command(subcommand)]
    Snapshot(SnapshotCmd),
    /// Run a parameter matrix across granted devices, with retries.
    #[command(subcommand)]
    Matrix(MatrixCmd),
    /// Replicate a Mission's assignments with Raft. Workers run only committed work.
    #[command(subcommand)]
    Mission(MissionCmd),
    /// Allow scoped model calls on this device for a paired controller.
    #[command(subcommand)]
    Agent(AgentCmd),
    /// Draft a script locally for review. This never grants access or starts work.
    Draft {
        #[arg(long, value_parser = sundancer_runtime::review::SCRIPTS.map(|s| s.name))]
        language: String,
        #[arg(long)]
        goal: String,
        /// Local CLI in preference order. Repeat to permit a fallback.
        #[arg(long = "agent", value_parser = sundancer_runtime::pilot::LOCAL_AGENTS, default_values_t = ["claude".to_owned(), "codex".to_owned()])]
        agents: Vec<String>,
    },
    /// List recent local script drafts without calling a model.
    Drafts,
    /// Show the conversation saved locally for a run, without calling an agent.
    History {
        run: String,
        /// Include the other runs in the same mission.
        #[arg(long)]
        mission: bool,
        /// Include saved findings and next steps for completed analyses.
        #[arg(long)]
        full: bool,
    },
    /// Ask an agent about a run's results; hand over to another on quota exhaustion.
    Analyze {
        /// The matrix run to analyse.
        #[arg(long)]
        run: String,
        #[arg(long)]
        question: String,
        /// Also send this run's last question and summary to the selected CLIs.
        #[arg(long)]
        follow_up: bool,
        /// Local codex, claude, gemini or opencode, or claude@ENDPOINT / codex@ENDPOINT for
        /// aggregate-only analysis on an explicitly authorized device. Repeatable.
        #[arg(long = "agent", default_values_t = ["claude".to_owned(), "codex".to_owned()])]
        agents: Vec<String>,
        /// The run's results directory, to include small result files.
        #[arg(long)]
        results: Option<PathBuf>,
        /// Seconds one agent turn may take.
        #[arg(long, default_value_t = 600)]
        timeout: u64,
    },
    /// Shared quota pools and recorded token usage.
    #[command(subcommand)]
    Quota(QuotaCmd),
    /// Save a run as a reusable workflow, and rerun it without any model call.
    #[command(subcommand)]
    Workflow(WorkflowCmd),
    /// Serve the Sundancer MCP tools on stdin/stdout for an existing agent session.
    Mcp {
        /// Allow this agent to request native editing and tests for one worktree.
        /// May approve local commands. No tool writes back the merged diff.
        #[arg(long, value_name = "DIR", conflicts_with = "read_only")]
        cow_project: Option<PathBuf>,
        /// Expose discovery, status and reading only. Reject starts and cancellation.
        #[arg(long)]
        read_only: bool,
        /// Allow remote grant requests and decisions within worker-issued delegations.
        #[arg(long, conflicts_with = "read_only")]
        allow_approvals: bool,
        /// Permit explicitly granted, potentially paid pipeline analyses.
        #[arg(long, conflicts_with = "read_only")]
        allow_agents: bool,
    },
}

#[derive(Subcommand)]
pub enum AgentCmd {
    /// Replace the grant for this peer, mission, CLI and scope. Calls may cost money.
    Allow {
        #[arg(long)]
        peer: String,
        #[arg(long)]
        mission: String,
        /// Local analysis supports all four providers. Remote grants use Codex or Claude.
        #[arg(long, value_parser=["codex","claude","gemini","opencode"])]
        agent: String,
        /// Keep planning and analysis permissions and budgets separate.
        #[arg(long, default_value="analysis", value_parser=["analysis","plan"])]
        scope: String,
        /// CLI launches, including failed calls. This is not a token limit.
        #[arg(long, default_value_t = 1)]
        calls: u32,
        /// Grant lifetime in seconds (at most one day).
        #[arg(long, default_value_t = 3600)]
        ttl: u64,
    },
    /// Show local agent grants and counted calls.
    List,
    /// Block further calls and reads. Does not cancel an in-flight turn.
    Revoke { id: String },
    /// Recover an existing remote decision receipt without a new model call.
    Result {
        #[arg(long)]
        from: EndpointId,
        #[arg(long)]
        id: String,
        #[command(flatten)]
        route: Route,
    },
}

#[derive(Subcommand)]
pub enum QuotaCmd {
    /// Each pool's windows, as last observed, and whether it can take work.
    Show,
    /// Query this device's logged-in Codex app-server without starting a model turn.
    Refresh,
    /// Read only rate_limits from a Claude Code status line JSON object on stdin.
    ClaudeStatus,
    /// Record an observation, e.g. one reported by another device on the same pool.
    Record {
        #[arg(long)]
        pool: String,
        #[arg(long)]
        window: String,
        /// allowed, warning or exhausted.
        #[arg(long)]
        state: String,
        #[arg(long)]
        used_pct: Option<f64>,
        /// Reset time, Unix milliseconds.
        #[arg(long)]
        resets_ms: Option<i64>,
        /// Device that observed it. Defaults to this one.
        #[arg(long)]
        device: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum WorkflowCmd {
    /// Save a run's matrix as the next version of a named workflow.
    Save {
        name: String,
        #[arg(long = "from")]
        run: String,
    },
    List,
    Show {
        name: String,
    },
    /// Run a saved workflow as a new run. Overrides apply to this run only.
    Run {
        name: String,
        /// New run id.
        #[arg(long = "id")]
        run: String,
        #[arg(long)]
        into: PathBuf,
        #[arg(long)]
        repeats: Option<u32>,
        #[arg(long)]
        max_attempts: Option<u32>,
        /// Use an existing grant with this ID on every saved target.
        #[arg(long)]
        grant: Option<String>,
        /// `NAME=V1,V2,...` or `NAME=LO..HI` replacing a saved parameter's values.
        #[arg(long = "param", value_parser = parse_param)]
        params: Vec<(String, Vec<String>)>,
        /// Also save these overrides as the workflow's new defaults.
        #[arg(long)]
        keep: bool,
        #[command(flatten)]
        rule: Retest,
        #[arg(long = "route", value_parser = parse_route)]
        routes: Vec<(String, String)>,
        #[arg(long, default_value_t = 4)]
        concurrency: usize,
        #[arg(long)]
        per_device: Option<usize>,
        /// Preload an independent queue on each worker.
        #[arg(long)]
        offline: bool,
        /// Minimize predicted time × cost. Optional fixed attempt price in worker ms.
        #[arg(long = "roi", value_name = "ATTEMPT_MS", num_args = 0..=1, default_missing_value = "10", require_equals = true)]
        roi_attempt_ms: Option<u32>,
        #[arg(long, default_value_t = 0, allow_negative_numbers = true)]
        priority: i64,
        #[arg(long)]
        no_mdns: bool,
    },
}

#[derive(Subcommand)]
pub enum MissionCmd {
    /// Form a Raft group of this device and the given voters. Needs `node serve`.
    Create {
        #[arg(long = "id")]
        mission: String,
        /// A voting device. Repeat for each; this device always votes.
        #[arg(long = "member", required = true)]
        members: Vec<String>,
        /// `DEVICE=HOST:PORT` address hint shared with every voter.
        #[arg(long = "route", value_parser = parse_route)]
        routes: Vec<(String, String)>,
    },
    /// Commit an assignment. The device runs it only if its own grant allows.
    Assign {
        #[arg(long)]
        mission: String,
        #[arg(long)]
        task: String,
        #[arg(long)]
        attempt: String,
        /// Device that should run it.
        #[arg(long)]
        device: String,
        /// The grant on that device, issued to this device.
        #[arg(long)]
        grant: String,
        #[arg(long, default_value_t = 0, allow_negative_numbers = true)]
        priority: i64,
        /// Seconds to wait for a majority before reporting NO_QUORUM.
        #[arg(long, default_value_t = 5)]
        wait: u64,
        #[arg(last = true)]
        args: Vec<String>,
    },
    /// Show leader, term, voters and committed assignments, from this node.
    Status { mission: String },
    /// Hand leadership to another voter. Run on the current leader.
    Handoff {
        mission: String,
        #[arg(long)]
        to: String,
    },
    /// List Mission groups on this device.
    List,
    /// Agree to keep a Mission's control data with a device, without granting it anything to run.
    Allow {
        #[arg(long)]
        mission: String,
        #[arg(long)]
        peer: String,
    },
}

#[derive(Subcommand)]
pub enum SnapshotCmd {
    /// Create a snapshot. Copied files are stored once by content.
    Create {
        /// Name to refer to the snapshot by, such as `baseline`.
        #[arg(long)]
        name: Option<String>,
        /// `PATH=SOURCE`: copy a file, or a directory's files, into the snapshot.
        #[arg(long = "file", value_parser = parse_pair)]
        files: Vec<(String, PathBuf)>,
        /// `PATH=LOCATION`: refer to data in place. Never copied.
        #[arg(long = "external", value_parser = parse_pair)]
        externals: Vec<(String, PathBuf)>,
        /// `PATH=VERSION`: the version you know an external input has. Not verified.
        #[arg(long = "data-version", value_parser = parse_pair)]
        versions: Vec<(String, PathBuf)>,
        /// Hash each external regular file now and before every fresh attempt.
        #[arg(long)]
        verify_external: bool,
    },
    /// Recheck object bytes and pinned files. With --exact all data must be pinned.
    Verify {
        key: String,
        #[arg(long)]
        exact: bool,
    },
    /// Let a controller (including this device) read copied files, excluding external data.
    Share {
        key: String,
        #[arg(long)]
        peer: EndpointId,
        #[arg(long, default_value_t = 3600)]
        ttl: u64,
    },
    /// Show issued snapshot shares.
    Shares,
    /// Stop serving this snapshot share.
    Revoke { id: String },
    /// Import only missing objects, rebinding external inputs to local paths.
    Pull {
        #[arg(long)]
        from: EndpointId,
        #[arg(long)]
        share: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long="external",value_parser=parse_pair)]
        externals: Vec<(String, PathBuf)>,
        #[command(flatten)]
        route: Route,
    },
    /// Show a snapshot's entries.
    Show { key: String },
    /// List snapshots and their names.
    List,
}

#[derive(Subcommand)]
pub enum MatrixCmd {
    /// Run, or resume, a matrix until every sample is valid or needs a decision.
    Run(Box<MatrixArgs>),
    /// Show the progress and current device observations without network calls.
    Status {
        id: String,
        /// Include the controller state and each task in the MCP run_status format.
        #[arg(long)]
        details: bool,
    },
    /// Hold new admissions. Already started work and transfers continue.
    Pause { id: String },
    /// Continue a run or retry collecting existing outputs after a local conflict.
    Resume { id: String },
    /// Verify the collected files and summarize measurements, without a model.
    Report {
        id: String,
        /// Refresh report.json, report.md and summary.json in the results directory.
        #[arg(long)]
        write: bool,
    },
    #[command(hide = true)]
    Drive { id: String },
}

#[derive(Args, Debug)]
pub(crate) struct Retest {
    /// Rank this many parameter combinations by mean throughput on the first target.
    #[arg(long, requires = "retest")]
    top: Option<usize>,
    /// Repetitions of each winner on every target, after verifying the first sweep.
    #[arg(long, requires = "top")]
    retest: Option<u32>,
}

impl Retest {
    pub(crate) fn rule(&self) -> Option<sundancer_runtime::refine::Rule> {
        Some(sundancer_runtime::refine::Rule {
            top: self.top?,
            repeats: self.retest?,
        })
    }
}

#[derive(Args, Debug)]
pub struct MatrixArgs {
    #[command(flatten)]
    rule: Retest,
    /// Stable run id. Running it again resumes; nothing valid is rerun.
    #[arg(long = "id")]
    run: String,
    #[arg(long)]
    mission: String,
    /// `NAME=V1,V2,...` or `NAME=LO..HI`. One per positional argument, in order.
    #[arg(long = "param", value_parser = parse_param, required = true)]
    params: Vec<(String, Vec<String>)>,
    /// Runs per parameter combination.
    #[arg(long, default_value_t = 1)]
    repeats: u32,
    /// Attempts per sample, including the first. Only clear failures are retried.
    #[arg(long, default_value_t = 3)]
    max_attempts: u32,
    /// Result file a valid sample must produce. Repeatable.
    #[arg(long = "expect")]
    expect: Vec<String>,
    /// Run every combination and repeat on each device, with retries pinned to it.
    #[arg(long)]
    each_target: bool,
    /// `DEVICE:GRANT`, a device and the grant it approved for this mission.
    #[arg(long = "target", value_parser = parse_target, required = true)]
    targets: Vec<(String, String)>,
    /// `DEVICE=HOST:PORT` route for a target, if LAN discovery cannot find it.
    #[arg(long = "route", value_parser = parse_route)]
    routes: Vec<(String, String)>,
    /// Attempts in flight across all devices.
    #[arg(long, default_value_t = 4)]
    concurrency: usize,
    /// Attempts in flight per device.
    #[arg(long)]
    per_device: Option<usize>,
    /// Preload the complete run. Workers enforce their share of concurrency.
    #[arg(long)]
    offline: bool,
    /// Minimize predicted time × cost. Optional fixed attempt price in worker ms.
    #[arg(long = "roi", value_name = "ATTEMPT_MS", num_args = 0..=1, default_missing_value = "10", require_equals = true)]
    roi_attempt_ms: Option<u32>,
    /// Priority of submitted attempts on the workers.
    #[arg(long, default_value_t = 0, allow_negative_numbers = true)]
    priority: i64,
    /// Directory for results: one subdirectory per sample and summary.json.
    #[arg(long)]
    into: PathBuf,
    /// Skip LAN discovery.
    #[arg(long)]
    no_mdns: bool,
    /// Check grants and print the proposed plan without running or saving anything.
    #[arg(long, conflicts_with = "detach")]
    plan: bool,
    /// Preflight and start an independent background controller.
    #[arg(long)]
    detach: bool,
}

impl MatrixArgs {
    pub fn parts(self) -> (matrix::Spec, matrix::Settings) {
        let Self {
            rule,
            run,
            mission,
            params,
            repeats,
            max_attempts,
            expect,
            each_target,
            targets,
            routes,
            concurrency,
            per_device,
            offline,
            roi_attempt_ms,
            priority,
            into,
            no_mdns,
            ..
        } = self;
        (
            matrix::Spec {
                retest: rule.rule(),
                run,
                mission,
                params,
                repeats,
                max_attempts,
                expect,
                each_target,
                targets: targets
                    .into_iter()
                    .map(|(device, grant)| matrix::Target { device, grant })
                    .collect(),
            },
            matrix::Settings {
                concurrency,
                priority,
                routes: routes.into_iter().collect(),
                per_device,
                offline,
                roi_attempt_ms,
                no_mdns,
                into,
                poll: Duration::from_millis(250),
            },
        )
    }
}

fn parse_pair(text: &str) -> Result<(String, PathBuf), String> {
    let (k, v) = text.split_once('=').ok_or("expected NAME=VALUE")?;
    Ok((k.to_owned(), PathBuf::from(v)))
}

fn parse_slot(text: &str) -> Result<(String, usize), String> {
    let (k, v) = text.split_once('=').ok_or("expected POOL=N")?;
    Ok((
        k.to_owned(),
        v.parse().map_err(|_| "slots must be a number")?,
    ))
}

pub(crate) fn parse_param(text: &str) -> Result<(String, Vec<String>), String> {
    let (name, values) = text.split_once('=').ok_or("expected NAME=VALUES")?;
    if let Some((lo, hi)) = values.split_once("..")
        && let (Ok(lo), Ok(hi)) = (lo.parse::<i64>(), hi.parse::<i64>())
    {
        if lo > hi || hi.abs_diff(lo) >= 10_000 {
            return Err("invalid range".into());
        }
        return Ok((name.to_owned(), (lo..=hi).map(|n| n.to_string()).collect()));
    }
    Ok((
        name.to_owned(),
        values.split(',').map(str::to_owned).collect(),
    ))
}

fn parse_target(text: &str) -> Result<(String, String), String> {
    let (d, g) = text.split_once(':').ok_or("expected DEVICE:GRANT")?;
    d.parse::<EndpointId>().map_err(|_| "invalid device id")?;
    Ok((d.to_owned(), g.to_owned()))
}

fn parse_route(text: &str) -> Result<(String, String), String> {
    let (d, via) = text.split_once('=').ok_or("expected DEVICE=HOST:PORT")?;
    d.parse::<EndpointId>().map_err(|_| "invalid device id")?;
    Ok((d.to_owned(), via.to_owned()))
}

// Parsed once per process; variant size does not matter.
#[allow(clippy::large_enum_variant)]
#[derive(Subcommand)]
pub enum GrantCmd {
    /// Allow one device to run one script, with arguments inside the given ranges.
    ///
    /// The script is copied when approved; later edits to the file need a new grant.
    Add {
        /// Device allowed to submit attempts.
        #[arg(long)]
        peer: EndpointId,
        /// Mission the attempts belong to.
        #[arg(long)]
        mission: String,
        /// Script to approve. Its current content is what will run.
        #[arg(long, conflicts_with_all = ["snapshot", "run", "draft"], required_unless_present_any = ["snapshot", "draft"])]
        script: Option<PathBuf>,
        /// A reviewed draft ID on this device. Supply its interpreter explicitly.
        #[arg(long, conflicts_with_all = ["snapshot", "run"], requires = "interpreter")]
        draft: Option<String>,
        /// Snapshot (id or name) whose files each attempt gets a private copy of.
        #[arg(long, requires = "run")]
        snapshot: Option<String>,
        /// File inside the snapshot to run.
        #[arg(long, requires = "snapshot")]
        run: Option<String>,
        /// Local admission pool, limited with `node serve --slots POOL=N`.
        #[arg(long)]
        pool: Option<String>,
        #[command(flatten)]
        execution: crate::containers::RuntimeSelection,
        /// Absolute interpreter path on the host or in the chosen container.
        #[arg(long)]
        interpreter: Option<PathBuf>,
        /// One rule per positional argument: `a,b,c` for exact values, `1..5` for integers.
        #[arg(long = "arg")]
        args: Vec<String>,
        /// Only expose this output file to the controller. Repeatable.
        #[arg(long = "output")]
        outputs: Vec<String>,
        /// Allow the named device to receive this listed result as a pipeline input.
        #[arg(long = "export", value_name = "OUTPUT=DEVICE", requires = "outputs")]
        exports: Vec<String>,
        /// Require a verified file from this device and grant. The limit is in bytes.
        #[arg(long = "input", value_name = "AS=DEVICE/GRANT/OUTPUT/MAX_BYTES")]
        imports: Vec<String>,
        /// Total permitted attempts over this grant's lifetime, including retries.
        #[arg(long)]
        max_runs: Option<u32>,
        /// Per-attempt runtime limit in seconds.
        #[arg(long, value_parser=clap::value_parser!(u64).range(1..))]
        timeout: Option<u64>,
        /// Seconds until the grant expires. Default one day, at most 30 days.
        #[arg(long, default_value_t = 86400)]
        ttl: u64,
        /// Grant identifier to share with the submitting device.
        #[arg(long)]
        id: Option<String>,
    },
    /// List grants on this device, including revoked and expired ones.
    List,
    /// Stop accepting new requests that rely on a grant. Running jobs continue.
    Revoke { id: String },
}

#[derive(Subcommand)]
pub enum Node {
    /// Show the running worker, its version and its managed job ID.
    Status,
    /// Replace an idle managed worker with this binary. Start one if stopped.
    Restart,
    /// Print this device's persistent public identity.
    Id,
    /// Accept pair requests and authorized tasks in the foreground.
    Serve {
        #[arg(long, default_value = "0.0.0.0:0")]
        bind: SocketAddr,
        /// Disable LAN advertisements.
        #[arg(long)]
        no_mdns: bool,
        /// Concurrent attempts for a pool, e.g. `gpu=1`. Unlisted pools are unlimited.
        #[arg(long = "slots", value_parser = parse_slot)]
        slots: Vec<(String, usize)>,
    },
    /// Look for LAN candidates. A discovery is not a trusted identity.
    Discover {
        #[arg(long,default_value_t=3,value_parser=clap::value_parser!(u64).range(1..=60))]
        seconds: u64,
    },
}

#[derive(Args)]
pub struct Route {
    /// LAN or existing Tailscale IP:port or hostname:port.
    #[arg(long)]
    via: Option<String>,
    /// Skip LAN discovery if no saved route works.
    #[arg(long)]
    no_mdns: bool,
}

impl From<Route> for Dial {
    fn from(route: Route) -> Self {
        Self {
            via: route.via,
            no_mdns: route.no_mdns,
            ..Default::default()
        }
    }
}

#[derive(Subcommand)]
pub enum Fleet {
    /// Issue a single-use invitation. Send it over a trusted private channel.
    Invite {
        /// Pre-approve this exact public identity. Otherwise confirm with fleet approve.
        #[arg(long = "for")]
        target: Option<EndpointId>,
        #[arg(long, default_value_t = 300)]
        ttl: u64,
    },
    /// Read an invitation from stdin or a hidden terminal prompt.
    Join(Route),
    /// List identities waiting for confirmation.
    Pending,
    /// Approve a pending request after checking the other device's ID.
    Approve { id: EndpointId },
    /// Reject a pending request.
    Reject { id: EndpointId },
    /// Show this device's latest verified membership.
    Members,
    /// Remove a member and invalidate outstanding invitations.
    Remove { id: EndpointId },
}

#[derive(Args)]
pub struct Remote {
    #[arg(long)]
    to: EndpointId,
    #[command(flatten)]
    route: Route,
    #[command(subcommand)]
    action: Command,
}

#[derive(Args)]
struct AttemptArgs {
    #[arg(long)]
    mission: String,
    #[arg(long)]
    attempt: String,
}

#[derive(Subcommand)]
enum Command {
    /// Check the authenticated session and view its execution boundary.
    Ping,
    /// A Mission group's state as the remote voter sees it. Voters only.
    Mission { mission: String },
    /// Submit an attempt under a grant. Repeating the same request is safe.
    Submit {
        #[arg(long)]
        mission: String,
        #[arg(long)]
        task: String,
        #[arg(long)]
        attempt: String,
        #[arg(long)]
        grant: String,
        /// Start order among waiting attempts on the device. Higher runs first.
        #[arg(long, default_value_t = 0, allow_negative_numbers = true)]
        priority: i64,
        /// Arguments checked against the grant on the remote device.
        #[arg(last = true)]
        args: Vec<String>,
    },
    /// Show an attempt's state, progress and result files.
    Status(AttemptArgs),
    /// Wait for an attempt to end, reconnecting if the link drops.
    Wait {
        #[command(flatten)]
        attempt: AttemptArgs,
        /// Give up after this many seconds. The remote job keeps running.
        #[arg(long)]
        timeout: Option<u64>,
    },
    /// Ask the remote device to cancel an attempt.
    Cancel(AttemptArgs),
    /// Download an ended attempt's result files, verifying length and digest.
    Fetch {
        #[command(flatten)]
        attempt: AttemptArgs,
        /// Local directory for the files.
        #[arg(long)]
        into: PathBuf,
    },
}

async fn drive(dev: &Device, spec: matrix::Spec, settings: matrix::Settings) -> Result<()> {
    let summary = matrix::run(dev, spec, settings).await?;
    output::json(&json!(summary))?;
    if !summary.complete() {
        bail!(
            "{} of {} samples are not valid, see report.md",
            summary.tasks - summary.valid,
            summary.tasks
        );
    }
    Ok(())
}

pub fn execute(home: &Path, action: Network) -> Result<()> {
    let dev = Device::open(home)?;
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?
        .block_on(run(dev, action))
}

async fn run(dev: Device, action: Network) -> Result<()> {
    let value = match action {
        Network::Pool(cmd) => return cmd.execute(&dev).await,
        Network::Cluster(cmd) => cmd.execute(&dev).await?,
        Network::Init(cmd) => cmd.execute(&dev)?,
        Network::Project(cmd) => cmd.execute(&dev)?,
        Network::Recovery(cmd) => cmd.execute(&dev)?,
        Network::Notifications(cmd) => cmd.execute(&dev).await?,
        Network::Service(cmd) => cmd.execute(&dev).await?,
        Network::Ci(cmd) => return cmd.execute(&dev).await,
        Network::Cow(cmd) => return cmd.execute(&dev).await,
        Network::Restart | Network::Node(Node::Restart) => {
            json!(crate::node::restart(&dev, None).await?)
        }
        Network::Node(Node::Status) => json!(crate::node::status(&dev).await?),
        Network::Node(Node::Id) => {
            println!("{}", dev.id());
            return Ok(());
        }
        Network::Node(Node::Serve {
            bind,
            no_mdns,
            slots,
        }) => {
            let listener = Listener::bind(&dev, bind, !no_mdns).await?;
            let launch: sundancer_runtime::Launch = Arc::new(crate::jobs::start_with_env);
            let options = sundancer_runtime::Options {
                slots: slots.into_iter().collect(),
                no_mdns,
            };
            return sundancer_runtime::serve(dev, listener, launch, options, |dev, listener| {
                let mut out = io::stdout().lock();
                writeln!(
                    out,
                    "{}",
                    json!({"endpoint":dev.id().to_string(),"addresses":listener.addresses,"mdns":listener.mdns})
                )?;
                Ok(out.flush()?)
            }).await;
        }
        Network::Node(Node::Discover { seconds }) => {
            json!(sundancer_beacon::discover(&dev, Duration::from_secs(seconds)).await?)
        }
        Network::Fleet(cmd) => match cmd {
            Fleet::Invite { target, ttl } => {
                println!("{}", dev.invite(target, ttl)?);
                return Ok(());
            }
            Fleet::Join(route) => {
                let text = if io::stdin().is_terminal() {
                    output::diagnostic(
                        "Confirm this ID on the owner device:",
                        &dev.id().to_string(),
                        output::WARN,
                    );
                    rpassword::prompt_password("Invitation: ")?
                } else {
                    let mut buf = String::new();
                    io::stdin().take(8193).read_to_string(&mut buf)?;
                    ensure!(buf.len() <= 8192, "invalid invitation");
                    buf
                };
                let invitation = Invitation::decode(&text)?;
                json!(Dial::from(route).join(&dev, invitation).await?)
            }
            Fleet::Members => json!(dev.roster()?),
            Fleet::Pending => json!(dev.pending()?),
            Fleet::Approve { id } => {
                dev.approve(id, true)?;
                json!({"approved":id.to_string()})
            }
            Fleet::Reject { id } => {
                dev.approve(id, false)?;
                json!({"rejected":id.to_string()})
            }
            Fleet::Remove { id } => {
                dev.remove(id)?;
                json!(dev.roster()?)
            }
        },
        Network::Grant(cmd) => grant(&dev, cmd)?,
        Network::Docker => sundancer_runtime::execution::docker::list()?,
        Network::Microvm { image } => {
            use sundancer_runtime::execution::microvm;
            let mut info = microvm::status();
            if let Some(dir) = image {
                info["image"] = json!(microvm::Target::resolve(&dir)?);
            }
            info
        }
        Network::Review(cmd) => cmd.execute(&dev)?,
        Network::Approvals(cmd) => cmd.execute(&dev).await?,
        Network::Doctor { device, no_mdns } => {
            crate::reviews::doctor(&dev, device, no_mdns).await?
        }
        Network::Mission(cmd) => mission(&dev, cmd).await?,
        Network::Task(cmd) => cmd.execute(&dev).await?,
        Network::Personal(cmd) => cmd.execute(&dev).await?,
        Network::Model { agent, id } => {
            crate::models::settings(dev.home(), agent.as_deref(), id.as_deref())?
        }
        Network::Effort { agent, level } => {
            crate::models::effort_settings(dev.home(), agent.as_deref(), level.as_deref())?
        }
        Network::Chat(cmd) => cmd.execute(&dev).await?,
        Network::Pipeline(cmd) => cmd.execute(&dev).await?,
        Network::Activity {
            mission,
            limit,
            history,
            since_ms,
            until_ms,
            cursor,
        } => {
            if history {
                sundancer_runtime::activity::history(
                    &dev,
                    mission.as_deref(),
                    limit,
                    since_ms,
                    until_ms,
                    cursor.as_deref(),
                )?
            } else {
                sundancer_runtime::activity::recent(&dev, mission.as_deref(), limit).await?
            }
        }
        Network::Mcp {
            read_only,
            allow_agents,
            allow_approvals,
            cow_project,
        } => {
            return crate::mcp::serve(
                &dev,
                read_only,
                allow_agents,
                allow_approvals,
                cow_project.as_deref(),
            )
            .await;
        }
        Network::Agent(cmd) => {
            use sundancer_runtime::delegation;
            match cmd {
                AgentCmd::Allow {
                    peer,
                    mission,
                    agent,
                    scope,
                    calls,
                    ttl,
                } => delegation::allow(
                    &dev,
                    &crate::fleet::Fleet::read(&dev)?.resolve(&peer)?,
                    &mission,
                    &agent,
                    &scope,
                    calls,
                    ttl,
                )?,
                AgentCmd::List => delegation::list(&dev)?,
                AgentCmd::Revoke { id } => delegation::revoke(&dev, &id)?,
                AgentCmd::Result { from, id, route } => {
                    let session = Dial::from(route).node(&dev, from).await?;
                    let result = session.call("pilot.result", json!({"id":id})).await;
                    session.close().await;
                    let receipt = result?;
                    sundancer_runtime::analysis::reconcile_receipt(
                        dev.home(),
                        &from.to_string(),
                        &id,
                        &receipt,
                    )?;
                    receipt
                }
            }
        }
        Network::Draft {
            language,
            goal,
            agents,
        } => {
            json!(sundancer_runtime::draft::create(&dev, &language, goal, agents).await?)
        }
        Network::Drafts => json!(sundancer_runtime::draft::list(dev.home())?),
        Network::History { run, mission, full } => {
            json!(Runs::open(dev.home())?.local_history(&run, mission, full)?)
        }
        Network::Analyze {
            run,
            question,
            follow_up,
            agents,
            results,
            timeout,
        } => {
            let req = sundancer_runtime::analysis::Request {
                run,
                question,
                agents,
                results,
                timeout: Duration::from_secs(timeout),
            };
            let prior = if follow_up {
                Some(Runs::open(dev.home())?.excerpt(&req.run)?)
            } else {
                None
            };
            sundancer_runtime::analysis::analyze_with(dev.home(), &dev.id().to_string(), req, prior)
                .await?
        }
        Network::Quota(QuotaCmd::Refresh) => {
            sundancer_runtime::pilot::limits::refresh(dev.home(), &dev.id().to_string()).await?
        }
        Network::Quota(QuotaCmd::ClaudeStatus) => {
            use sundancer_runtime::pilot::{Adapter, limits, now_ms, quota::Quota};
            let mut text = String::new();
            io::stdin().take(1048577).read_to_string(&mut text)?;
            ensure!(text.len() <= 1048576, "status line input too large");
            let input: Value =
                serde_json::from_str(&text).context("expected a Claude status line JSON object")?;
            let pool = Adapter::named("claude")?.pool;
            let rows = limits::claude_status(&input, &pool, now_ms())?;
            let quota = Quota::open(dev.home())?;
            for row in &rows {
                quota.observe(&dev.id().to_string(), row)?;
            }
            json!({"source":"claude:statusline","windows":rows,"model_calls":0})
        }
        Network::Quota(QuotaCmd::Show) => {
            use sundancer_runtime::pilot::{now_ms, quota::Quota};
            let q = Quota::open(dev.home())?;
            let now = now_ms();
            let mut pools = Vec::new();
            for pool in q.pools()? {
                pools.push(
                    json!({"pool": pool, "availability": q.availability(&pool, now)?,
                    "windows": q.windows(&pool)?}),
                );
            }
            json!({"pools": pools, "usage": q.usage(None)?, "turns": q.turns(None)?,
                "requests":q.requests(None)?, "unresolved":q.unresolved()?, "by_agent": q.by_agent()?})
        }
        Network::Quota(QuotaCmd::Record {
            pool,
            window,
            state,
            used_pct,
            resets_ms,
            device,
        }) => {
            use sundancer_runtime::pilot::{Observation, Window, now_ms, quota::Quota};
            let state = match state.as_str() {
                "allowed" => Window::Allowed,
                "warning" => Window::Warning,
                "exhausted" => Window::Exhausted,
                _ => bail!("state must be allowed, warning or exhausted"),
            };
            let o = Observation {
                pool,
                window,
                state,
                used_pct,
                resets_ms,
                source: "manual".into(),
                observed_ms: now_ms(),
            };
            let device = device.unwrap_or_else(|| dev.id().to_string());
            json!({"recorded": Quota::open(dev.home())?.observe(&device, &o)?})
        }
        Network::Workflow(cmd) => {
            use sundancer_runtime::workflow;
            match cmd {
                WorkflowCmd::Save { name, run } => json!(workflow::save(dev.home(), &name, &run)?),
                WorkflowCmd::List => json!(workflow::list(dev.home())?),
                WorkflowCmd::Show { name } => json!(workflow::get(dev.home(), &name)?),
                WorkflowCmd::Run {
                    rule,
                    name,
                    run,
                    into,
                    repeats,
                    max_attempts,
                    grant,
                    params,
                    keep,
                    routes,
                    concurrency,
                    per_device,
                    offline,
                    roi_attempt_ms,
                    priority,
                    no_mdns,
                } => {
                    let o = workflow::Overrides {
                        retest: rule.rule(),
                        repeats,
                        max_attempts,
                        grant,
                        params,
                    };
                    let (spec, version) = workflow::instantiate(dev.home(), &name, &run, &o, keep)?;
                    let settings = matrix::Settings {
                        concurrency,
                        priority,
                        routes: routes.into_iter().collect(),
                        per_device,
                        offline,
                        roi_attempt_ms,
                        no_mdns,
                        into,
                        poll: Duration::from_millis(250),
                    };
                    let summary = matrix::run(&dev, spec, settings).await?;
                    output::json(
                        &json!({"workflow": name, "version": version, "summary": summary}),
                    )?;
                    if !summary.complete() {
                        bail!(
                            "{} of {} samples are not valid; see summary.json",
                            summary.tasks - summary.valid,
                            summary.tasks
                        );
                    }
                    return Ok(());
                }
            }
        }
        Network::Snapshot(cmd) => snapshot(&dev, cmd).await?,
        Network::Matrix(MatrixCmd::Status { id, details: true }) => {
            crate::controller::details(&dev, &id)?
        }
        Network::Matrix(MatrixCmd::Status { id, details: false }) => {
            let runs = Runs::open(dev.home())?;
            let mut summary = json!(runs.summary(&id)?);
            summary["paused"] = json!(runs.paused(&id)?);
            summary["controller"] = json!(runs.supervisor(&id)?);
            summary["recent"] = json!(runs.recent(&id)?);
            summary
        }
        Network::Matrix(MatrixCmd::Report { id, write }) => {
            let runs = Runs::open(dev.home())?;
            let report = if write {
                runs.publish(&id)?
            } else {
                runs.report(&id)?
            };
            json!(report)
        }
        Network::Matrix(MatrixCmd::Pause { id }) => {
            Runs::open(dev.home())?.pause(&id, true)?;
            json!({"run":id,"paused":true})
        }
        Network::Matrix(MatrixCmd::Resume { id }) => crate::controller::resume(&dev, &id)?,
        Network::Matrix(MatrixCmd::Drive { id }) => {
            let runs = Runs::open(dev.home())?;
            return drive(&dev, runs.spec(&id)?, runs.settings(&id)?).await;
        }
        Network::Matrix(MatrixCmd::Run(args)) => {
            let (preview, detach) = (args.plan, args.detach);
            let (spec, settings) = args.parts();
            if preview || detach {
                let plan = sundancer_runtime::plan::preview(&dev, spec, settings).await?;
                if detach {
                    crate::controller::start(
                        &dev,
                        &plan.spec,
                        plan.settings.clone(),
                        Some(&plan),
                        "matrix",
                    )?
                } else {
                    json!(plan)
                }
            } else {
                return drive(&dev, spec, settings).await;
            }
        }
        Network::Remote(Remote { to, route, action }) => {
            let dial = Dial::from(route);
            if let Command::Wait { attempt, timeout } = action {
                wait(&dev, &dial, to, &attempt, timeout).await?
            } else {
                let session = dial.node(&dev, to).await?;
                let result = remote(&session, action).await;
                session.close().await;
                result?
            }
        }
    };
    output::json(&value)?;
    Ok(())
}

/// CLI and terminal use the same program, argument and budget rules.
pub(super) fn grant_request(
    dev: &Device,
    cmd: GrantCmd,
    fallback: Option<sundancer_runtime::execution::Target>,
) -> Result<sundancer_runtime::GrantPreview> {
    let GrantCmd::Add {
        peer,
        mission,
        script,
        draft,
        snapshot,
        run,
        pool,
        execution,
        interpreter,
        args,
        outputs,
        exports,
        imports,
        max_runs,
        timeout,
        ttl,
        id,
    } = cmd
    else {
        bail!("use grant add")
    };
    let script = match draft {
        Some(id) => Some(sundancer_runtime::draft::resolve(dev.home(), &id)?),
        None => script,
    };
    let program = match (script, snapshot, run) {
        (Some(path), None, None) => Program::Script(path),
        (None, Some(snapshot), Some(run)) => Program::Snapshot { snapshot, run },
        _ => bail!("give --script, --draft with --interpreter, or --snapshot with --run"),
    };
    let args = args
        .iter()
        .map(|a| ArgRule::parse(a))
        .collect::<Result<Vec<_>>>()?;
    let preview = Ledger::open(dev.home())?.preview_grant(
        dev,
        NewGrant {
            id,
            peer,
            mission,
            program,
            pool,
            interpreter,
            args,
            timeout_secs: timeout,
            ttl_secs: ttl,
            outputs,
            max_runs,
        },
    )?;
    let preview = match execution.resolve(fallback)? {
        Some(target) => preview.in_guest(target)?,
        None => preview,
    };
    if exports.is_empty() && imports.is_empty() {
        return Ok(preview);
    }
    use sundancer_runtime::inputs::{Export, Import, Policy};
    let fleet = crate::fleet::Fleet::read(dev)?;
    let mut policy = Policy::default();
    for rule in exports {
        let (name, recipient) = rule
            .split_once('=')
            .context("expected --export OUTPUT=DEVICE")?;
        let device = fleet.resolve(recipient)?;
        policy.exports.push(Export {
            artifact: name.into(),
            member_rev: dev.member(&device)?,
            device,
        });
    }
    for rule in imports {
        const USAGE: &str = "expected --input AS=DEVICE/GRANT/OUTPUT/MAX_BYTES";
        let (alias, origin) = rule.split_once('=').context(USAGE)?;
        let parts = origin.split('/').collect::<Vec<_>>();
        let [source, grant, name, limit] = parts.as_slice() else {
            bail!(USAGE)
        };
        let device = fleet.resolve(source)?;
        policy.imports.push(Import {
            member_rev: dev.member(&device)?,
            device,
            alias: alias.into(),
            grant: (*grant).into(),
            artifact: (*name).into(),
            max_bytes: limit.parse().context(USAGE)?,
        });
    }
    preview.with_file_policy(dev, policy)
}

fn grant(dev: &Device, cmd: GrantCmd) -> Result<Value> {
    let ledger = Ledger::open(dev.home())?;
    Ok(match cmd {
        grant @ GrantCmd::Add { .. } => {
            json!(ledger.approve_grant(dev, grant_request(dev, grant, None)?)?)
        }
        GrantCmd::List => json!(ledger.grants()?),
        GrantCmd::Revoke { id } => json!(ledger.revoke(&id)?),
    })
}

async fn remote(session: &Session, action: Command) -> Result<Value> {
    Ok(match action {
        Command::Ping => session.call("node.capabilities", json!({})).await?,
        Command::Mission { mission } => {
            session
                .call("mission.status", json!({"mission": mission}))
                .await?
        }
        Command::Submit {
            mission,
            task,
            attempt,
            grant,
            priority,
            args,
        } => {
            let req = Submit {
                mission_id: mission,
                task_id: task,
                attempt_id: attempt,
                grant_id: grant,
                args,
                priority,
                queue: None,
            };
            client::submit(session, &req).await?
        }
        Command::Status(a) => client::status(session, &a.mission, &a.attempt).await?,
        Command::Cancel(a) => client::cancel(session, &a.mission, &a.attempt).await?,
        Command::Fetch { attempt: a, into } => {
            let status = client::status(session, &a.mission, &a.attempt).await?;
            let state = status["state"].as_str().unwrap_or_default();
            ensure!(
                terminal(state),
                "attempt is still {state}, wait for it first"
            );
            let mut saved = Vec::new();
            for artifact in client::artifacts(&status)? {
                let path = client::fetch(session, &a.mission, &artifact, &into).await?;
                saved.push(json!({"name":artifact.name,"path":path,
                    "size":artifact.size,"digest":artifact.digest}));
            }
            json!({"state":state,"files":saved})
        }
        Command::Wait { .. } => unreachable!("handled by wait"),
    })
}

#[derive(Debug)]
struct WaitTimeout;
impl std::fmt::Display for WaitTimeout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("still running when the wait timed out; the job continues")
    }
}
impl std::error::Error for WaitTimeout {}

/// Poll an attempt until it ends. Losing the link only delays the answer:
/// the remote job keeps running and no request here can start it again.
async fn wait(
    dev: &Device,
    dial: &Dial,
    to: EndpointId,
    a: &AttemptArgs,
    limit: Option<u64>,
) -> Result<Value> {
    let deadline = limit.map(|s| Instant::now() + Duration::from_secs(s));
    let mut backoff = Duration::from_millis(500);
    loop {
        let outcome = async {
            let session = dial.node(dev, to).await?;
            let result = async {
                loop {
                    let status = client::status(&session, &a.mission, &a.attempt).await?;
                    if terminal(status["state"].as_str().unwrap_or_default()) {
                        return Ok::<_, anyhow::Error>(status);
                    }
                    if deadline.is_some_and(|d| Instant::now() >= d) {
                        bail!(WaitTimeout);
                    }
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            }
            .await;
            session.close().await;
            result
        }
        .await;
        match outcome {
            Ok(status) => return Ok(status),
            Err(err) => {
                // A refusal from the device is final; only transport errors retry.
                if err
                    .downcast_ref::<sundancer_beacon::wire::Failure>()
                    .is_some_and(|f| !matches!(f.code.as_str(), "BUSY" | "NOT_READY" | "NO_QUORUM"))
                    || err.is::<WaitTimeout>()
                {
                    return Err(err);
                }
                if deadline.is_some_and(|d| Instant::now() >= d) {
                    return Err(err).context("device unreachable until the wait timed out");
                }
                output::diagnostic("waiting for the device:", &err.to_string(), output::WARN);
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(Duration::from_secs(5));
            }
        }
    }
}

async fn snapshot(dev: &Device, cmd: SnapshotCmd) -> Result<Value> {
    use sundancer_runtime::sharing;
    let strata = Strata::open(dev.home())?;
    Ok(match cmd {
        SnapshotCmd::Create {
            name,
            files,
            externals,
            versions,
            verify_external,
        } => {
            let count = versions.len();
            let mut versions: std::collections::HashMap<String, String> = versions
                .into_iter()
                .map(|(k, v)| (k, v.to_string_lossy().into_owned()))
                .collect();
            ensure!(versions.len() == count, "duplicate version");
            let mut sources: Vec<Source> = files
                .into_iter()
                .map(|(path, from)| Source::Copy { path, from })
                .collect();
            for (path, location) in externals {
                let location = std::path::absolute(location)?;
                let version = versions.remove(&path);
                sources.push(Source::External {
                    path,
                    location,
                    version,
                });
            }
            ensure!(
                versions.is_empty(),
                "--data-version names an input that is not --external"
            );
            json!(strata.create_with_checks(sources, name.as_deref(), verify_external)?)
        }
        SnapshotCmd::Verify { key, exact } => {
            let snapshot = strata.get(&key)?;
            let unverified = strata.verify(&snapshot)?;
            ensure!(
                !exact || unverified.is_empty(),
                "unverified external inputs: {}",
                unverified.join(", ")
            );
            json!({"snapshot":snapshot.id,"manifest":snapshot.manifest()?.id,
                   "verified":snapshot.entries.len()-unverified.len(),"unverified":unverified,"exact":unverified.is_empty()})
        }
        SnapshotCmd::Share { key, peer, ttl } => sharing::share(dev, &key, &peer.to_string(), ttl)?,
        SnapshotCmd::Shares => sharing::list(dev)?,
        SnapshotCmd::Revoke { id } => sharing::revoke(dev, &id)?,
        SnapshotCmd::Pull {
            from,
            share,
            name,
            externals,
            route,
        } => {
            let count = externals.len();
            let bindings = externals
                .into_iter()
                .collect::<std::collections::BTreeMap<_, _>>();
            ensure!(bindings.len() == count, "duplicate external binding");
            let session = Dial::from(route).node(dev, from).await?;
            let result = sharing::pull(dev, &session, &share, name.as_deref(), bindings).await;
            session.close().await;
            result?
        }
        SnapshotCmd::Show { key } => json!(strata.get(&key)?),
        SnapshotCmd::List => json!(
            strata
                .list()?
                .into_iter()
                .map(
                    |(s, names)| json!({"id":s.id,"names":names,"entries":s.entries.len(),
                    "created_ms":s.created_ms})
                )
                .collect::<Vec<_>>()
        ),
    })
}

async fn mission(dev: &Device, cmd: MissionCmd) -> Result<Value> {
    use sundancer_runtime::control::local;
    let home = dev.home();
    Ok(match cmd {
        MissionCmd::Create {
            mission,
            members,
            routes,
        } => {
            let mut hints: std::collections::HashMap<String, Vec<std::net::SocketAddr>> =
                Default::default();
            for (device, via) in routes {
                let addrs = tokio::net::lookup_host(via.as_str())
                    .await?
                    .collect::<Vec<_>>();
                hints.entry(device).or_default().extend(addrs);
            }
            let members: Vec<Value> = members
                .into_iter()
                .map(|id| {
                    let addrs = hints.remove(&id).unwrap_or_default();
                    json!({"id": id, "addrs": addrs})
                })
                .collect();
            ensure!(
                hints.is_empty(),
                "--route names a device that is not a --member"
            );
            local(
                home,
                "mission.create",
                json!({"mission":mission,"members":members}),
            )
            .await?
        }
        MissionCmd::Assign {
            mission,
            task,
            attempt,
            device,
            grant,
            priority,
            wait,
            args,
        } => {
            local(
                home,
                "mission.assign",
                json!({"mission":mission,"task":task,"attempt":attempt,"device":device,
                    "grant":grant,"args":args,"priority":priority,"wait_ms":wait*1000}),
            )
            .await?
        }
        MissionCmd::Status { mission } => {
            local(home, "mission.status", json!({"mission": mission})).await?
        }
        MissionCmd::Handoff { mission, to } => {
            local(
                home,
                "mission.handoff",
                json!({"mission": mission, "to": to}),
            )
            .await?
        }
        MissionCmd::List => local(home, "mission.list", json!({})).await?,
        MissionCmd::Allow { mission, peer } => {
            Ledger::open(home)?.allow_voting(dev, &mission, &peer)?;
            json!({"mission": mission, "peer": peer, "voting": true})
        }
    })
}
