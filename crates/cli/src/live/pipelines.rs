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
    Cluster(Value),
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
            Self::Activity(_) | Self::Cluster(_) => ui_text!("Reading recent work…"),
            Self::Preview(_) => ui_text!("Checking stage permissions and resources…"),
            Self::Start(_) => ui_text!("Starting pipeline…"),
            Self::Control(_, true) => ui_text!("Requesting cancellation…"),
            Self::Control(_, false) => ui_text!("Resuming pipeline…"),
        }
    }
    pub(super) fn hint(&self) -> &'static str {
        match self {
            Self::Control(_, true) => {
                ui_text!("Y Cancel pipeline   Esc Back")
            }
            Self::Control(_, false) => ui_text!("Y Resume   Esc Back"),
            _ => ui_text!("Y Start pipeline   Esc Back"),
        }
    }
    pub(super) async fn perform(self, dev: &Device, fleet: &Fleet) -> Result<Answer> {
        match self {
            Self::Activity(mission) => history(dev, fleet, mission.as_deref()).await,
            Self::Cluster(reference) => inspect_cluster(dev, fleet, &reference).await,
            Self::Preview(path) => {
                ensure!(
                    path.is_file(),
                    ui_text!("select a regular JSON pipeline file")
                );
                let spec = pipeline::resolve(dev, pipeline::read(&path)?)?;
                if let Some(p) = Pipelines::open(dev.home())?.lookup(&spec.id)? {
                    ensure!(
                        p.spec == spec,
                        ui_text!("pipeline ID already belongs to a different plan")
                    );
                    return Ok(Answer::Pipeline(spec.id));
                }
                let preview = runtime::preview(dev, &spec).await?;
                let lines = review(&spec, &preview, fleet);
                if let Some(title) = blocked(&preview) {
                    return Ok(Answer::Page(title.into(), lines));
                }
                Ok(Answer::Confirm(
                    ui_format!("Review pipeline   /   {}", spec.id),
                    lines,
                    Work::Pipeline(Self::Start(spec)),
                ))
            }
            Self::Start(spec) => {
                let id = spec.id.clone();
                pipeline::start(dev, spec, true).await?;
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
        let words = shlex::split(args).context(ui_text!("unclosed quote"))?;
        let fields: Vec<_> = words.iter().map(String::as_str).collect();
        match fields.as_slice() {
            ["start", file] => self.dispatch(Work::Pipeline(Action::Preview(
                self.workspace.path().join(file),
            )))?,
            [op @ ("cancel" | "resume"), id] => {
                let p = Pipelines::open(self.dev.home())?.get(id)?;
                ensure!(!p.state.terminal(), ui_text!("pipeline already ended"));
                let stop = *op == "cancel";
                let mut lines = if stop {
                    vec![ui_text!("Stop new work and request cancellation of running tasks. In-flight model calls may finish.").into()]
                } else {
                    review(&p.spec, &Value::Null, &self.fleet)
                };
                lines.extend(details(&self.dev, &self.fleet, id)?);
                let op = if stop {
                    ui_text!("cancel")
                } else {
                    ui_text!("resume")
                };
                self.sheet = Some(Sheet::Confirm(
                    ui_format!("{op} pipeline   /   {id}", op = op, id = id,),
                    lines,
                    Work::Pipeline(Action::Control(id.to_string(), stop)),
                ));
            }
            ["read", id, stage, name] => self.stage_files(id, Some((stage, name)))?,
            [id] => self.open_pipeline(id)?,
            _ => bail!(ui_text!(
                "use /pipeline ID, /pipeline start FILE, /pipeline resume ID, /pipeline cancel ID or /pipeline read ID STAGE NAME"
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

/// Dashboard and Activity open the same typed reference. Give cluster IDs
/// the full title column so a shared prefix cannot hide short job names.
pub(super) fn activity_row(
    item: &Value,
    fleet: &Fleet,
    separator: &str,
) -> Option<(String, String, picker::Action)> {
    let id = item["id"].as_str()?;
    let mission = item["mission"].as_str()?;
    let (label, detail, action) = match item["kind"].as_str()? {
        "cluster" => {
            let owner = fleet.label(item["by"].as_str()?);
            let progress = ui_format!("{} / {} valid", item["succeeded"], item["total"]);
            return Some((
                id.to_owned(),
                format!(
                    "{} · {mission} · @{owner} · {progress}",
                    ui_text!("Cluster job")
                ),
                picker::Action::Cluster(item["ref"].clone()),
            ));
        }
        "matrix" => (
            ui_text!("Matrix"),
            ui_format!("{} / {} valid", item["completed"], item["tasks"]),
            picker::Action::Run(id.into()),
        ),
        "pipeline" => (
            ui_text!("Pipeline"),
            ui_format!("{} / {} stages", item["completed"], item["stages"]),
            picker::Action::Pipeline(id.into()),
        ),
        "task" => {
            let worker = item["device"].as_str()?;
            if !fleet.members.contains_key(worker) {
                return None;
            }
            (
                ui_text!("Task"),
                format!("@{}", fleet.label(worker)),
                picker::Action::Task(direct::Request::status(worker, mission, id)),
            )
        }
        _ => return None,
    };
    Some((
        format!("{label}{separator}{id}"),
        format!("{mission}   ·   {detail}"),
        action,
    ))
}

async fn inspect_cluster(dev: &Device, fleet: &Fleet, reference: &Value) -> Result<Answer> {
    let text = |key: &str| reference[key].as_str().context("missing job reference");
    let (mission, by, id) = (text("mission")?, text("by")?, text("id")?);
    let job = sundancer_runtime::control::local(
        dev.home(),
        "cluster.inspect",
        json!({"mission":mission,"by":by,"id":id,"limit":25}),
    )
    .await?;
    let mut lines = vec![
        format!("{mission}   ·   @{0}   ·   {id}", fleet.label(by)),
        ui_format!(
            "{}   ·   {} / {} valid   ·   {} pending",
            super::language::state(job["state"].as_str().unwrap_or_default()),
            job["succeeded"],
            job["total"],
            job["queued"]
        ),
        ui_format!("{} attempts", job["attempts"]),
    ];
    if let Some(reason) = job["waiting"].as_str() {
        let reason = match reason {
            "capacity" => ui_text!("worker capacity"),
            "quorum" => ui_text!("a voting majority"),
            "unsupported" => ui_text!("compatible worker"),
            "no_match" => ui_text!("matching worker"),
            "permission" => ui_text!("valid worker grant"),
            "inputs" => ui_text!("required inputs"),
            other => super::language::state(other),
        };
        lines.push(format!(
            "{}   ·   {reason}",
            super::language::state("waiting")
        ));
    }
    if job["artifact_count"].as_u64().is_some_and(|n| n > 0) {
        lines.push(ui_format!(
            "{} / {} files saved here   ·   {} pending collection",
            job["collected_count"],
            job["artifact_count"],
            job["pending_collection_count"]
        ));
    }
    for row in job["samples"].as_array().into_iter().flatten() {
        let device = row["attempts"]
            .as_array()
            .and_then(|a| a.last())
            .and_then(|a| a["device"].as_str());
        let target = device.map_or_else(String::new, |d| format!("   ·   @{}", fleet.label(d)));
        let state = super::language::state(row["state"].as_str().unwrap_or_default());
        lines.push(format!("#{}   {state}{target}", row["index"]));
    }
    let offset = job["next_offset"]
        .as_u64()
        .map_or_else(String::new, |n| format!(" --offset {n}"));
    let owner = if by == fleet.local {
        String::new()
    } else {
        format!(" --by {by}")
    };
    lines.push(format!(
        "sundancer cluster inspect {id} --mission {mission}{owner}{offset}"
    ));
    Ok(Answer::Page(ui_text!("Cluster job").into(), lines))
}

async fn history(dev: &Device, fleet: &Fleet, mission: Option<&str>) -> Result<Answer> {
    let feed = activity::recent(dev, mission, 50).await?;
    let mut menu = picker::Picker::new(ui_text!("Activity   /   newest first"));
    let mut count = 0;
    for item in feed["items"].as_array().into_iter().flatten() {
        let state = super::language::state(item["state"].as_str().unwrap_or_default());
        let Some((title, detail, action)) = activity_row(item, fleet, "   ·   ") else {
            continue;
        };
        menu.add(title, detail, state, action);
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
            ui_text!("Direct history unavailable"),
            "offline",
            picker::Action::Details(
                ui_text!("Unavailable"),
                vec![
                    id.to_string(),
                    ui_text!("Check /doctor or /route and reopen /activity.").into(),
                ],
            ),
        );
        count += 1;
    }
    if count == 0 {
        return Ok(Answer::Page(
            ui_text!("Activity").into(),
            vec![ui_text!("No matching work yet.").into()],
        ));
    }
    Ok(Answer::Picker(menu))
}

pub(super) fn blocked(preview: &Value) -> Option<&'static str> {
    match preview["budget"]["status"].as_str() {
        Some("insufficient") => Some(ui_text!("Insufficient grant budget")),
        Some("incompatible") => Some(ui_text!("No compatible grant for pinned inputs")),
        _ => None,
    }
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
    let attempts = if tasks == 1 {
        ui_text!("1 task attempt").to_owned()
    } else {
        ui_format!("{} task attempts", tasks)
    };
    let analysts = if calls == 1 {
        ui_text!("1 agent call").to_owned()
    } else {
        ui_format!("{} agent calls", calls)
    };
    let mut lines = vec![
        ui_format!(
            "{}   ·   {} stages   ·   {} at once",
            spec.mission,
            spec.stages.len(),
            spec.parallelism
        ),
        ui_format!("At most {} and {}.", attempts, analysts),
        ui_format!(
            "Grant coverage   {} / {} first attempts",
            preview["budget"]["matched"],
            preview["budget"]["required"]
        ),
    ];
    match preview["budget"]["status"].as_str() {
        Some("insufficient") => {
            lines.push(ui_text!("Insufficient grant budget").into());
            lines.push(ui_format!("At least {} more uses needed. Nothing started. Check /grants and request access or change targets.",preview["budget"]["shortfall"]));
        }
        Some("incompatible") => {
            lines.push(ui_text!("No compatible grant for pinned inputs").into());
        }
        Some("unconfirmed") => {
            lines.push(ui_text!("Some targets are unconfirmed. Check their status below.").into())
        }
        _ => {}
    }
    if tasks > 0 {
        lines.push(
            ui_text!("Native tasks have no sandbox. Retries can use any listed target.").into(),
        );
    }
    if calls > 0 {
        lines.push(ui_text!("Agent calls may cost money. Questions, dependency metrics, benchmark measurements and prior answers go to the listed agents.").into());
    }
    for s in &spec.stages {
        lines.push(String::new());
        let deps = if s.needs.is_empty() {
            ui_text!("ready").into()
        } else {
            ui_format!("after {}", s.needs.join(", "))
        };
        lines.push(ui_format!(
            "{}   ·   {deps}   ·   at most {}",
            s.id,
            if s.max_attempts == 1 {
                ui_text!("1 attempt").to_owned()
            } else {
                ui_format!("{} attempts", s.max_attempts)
            },
            deps = deps,
        ));
        let preferred = &preview["stages"][&s.id]["preferred"];
        if let (Some(device), Some(grant)) =
            (preferred["device"].as_str(), preferred["grant"].as_str())
        {
            lines.push(ui_format!(
                "Preferred   @{}   ·   grant {}",
                fleet.label(device),
                grant
            ));
        }
        if let Some(a) = &s.analysis {
            lines.push(ui_format!(
                "Question   {}   ·   {}s",
                a.question,
                a.timeout_secs
            ));
        } else {
            lines.push(ui_format!(
                "Arguments   {}   ·   Collect {}",
                json!(s.args),
                json!(s.expect)
            ));
            for input in &s.inputs {
                lines.push(format!(
                    "{} / {}  →  $SUNDANCER_INPUT_DIR/{}",
                    input.from, input.artifact, input.alias
                ));
            }
            if let Some(d) = &s.digest {
                lines.push(ui_format!("Required SHA-256   {d}", d = d,));
            }
        }
        let mut r = json!(s.requires);
        r.as_object_mut().unwrap().retain(|_, v| !v.is_null());
        if r != json!({}) {
            lines.push(ui_format!("Requires   {r}", r = r,));
        }
        for t in &s.targets {
            lines.push(ui_format!(
                "@{}   {}   ·   grant {}",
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
        lines.push(ui_text!("Cancellation requested").into());
    }
    if p["controller_active"] == false
        && matches!(p["state"].as_str(), Some("pending" | "waiting" | "running"))
    {
        lines.push(ui_format!(
            "Controller stopped   ·   /pipeline resume {id}",
            id = id,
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
                t["agent"].as_str().unwrap_or(ui_text!("Task")),
                fleet.label(t["device"].as_str().unwrap_or_default()),
                super::language::state(a["state"].as_str().unwrap_or_default()),
                a["id"].as_str().unwrap_or_default()
            ));
            let receipt = &a["receipt"];
            if let Some(answer) = receipt["answer"]["summary"].as_str() {
                lines.push(ui_format!("  Answer   {answer}", answer = answer,));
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
                        f["size"],
                        id = id,
                        name = name,
                        output = output,
                    ));
                }
            }
        }
    }
    Ok(lines)
}
