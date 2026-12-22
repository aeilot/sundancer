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
    Request(Box<Dispatch>),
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
            Self::Request(_) => ui_text!("Checking script request…", "正在检查脚本申请…"),
            Self::Doctor(_) => ui_text!("Checking device connections…", "正在检查设备连接…"),
            Self::Example(_) | Self::File(_) => ui_text!(
                "Checking the script and selected workers…",
                "正在检查脚本和所选工作节点…"
            ),
            Self::Design(..) => ui_text!(
                "Checking devices and designing the experiment…",
                "正在检查设备并设计实验…"
            ),
            Self::Deliver(_) => ui_text!("Sharing the reviewed source…", "正在分享已审阅的源码…"),
            Self::Check(..) => ui_text!("Checking approvals…", "正在检查批准状态…"),
            Self::Approve(_) | Self::Decline(_) => {
                ui_text!("Saving this decision…", "正在保存审批结果…")
            }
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
        ensure!(
            name.starts_with('@'),
            ui_text!("choose devices with @name", "用 @name 选择设备")
        );
        let id = fleet.resolve(name)?;
        ensure!(
            !devices.contains(&id),
            ui_text!("duplicate device", "设备重复")
        );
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
    let words =
        shlex::split(line).context(ui_text!("unclosed quote in /send", "/send 中的引号未闭合"))?;
    let mut args =
        SendArgs::try_parse_from(std::iter::once("/send").chain(words.iter().map(String::as_str)))?;
    let mut params = Vec::new();
    let mut devices = Vec::new();
    let mut repeats = None;
    for word in std::mem::take(&mut args.values) {
        if word.starts_with('@') {
            devices.push(fleet.resolve(&word)?);
        } else if let Some(n) = word.strip_prefix('x').filter(|s| !s.contains('=')) {
            ensure!(
                repeats.is_none(),
                ui_text!("choose one repeat count", "只需指定一个重复次数")
            );
            repeats = Some(
                n.parse()
                    .context(ui_text!("use x2 for two repeats", "重复两次请用 x2"))?,
            );
        } else {
            params.push(crate::net::parse_param(&word).map_err(anyhow::Error::msg)?);
        }
    }
    ensure!(
        !devices.is_empty(),
        ui_text!(
            "name at least one target such as @arch",
            "请指定至少一个目标，例如 @arch"
        )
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
            let path = args.script.context(ui_text!(
                "choose --script or --draft",
                "请选择 --script 或 --draft"
            ))?;
            ensure!(
                path.is_file(),
                ui_text!("choose a regular source file", "请选择普通脚本文件")
            );
            let mut source = String::new();
            File::open(&path)?.take(65537).read_to_string(&mut source)?;
            (path, source, args.outputs)
        };
        let language = match args.language {
            Some(s) => s,
            None => match path.extension().and_then(|s| s.to_str()) {
                Some("py") => "python".into(),
                Some("sh") => "sh".into(),
                _ => bail!(ui_text!(
                    "set --language sh or --language python",
                    "请设置 --language sh 或 --language python"
                )),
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
        lines.push(ui_format!("After verification, retest the top {} inputs {} times each. Both stages count toward this grant.", "校验完成后，对前 {} 组输入各复测 {} 次。两个阶段都会占用本次授权。",
            rule.top, rule.repeats
        ));
    }
    lines.push(String::new());
    lines.push(ui_format!(
        "Source   ·   {}   ·   untrusted text",
        "源码   ·   {}   ·   未受信任的文本",
        recipe.language
    ));
    lines.extend(
        recipe
            .source
            .lines()
            .enumerate()
            .map(|(i, line)| format!("{:>4}  │  {}", i + 1, line.replace('\t', "    "))),
    );
    lines.push(ui_text!("End of source", "源码结束").into());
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
    let summary = if d.mission_chat {
        ui_format!(
            "{}   ·   Single script run",
            "{}   ·   单次脚本运行",
            o.mission
        )
    } else {
        let size = match samples {
            1 => ui_text!("1 sample per device", "每台设备 1 个样本").into(),
            n => ui_format!("{n} samples per device", "每台设备 {n} 个样本"),
        };
        ui_format!(
            "{}   ·   {size}   ·   Repeats {}",
            "{}   ·   {size}   ·   重复 {} 次",
            o.mission,
            recipe.repeats
        )
    };
    let limit = match o.max_runs {
        1 => ui_text!("1 attempt per device", "每台设备最多尝试 1 次").into(),
        n => ui_format!("Up to {n} attempts per device", "每台设备最多尝试 {n} 次"),
    };
    let approval = if d.targets.len() == 1 && dispatch.local.is_some() {
        ui_text!(
            "Confirm to grant local permission. Starting the job requires a separate decision.",
            "确认后授予本机执行权限，启动仍需单独确认。"
        )
    } else {
        ui_text!(
            "Send the source and limits for approval. No job or further model call starts here.",
            "将源码和限制发送给对方独立审批。此操作不会启动作业或再次调用模型。"
        )
    };
    let mut lines = vec![
        summary,
        ui_format!(
            "{limit}   ·   {}s each   ·   grant valid for 24h",
            "{limit}   ·   每次限时 {} 秒   ·   授权有效期 24 小时",
            o.timeout_secs
        ),
        ui_format!("Return only   {}", "仅返回   {}", recipe.outputs.join(", ")),
        ui_text!(
            "Native code runs with the worker's permissions. No OS sandbox.",
            "原生代码将使用工作节点的权限运行。无操作系统沙箱。"
        )
        .into(),
        approval.into(),
    ];
    if let Some(local) = &dispatch.local {
        lines.push(ui_format!(
            "Local approval   {}   ·   pool {}",
            "本机批准   {}   ·   资源池 {}",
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
        ui_format!("Request   {}", "申请   {}", o.id),
        format!("SHA-256   {}", recipe.digest()),
    ]);
    lines.extend(source_lines(recipe));
    Ok(Answer::Confirm(
        if d.mission_chat {
            ui_text!("Review access request", "审阅授权申请").into()
        } else {
            ui_text!("Review experiment", "审阅实验").into()
        },
        lines,
        Work::Share(Action::Deliver(Box::new(dispatch))),
    ))
}

async fn observe(dev: &Device, fleet: &Fleet, devices: &[String]) -> Result<Vec<Value>> {
    ensure!(
        (1..=16).contains(&devices.len()),
        ui_text!("choose 1 to 16 targets", "请选择 1 至 16 个目标")
    );
    let mut observations = Vec::new();
    for target in devices {
        let name = fleet.label(target);
        let mut info = review::inspect(dev, target, &settings(dev, "check"))
            .await
            .with_context(|| {
                if target == &fleet.local {
                    ui_text!(
                        "Local worker unavailable. Use /node here, then try again.",
                        "本机工作节点不可用。请在此处输入 /node 后重试。"
                    )
                    .to_owned()
                } else {
                    ui_format!(
                        "@{name} unavailable. Start /node there or use /route here",
                        "@{name} 不可用。请在对方设备上启动 /node，或在此处使用 /route"
                    )
                }
            })?;
        ensure!(
            info["script_review"] == true && info["offline_queue"] == true,
            ui_format!(
                "update Sundancer on @{name} and restart its worker",
                "请更新 @{name} 上的 Sundancer 并重启工作节点"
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
        "{cpu}   ·   内存 {memory}   ·   GPU {gpu}   ·   负载 {load}"
    ))
}

fn capabilities(info: &Value) -> String {
    let found = |key: &str| {
        if info[key] == true {
            "found"
        } else {
            ui_text!("not found", "未找到")
        }
    };
    ui_format!(
        "{} CPUs   ·   sh {}   ·   python3 {}",
        "{} 个逻辑核心   ·   sh {}   ·   python3 {}",
        info["parallelism"].as_u64().unwrap_or_default(),
        found("sh"),
        found("python")
    )
}

async fn doctor(dev: &Device, fleet: &Fleet, devices: Vec<String>) -> Result<Answer> {
    let mut lines = vec![
        ui_text!("Checks connections and available programs without running a script or calling a model.", "检查连接和可用程序，不运行脚本或调用模型。")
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
                    "@{name:<14}   ·   在线   ·   {platform:<16}   ·   Sundancer {}",
                    info["version"].as_str().unwrap_or("unknown"),
                ));
                lines.push(ui_format!(
                    "  {}   ·   worker pools {}",
                    "  {}   ·   工作节点资源池 {}",
                    capabilities(&info),
                    info["slots"]
                ));
                if let Some(details) = hardware(&info) {
                    lines.push(format!("  {details}"));
                }
                if let Some(hint) = info["accelerator_hint"].as_str() {
                    lines.push(ui_format!(
                        "  {hint} detected. GPU drivers and Python packages untested.",
                        "  检测到 {hint}。GPU 驱动和 Python 包尚未测试。"
                    ));
                }
                if info["script_review"] != true || info["offline_queue"] != true {
                    lines.push(
                        ui_text!(
                            "  Upgrade this worker before sending scripts or offline queues.",
                            "  发送脚本或离线队列前请升级此工作节点。"
                        )
                        .into(),
                    );
                }
            }
            Err(e) => {
                lines.push(ui_format!(
                    "@{name:<14}   ·   unavailable   ·   {e}",
                    "@{name:<14}   ·   不可用   ·   {e}"
                ));
                lines.push(if id == fleet.local {
                    ui_text!("  Use /node to start this worker.", "  用 /node 启动此工作节点。").into()
                } else {
                    ui_format!("  Start /node there. After a network change, use /route @{name} HOST:PORT.", "  请在对方设备上启动 /node。如网络已变更，用 /route @{name} HOST:PORT 更新。"
                    )
                });
            }
        }
    }
    lines.extend([
        String::new(),
        ui_text!(
            "Use /start to try the CPU comparison or /grants for approved scripts.",
            "用 /start 尝试 CPU 对比实验，或用 /grants 查看已批准脚本。"
        )
        .into(),
    ]);
    Ok(Answer::Page(
        ui_text!("Device check", "设备检查").into(),
        lines,
    ))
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
        ui_text!("select one valid mission", "请选择一个有效项目")
    );
    let info = observe(dev, fleet, &targets).await?;
    let limits = review::Limits::new(86400, 1);
    let design = design::propose(dev, &limits.id, goal, agents, &info).await?;
    let dispatch = Dispatch::prepare(dev, design.recipe, mission, targets, limits)?;
    let mut notes = vec![
        ui_format!(
            "Drafted by {}   ·   {} handoffs",
            "由 {} 起草   ·   切换 {} 次",
            design.agent,
            design.handoffs
        ),
        ui_format!("Agent description   {}", "Agent 说明   {}", design.summary),
    ];
    notes.extend(info.iter().map(device_line));
    dispatch_page(fleet, dispatch, notes)
}

