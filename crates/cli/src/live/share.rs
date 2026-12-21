//! From a goal, built-in example or reviewed file to a finite experiment.
//! No proposal is dispatched until the user confirms the source and targets.
use super::{Answer, Fleet, Live, Sheet, Work, actions::settings, grants};
use anyhow::{Context, Result, bail, ensure};
use clap::Parser;
use serde_json::Value;
use std::{fs::File, io::Read, path::PathBuf};
use sundancer_beacon::Device;
use sundancer_runtime::{
    design, draft,
    matrix::Runs,
    review::{self, Delivery, Dispatch, Recipe, Review},
};

pub(super) enum Action {
    Doctor(Vec<String>),
    Example(String),
    File(String),
    Design(String, Vec<String>),
    Deliver(Box<Dispatch>),
    Check(String, bool),
    Approve(Box<Review>),
    Decline(String),
}

impl Action {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Doctor(_) => "Checking device connections…",
            Self::Example(_) | Self::File(_) => "Checking the script and selected workers…",
            Self::Design(..) => "Checking devices and designing the experiment…",
            Self::Deliver(_) => "Sharing the reviewed source…",
            Self::Check(..) => "Checking approvals…",
            Self::Approve(_) | Self::Decline(_) => "Saving this decision…",
        }
    }
}

#[derive(Parser)]
#[command(name = "/send", disable_version_flag = true)]
struct SendArgs {
    #[command(flatten)]
    rule: crate::net::Retest,
    mission: String,
    /// @device, n=1..5, x2
    values: Vec<String>,
    #[arg(long, conflicts_with = "script", required_unless_present = "script")]
    draft: Option<String>,
    #[arg(long)]
    script: Option<PathBuf>,
    #[arg(long,value_parser=["sh","python"],requires="script")]
    language: Option<String>,
    #[arg(long = "output", requires = "script")]
    outputs: Vec<String>,
    #[arg(long, default_value_t = 3600)]
    timeout: u64,
    /// Total full runs to authorize on each device, including replays.
    #[arg(long, default_value_t = 1)]
    copies: u32,
    /// On this device only. Each recipient picks its own pool.
    #[arg(long)]
    pool: Option<String>,
    #[arg(long)]
    interpreter: Option<PathBuf>,
}

#[derive(Parser)]
#[command(name = "/review", disable_version_flag = true)]
struct ReviewArgs {
    id: Option<String>,
    #[arg(long)]
    interpreter: Option<PathBuf>,
    #[arg(long)]
    pool: Option<String>,
}

fn names(fleet: &Fleet, tokens: &str) -> Result<Vec<String>> {
    let mut devices = Vec::new();
    for name in tokens.split_whitespace() {
        ensure!(name.starts_with('@'), "choose devices with @name");
        let id = fleet.resolve(name)?;
        ensure!(!devices.contains(&id), "duplicate device");
        devices.push(id);
    }
    Ok(devices)
}

fn selected(fleet: &Fleet, goal: &str) -> Result<Vec<String>> {
    let mut devices = Vec::new();
    for name in goal
        .split_whitespace()
        .filter(|s| s.starts_with('@') && !s.starts_with("@mission-"))
    {
        let device = fleet.resolve(name)?;
        if !devices.contains(&device) {
            devices.push(device);
        }
    }
    if devices.is_empty() {
        devices.push(fleet.local.clone());
    }
    Ok(devices)
}

fn read_file(fleet: &Fleet, line: &str) -> Result<DispatchInput> {
    let words = shlex::split(line).context("unclosed quote in /send")?;
    let mut args =
        SendArgs::try_parse_from(std::iter::once("/send").chain(words.iter().map(String::as_str)))?;
    let mut params = Vec::new();
    let mut devices = Vec::new();
    let mut repeats = None;
    for word in std::mem::take(&mut args.values) {
        if word.starts_with('@') {
            devices.push(fleet.resolve(&word)?);
        } else if let Some(n) = word.strip_prefix('x').filter(|s| !s.contains('=')) {
            ensure!(repeats.is_none(), "choose one repeat count");
            repeats = Some(n.parse().context("use x2 for two repeats")?);
        } else {
            params.push(crate::net::parse_param(&word).map_err(anyhow::Error::msg)?);
        }
    }
    ensure!(
        !devices.is_empty(),
        "name at least one target such as @arch"
    );
    Ok(DispatchInput {
        args,
        params,
        devices,
        repeats: repeats.unwrap_or(1),
    })
}

