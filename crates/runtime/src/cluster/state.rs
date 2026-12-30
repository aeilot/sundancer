//! Deterministic job transitions. No clock, network, filesystem or grant lookup
//! runs here. A local transaction and an applied Raft entry use the same code.
use super::*;
use crate::{Artifact, Refusal, valid_id, valid_name};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use sundancer_beacon::EndpointId;

pub const MAX_SAMPLES: usize = 1024;
pub const MAX_WORKERS: usize = 64;
const MAX_PARALLEL: usize = 32;
const MAX_ATTEMPTS: usize = 3;
const MAX_ARTIFACTS: usize = crate::ledger::MAX_ARTIFACTS;

fn one() -> usize {
    1
}
fn single() -> Vec<Vec<String>> {
    vec![vec![]]
}

/// Arguments for each sample follow the common positional arguments in program.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub program: crate::pool::Check,
    #[serde(default = "single")]
    pub samples: Vec<Vec<String>>,
    #[serde(default = "one")]
    pub max_parallel: usize,
    #[serde(default = "one")]
    pub max_attempts: usize,
    #[serde(default)]
    pub priority: i32,
    /// Empty means all current members, pinned once on first submission.
    #[serde(default)]
    pub workers: BTreeSet<String>,
    /// Additional voters who may inspect this job. Files need a worker ACL too.
    #[serde(default)]
    pub readers: BTreeSet<String>,
}

impl Spec {
    pub fn validate(&self) -> Result<()> {
        self.program.validate()?;
        ensure!(
            self.program.mission != crate::personal::MISSION,
            "personal commands cannot be scheduled"
        );
        ensure!(
            (1..=MAX_SAMPLES).contains(&self.samples.len()),
            "expected 1–{MAX_SAMPLES} samples"
        );
        ensure!(
            (1..=MAX_PARALLEL).contains(&self.max_parallel)
                && (1..=MAX_ATTEMPTS).contains(&self.max_attempts),
            "invalid concurrency or attempt limit"
        );
        ensure!(
            self.workers.len() <= MAX_WORKERS && self.readers.len() <= MAX_WORKERS,
            "too many workers or readers"
        );
        for id in self.workers.iter().chain(&self.readers) {
            ensure!(
                id.parse::<EndpointId>().is_ok(),
                "expected full endpoint ID"
            );
        }
        for extra in &self.samples {
            let mut args = self.program.args.clone();
            args.extend_from_slice(extra);
            crate::pipeline::validate_script(&args, &[], None)?;
        }
        ensure!(
            serde_json::to_vec(self)?.len() <= 128 * 1024,
            "job specification exceeds 128 KiB"
        );
        Ok(())
    }

    pub(super) fn sample(&self, index: usize) -> Result<crate::pool::Check> {
        let mut p = self.program.clone();
        p.args
            .extend_from_slice(self.samples.get(index).ok_or(Refusal("INVALID_ARGUMENT"))?);
        Ok(p)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub(crate) struct Key {
    pub mission: String,
    pub by: String,
    pub id: String,
}
impl Key {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            valid_id(&self.id) && valid_id(&self.mission) && self.by.parse::<EndpointId>().is_ok(),
            Refusal("INVALID_ARGUMENT")
        );
        Ok(())
    }
}

/// Only public scheduling metadata is replicated. The full spec stays with
/// the submitter and the workers to which it was explicitly provisioned.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Manifest {
    pub key: Key,
    pub digest: String,
    pub workers: BTreeSet<String>,
    pub voters: BTreeSet<String>,
    pub readers: BTreeSet<String>,
    /// Roster generation of the submitter and each additional reader.
    pub access: BTreeMap<String, u64>,
    pub count: usize,
    pub requires_snapshot: bool,
    pub max_parallel: usize,
    pub max_attempts: usize,
    pub priority: i32,
    pub created_ms: i64,
}

