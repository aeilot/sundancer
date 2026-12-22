//! The preview owns a fully resolved spec. Confirmation never re-reads a
//! file, expands a nickname, or accepts a plan returned by a model.
use super::{Answer, Fleet, Live, Sheet, Work, direct, picker};
use crate::pipeline;
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::path::PathBuf;
use sundancer_beacon::Device;
use sundancer_runtime::{
    activity,
    pipeline::{self as runtime, Pipelines, Spec},
};

pub(super) enum Action {
    Activity(Option<String>),
    Preview(PathBuf),
    Start(Spec),
    Control(String, bool),
}

impl Action {
    pub(super) fn commits(&self) -> bool {
        matches!(self, Self::Start(_) | Self::Control(..))
    }
    pub(super) fn label(&self) -> &'static str {
        match self {
            Self::Activity(_) => ui_text!("Reading recent work…", "正在读取最近的工作…"),
            Self::Preview(_) => ui_text!(
                "Checking stage permissions and resources…",
                "正在检查各阶段的权限和资源…"
            ),
            Self::Start(_) => ui_text!("Starting pipeline…", "正在启动流水线…"),
            Self::Control(_, true) => ui_text!("Requesting cancellation…", "正在请求取消…"),
            Self::Control(_, false) => ui_text!("Resuming pipeline…", "正在恢复流水线…"),
        }
    }
    pub(super) fn hint(&self) -> &'static str {
        match self {
            Self::Control(_, true) => {
                ui_text!("Y Cancel pipeline   Esc Back", "Y 取消流水线   Esc 返回")
            }
            Self::Control(_, false) => ui_text!("Y Resume   Esc Back", "Y 恢复   Esc 返回"),
            _ => ui_text!("Y Start pipeline   Esc Back", "Y 启动流水线   Esc 返回"),
        }
    }
    pub(super) async fn perform(self, dev: &Device, fleet: &Fleet) -> Result<Answer> {
        match self {
            Self::Activity(mission) => history(dev, fleet, mission.as_deref()).await,
            Self::Preview(path) => {
                ensure!(
                    path.is_file(),
                    ui_text!(
                        "select a regular JSON pipeline file",
                        "请选择普通 JSON 流水线文件"
                    )
                );
                let spec = pipeline::resolve(dev, pipeline::read(&path)?)?;
                let preview = runtime::preview(dev, &spec).await?;
                let lines = review(&spec, &preview, fleet);
                Ok(Answer::Confirm(
                    ui_format!("Review pipeline   /   {}", "审阅流水线   /   {}", spec.id),
                    lines,
                    Work::Pipeline(Self::Start(spec)),
                ))
            }
            Self::Start(spec) => {
                let id = spec.id.clone();
                pipeline::start(dev, spec, true)?;
                Ok(Answer::Pipeline(id))
            }
            Self::Control(id, stop) => {
                pipeline::resume(dev, &id, true, stop)?;
                Ok(Answer::Pipeline(id))
            }
        }
    }
}

impl Live {
    pub(super) fn pipelines(&mut self, cmd: &str, args: &str) -> Result<()> {
        if cmd == "/activity" || args.is_empty() {
            return self.dispatch(Work::Pipeline(Action::Activity(
                (!args.is_empty()).then(|| args.to_owned()),
            )));
        }
        let words = shlex::split(args).context(ui_text!("unclosed quote", "引号未闭合"))?;
        let fields: Vec<_> = words.iter().map(String::as_str).collect();
        match fields.as_slice() {
            ["start", file] => self.dispatch(Work::Pipeline(Action::Preview(
                self.workspace.path().join(file),
            )))?,
            [op @ ("cancel" | "resume"), id] => {
                let p = Pipelines::open(self.dev.home())?.get(id)?;
                ensure!(
                    !p.state.terminal(),
                    ui_text!("pipeline already ended", "流水线已结束")
                );
                let stop = *op == "cancel";
                let mut lines = if stop {
                    vec![ui_text!("Stop new work and request cancellation of running tasks. In-flight model calls may finish.", "停止新工作，并请求取消运行中的任务。已发出的模型调用可能仍会完成。").into()]
                } else {
                    review(&p.spec, &Value::Null, &self.fleet)
                };
                lines.extend(details(&self.dev, &self.fleet, id)?);
                let op = if stop {
                    ui_text!("cancel", "取消")
                } else {
                    ui_text!("resume", "恢复")
                };
                self.sheet = Some(Sheet::Confirm(
                    ui_format!("{op} pipeline   /   {id}", "{op}流水线   /   {id}"),
                    lines,
                    Work::Pipeline(Action::Control(id.to_string(), stop)),
                ));
            }
            ["read", id, stage, name] => self.stage_files(id, Some((stage, name)))?,
            [id] => self.open_pipeline(id)?,
            _ => bail!(ui_text!(
                "use /pipeline ID, /pipeline start FILE, /pipeline resume ID, /pipeline cancel ID or /pipeline read ID STAGE NAME",
                "用法 /pipeline ID、/pipeline start FILE、/pipeline resume ID、/pipeline cancel ID 或 /pipeline read ID STAGE NAME"
            )),
        }
        Ok(())
    }