struct DispatchInput {
    args: SendArgs,
    params: Vec<(String, Vec<String>)>,
    devices: Vec<String>,
    repeats: u32,
}

impl DispatchInput {
    fn prepare(self, dev: &Device) -> Result<Dispatch> {
        let args = self.args;
        let (path, source, outputs) = if let Some(id) = args.draft {
            let d = draft::review(dev.home(), &id)?;
            ensure!(
                self.params.iter().map(|(n, _)| n).eq(&d.parameters),
                "use draft parameters in this order: {}",
                d.parameters.join(", ")
            );
            (d.path, d.source, d.outputs)
        } else {
            let path = args.script.context("choose --script or --draft")?;
            ensure!(path.is_file(), "choose a regular source file");
            let mut source = String::new();
            File::open(&path)?.take(65537).read_to_string(&mut source)?;
            (path, source, args.outputs)
        };
        let language = match args.language {
            Some(s) => s,
            None => match path.extension().and_then(|s| s.to_str()) {
                Some("py") => "python".into(),
                Some("sh") => "sh".into(),
                _ => bail!("set --language sh or --language python"),
            },
        };
        let recipe = Recipe {
            retest: args.rule.rule(),
            language,
            source,
            outputs,
            params: self.params,
            repeats: self.repeats,
        };
        Dispatch::prepare(
            dev,
            recipe,
            args.mission,
            self.devices,
            review::Limits {
                local_path: args.interpreter,
                local_pool: args.pool,
                ..review::Limits::new(args.timeout, args.copies)
            },
        )
    }
}

fn source_lines(recipe: &Recipe) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(rule) = recipe.retest {
        lines.push(format!(
            "After verification, retest the top {} inputs {} times each. Both stages count toward this grant.",
            rule.top, rule.repeats
        ));
    }
    lines.push(String::new());
    lines.push(format!(
        "Source   ·   {}   ·   untrusted text",
        recipe.language
    ));
    lines.extend(
        recipe
            .source
            .lines()
            .enumerate()
            .map(|(i, line)| format!("{:>4}  │  {}", i + 1, line.replace('\t', "    "))),
    );
    lines.push("End of source".into());
    lines
}

fn dispatch_page(fleet: &Fleet, dispatch: Dispatch, mut notes: Vec<String>) -> Result<Answer> {
    let d = &dispatch.delivery;
    let o = &d.offer;
    let recipe = &o.recipe;
    let mut lines = vec![
        format!("{}   ·   {} samples per device   ·   {} repeats", o.mission, recipe.samples()?, recipe.repeats),
        format!("Allow up to {} attempts per device   ·   {}s each   ·   grant valid for 24h", o.max_runs, o.timeout_secs),
        format!("Return only   {}", recipe.outputs.join(", ")),
        "Native code runs with the worker's permissions. No OS sandbox.".into(),
        "Send the source and limits for independent approval. No job or further model call starts here.".into(),
    ];
    if let Some(local) = &dispatch.local {
        lines.push(format!(
            "Local approval   {}   ·   pool {}",
            local.details().interpreter.as_deref().unwrap_or_default(),
            local.details().pool
        ));
    }
    lines.append(&mut notes);
    for (id, _) in &d.targets {
        lines.push(format!("@{}   {}", fleet.label(id), id));
    }
    for (name, values) in &recipe.params {
        lines.push(format!("{name}   {}", serde_json::to_string(values)?));
    }
    lines.extend([
        format!("Request   {}", o.id),
        format!("SHA-256   {}", recipe.digest()),
    ]);
    lines.extend(source_lines(recipe));
    Ok(Answer::Confirm(
        "Review experiment".into(),
        lines,
        Work::Share(Action::Deliver(Box::new(dispatch))),
    ))
}