impl Manifest {
    pub fn validate(&self) -> Result<()> {
        self.key.validate()?;
        ensure!(
            !self.workers.is_empty()
                && self.key.mission != crate::personal::MISSION
                && self.workers.len() <= MAX_WORKERS
                && self.voters.len() <= MAX_WORKERS
                && self.readers.is_subset(&self.voters)
                && self.access.contains_key(&self.key.by)
                && self.readers.iter().all(|id| self.access.contains_key(id))
                && self.access.keys().all(|id| self.may_read(id))
                && (self.voters.is_empty() || self.voters.contains(&self.key.by))
                && self
                    .workers
                    .iter()
                    .chain(&self.voters)
                    .all(|id| id.parse::<EndpointId>().is_ok())
                && (1..=MAX_SAMPLES).contains(&self.count)
                && (1..=MAX_PARALLEL).contains(&self.max_parallel)
                && (1..=MAX_ATTEMPTS).contains(&self.max_attempts)
                && self.digest.len() == 64
                && self.digest.bytes().all(|c| c.is_ascii_hexdigit()),
            Refusal("INVALID_ARGUMENT")
        );
        Ok(())
    }

    pub fn attempt(&self, index: usize, number: usize) -> String {
        format!(
            "cl-{}-{}-{}",
            &fingerprint(&(&self.key, &self.digest))[..40],
            index,
            number
        )
    }

    pub fn may_read(&self, peer: &str) -> bool {
        self.key.by == peer || self.readers.contains(peer)
    }