    pub(super) fn open_pipeline(&mut self, id: &str) -> Result<()> {
        let lines = details(&self.dev, &self.fleet, id)?;
        self.sheet = Some(Sheet::Pipeline(id.into(), lines));
        self.scroll = 0;
        Ok(())
    }
}

async fn history(dev: &Device, fleet: &Fleet, mission: Option<&str>) -> Result<Answer> {
    let feed = activity::recent(dev, mission, 50).await?;
    let mut menu = picker::Picker::new(ui_text!(
        "Activity   /   newest first",
        "活动   /   最近更新在前"
    ));
    let mut count = 0;
    for item in feed["items"].as_array().into_iter().flatten() {
        let field = |k: &str| item[k].as_str().unwrap_or_default();
        let id = field("id");
        let mission = field("mission");
        let state = super::language::state(field("state"));
        let (kind, detail, action) = match field("kind") {
            "matrix" => (
                ui_text!("Matrix", "实验矩阵"),
                ui_format!(
                    "{} / {} valid",
                    "{} / {} 有效",
                    item["completed"],
                    item["tasks"]
                ),
                picker::Action::Run(id.into()),
            ),
            "pipeline" => (
                ui_text!("Pipeline", "流水线"),
                ui_format!(
                    "{} / {} stages",
                    "{} / {} 个阶段",
                    item["completed"],
                    item["stages"]
                ),
                picker::Action::Pipeline(id.into()),
            ),
            "task" => {
                let worker = field("device");
                let request = direct::Request::status(worker, mission, id);
                (
                    ui_text!("Task", "任务"),
                    format!("@{}", fleet.label(worker)),
                    picker::Action::Task(request),
                )
            }
            _ => continue,
        };
        menu.add(
            format!("{kind}   ·   {id}"),
            format!("{mission}   ·   {detail}"),
            state,
            action,
        );
        count += 1;
    }
    for id in feed["unavailable"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        menu.add(
            format!("@{}", fleet.label(id)),
            ui_text!("Direct history unavailable", "无法查看单个任务历史"),
            "offline",
            picker::Action::Details(
                ui_text!("Unavailable", "不可用"),
                vec![
                    id.to_string(),
                    ui_text!(
                        "Check /doctor or /route and reopen /activity.",
                        "请查看 /doctor 或 /route，再打开 /activity。"
                    )
                    .into(),
                ],
            ),
        );
        count += 1;
    }
    if count == 0 {
        return Ok(Answer::Page(
            ui_text!("Activity", "最近动态").into(),
            vec![ui_text!("No matching work yet.", "暂无匹配的工作。").into()],
        ));
    }
    Ok(Answer::Picker(menu))
}

