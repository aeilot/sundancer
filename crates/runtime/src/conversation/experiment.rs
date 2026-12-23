//! Bind the master's proposed aliases to the exact observed memberships.
//! A proposal is inert. Only the operator can turn it into a source review.
use super::{Conversation, Turn};
use crate::{
    design,
    review::{Dispatch, Limits, Recipe},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use sundancer_beacon::Device;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Distribution {
    Each,
    Split,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Experiment {
    requested_count: usize,
    devices: Vec<String>,
    distribution: Distribution,
    script: Program,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Program {
    Script(design::Proposal),
    Command(Command),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Command {
    summary: String,
    argv: Vec<String>,
}

pub(super) fn schema() -> Value {
    json!({"type":"object","additionalProperties":false,
    "required":["requested_count","devices","distribution","script"],
    "properties":{
        "requested_count":{"type":"integer"},
        "devices":{"type":"array","items":{"type":"string"}},
        "distribution":{"type":"string","enum":["each","split"]},
        "script":{"anyOf":[design::schema(), {"type":"object","additionalProperties":false,
        "required":["summary","argv"], "properties":{"summary":{"type":"string"},
        "argv":{"type":"array","items":{"type":"string"}}}}]}
    }})
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Draft {
    pub id: String,
    pub targets: Vec<(String, u64)>,
    pub distribution: Distribution,
    pub summary: String,
    pub recipe: Recipe,
}

impl Experiment {
    pub(super) fn bind(
        self,
        dev: &Device,
        turn: &Turn,
        labels: &BTreeMap<String, String>,
        devices: &[Value],
        selected: &[String],
    ) -> Result<Draft> {
        let (recipe, summary) = match self.script {
            Program::Script(s) => s.unpack()?,
            Program::Command(cmd) => {
                ensure!(
                    (1..=1024).contains(&cmd.summary.len())
                        && cmd.summary.chars().all(crate::review::printable),
                    "invalid command summary"
                );
                (Recipe::command(cmd.argv)?, cmd.summary)
            }
        };
        let n = self.devices.len();
        ensure!(
            (1..=16).contains(&n) && self.requested_count == n,
            "requested device count is unavailable. Ask the master to clarify the selection"
        );
        let mut targets = vec![];
        let mut ids = BTreeSet::new();
        for name in self.devices {
            let mut matches = labels.iter().filter(|(_, label)| **label == name);
            let (id, _) = matches.next().context("unknown proposed device")?;
            ensure!(
                matches.next().is_none() && ids.insert(id.clone()),
                "ambiguous or duplicate proposed device"
            );
            ensure!(
                devices.iter().any(|d| d["name"] == name
                    && d["online"] == true
                    && d["script_review"] == true
                    && (recipe.language != "command" || d["fixed_command"] == true)),
                "@{name} cannot review scripts right now"
            );
            targets.push((id.clone(), dev.member(id)?));
        }
        check_selection(&ids, selected)?;
        let samples = recipe.samples()?;
        match self.distribution {
            Distribution::Split => ensure!(
                n >= 2 && recipe.params.len() == 1 && recipe.repeats == 1 && samples == n,
                "a split must assign one distinct argument to every device"
            ),
            Distribution::Each => ensure!(samples * n <= 1024, "proposal exceeds 1024 samples"),
        }
        Ok(Draft {
            id: format!("p-{}", &turn.id[2..18]),
            targets,
            distribution: self.distribution,
            summary,
            recipe,
        })
    }
}

pub(super) fn check_selection(ids: &BTreeSet<String>, selected: &[String]) -> Result<()> {
    ensure!(
        selected.is_empty()
            || (ids.len() == selected.len() && selected.iter().all(|id| ids.contains(id))),
        "the plan does not cover the exact requested devices. No work started"
    );
    Ok(())
}

impl Draft {
    /// The controller binds the budget and identity, never the model.
    pub fn prepare(&self, dev: &Device, turn: &Turn) -> Result<Dispatch> {
        self.prepare_on(dev, turn, None)
    }

    pub fn prepare_on(
        &self,
        dev: &Device,
        turn: &Turn,
        target: Option<crate::execution::Target>,
    ) -> Result<Dispatch> {
        ensure!(
            turn.state == "review" && turn.plan.is_none(),
            "this draft is no longer pending"
        );
        let mut devices = Vec::new();
        for (id, rev) in &self.targets {
            ensure!(
                dev.member(id)? == *rev,
                "device membership changed, request a new draft"
            );
            devices.push(id.clone());
        }
        let mut limits = Limits::new(
            if self.recipe.language == "command" {
                60
            } else {
                86400
            },
            1,
        );
        limits.id = self.id.clone();
        limits.local_execution = target;
        let prepare = match self.distribution {
            Distribution::Split => Dispatch::split,
            Distribution::Each => Dispatch::prepare,
        };
        let mut dispatch = prepare(
            dev,
            self.recipe.clone(),
            turn.mission.clone(),
            devices,
            limits,
        )?;
        dispatch.delivery.origin = Some(turn.id.clone());
        Ok(dispatch)
    }
}

impl Conversation {
    /// The outbox and grants have a separate durable store. An interruption
    /// between the two writes is recoverable by the immutable request ID.
    pub fn share_draft(dev: &Device, dispatch: Dispatch) -> Result<crate::review::Delivery> {
        let d = &dispatch.delivery;
        let Some(origin) = d.origin.as_deref() else {
            return dispatch.confirm(dev);
        };
        let db = Self::open(dev.home(), &d.offer.mission)?;
        let _lock = db.lease()?;
        let turn = db.get(origin)?;
        let draft = turn.experiment.as_ref().context("draft missing")?;
        let target = dispatch
            .local
            .as_ref()
            .and_then(|grant| grant.details().execution.clone());
        let expected = draft.prepare_on(dev, &turn, target)?.delivery;
        ensure!(
            expected.offer.id == d.offer.id
                && expected.offer.recipe == d.offer.recipe
                && expected.offer.mission == d.offer.mission
                && expected.mission_chat == d.mission_chat
                && expected.targets == d.targets
                && expected.partitions == d.partitions
                && expected.offer.max_runs == d.offer.max_runs
                && expected.offer.timeout_secs == d.offer.timeout_secs,
            "review differs from the proposed script"
        );
        let delivery = dispatch.confirm(dev)?;
        if draft.distribution == Distribution::Each {
            // Keep the approved matrix's question and summary available for
            // explicit /followup. Do not copy the transcript or read files.
            crate::matrix::Runs::open(dev.home())?.db().execute(
                "INSERT OR IGNORE INTO analyses VALUES(?1,0,?2,?3,?4,NULL,'completed',NULL,?5,?6)",
                rusqlite::params![
                    format!("design-{}", turn.id),
                    draft.id,
                    turn.question,
                    turn.agent,
                    json!({"summary":draft.summary}).to_string(),
                    turn.created_ms
                ],
            )?;
        }
        db.mark_shared(&turn.id)?;
        Ok(delivery)
    }
}
