//! One private conversation per mission. The master can propose a graph using
//! indices from a live catalog, but only an operator can start it. Conversation
//! history is local to this controller and never inherited by child agents.
mod attachments;
pub use attachments::Attachments;
mod catalog;
pub mod coding;
mod experiment;
pub use experiment::{Distribution, Draft};
mod store;
mod team;
mod workspace;
use crate::{
    analysis::{self, Decision, Request},
    pipeline::{Analysis, Spec, Stage},
    review::printable,
};
use anyhow::{Context, Result, ensure};
pub use catalog::{AnalystGrant, offers};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Duration};
pub use store::{Conversation, ThreadSummary, Turn};
use sundancer_beacon::Device;
pub use workspace::{Trust, Workspace};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Chat,
    #[default]
    Plan,
    Design,
    Team,
    /// Coordinate one coding workspace selected in the terminal.
    Code,
}

/// Locate the same explicit agent, model and device selectors in a terminal
/// or CLI prompt. Offsets are UTF-8 byte positions in the original question.
/// A selector may touch Han text or punctuation. Skip embedded email addresses.
pub fn selectors(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let id = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    text.match_indices('@').filter_map(move |(offset, _)| {
        if text[..offset].ends_with(id) {
            return None;
        }
        let tail = &text[offset + 1..];
        let mut len = tail.find(|c| !id(c)).unwrap_or(tail.len());
        if len == 0 {
            return None;
        }
        if tail[len..].starts_with([':', '/']) {
            let suffix = &tail[len..];
            len += suffix
                .find(|c| !id(c) && !".:/+[]".contains(c))
                .unwrap_or(suffix.len());
        }
        Some((offset, &text[offset..offset + len + 1]))
    })
}

/// A caller chooses these constraints before inference. Only the local
/// terminal can attach an explicitly trusted directory.
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub mode: Mode,
    pub model: Option<String>,
    pub effort: Option<sundancer_pilot::Effort>,
    pub allow_agents: bool,
    pub request: Option<String>,
    pub selected: Vec<String>,
    pub workspace: Option<Workspace>,
    pub coding: Option<coding::Scope>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    #[serde(default)]
    request_device: String,
    answer: String,
    #[serde(default)]
    stages: Vec<Step>,
    experiment: Option<experiment::Experiment>,
    team: Option<team::Draft>,
    coding: Option<coding::Coding>,
    #[serde(default)]
    reads: Vec<workspace::ReadRequest>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    needs: Vec<usize>,
    choices: Vec<usize>,
    args: Vec<String>,
    expect: Vec<String>,
    question: String,
}

pub(crate) fn valid(value: &Value) -> bool {
    serde_json::from_value::<Proposal>(value.clone()).is_ok_and(|p| {
        (1..=8192).contains(&p.answer.trim().len())
            && p.answer.chars().all(|c| printable(c) || c == '\n')
            && p.stages.len() <= 12
            && p.reads.len() <= 4
            && p.coding.as_ref().is_none_or(coding::Coding::valid)
            && [
                !p.stages.is_empty(),
                p.experiment.is_some(),
                p.team.is_some(),
                p.coding.as_ref().is_some_and(|c| !c.is_empty()),
                !p.reads.is_empty(),
                !p.request_device.is_empty(),
            ]
            .into_iter()
            .filter(|b| *b)
            .count()
                <= 1
    })
}

pub(crate) fn schema(context: &Value) -> Value {
    let strings = json!({"type":"array","items":{"type":"string"}});
    let indices = json!({"type":"array","items":{"type":"integer"}});
    let mut out = json!({"type":"object","additionalProperties":false,"required":["answer","stages","request_device"],
    "properties":{"request_device":{"type":"string"},"answer":{"type":"string"},"stages":{"type":"array","items":{
      "type":"object","additionalProperties":false,
      "required":["needs","choices","args","expect","question"],
      "properties":{"needs":indices,"choices":indices,"args":strings,"expect":strings,
        "question":{"type":"string"}}
    }}}});
    let fields = out["properties"].as_object_mut().unwrap();
    if context["mode"] != "plan" {
        fields.remove("stages");
        fields.remove("request_device");
    }
    if context["mode"] == "team" {
        fields.insert("team".into(), team::schema());
    } else if context["mode"] == "code" {
        fields.insert("coding".into(), coding::schema());
    } else if context["mode"] != "chat" {
        fields.insert(
            "experiment".into(),
            json!({"anyOf":[experiment::schema(),{"type":"null"}]}),
        );
    }
    if context["reads_remaining"].as_u64().unwrap_or_default() > 0 {
        fields.insert(
            "reads".into(),
            json!({"type":"array","items":{
            "type":"object","additionalProperties":false,
            "properties":{"path":{"type":"string"},"first_line":{"type":"integer"}},
            "required":["path","first_line"]}}),
        );
    }
    let required: Vec<_> = fields.keys().cloned().collect();
    out["required"] = json!(required);
    out
}