async fn check(dev: &Device, fleet: &Fleet, delivery: Delivery, send: bool) -> Result<Answer> {
    let id = &delivery.offer.id;
    let runs = Runs::open(dev.home())?;
    if runs.exists(id)? {
        return Ok(Answer::Message(ui_format!(
            "Already submitted. Use /watch {id} or /resume {id}.",
            "已提交。用 /watch {id} 查看，或用 /resume {id} 继续。"
        )));
    }
    let mut config = settings(dev, id);
    config.offline = true;
    config.concurrency = delivery.targets.len();
    let pending = delivery.check(dev, &config, send).await.map_err(|error| {
        anyhow::anyhow!(ui_format!(
            "{error:#}. Check /sent for request {id}.",
            "{error:#}。请在 /sent 中检查申请 {id}。"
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
            "review" => super::conversation::review(dev, fleet, turn).await,
            "accepted" => Ok(Answer::Message(ui_format!(
                "Already accepted. Check /pipeline {id}.",
                "已接受。请查看 /pipeline {id}。"
            ))),
            _ => Ok(Answer::Message(
                ui_text!(
                    "Plan declined. No work started.",
                    "已拒绝计划。未启动任务。"
                )
                .into(),
            )),
        };
    }
    let plan = delivery.preview(dev, config).await?;
    Ok(Answer::Plan(
        Box::new(plan),
        vec![
            ui_text!(
                "Every target approved the same source. No further model calls.",
                "所有目标均已批准相同源码。不会再次调用模型。"
            )
            .into(),
        ],
    ))
}

pub(super) async fn perform(dev: &Device, fleet: &Fleet, action: Action) -> Result<Answer> {
    match action {
        Action::Request(request) => super::request::preview(dev, fleet, *request).await,
        Action::Doctor(devices) => doctor(dev, fleet, devices).await,
        Action::Example(args) => {
            let mut targets = names(fleet, &args)?;
            if targets.is_empty() {
                ensure!(
                    fleet.members.len() <= 2,
                    ui_text!(
                        "choose devices, for example /start @local @arch",
                        "请选择设备，例如 /start @local @arch"
                    )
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
            Ok(Answer::Message(ui_format!(
                "Approved {}. Waiting for the controller to start.",
                "已批准 {}。等待控制端启动。",
                grant.id
            )))
        }
        Action::Decline(id) => {
            review::decline(dev, &id)?;
            Ok(Answer::Message(ui_format!(
                "Declined {id}. No grant issued.",
                "已拒绝 {id}。未授予权限。"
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
                    bail!(ui_text!(
                        "select a request from /inbox",
                        "请从 /inbox 中选择申请"
                    ))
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
                    ui_text!("design uses local CLIs only", "实验设计仅使用本机 CLI")
                );
                let devices = selected(&self.fleet, &goal)?;
                let targets = devices
                    .iter()
                    .map(|id| format!("@{}", self.fleet.label(id)))
                    .collect::<Vec<_>>()
                    .join(", ");
                self.sheet = Some(Sheet::Confirm(
                    ui_text!("Design an experiment?", "要设计实验吗？").into(),
                    vec![
                        goal.clone(),
                        ui_format!("Targets   {targets}", "目标   {targets}"),
                        ui_format!("Local CLIs   {}   ·   at most one call each", "本机 CLI   {}   ·   每个最多调用一次",
                            self.agent_labels(&agents)
                        ),
                        ui_text!("Send the goal and device capabilities. Token cost unknown.", "发送目标和设备能力。Token 成本未知。").into(),
                        ui_text!("Review the source, targets and budget before sharing or running anything.", "请在分享和执行前审阅源码、目标和预算。")
                            .into(),
                    ],
                    Work::Share(Action::Design(goal, agents)),
                ));
            }
            "/inbox" => {
                let mut lines = vec![
                    ui_text!(
                        "Only approve code you trust. Decline with /decline ID.",
                        "仅批准可信代码。拒绝请用 /decline ID。"
                    )
                    .into(),
                ];
                for p in review::pending(&self.dev)? {
                    lines.push(format!(
                        "/review {}   ·   @{}   ·   {}",
                        p.id,
                        self.fleet.label(&p.peer),
                        p.mission
                    ));
                }
                if lines.len() == 1 {
                    lines.push(ui_text!("No requests are waiting.", "暂无待审申请。").into());
                }
                self.page(ui_text!("Script requests", "脚本申请"), lines);
            }
            "/review" => {
                let words = shlex::split(args).context(ui_text!(
                    "unclosed quote in /review",
                    "/review 中的引号未闭合"
                ))?;
                let input = ReviewArgs::try_parse_from(
                    std::iter::once("/review").chain(words.iter().map(String::as_str)),
                )?;
                let id = self.review_id(input.id)?;
                let review = review::review(&self.dev, &id, input.interpreter, input.pool)?;
                let mut lines = vec![
                    ui_text!("Native program with your file and network permissions. No OS sandbox.", "原生程序将使用你的文件和网络权限。无操作系统沙箱。").into(),
                    ui_text!("Approve only after reading all the source. No model or job will start now.", "请阅读全部源码后再批准。此操作不会调用模型或启动作业。")
                        .into(),
                ];
                lines.extend(grants::lines(review.grant.details(), &self.fleet));
                lines.extend(source_lines(&review.offer.recipe));
                self.sheet = Some(Sheet::Confirm(
                    ui_text!("Review incoming script", "审阅收到的脚本").into(),
                    lines,
                    Work::Share(Action::Approve(Box::new(review))),
                ));
            }
            "/decline" => {
                let id = self.review_id(Some(args.to_owned()))?;
                self.sheet = Some(Sheet::Confirm(
                    ui_text!("Decline script request?", "拒绝脚本申请吗？").into(),
                    vec![id.clone()],
                    Work::Share(Action::Decline(id)),
                ));
            }
            "/sent" => {
                let mut lines = vec![
                    ui_text!(
                        "Resume a delivery with /launch ID. Each request has one run ID.",
                        "用 /launch ID 继续处理申请。每个申请对应一个运行 ID。"
                    )
                    .into(),
                ];
                for d in review::sent(&self.dev)? {
                    let o = d.offer;
                    let scope = if let (true, [(peer, _)]) = (d.mission_chat, d.targets.as_slice())
                    {
                        ui_format!(
                            "1 attempt   ·   @{}",
                            "尝试 1 次   ·   @{}",
                            self.fleet.label(peer)
                        )
                    } else {
                        ui_format!(
                            "Devices {}   ·   Samples per device {}",
                            "设备数量 {}   ·   每台 {} 个样本",
                            d.targets.len(),
                            o.recipe.samples()?
                        )
                    };
                    lines.push(format!("{}   ·   {}   ·   {scope}", o.id, o.mission));
                }
                if lines.len() == 1 {
                    lines.push(ui_text!("No recent deliveries.", "暂无发送记录。").into());
                }
                self.page(ui_text!("Sent for review", "已发送待审"), lines);
            }
            "/launch" => {
                ensure!(
                    !args.is_empty(),
                    ui_text!("choose a request from /sent", "请从 /sent 中选择申请")
                );
                self.dispatch(Work::Share(Action::Check(args.to_owned(), true)))?;
            }
            _ => bail!(ui_text!("unknown review action", "未知的审批操作")),
        }
        Ok(())
    }
}