async fn observe(dev: &Device, fleet: &Fleet, devices: &[String]) -> Result<Vec<Value>> {
    ensure!((1..=16).contains(&devices.len()), "choose 1 to 16 targets");
    let mut observations = Vec::new();
    for target in devices {
        let name = fleet.label(target);
        let mut info = review::inspect(dev, target, &settings(dev, "check"))
            .await
            .with_context(|| {
                if target == &fleet.local {
                    "Local worker unavailable. Use /node here, then try again.".to_owned()
                } else {
                    format!("@{name} unavailable. Start /node there or use /route here")
                }
            })?;
        ensure!(
            info["script_review"] == true && info["offline_queue"] == true,
            "update Sundancer on @{name} and restart its worker"
        );
        info["name"] = Value::String(name);
        observations.push(info);
    }
    Ok(observations)
}

fn device_line(info: &Value) -> String {
    let label = |key: &str| info[key].as_str().unwrap_or("unknown");
    format!(
        "@{}   {} {}   ·   {}",
        label("name"),
        label("os"),
        label("arch"),
        capabilities(info)
    )
}

fn capabilities(info: &Value) -> String {
    let found = |key: &str| {
        if info[key] == true {
            "found"
        } else {
            "not found"
        }
    };
    format!(
        "{} CPUs   ·   sh {}   ·   python3 {}",
        info["parallelism"].as_u64().unwrap_or_default(),
        found("sh"),
        found("python")
    )
}

async fn doctor(dev: &Device, fleet: &Fleet, devices: Vec<String>) -> Result<Answer> {
    let mut lines = vec![
        "Checks connections and available programs without running a script or calling a model."
            .into(),
    ];
    for id in devices {
        let name = fleet.label(&id);
        lines.push(String::new());
        match review::inspect(dev, &id, &settings(dev, "check")).await {
            Ok(info) => {
                let platform = format!(
                    "{} {}",
                    info["os"].as_str().unwrap_or("unknown"),
                    info["arch"].as_str().unwrap_or("unknown")
                );
                lines.push(format!(
                    "@{name:<14}   ·   online   ·   {platform:<16}   ·   Sundancer {}",
                    info["version"].as_str().unwrap_or("unknown"),
                ));
                lines.push(format!(
                    "  {}   ·   worker pools {}",
                    capabilities(&info),
                    info["slots"]
                ));
                if let Some(hint) = info["accelerator_hint"].as_str() {
                    lines.push(format!(
                        "  {hint} detected. GPU drivers and Python packages untested."
                    ));
                }
                if info["script_review"] != true || info["offline_queue"] != true {
                    lines.push(
                        "  Upgrade this worker before sending scripts or offline queues.".into(),
                    );
                }
            }
            Err(e) => {
                lines.push(format!("@{name:<14}   ·   unavailable   ·   {e}"));
                lines.push(if id == fleet.local {
                    "  Use /node to start this worker.".into()
                } else {
                    format!(
                        "  Start /node there. After a network change, use /route @{name} HOST:PORT."
                    )
                });
            }
        }
    }
    lines.extend([
        String::new(),
        "Use /start to try the CPU comparison or /grants for approved scripts.".into(),
    ]);
    Ok(Answer::Page("Device check".into(), lines))
}

pub(super) async fn design_goal(
    dev: &Device,
    fleet: &Fleet,
    goal: String,
    agents: Vec<String>,
) -> Result<Answer> {
    let targets = selected(fleet, &goal)?;
    let mut missions = goal
        .split_whitespace()
        .filter_map(|s| s.strip_prefix("@mission-"));
    let mission = missions.next().unwrap_or("experiment").to_owned();
    ensure!(
        missions.next().is_none() && sundancer_runtime::valid_id(&mission),
        "select one valid mission"
    );
    let info = observe(dev, fleet, &targets).await?;
    let limits = review::Limits::new(86400, 1);
    let design = design::propose(dev, &limits.id, goal, agents, &info).await?;
    let dispatch = Dispatch::prepare(dev, design.recipe, mission, targets, limits)?;
    let mut notes = vec![
        format!(
            "Drafted by {}   ·   {} handoffs",
            design.agent, design.handoffs
        ),
        format!("Agent description   {}", design.summary),
    ];
    notes.extend(info.iter().map(device_line));
    dispatch_page(fleet, dispatch, notes)
}

