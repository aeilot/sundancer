//! From a goal, built-in example or reviewed file to a finite experiment.
//! No proposal is dispatched until the user confirms the source and targets.
use super::{Answer, Fleet, Live, Sheet, Work, actions::settings, grants};
use anyhow::{Context, Result, bail, ensure};
use clap::Parser;
use serde_json::Value;
use std::{fs::File, io::Read, path::PathBuf};
use sundancer_beacon::Device;
use sundancer_runtime::{
    draft,
    matrix::Runs,
    review::{self, Delivery, Dispatch, Recipe, Review},
};

pub(super) enum Action {
    Doctor(Vec<String>),
    Request(Box<Dispatch>),
    Example(String),
    File(String),
    Deliver(Box<Dispatch>),
    RunLocal(Box<Dispatch>),
    Check(String),
    Approve(Box<Review>),
    Decline(String),
}

impl Action {
    pub fn label(&self) -> &'static str {
        match self {
            Self::RunLocal(_) => ui_text!("Starting the reviewed plan…"),
            Self::Request(_) => ui_text!("Checking script request…"),
            Self::Doctor(_) => ui_text!("Checking device connections…"),
            Self::Example(_) | Self::File(_) => {
                ui_text!("Checking the script and selected workers…")
            }
            Self::Deliver(_) => ui_text!("Sharing the reviewed source…"),
            Self::Check(..) => ui_text!("Checking approvals…"),
            Self::Approve(_) | Self::Decline(_) => {
                ui_text!("Saving this decision…")
            }
        }
    }
}

// One interactive choice can authorize and launch a fully specified local
// draft. Never carry a start decision across a network wait or a retry.
pub(super) fn local_draft(dispatch: &Dispatch) -> bool {
    let d = &dispatch.delivery;
    d.origin.is_some() && !d.mission_chat && d.targets.len() == 1 && dispatch.local.is_some()
}