pub(crate) fn prompt(question: &str, context: &Value) -> String {
    format!(
        "{}\nRecord (JSON): {context}\nCurrent user request (JSON): {}",
        include_str!("instructions.txt"),
        json!(question)
    )
}

fn build(
    dev: &Device,
    turn: &Turn,
    proposal: Proposal,
    choices: &[catalog::Choice],
) -> Result<Option<Spec>> {
    if proposal.stages.is_empty() {
        return Ok(None);
    }
    let mut stages = Vec::new();
    let mut used = BTreeMap::new();
    for (i, step) in proposal.stages.into_iter().enumerate() {
        ensure!(
            step.needs.iter().all(|n| *n < i),
            "only earlier stages can supply context"
        );
        let mut digest = None;
        let mut requires = crate::pipeline::Requirements::default();
        let mut targets = Vec::new();
        for index in step.choices.iter().copied() {
            let selected = choices.get(index).context("unknown catalog choice")?;
            ensure!(
                selected.target.agent.is_some() != step.question.is_empty(),
                "wrong operation for this grant"
            );
            if let Some(g) = &selected.program {
                ensure!(
                    g.admits(&step.args) && step.expect.iter().all(|n| g.outputs.contains(n)),
                    "proposed arguments or files exceed the grant"
                );
                ensure!(
                    digest.as_ref().is_none_or(|d| d == &g.digest),
                    "alternative scripts differ"
                );
                ensure!(
                    digest.is_none() || g.snapshot == requires.snapshot,
                    "alternative script inputs differ"
                );
                requires.snapshot = g.snapshot.clone();
                digest = Some(g.digest.clone());
            }
            if step.choices.len() == 1 {
                let count = used.entry(index).or_insert(0u32);
                *count += 1;
                ensure!(
                    selected.remaining.is_none_or(|n| *count <= n),
                    "proposed work exceeds remaining grant budget"
                );
            }
            targets.push(selected.target.clone());
        }
        stages.push(Stage {
            inputs: Vec::new(),
            id: format!("step-{}", i + 1),
            needs: step
                .needs
                .iter()
                .map(|n| format!("step-{}", n + 1))
                .collect(),
            targets,
            requires,
            max_attempts: 1,
            args: step.args,
            expect: step.expect,
            digest,
            analysis: (!step.question.is_empty()).then_some(Analysis {
                question: step.question,
                timeout_secs: 120,
            }),
        });
    }
    let spec = Spec {
        id: turn.id.clone(),
        mission: turn.mission.clone(),
        parallelism: 2,
        stages,
    };
    spec.validate(dev)?;
    Ok(Some(spec))
}

/// A turn has a durable ID before inference. A retry with the same request
/// key only reads that turn, including when the original caller was lost.
pub async fn ask(
    dev: &Device,
    mission: &str,
    labels: &BTreeMap<String, String>,
    question: String,
    agent: &str,
    allow_agents: bool,
    request: Option<&str>,
) -> Result<Turn> {
    let model = sundancer_pilot::Adapter::configured(dev.home(), agent)?.model;
    submit(
        dev,
        mission,
        labels,
        question,
        agent,
        Options {
            allow_agents,
            model,
            request: request.map(str::to_owned),
            ..Default::default()
        },
    )
    .await
}

/// One user submission, with at most two additional read-only exchanges
/// when the operator has explicitly enabled workspace access.
pub async fn submit(
    dev: &Device,
    mission: &str,
    labels: &BTreeMap<String, String>,
    question: String,
    agent: &str,
    options: Options,
) -> Result<Turn> {
    submit_attached(
        dev,
        mission,
        labels,
        question,
        agent,
        options,
        &Attachments::default(),
    )
    .await
}

