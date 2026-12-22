//! A durable graph of granted tasks and explicitly budgeted analysis turns.
//! Each stage has a finite, operator-supplied candidate set. The controller
//! records a placement before the first RPC and never speculates after a
//! lost acknowledgement. Workers retain final authority over every start.
mod bindings;
mod drive;
mod execute;
mod schedule;
mod store;

pub use drive::drive;
pub use schedule::{preflight, preview};
pub use store::Pipelines;

use crate::{plan, review::printable, valid_id, valid_name};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use sundancer_beacon::{Device, now_ms};

pub const MAX_STAGES: usize = 32;
pub const MAX_ATTEMPTS: usize = 64;
pub const MAX_CANDIDATES: usize = 8;
const MAX_DEPTH: usize = 12;

fn one() -> usize {
    1
}
fn two() -> usize {
    2
}
fn default_timeout() -> u64 {
    120
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub id: String,
    pub mission: String,
    #[serde(default = "two")]
    pub parallelism: usize,
    pub stages: Vec<Stage>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stage {
    pub id: String,
    #[serde(default)]
    pub needs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<Input>,
    pub targets: Vec<Target>,
    #[serde(default)]
    pub requires: Requirements,
    #[serde(default = "one")]
    pub max_attempts: usize,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub expect: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
    /// An analysis stage is a different operation. It never submits a script.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub analysis: Option<Analysis>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub from: String,
    pub artifact: String,
    #[serde(rename = "as")]
    pub alias: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Analysis {
    pub question: String,
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub device: String,
    pub grant: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Requirements {
    /// Exact, already authorized Strata manifest. This never transfers files.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
    pub os: Option<String>,
    pub arch: Option<String>,
    pub min_cpus: Option<u32>,
    pub min_memory_mib: Option<u64>,
    pub gpu: Option<String>,
    pub runtime: Option<String>,
    pub max_load_per_cpu: Option<f64>,
}

impl Spec {
    pub fn has_agents(&self) -> bool {
        self.stages.iter().any(|s| s.analysis.is_some())
    }

    pub fn validate(&self, dev: &Device) -> Result<()> {
        ensure!(
            valid_id(&self.id) && valid_id(&self.mission),
            "invalid pipeline or mission ID"
        );
        ensure!(
            (1..=8).contains(&self.parallelism),
            "parallelism must be 1–8"
        );
        ensure!(
            (1..=MAX_STAGES).contains(&self.stages.len()),
            "choose 1–{MAX_STAGES} stages"
        );
        ensure!(
            !plan::replicated(dev, &self.mission)?,
            "replicated missions require committed matrix assignments"
        );
        let roster = dev.roster()?;
        dev.member(&dev.id().to_string())?;
        let mut ids = BTreeSet::new();
        let mut attempts = 0;
        for stage in &self.stages {
            ensure!(
                valid_id(&stage.id) && ids.insert(&stage.id),
                "invalid or duplicate stage ID"
            );
            ensure!(
                (1..=3).contains(&stage.max_attempts),
                "max_attempts must be 1–3"
            );
            attempts += stage.max_attempts;
            ensure!(
                (1..=MAX_CANDIDATES).contains(&stage.targets.len()),
                "choose 1–{MAX_CANDIDATES} targets per stage"
            );
            let mut unique = BTreeSet::new();
            for t in &stage.targets {
                ensure!(
                    roster.members.contains_key(&t.device),
                    "unpaired target in {}",
                    stage.id
                );
                ensure!(
                    valid_id(&t.grant) && unique.insert((&t.device, &t.grant)),
                    "invalid or duplicate grant in {}",
                    stage.id
                );
                ensure!(
                    match (&stage.analysis, t.agent.as_deref()) {
                        (None, None) => true,
                        (Some(_), Some(agent)) =>
                            sundancer_pilot::DELEGATES.contains(&agent)
                                || (t.device == dev.id().to_string()
                                    && sundancer_pilot::LOCAL_AGENTS.contains(&agent)),
                        _ => false,
                    },
                    "analysis targets need an agent, script targets cannot specify one"
                );
            }
            let r = &stage.requires;
            ensure!(
                r.snapshot.as_deref().is_none_or(crate::strata::valid_id)
                    && r.os.as_deref().is_none_or(valid_id)
                    && r.arch.as_deref().is_none_or(valid_id)
                    && r.min_cpus != Some(0)
                    && r.min_memory_mib != Some(0)
                    && r.max_load_per_cpu.is_none_or(|n| n.is_finite() && n >= 0.)
                    && matches!(
                        r.gpu.as_deref(),
                        None | Some("any" | "apple" | "nvidia" | "amd" | "intel")
                    )
                    && matches!(
                        r.runtime.as_deref(),
                        None | Some("python" | "sh" | "node" | "ruby" | "bash" | "cargo" | "rustc")
                    ),
                "invalid resource requirement in {}",
                stage.id
            );
            if let Some(analysis) = &stage.analysis {
                ensure!(
                    stage.args.is_empty()
                        && stage.expect.is_empty()
                        && stage.digest.is_none()
                        && stage.requires.snapshot.is_none()
                        && (!stage.needs.is_empty()
                            || stage
                                .targets
                                .iter()
                                .all(|t| t.device == dev.id().to_string())),
                    "remote analysis needs prior stages. Analysis accepts no task arguments, snapshots, digests or output paths"
                );
                ensure!(
                    !analysis.question.trim().is_empty()
                        && analysis.question.len() <= 4096
                        && analysis.question.chars().all(printable)
                        && (1..=crate::delegation::MAX_SECONDS).contains(&analysis.timeout_secs),
                    "invalid analysis question or timeout"
                );
            } else {
                ensure!(
                    stage.args.len() <= 32
                        && stage
                            .args
                            .iter()
                            .all(|a| a.len() <= crate::MAX_ARG && a.chars().all(printable)),
                    "invalid task arguments"
                );
                let mut names = BTreeSet::new();
                ensure!(
                    stage.expect.len() <= 16
                        && stage
                            .expect
                            .iter()
                            .all(|n| valid_name(n) && names.insert(n.to_ascii_lowercase())),
                    "invalid or duplicate output"
                );
                ensure!(
                    stage
                        .digest
                        .as_ref()
                        .is_none_or(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit())),
                    "invalid script digest"
                );
            }
        }
        ensure!(
            attempts <= MAX_ATTEMPTS,
            "pipeline exceeds {MAX_ATTEMPTS} attempts"
        );
        for stage in &self.stages {
            let mut deps = BTreeSet::new();
            ensure!(
                stage
                    .needs
                    .iter()
                    .all(|id| ids.contains(id) && deps.insert(id)),
                "missing or duplicate dependency in {}",
                stage.id
            );
        }
        bindings::validate(self)?;
        // Iterate in waves so depth is independent of the order in the file.
        let mut done = BTreeSet::new();
        for _ in 0..MAX_DEPTH {
            let wave: Vec<_> = self
                .stages
                .iter()
                .filter(|s| s.needs.iter().all(|n| done.contains(n)))
                .map(|s| &s.id)
                .collect();
            done.extend(wave);
            if done.len() == ids.len() {
                return Ok(());
            }
        }
        anyhow::bail!("cycle or graph deeper than {MAX_DEPTH} stages")
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    #[default]
    Pending,
    Waiting,
    Running,
    Succeeded,
    Failed,
    Skipped,
    Cancelled,
    NeedsReview,
}

impl Phase {
    pub fn terminal(self) -> bool {
        !matches!(self, Self::Pending | Self::Waiting | Self::Running)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Progress {
    pub state: Phase,
    pub reason: String,
    pub candidates: Vec<schedule::Candidate>,
    pub attempts: Vec<Attempt>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Attempt {
    /// Also the direct task ID or delegated call ID used for recovery.
    pub id: String,
    pub target: Target,
    pub reason: String,
    pub created_ms: i64,
    pub state: String,
    pub program_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bound_inputs: Vec<crate::inputs::Binding>,
    pub receipt: Option<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pipeline {
    pub spec: Spec,
    pub stages: BTreeMap<String, Progress>,
    pub created_ms: i64,
    pub updated_ms: i64,
    pub state: Phase,
}

impl Pipeline {
    fn new(spec: Spec) -> Self {
        let stages = spec
            .stages
            .iter()
            .map(|s| (s.id.clone(), Progress::default()))
            .collect();
        let now = now_ms();
        Self {
            spec,
            stages,
            created_ms: now,
            updated_ms: now,
            state: Phase::Pending,
        }
    }

    fn aggregate(&self) -> Phase {
        let has = |phase| self.stages.values().any(|p| p.state == phase);
        if has(Phase::Running) {
            Phase::Running
        } else if has(Phase::Waiting) {
            Phase::Waiting
        } else if has(Phase::Pending) {
            Phase::Pending
        } else if has(Phase::NeedsReview) {
            Phase::NeedsReview
        } else if has(Phase::Failed) {
            Phase::Failed
        } else if has(Phase::Cancelled) {
            Phase::Cancelled
        } else {
            Phase::Succeeded
        }
    }
}