#[derive(Parser)]
#[command(name = "/send", disable_version_flag = true)]
pub(super) struct SendArgs {
    #[command(flatten)]
    rule: crate::net::Retest,
    mission: String,
    /// @device, n=1..5, x2
    values: Vec<String>,
    #[arg(long, conflicts_with = "script", required_unless_present = "script")]
    draft: Option<String>,
    #[arg(long)]
    script: Option<PathBuf>,
    #[arg(long,value_parser=review::SCRIPTS.map(|s| s.name),requires="script")]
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
pub(super) struct ReviewArgs {
    id: Option<String>,
    #[arg(long)]
    interpreter: Option<PathBuf>,
    #[arg(long)]
    pool: Option<String>,
}

fn names(fleet: &Fleet, tokens: &str) -> Result<Vec<String>> {
    fleet.select(&tokens.split_whitespace().collect::<Vec<_>>())
}

fn read_file(fleet: &Fleet, line: &str) -> Result<DispatchInput> {
    let words = shlex::split(line).context(ui_text!("unclosed quote in /send"))?;
    let mut args =
        SendArgs::try_parse_from(std::iter::once("/send").chain(words.iter().map(String::as_str)))?;
    let mut params = Vec::new();
    let mut selectors = Vec::new();
    let mut repeats = None;
    for word in std::mem::take(&mut args.values) {
        if word.starts_with('@') {
            selectors.push(word);
        } else if let Some(n) = word.strip_prefix('x').filter(|s| !s.contains('=')) {
            ensure!(repeats.is_none(), ui_text!("choose one repeat count"));
            repeats = Some(n.parse().context(ui_text!("use x2 for two repeats"))?);
        } else {
            params.push(crate::net::parse_param(&word).map_err(anyhow::Error::msg)?);
        }
    }
    let devices = fleet.select(&selectors.iter().map(String::as_str).collect::<Vec<_>>())?;
    ensure!(
        !devices.is_empty(),
        ui_text!("name at least one target such as @arch")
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
    fn prepare(
        self,
        dev: &Device,
        execution: Option<sundancer_runtime::execution::Target>,
    ) -> Result<Dispatch> {
        let args = self.args;
        let (path, source, outputs) = if let Some(id) = args.draft {
            let d = draft::review(dev.home(), &id)?;
            ensure!(
                self.params.iter().map(|(n, _)| n).eq(&d.parameters),
                ui_format!(
                    "Use this order for draft parameters   {}",
                    d.parameters.join(", ")
                )
            );
            (d.path, d.source, d.outputs)
        } else {
            let path = args
                .script
                .context(ui_text!("choose --script or --draft"))?;
            ensure!(path.is_file(), ui_text!("choose a regular source file"));
            let mut source = String::new();
            File::open(&path)?.take(65537).read_to_string(&mut source)?;
            (path, source, args.outputs)
        };
        let language = match args.language {
            Some(s) => s,
            None => review::Script::from_path(&path)
                .context(ui_text!(
                    "set --language sh, python, bash, javascript or ruby"
                ))?
                .name
                .into(),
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
                local_execution: execution,
                ..review::Limits::new(args.timeout, args.copies)
            },
        )
    }
}

fn source_lines(recipe: &Recipe) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(rule) = recipe.retest {
        lines.push(ui_format!("After verification, retest the top {} inputs {} times each. Both stages count toward this grant.",
            rule.top, rule.repeats
        ));
    }
    lines.push(String::new());
    lines.push(ui_format!(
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
    lines.push(ui_text!("End of source").into());
    lines
}

pub(super) fn dispatch_page(
    fleet: &Fleet,
    dispatch: Dispatch,
    mut notes: Vec<String>,
) -> Result<Answer> {
    let d = &dispatch.delivery;
    let o = &d.offer;
    let recipe = &o.recipe;
    let samples = recipe.samples()?;
    let summary = if !d.partitions.is_empty() {
        ui_format!(
            "{}   ·   Split across {} devices   ·   1 partition each",
            o.mission,
            d.targets.len()
        )
    } else if d.mission_chat {
        ui_format!("{}   ·   Single script run", o.mission)
    } else {
        let size = match samples {
            1 => ui_text!("1 sample per device").into(),
            n => ui_format!("{n} samples per device", n = n,),
        };
        ui_format!(
            "{}   ·   {size}   ·   Repeats {}",
            o.mission,
            recipe.repeats,
            size = size,
        )
    };
    let limit = match o.max_runs {
        1 => ui_text!("1 attempt per device").into(),
        n => ui_format!("Up to {n} attempts per device", n = n,),
    };
    let approval = if local_draft(&dispatch) {
        ui_text!("S grants and starts this local plan now. Y grants access only.")
    } else if d.targets.len() == 1 && dispatch.local.is_some() {
        ui_text!(
            "Confirm to grant local permission. Starting the job requires a separate decision."
        )
    } else {
        ui_text!(
            "Send the source and limits for approval. No job or further model call starts here."
        )
    };
    let mut lines = vec![
        summary,
        ui_format!(
            "{limit}   ·   {}s each   ·   grant valid for 24h",
            o.timeout_secs,
            limit = limit,
        ),
        ui_format!("Return only   {}", recipe.outputs.join(", ")),
        match dispatch.local.as_ref() {
            Some(grant) => crate::containers::warning(grant.details().execution.as_ref()),
            None => {
                ui_text!("Each worker chooses the runtime. Native scripts run without a sandbox.")
            }
        }
        .into(),
        approval.into(),
    ];
    if let Some(local) = &dispatch.local {
        if let Some(target) = &local.details().execution {
            lines.push(format!(
                "{}   {}   {}",
                target.label(),
                target.name(),
                target.id()
            ));
        }
        lines.push(ui_format!(
            "Local approval   {}   ·   pool {}",
            local.details().executable().unwrap_or_default(),
            local.details().pool
        ));
    }
    lines.append(&mut notes);
    for (index, (id, _)) in d.targets.iter().enumerate() {
        let label = fleet.label(id);
        if let Some(part) = d.partitions.get(index) {
            lines.push(format!(
                "@{label}   {} = {:?}   ·   {id}",
                recipe.params[0].0, part
            ));
        } else {
            lines.push(format!("@{label}   {id}"));
        }
    }
    if d.partitions.is_empty() {
        for (name, values) in &recipe.params {
            lines.push(format!("{name}   {}", serde_json::to_string(values)?));
        }
    }
    lines.extend([
        ui_format!("Request   {}", o.id),
        format!("SHA-256   {}", recipe.digest()),
    ]);
    lines.extend(source_lines(recipe));
    Ok(Answer::Confirm(
        if d.mission_chat && d.partitions.is_empty() {
            ui_text!("Review access request").into()
        } else {
            ui_text!("Review experiment").into()
        },
        lines,
        Work::Share(Action::Deliver(Box::new(dispatch))),
    ))
}

async fn observe(dev: &Device, fleet: &Fleet, devices: &[String]) -> Result<Vec<Value>> {
    ensure!(
        (1..=16).contains(&devices.len()),
        ui_text!("choose 1 to 16 targets")
    );
    let mut observations = Vec::new();
    for target in devices {
        let name = fleet.label(target);
        let mut info = review::inspect(dev, target, &settings(dev, "check"))
            .await
            .with_context(|| {
                if target == &fleet.local {
                    ui_text!("Local worker unavailable. Use /node here, then try again.").to_owned()
                } else {
                    ui_format!(
                        "@{name} unavailable. Start /node there or use /route here",
                        name = name,
                    )
                }
            })?;
        ensure!(
            info["script_review"] == true && info["offline_queue"] == true,
            ui_format!(
                "update Sundancer on @{name} and restart its worker",
                name = name,
            )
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

pub(super) fn hardware(info: &Value) -> Option<String> {
    let r = info.get("resources")?;
    let cpu = r["cpu_model"]
        .as_str()
        .or_else(|| info["arch"].as_str())
        .unwrap_or("unknown");
    let memory = r["memory_mib"]
        .as_u64()
        .map(|n| format!("{:.1} GiB", n as f64 / 1024.))
        .unwrap_or("unknown".into());
    let load = r["load_1m"]
        .as_f64()
        .map(|n| format!("{n:.2}"))
        .unwrap_or("unknown".into());
    let gpu = r["gpu_vendor"].as_str().unwrap_or("unknown");
    Some(ui_format!(
        "{cpu}   ·   RAM {memory}   ·   GPU {gpu}   ·   load {load}",
        cpu = cpu,
        memory = memory,
        gpu = gpu,
        load = load,
    ))
}

fn capabilities(info: &Value) -> String {
    let found = |key: &str| {
        if info[key] == true {
            ui_text!("found")
        } else {
            ui_text!("not found")
        }
    };
    let mut summary = ui_format!(
        "{} CPUs   ·   sh {}   ·   python3 {}",
        info["parallelism"].as_u64().unwrap_or_default(),
        found("sh"),
        found("python")
    );
    if let Some(runtimes) = info["resources"]["runtimes"].as_array() {
        for name in ["node", "bash", "ruby"] {
            if runtimes.iter().any(|r| r == name) {
                summary.push_str(&format!("   ·   {name}"));
            }
        }
    }
    summary
}

async fn doctor(dev: &Device, fleet: &Fleet, devices: Vec<String>) -> Result<Answer> {
    let mut lines = vec![
        ui_text!(
            "Checks connections and available programs without running a script or calling a model."
        )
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
                lines.push(ui_format!(
                    "@{name:<14}   ·   online   ·   {platform:<16}   ·   Sundancer {}",
                    info["version"].as_str().unwrap_or("unknown"),
                    name = name,
                    platform = platform,
                ));
                lines.push(ui_format!(
                    "  {}   ·   worker pools {}",
                    capabilities(&info),
                    info["slots"]
                ));
                if let Some(details) = hardware(&info) {
                    lines.push(format!("  {details}"));
                }
                if let Some(hint) = info["accelerator_hint"].as_str() {
                    lines.push(ui_format!(
                        "  {hint} detected. GPU drivers and Python packages untested.",
                        hint = hint,
                    ));
                }
                if info["script_review"] != true || info["offline_queue"] != true {
                    lines.push(
                        ui_text!("  Upgrade this worker before sending scripts or offline queues.")
                            .into(),
                    );
                }
            }
            Err(e) => {
                lines.push(ui_format!(
                    "@{name:<14}   ·   unavailable   ·   {e}",
                    name = name,
                    e = e,
                ));
                lines.push(if id == fleet.local {
                    ui_text!("  Use /node to start this worker.").into()
                } else {
                    ui_format!("  Start /node there. After a network change, use /route @{name} HOST:PORT.",name=name,)
                });
            }
        }
    }
    lines.extend([
        String::new(),
        ui_text!("Use /start to try the CPU comparison or /grants for approved scripts.").into(),
    ]);
    Ok(Answer::Page(ui_text!("Device check").into(), lines))
}

pub(super) async fn check(
    dev: &Device,
    fleet: &Fleet,
    delivery: Delivery,
    send: bool,
) -> Result<Answer> {
    let id = &delivery.offer.id;
    let runs = Runs::open(dev.home())?;
    if runs.exists(id)? {
        return Ok(Answer::Message(ui_format!(
            "Already submitted. Use /watch {id} or /resume {id}.",
            id = id,
        )));
    }
    let mut config = settings(dev, id);
    config.offline = true;
    config.concurrency = delivery.targets.len();
    let pending = delivery.check(dev, &config, send).await.map_err(|error| {
        if error.is::<sundancer_runtime::activity::follow::Disconnected>() {
            return error;
        }
        anyhow::anyhow!(ui_format!(
            "{error:#}. Check /sent for request {id}.",
            error = error,
            id = id,
        ))
    })?;
    if !pending.is_empty() {
        let names = pending
            .iter()
            .map(|d| format!("@{}", fleet.label(d)))
            .collect::<Vec<_>>()
            .join(", ");
        return Ok(Answer::Waiting(id.clone(), names));
    }
    if delivery.mission_chat {
        let turn =
            sundancer_runtime::conversation::Conversation::reviewed_script(dev, &delivery).await?;
        return match turn.state.as_str() {
            "review" if delivery.origin.is_some() => Ok(Answer::Message(
                ui_text!("All partitions approved   ·   /plan to review startup").into(),
            )),
            "review" => super::conversation::review(dev, fleet, turn, None).await,
            "accepted" => Ok(Answer::Message(ui_format!(
                "Already accepted. Check /pipeline {id}.",
                id = id,
            ))),
            _ => Ok(Answer::Message(
                ui_text!("Plan declined. No work started.").into(),
            )),
        };
    }
    let plan = delivery.preview(dev, config).await?;
    Ok(Answer::Plan(
        Box::new(plan),
        vec![ui_text!("Every target approved the same source. No further model calls.").into()],
    ))
}

pub(super) async fn perform(
    dev: &Device,
    fleet: &Fleet,
    action: Action,
    root: &std::path::Path,
    execution: Option<sundancer_runtime::execution::Target>,
) -> Result<Answer> {
    let start = matches!(action, Action::RunLocal(_));
    match action {
        Action::Request(request) => super::request::preview(dev, fleet, *request).await,
        Action::Doctor(devices) => doctor(dev, fleet, devices).await,
        Action::Example(args) => {
            let mut targets = names(fleet, &args)?;
            if targets.is_empty() {
                ensure!(
                    fleet.members.len() <= 2,
                    ui_text!("choose devices, for example /start @local @arch")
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
                review::Limits {
                    local_execution: execution,
                    ..review::Limits::new(30, 2)
                },
            )?;
            dispatch_page(fleet, dispatch, info.iter().map(device_line).collect())
        }
        Action::File(line) => {
            let mut input = read_file(fleet, &line)?;
            if let Some(script) = &mut input.args.script {
                *script = root.join(&*script);
            }
            let dispatch = input.prepare(dev, execution)?;
            let devices = dispatch
                .delivery
                .targets
                .iter()
                .map(|(id, _)| id.clone())
                .collect::<Vec<_>>();
            let info = observe(dev, fleet, &devices).await?;
            dispatch_page(fleet, dispatch, info.iter().map(device_line).collect())
        }
        Action::Deliver(dispatch) | Action::RunLocal(dispatch) => {
            ensure!(!start || local_draft(&dispatch), "expected a local draft");
            let delivery =
                sundancer_runtime::conversation::Conversation::share_draft(dev, *dispatch)?;
            let answer = check(dev, fleet, delivery, true).await?;
            if start && let Answer::Plan(plan, _) = answer {
                if !plan.replicated && plan.model_calls == 0 {
                    return super::actions::start_plan(dev, &plan);
                }
                return Ok(Answer::Plan(plan, vec![]));
            }
            Ok(answer)
        }
        Action::Check(id) => check(dev, fleet, Delivery::load(dev, &id)?, true).await,
        Action::Approve(request) => {
            let grant = review::approve(dev, *request)?;
            Ok(Answer::Message(ui_format!(
                "Approved {}. Waiting for the controller to start.",
                grant.id
            )))
        }
        Action::Decline(id) => {
            review::decline(dev, &id)?;
            Ok(Answer::Message(ui_format!(
                "Declined {id}. No grant issued.",
                id = id,
            )))
        }
    }
}

impl Live {
    fn review_id(&self, id: Option<String>) -> Result<String> {
        match id {
            Some(id) if !id.is_empty() => Ok(id),
            _ => {
                let pending = review::pending(&self.dev)?;
                let [request] = pending.as_slice() else {
                    bail!(ui_text!("select a request from /inbox"))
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
            "/design" => self.submit_chat(
                args.to_owned(),
                sundancer_runtime::conversation::Mode::Design,
            )?,
            "/inbox" => {
                let mut lines =
                    vec![ui_text!("Only approve code you trust. Decline with /decline ID.").into()];
                for p in review::pending(&self.dev)? {
                    lines.push(format!(
                        "/review {}   ·   @{}   ·   {}",
                        p.id,
                        self.fleet.label(&p.peer),
                        p.mission
                    ));
                }
                if lines.len() == 1 {
                    lines.push(ui_text!("No requests are waiting.").into());
                }
                self.page(ui_text!("Script requests"), lines);
            }
            "/review" => {
                let words = shlex::split(args).context(ui_text!("unclosed quote in /review"))?;
                let input = ReviewArgs::try_parse_from(
                    std::iter::once("/review").chain(words.iter().map(String::as_str)),
                )?;
                let id = self.review_id(input.id)?;
                let review = review::review_in(
                    &self.dev,
                    &id,
                    input.interpreter,
                    input.pool,
                    self.execution.clone(),
                )?;
                let mut lines = vec![
                    crate::containers::warning(review.grant.details().execution.as_ref()).into(),
                    ui_text!(
                        "Approve only after reading all the source. No model or job will start now."
                    )
                    .into(),
                ];
                lines.extend(grants::lines(review.grant.details(), &self.fleet));
                lines.extend(source_lines(&review.offer.recipe));
                self.sheet = Some(Sheet::Confirm(
                    ui_text!("Review incoming script").into(),
                    lines,
                    Work::Share(Action::Approve(Box::new(review))),
                ));
            }
            "/decline" => {
                let id = self.review_id(Some(args.to_owned()))?;
                self.sheet = Some(Sheet::Confirm(
                    ui_text!("Decline script request?").into(),
                    vec![id.clone()],
                    Work::Share(Action::Decline(id)),
                ));
            }
            "/sent" => {
                let mut lines = vec![
                    ui_text!("Resume a delivery with /launch ID. Each request has one run ID.")
                        .into(),
                ];
                for d in review::sent(&self.dev)? {
                    let o = d.offer;
                    let scope = if let (true, [(peer, _)]) = (d.mission_chat, d.targets.as_slice())
                    {
                        ui_format!("1 attempt   ·   @{}", self.fleet.label(peer))
                    } else {
                        ui_format!(
                            "Devices {}   ·   Samples per device {}",
                            d.targets.len(),
                            o.recipe.samples()?
                        )
                    };
                    lines.push(format!("{}   ·   {}   ·   {scope}", o.id, o.mission));
                }
                if lines.len() == 1 {
                    lines.push(ui_text!("No recent deliveries.").into());
                }
                self.page(ui_text!("Sent for review"), lines);
            }
            "/launch" => {
                ensure!(!args.is_empty(), ui_text!("choose a request from /sent"));
                self.dispatch(Work::Share(Action::Check(args.to_owned())))?;
            }
            _ => bail!(ui_text!("unknown review action")),
        }
        Ok(())
    }
}