/// Send only the pinned files selected by the operator for this turn.
pub async fn submit_attached(
    dev: &Device,
    mission: &str,
    labels: &BTreeMap<String, String>,
    question: String,
    agent: &str,
    options: Options,
    files: &Attachments,
) -> Result<Turn> {
    ensure!(
        sundancer_pilot::LOCAL_AGENTS.contains(&agent),
        "select a local master agent"
    );
    ensure!(
        !question.trim().is_empty()
            && question.len() <= 4096
            && question.chars().all(|c| printable(c) || c == '\n')
            && !question.contains("sd1."),
        "enter a question of up to 4096 bytes without invitations"
    );
    if let Some(effort) = options.effort {
        sundancer_pilot::Effort::parse(agent, effort.as_str())?;
    }
    if options.mode == Mode::Team {
        ensure!(
            options.allow_agents,
            "team proposals require --allow-agents"
        );
        ensure!(
            options.workspace.is_none() && files.is_empty(),
            "team proposals cannot inspect a workspace"
        );
    }
    ensure!(
        (options.mode == Mode::Code) == options.coding.is_some(),
        "select a coding workspace in the terminal first"
    );
    let db = Conversation::open(dev.home(), mission)?;
    let _lease = db.lease()?;
    if let Some(key) = &options.request {
        ensure!(crate::valid_id(key), "invalid request key");
        if let Some(previous) = db.find(key)? {
            ensure!(
                previous.question == question
                    && previous.agent == agent
                    && previous.allow_agents == options.allow_agents
                    && previous.mode == options.mode
                    && previous.model == options.model
                    && previous.effort == options.effort
                    && previous
                        .reads
                        .iter()
                        .filter(|r| r.starts_with("run://") || r.starts_with("share://"))
                        .eq(files.labels().iter()),
                "request key was already used for another question"
            );
            return Ok(previous);
        }
    }
    if let Some(workspace) = &options.workspace {
        workspace.check(dev.home())?;
    }
    let attached = files.read(dev, labels).await?;
    let (mut turn, key) = db.begin(agent, question, &options)?;
    turn.reads = files.labels();
    let result = answer(dev, &db, labels, &mut turn, options, attached).await;
    if let Err(error) = &result {
        turn.state = "failed".into();
        if let Some(failure) = error.downcast_ref::<analysis::AgentFailure>() {
            turn.answer = failure.hint().into();
            turn.decision = json!(failure.decision);
            turn.decisions.push(failure.decision.clone());
        } else {
            turn.answer =
                "No valid answer or plan. No work started. Check /usage and the available grants."
                    .into();
        }
        turn.experiment = None;
        turn.plan = None;
        turn.coding = None;
    }
    db.finish(&turn, &key)?;
    result?;
    Ok(turn)
}

// An inspection can use three decisions. Keep every receipt but do not
// publish a partial or overflowing total as a complete token count.
fn combine_usage(previous: &Value, next: &Value, first: bool) -> Value {
    let add = || -> Option<sundancer_pilot::Usage> {
        use sundancer_pilot::Usage;
        let a: Usage = if first {
            Usage::default()
        } else {
            serde_json::from_value(previous.clone()).ok()?
        };
        let b: Usage = serde_json::from_value(next.clone()).ok()?;
        let usage = Usage {
            input: a.input.checked_add(b.input)?,
            output: a.output.checked_add(b.output)?,
            cached_input: a.cached_input.checked_add(b.cached_input)?,
            cache_write: a.cache_write.checked_add(b.cache_write)?,
        };
        usage
            .input
            .checked_add(usage.output)?
            .checked_add(usage.cached_input)?
            .checked_add(usage.cache_write)?;
        Some(usage)
    };
    json!(add())
}