    pub fn visible(&self, dev: &Device) -> bool {
        let me = dev.id().to_string();
        self.may_read(&me)
            && [&self.key.by, &me].into_iter().all(|id| {
                dev.member(id)
                    .is_ok_and(|revision| self.access.get(id) == Some(&revision))
            })
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Phase {
    Assigned,
    Accepted,
    Running,
    NeedsReview,
    Succeeded,
    Failed,
    Cancelled,
    Refused,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Issue {
    MissingOutput,
    InputsUnavailable,
    Permission,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Outcome {
    pub phase: Phase,
    pub exit_code: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<Issue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artifacts: Vec<Artifact>,
}
impl Outcome {
    pub fn phase(phase: Phase) -> Self {
        Self {
            phase,
            exit_code: None,
            issue: None,
            artifacts: vec![],
        }
    }
    pub fn active(&self) -> bool {
        matches!(
            self.phase,
            Phase::Assigned | Phase::Accepted | Phase::Running
        ) || self.phase == Phase::NeedsReview && self.issue != Some(Issue::MissingOutput)
    }
    pub fn valid(&self) -> bool {
        let valid_issue = match self.issue {
            Some(Issue::MissingOutput) => {
                self.phase == Phase::NeedsReview && self.exit_code == Some(0)
            }
            Some(Issue::InputsUnavailable | Issue::Permission) => self.phase == Phase::Refused,
            None => true,
        };
        let mut names = BTreeSet::new();
        valid_issue
            && self.artifacts.len() <= MAX_ARTIFACTS
            && (self.phase == Phase::Succeeded || self.artifacts.is_empty())
            && (self.phase != Phase::Succeeded || self.exit_code == Some(0))
            && self.artifacts.iter().all(|a| {
                valid_id(&a.artifact_id)
                    && valid_name(&a.name)
                    && names.insert(a.name.to_ascii_lowercase())
                    && a.digest.len() == 64
                    && a.digest.bytes().all(|c| c.is_ascii_hexdigit())
            })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Attempt {
    pub device: String,
    pub attempt: String,
    pub outcome: Outcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<Wait>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Job {
    pub manifest: Manifest,
    pub revision: u64,
    pub updated_ms: i64,
    pub last_turn: u64,
    pub cancel: bool,
    pub blocked: Option<Wait>,
    pub samples: Vec<Vec<Attempt>>,
}

/// Report the most actionable reason independent of reply order. A full
/// qualifying worker takes precedence over all the rejected candidates.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Wait {
    Unreachable,
    Unsupported,
    Permission,
    Inputs,
    NoMatch,
    Capacity,
    Quorum,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) enum Event {
    Assign {
        index: usize,
        device: String,
    },
    Observe {
        index: usize,
        attempt: String,
        outcome: Outcome,
    },
    Pending {
        index: usize,
        attempt: String,
        reason: Option<Wait>,
    },
    Wait(Option<Wait>),
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) enum Change {
    Submit(Manifest),
    Cancel {
        key: Key,
        at_ms: i64,
    },
    Update {
        key: Key,
        revision: u64,
        at_ms: i64,
        events: Vec<Event>,
    },
}

impl Change {
    pub fn key(&self) -> &Key {
        match self {
            Self::Submit(m) => &m.key,
            Self::Cancel { key: k, .. } | Self::Update { key: k, .. } => k,
        }
    }
}

impl Job {
    pub fn new(manifest: Manifest) -> Self {
        Self {
            revision: 1,
            updated_ms: manifest.created_ms,
            last_turn: 0,
            cancel: false,
            blocked: None,
            samples: vec![Vec::new(); manifest.count],
            manifest,
        }
    }

    fn can_retry(&self, sample: &[Attempt]) -> bool {
        sample.len() < self.manifest.max_attempts
            && sample
                .last()
                .is_none_or(|a| a.outcome.phase == Phase::Failed)
    }

    pub fn pending(&self) -> impl Iterator<Item = usize> + '_ {
        self.samples
            .iter()
            .enumerate()
            .filter(|(_, s)| !self.cancel && self.can_retry(s))
            .map(|(i, _)| i)
    }

    pub fn active(&self) -> impl Iterator<Item = (usize, &Attempt)> {
        self.samples
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.last().filter(|a| a.outcome.active()).map(|a| (i, a)))
    }

    pub fn terminal(&self) -> bool {
        self.pending().next().is_none() && self.active().next().is_none()
    }

    /// Validate the durable history before installing a snapshot. The only
    /// legal predecessor of a retry is a confirmed execution failure.
    pub fn validate(&self) -> Result<()> {
        let m = &self.manifest;
        m.validate()?;
        ensure!(
            self.revision > 0
                && self.revision < u64::MAX
                && self.samples.len() == m.count
                && self.active().count() <= m.max_parallel,
            "invalid job counters"
        );
        for (index, sample) in self.samples.iter().enumerate() {
            ensure!(sample.len() <= m.max_attempts, "attempt budget exceeded");
            for (n, a) in sample.iter().enumerate() {
                ensure!(
                    a.attempt == m.attempt(index, n + 1)
                        && m.workers.contains(&a.device)
                        && a.outcome.valid()
                        && (a.outcome.active() || a.waiting.is_none())
                        && (n + 1 == sample.len() || a.outcome.phase == Phase::Failed),
                    "invalid attempt history"
                );
            }
        }
        Ok(())
    }

    pub fn apply(&mut self, change: &Change, sequence: u64) -> bool {
        if change.key() != &self.manifest.key {
            return false;
        }
        match change {
            Change::Submit(_) => return false,
            Change::Cancel { at_ms, .. } => {
                if self.cancel || self.terminal() {
                    return false;
                }
                self.cancel = true;
                self.updated_ms = self.updated_ms.max(*at_ms);
                self.blocked = None;
            }
            Change::Update {
                revision,
                at_ms,
                events,
                ..
            } => {
                if self.revision != *revision
                    || events.is_empty()
                    || events.len() > 2 * MAX_PARALLEL + 1
                {
                    return false;
                }
                self.updated_ms = self.updated_ms.max(*at_ms);
                // The caller discards this copy on any failed transition.
                for event in events {
                    match event {
                        Event::Wait(reason) => self.blocked = *reason,
                        Event::Assign { index, device } => {
                            if self.cancel
                                || self.active().count() >= self.manifest.max_parallel
                                || !self.manifest.workers.contains(device)
                                || !self.samples.get(*index).is_some_and(|s| self.can_retry(s))
                            {
                                return false;
                            }
                            let sample = &mut self.samples[*index];
                            sample.push(Attempt {
                                device: device.clone(),
                                attempt: self.manifest.attempt(*index, sample.len() + 1),
                                outcome: Outcome::phase(Phase::Assigned),
                                waiting: None,
                            });
                            self.last_turn = sequence;
                            self.blocked = None;
                        }
                        Event::Pending {
                            index,
                            attempt,
                            reason,
                        } => {
                            let Some(a) = self.samples.get_mut(*index).and_then(|s| s.last_mut())
                            else {
                                return false;
                            };
                            if !a.outcome.active() || a.attempt != *attempt || a.waiting == *reason
                            {
                                return false;
                            }
                            a.waiting = *reason;
                        }
                        Event::Observe {
                            index,
                            attempt,
                            outcome,
                        } => {
                            let Some(a) = self.samples.get_mut(*index).and_then(|s| s.last_mut())
                            else {
                                return false;
                            };
                            if !a.outcome.active()
                                || a.attempt != *attempt
                                || !outcome.valid()
                                || outcome.phase == Phase::Assigned
                                || outcome == &a.outcome
                            {
                                return false;
                            }
                            a.outcome = outcome.clone();
                            a.waiting = None;
                        }
                    }
                }
            }
        }
        self.revision += 1;
        true
    }

    pub fn summary(&self) -> Value {
        let mut valid = 0;
        let mut failed = 0;
        let mut cancelled = 0;
        let mut attempts = 0;
        let mut running = 0;
        let mut review = 0;
        let mut assigned = 0;
        let mut accepted = 0;
        let mut receipts = 0;
        for sample in &self.samples {
            attempts += sample.len();
            if self.can_retry(sample) {
                cancelled += usize::from(self.cancel);
                continue;
            }
            let outcome = &sample.last().unwrap().outcome;
            match outcome.phase {
                Phase::Succeeded => {
                    valid += 1;
                    receipts += outcome.artifacts.len();
                }
                Phase::Cancelled => cancelled += 1,
                Phase::Running => running += 1,
                Phase::NeedsReview => review += 1,
                Phase::Assigned => assigned += 1,
                Phase::Accepted => accepted += 1,
                Phase::Failed | Phase::Refused => failed += 1,
            }
        }
        let queued = self.pending().count();
        let terminal = self.terminal();
        let waiting = self
            .active()
            .find_map(|(_, a)| a.waiting)
            .or_else(|| (queued > 0).then_some(self.blocked).flatten());
        let state = if valid == self.manifest.count {
            "succeeded"
        } else if review > 0 {
            "needs_review"
        } else if terminal && failed > 0 {
            "failed"
        } else if terminal {
            "cancelled"
        } else if self.cancel {
            "cancelling"
        } else if running + assigned + accepted > 0 {
            "running"
        } else if self.blocked.is_some() {
            "blocked"
        } else {
            "queued"
        };
        let m = &self.manifest;
        json!({"kind":"cluster","ref":{"kind":"cluster","mission":m.key.mission,"by":m.key.by,"id":m.key.id},
            "mission":m.key.mission,"by":m.key.by,"id":m.key.id,"digest":m.digest,"updated_ms":self.updated_ms,
            "created_ms":m.created_ms,"replicated":!m.voters.is_empty(),"priority":m.priority,"max_parallel":m.max_parallel,
            "max_attempts":m.max_attempts,"revision":self.revision,"state":state,"terminal":terminal,
            "waiting":waiting,"total":m.count,"succeeded":valid,"failed":failed,
            "accepted":accepted,"artifact_count":receipts,
            "queued":queued,"assigned":assigned,"running":running,"needs_review":review,
            "cancelled":cancelled,"cancel_requested":self.cancel,"attempts":attempts})
    }

    pub(super) fn details(&self, offset: usize, limit: usize, saved: &store::Collections) -> Value {
        let mut summary = self.summary();
        let mut collected = 0usize;
        let mut pending = 0usize;
        let mut rows = vec![];
        let mut bytes = 0;
        for (i, sample) in self.samples.iter().enumerate() {
            let include = i >= offset && rows.len() < limit && bytes < 160 * 1024;
            let mut collection = BTreeMap::new();
            if let Some(a) = sample.last() {
                for item in &a.outcome.artifacts {
                    let receipt =
                        saved.get(&(a.attempt.clone(), item.name.clone(), item.digest.clone()));
                    if receipt.is_some() {
                        collected += 1;
                    } else {
                        pending += 1;
                    }
                    if include {
                        collection.insert(
                            &item.name,
                            json!({
                                "state":if receipt.is_some() {"saved"} else {"pending"},
                                "verified_ms":receipt
                            }),
                        );
                    }
                }
            }
            if !include {
                continue;
            }
            let state = if self.can_retry(sample) {
                json!(if self.cancel { "cancelled" } else { "queued" })
            } else {
                json!(sample.last().unwrap().outcome.phase)
            };
            let row = json!({"index":i,"state":state,"attempts":sample,"collection":collection});
            bytes += row.to_string().len();
            if bytes > 160 * 1024 {
                continue;
            }
            rows.push(row);
        }
        let end = offset + rows.len();
        summary["collected_count"] = json!(collected);
        summary["pending_collection_count"] = json!(pending);
        summary["next_offset"] = json!((end < self.samples.len()).then_some(end));
        summary["samples"] = Value::Array(rows);
        summary
    }
}