async fn check(dev: &Device, fleet: &Fleet, delivery: Delivery, send: bool) -> Result<Answer> {
    let id = &delivery.offer.id;
    let runs = Runs::open(dev.home())?;
    if runs.exists(id)? {
        return Ok(Answer::Message(format!(
            "Already submitted. Use /watch {id} or /resume {id}."
        )));
    }
    let mut config = settings(dev, id);
    config.offline = true;
    config.concurrency = delivery.targets.len();
    let pending = delivery
        .check(dev, &config, send)
        .await
        .map_err(|error| anyhow::anyhow!("{error:#}. Check /sent for request {id}."))?;
    if !pending.is_empty() {
        let names = pending
            .iter()
            .map(|d| format!("@{}", fleet.label(d)))
            .collect::<Vec<_>>()
            .join(", ");
        return Ok(Answer::Waiting(id.clone(), names));
    }
    let plan = delivery.preview(dev, config).await?;
    Ok(Answer::Plan(
        Box::new(plan),
        vec!["Every target approved the same source. No further model calls.".into()],
    ))
}

pub(super) async fn perform(dev: &Device, fleet: &Fleet, action: Action) -> Result<Answer> {
    match action {
        Action::Doctor(devices) => doctor(dev, fleet, devices).await,
        Action::Example(args) => {
            let mut targets = names(fleet, &args)?;
            if targets.is_empty() {
                ensure!(
                    fleet.members.len() <= 2,
                    "choose devices, for example /start @local @arch"
                );
                targets.push(fleet.local.clone());
                targets.extend(
                    fleet
                        .members
                        .keys()
                        .filter(|id| **id != fleet.local)
                        .cloned(),
                );
            }
            let info = observe(dev, fleet, &targets).await?;
            let recipe = Recipe {
                retest: None,
                source: include_str!("../../assets/throughput.sh").into(),
                language: "sh".into(),
                params: vec![("mib".into(), vec!["1".into(), "2".into(), "3".into()])],
                repeats: 2,
                outputs: vec!["benchmark.json".into()],
            };
            let dispatch = Dispatch::prepare(
                dev,
                recipe,
                "compare".into(),
                targets,
                review::Limits::new(30, 2),
            )?;
            dispatch_page(fleet, dispatch, info.iter().map(device_line).collect())
        }
        Action::File(line) => {
            let dispatch = read_file(fleet, &line)?.prepare(dev)?;
            let devices = dispatch
                .delivery
                .targets
                .iter()
                .map(|(id, _)| id.clone())
                .collect::<Vec<_>>();
            let info = observe(dev, fleet, &devices).await?;
            dispatch_page(fleet, dispatch, info.iter().map(device_line).collect())
        }
        Action::Design(goal, agents) => design_goal(dev, fleet, goal, agents).await,
        Action::Deliver(dispatch) => check(dev, fleet, dispatch.confirm(dev)?, true).await,
        Action::Check(id, send) => check(dev, fleet, Delivery::load(dev, &id)?, send).await,
        Action::Approve(request) => {
            let grant = review::approve(dev, *request)?;
            Ok(Answer::Message(format!(
                "Approved {}. Waiting for the controller to start.",
                grant.id
            )))
        }
        Action::Decline(id) => {
            review::decline(dev, &id)?;
            Ok(Answer::Message(format!("Declined {id}. No grant issued.")))
        }
    }
}

impl Live {
    fn review_id(&self, id: Option<String>) -> Result<String> {
        match id {
            Some(id) if !id.is_empty() => Ok(id),
            _ => {
                let [request] = self.snapshot.inbox.as_slice() else {
                    bail!("select a request from /inbox")
                };
                Ok(request.id.clone())
            }
        }
    }