async fn answer(
    dev: &Device,
    db: &Conversation,
    labels: &BTreeMap<String, String>,
    turn: &mut Turn,
    options: Options,
    attached: Vec<Value>,
) -> Result<()> {
    let mission = turn.mission.as_str();
    let members = dev.roster()?.members;
    let selected: Vec<_> = options
        .selected
        .iter()
        .map(|id| labels.get(id).context("unknown device"))
        .collect::<Result<_>>()?;
    ensure!(selected.len() <= 16, "select at most 16 devices");
    let (devices, mut choices) = catalog::collect(dev, mission, labels, &options).await?;
    let mut context = db.context(labels)?;
    if !attached.is_empty() {
        context["attachments"] = Value::Array(attached);
    }
    let group = if options.mode == Mode::Team {
        let group = team::Group::select(
            &dev.id().to_string(),
            &turn.agent,
            &turn.question,
            &options,
            &mut choices,
        )?;
        context["team"] = group.context();
        Some(group)
    } else {
        None
    };
    if let Some(scope) = &options.coding {
        // Coding uses its own approval. Script and analysis grants from this
        // mission are neither offered nor usable here.
        choices.clear();
        context["coding_workspace"] = scope.context.clone();
    }
    context["mode"] = json!(options.mode);
    context["devices"] = json!(devices);
    context["controller"] = json!(labels.get(&dev.id().to_string()));
    context["selected_devices"] = json!(selected);
    context["recent_matrices"] = json!(crate::activity::matrices(dev, Some(mission), 6)?);
    context["catalog"] = json!(
        choices
            .iter()
            .enumerate()
            .map(|(i, c)| c.brief(i, labels))
            .collect::<Vec<_>>()
    );
    let req = Request {
        run: turn.id.clone(),
        question: turn.question.clone(),
        agents: vec![turn.agent.clone()],
        results: None,
        timeout: Duration::from_secs(180),
    };
    let mut remaining = if options.workspace.is_some() { 2u8 } else { 0 };
    let mut data = vec![];
    let mut proposal = loop {
        if let Some(w) = &options.workspace {
            w.check(dev.home())?;
            context["reads_remaining"] = json!(remaining);
            context["workspace"] = json!(data);
        }
        let decision = analysis::decide(
            dev.home(),
            &dev.id().to_string(),
            &req,
            &context,
            Decision::Conversation {
                model: options.model.as_deref(),
                effort: options.effort,
            },
        )
        .await?;
        turn.decision = decision["analysis"].clone();
        turn.decisions.push(
            turn.decision
                .as_str()
                .context("missing decision receipt")?
                .into(),
        );
        turn.usage = combine_usage(
            &turn.usage,
            &decision["steps"][0]["usage"],
            turn.decisions.len() == 1,
        );
        let p: Proposal = serde_json::from_value(decision["output"].clone())?;
        if p.reads.is_empty() {
            break p;
        }
        ensure!(remaining > 0, "no further workspace reads authorized");
        remaining -= 1;
        let workspace = options.workspace.as_ref().context("workspace restricted")?;
        for read in p.reads {
            match workspace.read(&read) {
                Ok(item) => {
                    turn.reads.push(read.path);
                    data.push(item);
                }
                Err(_) => data.push(json!({"unavailable":true})),
            }
        }
        ensure!(
            serde_json::to_vec(&data)?.len() <= 96 * 1024,
            "workspace context too large"
        );
    };
    if matches!(options.mode, Mode::Chat | Mode::Code) {
        // Ignore unsolicited actions even when a provider does not enforce its schema.
        proposal.stages.clear();
        proposal.experiment = None;
        proposal.request_device.clear();
    }
    ensure!(
        options.mode != Mode::Design || proposal.stages.is_empty(),
        "design can only draft source"
    );
    if !proposal.request_device.is_empty() && options.mode == Mode::Plan {
        let name = &proposal.request_device;
        if devices
            .iter()
            .any(|d| d["name"] == *name && d["online"] == true)
        {
            turn.request_device = labels
                .iter()
                .find(|(id, label)| {
                    *label == name && (options.selected.is_empty() || options.selected.contains(id))
                })
                .map(|(id, _)| id.clone());
        }
    }
    turn.answer = proposal.answer.clone();
    if let (Mode::Code, Some(scope)) = (options.mode, &options.coding) {
        turn.coding = proposal
            .coding
            .take()
            .filter(|c| !c.is_empty())
            .map(|c| c.bind(labels, &options.selected, scope))
            .transpose()?;
    }
    if let Some(experiment) = proposal.experiment.take() {
        turn.experiment = Some(experiment.bind(dev, turn, labels, &devices, &options.selected)?);
    }
    if let Some(group) = group {
        ensure!(
            turn.experiment.is_none()
                && proposal.stages.is_empty()
                && proposal.request_device.is_empty(),
            "a team can only assign analysis questions"
        );
        if let Some(draft) = proposal.team {
            turn.plan = Some(group.bind(dev, turn, &choices, draft)?);
        }
    } else {
        ensure!(
            proposal.team.is_none(),
            "team assignments require team mode"
        );
        turn.plan = build(dev, turn, proposal, &choices)?;
    }
    if let Some(plan) = &turn.plan {
        let ids = plan
            .stages
            .iter()
            .flat_map(|s| s.targets.iter().map(|t| t.device.clone()))
            .collect();
        experiment::check_selection(&ids, &options.selected)?;
        // Alternatives alone do not guarantee participation. Require one
        // pinned stage on each explicitly requested endpoint.
        ensure!(
            options.selected.iter().all(|id| plan
                .stages
                .iter()
                .any(|s| s.targets.len() == 1 && &s.targets[0].device == id)),
            "the plan must assign work to each selected device"
        );
    }
    turn.state = if turn.plan.is_some() || turn.experiment.is_some() {
        ensure!(
            dev.roster()?.members == members,
            "membership changed while planning, ask again"
        );
        "review"
    } else {
        ensure!(
            turn.coding.is_none() || dev.roster()?.members == members,
            "membership changed while planning, ask again"
        );
        "answered"
    }
    .into();
    Ok(())
}