pub(super) fn review(spec: &Spec, preview: &Value, fleet: &Fleet) -> Vec<String> {
    let calls: usize = spec
        .stages
        .iter()
        .filter(|s| s.analysis.is_some())
        .map(|s| s.max_attempts)
        .sum();
    let tasks: usize = spec
        .stages
        .iter()
        .filter(|s| s.analysis.is_none())
        .map(|s| s.max_attempts)
        .sum();
    let count = |n: usize, unit: &str| {
        format!(
            "{n} {unit}{}",
            if super::language::chinese() || n == 1 {
                ""
            } else {
                "s"
            }
        )
    };
    let mut lines = vec![
        ui_format!(
            "{}   ·   {} stages   ·   {} at once",
            "{}   ·   {} 个阶段   ·   最多同时运行 {} 个",
            spec.mission,
            spec.stages.len(),
            spec.parallelism
        ),
        ui_format!(
            "At most {} and {}.",
            "上限为 {} 和 {}。",
            count(tasks, ui_text!("task attempt", "次任务尝试")),
            count(calls, ui_text!("agent call", "次 Agent 调用"))
        ),
        ui_text!(
            "Native tasks have no sandbox. Retries can use any listed target.",
            "原生任务无沙箱。重试时可能选择任意列出的目标。"
        )
        .into(),
    ];
    if calls > 0 {
        lines.push(ui_text!("Agent calls may cost money. Questions, dependency metrics, benchmark measurements and prior answers go to the listed agents.", "调用 Agent 可能产生费用。将向列出的 Agent 发送问题、依赖阶段指标、基准测量值和先前回答。").into());
    }
    for s in &spec.stages {
        lines.push(String::new());
        let deps = if s.needs.is_empty() {
            ui_text!("ready", "就绪").into()
        } else {
            ui_format!("after {}", "等待 {} 完成", s.needs.join(", "))
        };
        lines.push(ui_format!(
            "{}   ·   {deps}   ·   at most {}",
            "{}   ·   {deps}   ·   最多 {}",
            s.id,
            count(s.max_attempts, ui_text!("attempt", "次尝试"))
        ));
        if let Some(a) = &s.analysis {
            lines.push(ui_format!(
                "Question   {}   ·   {}s",
                "问题   {}   ·   {} 秒",
                a.question,
                a.timeout_secs
            ));
        } else {
            lines.push(ui_format!(
                "Arguments   {}   ·   Collect {}",
                "参数   {}   ·   收集 {}",
                json!(s.args),
                json!(s.expect)
            ));
            if let Some(d) = &s.digest {
                lines.push(ui_format!("Required SHA-256   {d}", "要求的 SHA-256   {d}"));
            }
        }
        let mut r = json!(s.requires);
        r.as_object_mut().unwrap().retain(|_, v| !v.is_null());
        if r != json!({}) {
            lines.push(ui_format!("Requires   {r}", "需要   {r}"));
        }
        for t in &s.targets {
            lines.push(ui_format!(
                "@{}   {}   ·   grant {}",
                "@{}   {}   ·   授权 {}",
                fleet.label(&t.device),
                t.agent.as_deref().unwrap_or("script"),
                t.grant
            ));
            lines.push(t.device.clone());
            if let Some(c) = preview["stages"][&s.id]["candidates"]
                .as_array()
                .and_then(|cs| cs.iter().find(|c| c["target"] == json!(t)))
            {
                lines.push(
                    super::diagnostics::reason(c["reason"].as_str().unwrap_or_default()).to_owned(),
                );
                if let Some(backend) = c["backend"].as_str() {
                    lines.push(crate::containers::execution(backend));
                }
                if let Some(d) = c["program_digest"].as_str() {
                    lines.push(format!("SHA-256   {d}"));
                }
            }
        }
    }
    lines
}

pub(super) fn details(dev: &Device, fleet: &Fleet, id: &str) -> Result<Vec<String>> {
    let p = pipeline::status(dev, id)?;
    let mut lines = vec![format!(
        "{}   ·   {}",
        p["spec"]["mission"].as_str().unwrap_or_default(),
        super::language::state(p["state"].as_str().unwrap_or_default())
    )];
    if p["cancel_requested"] == true {
        lines.push(ui_text!("Cancellation requested", "已请求取消").into());
    }
    if p["controller_active"] == false
        && matches!(p["state"].as_str(), Some("pending" | "waiting" | "running"))
    {
        lines.push(ui_format!(
            "Controller stopped   ·   /pipeline resume {id}",
            "控制端已停止   ·   /pipeline resume {id}"
        ));
    }
    for spec in p["spec"]["stages"].as_array().into_iter().flatten() {
        let name = spec["id"].as_str().unwrap_or_default();
        let s = &p["stages"][name];
        lines.push(String::new());
        lines.push(format!(
            "{name}   ·   {}   ·   {}",
            super::language::state(s["state"].as_str().unwrap_or_default()),
            super::diagnostics::reason(s["reason"].as_str().unwrap_or_default())
        ));
        if matches!(s["state"].as_str(), Some("failed" | "waiting")) {
            for c in s["candidates"].as_array().into_iter().flatten() {
                lines.push(format!(
                    "  @{}   {}",
                    fleet.label(c["target"]["device"].as_str().unwrap_or_default()),
                    super::diagnostics::reason(c["reason"].as_str().unwrap_or_default())
                ));
            }
        }
        for a in s["attempts"].as_array().into_iter().flatten() {
            let t = &a["target"];
            lines.push(format!(
                "  {} @{}   ·   {}   ·   {}",
                t["agent"].as_str().unwrap_or(ui_text!("Task", "任务")),
                fleet.label(t["device"].as_str().unwrap_or_default()),
                super::language::state(a["state"].as_str().unwrap_or_default()),
                a["id"].as_str().unwrap_or_default()
            ));
            let receipt = &a["receipt"];
            if let Some(answer) = receipt["answer"]["summary"].as_str() {
                lines.push(ui_format!("  Answer   {answer}", "  回答   {answer}"));
                for part in ["findings", "next_steps"] {
                    for item in receipt["answer"][part]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                    {
                        lines.push(format!("  ·   {item}"));
                    }
                }
            }
            if receipt["verified"] == true {
                for f in receipt["artifacts"].as_array().into_iter().flatten() {
                    let output = f["name"].as_str().unwrap_or_default();
                    lines.push(ui_format!(
                        "  Verified   {} bytes   ·   /pipeline read {id} {name} {output}",
                        "  已校验   {} 字节   ·   /pipeline read {id} {name} {output}",
                        f["size"]
                    ));
                }
            }
        }
    }
    Ok(lines)
}