    pub(super) fn share_command(&mut self, cmd: &str, args: &str) -> Result<()> {
        match cmd {
            "/doctor" => {
                let mut devices = names(&self.fleet, args)?;
                if devices.is_empty() {
                    devices = self.fleet.members.keys().cloned().collect();
                }
                self.dispatch(Work::Share(Action::Doctor(devices)))?;
            }
            "/start" => self.dispatch(Work::Share(Action::Example(args.to_owned())))?,
            "/send" => self.dispatch(Work::Share(Action::File(args.to_owned())))?,
            "/design" => {
                let (agents, goal) = self.agents(args)?;
                ensure!(
                    !agents.iter().any(|n| n.contains('@')),
                    "design uses local CLIs only"
                );
                let devices = selected(&self.fleet, &goal)?;
                let targets = devices
                    .iter()
                    .map(|id| format!("@{}", self.fleet.label(id)))
                    .collect::<Vec<_>>()
                    .join(", ");
                self.sheet = Some(Sheet::Confirm(
                    "Design an experiment?".into(),
                    vec![
                        goal.clone(),
                        format!("Targets   {targets}"),
                        format!(
                            "Local CLIs   {}   ·   at most one call each",
                            self.agent_labels(&agents)
                        ),
                        "Send the goal and device capabilities. Token cost unknown.".into(),
                        "Review the source, targets and budget before sharing or running anything."
                            .into(),
                    ],
                    Work::Share(Action::Design(goal, agents)),
                ));
            }
            "/inbox" => {
                let mut lines =
                    vec!["Only approve code you trust. Decline with /decline ID.".into()];
                for p in review::pending(&self.dev)? {
                    lines.push(format!(
                        "/review {}   ·   @{}   ·   {}",
                        p.id,
                        self.fleet.label(&p.peer),
                        p.mission
                    ));
                }
                if lines.len() == 1 {
                    lines.push("No requests are waiting.".into());
                }
                self.page("Script requests", lines);
            }
            "/review" => {
                let words = shlex::split(args).context("unclosed quote in /review")?;
                let input = ReviewArgs::try_parse_from(
                    std::iter::once("/review").chain(words.iter().map(String::as_str)),
                )?;
                let id = self.review_id(input.id)?;
                let review = review::review(&self.dev, &id, input.interpreter, input.pool)?;
                let mut lines = vec![
                    "Native program with your file and network permissions. No OS sandbox.".into(),
                    "Approve only after reading all the source. No model or job will start now."
                        .into(),
                ];
                lines.extend(grants::lines(review.grant.details(), &self.fleet));
                lines.extend(source_lines(&review.offer.recipe));
                self.sheet = Some(Sheet::Confirm(
                    "Review incoming script".into(),
                    lines,
                    Work::Share(Action::Approve(Box::new(review))),
                ));
            }
            "/decline" => {
                let id = self.review_id(Some(args.to_owned()))?;
                self.sheet = Some(Sheet::Confirm(
                    "Decline script request?".into(),
                    vec![id.clone()],
                    Work::Share(Action::Decline(id)),
                ));
            }
            "/sent" => {
                let mut lines =
                    vec!["Resume a delivery with /launch ID. Each request has one run ID.".into()];
                for d in review::sent(&self.dev)? {
                    let o = d.offer;
                    lines.push(format!(
                        "{}   ·   {}   ·   {} devices   ·   {} samples each",
                        o.id,
                        o.mission,
                        d.targets.len(),
                        o.recipe.samples()?
                    ));
                }
                if lines.len() == 1 {
                    lines.push("No recent deliveries.".into());
                }
                self.page("Sent for review", lines);
            }
            "/launch" => {
                ensure!(!args.is_empty(), "choose a request from /sent");
                self.dispatch(Work::Share(Action::Check(args.to_owned(), true)))?;
            }
            _ => bail!("unknown review action"),
        }
        Ok(())
    }
}
