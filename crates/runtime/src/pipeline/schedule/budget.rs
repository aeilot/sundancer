//! A dependency delays dispatch. It does not replenish a grant.
//! Count one attempt per reachable, unstarted stage. A retry becomes new
//! demand only after the worker has proved that the previous attempt failed.
use super::*;

#[derive(Debug, Serialize)]
pub(in crate::pipeline) struct Budget {
    status: &'static str,
    required: usize,
    matched: usize,
    unassigned: Vec<String>,
    /// No eligible or transient grant for a pinned script or snapshot.
    pub(in crate::pipeline) incompatible: Vec<String>,
    /// Unmet first attempts even if every transient target recovers.
    shortfall: usize,
}

impl Budget {
    pub(in crate::pipeline) fn insufficient(&self) -> bool {
        self.shortfall != 0
    }

    pub(super) fn check(&self) -> Result<()> {
        ensure!(
            !self.insufficient(),
            "insufficient grant budget. Stages requiring a first attempt = {}, minimum shortfall = {}. \
             No work started. Review {} and request a new grant or change targets",
            self.required,
            self.shortfall,
            self.unassigned.join(", ")
        );
        ensure!(
            self.incompatible.is_empty(),
            "no compatible grant for pinned inputs in {}. Nothing started. Check the script digest, snapshot, file permissions and worker requirements",
            self.incompatible.join(", ")
        );
        Ok(())
    }
}

pub(in crate::pipeline) struct Selection {
    pub(in crate::pipeline) choices: BTreeMap<String, Vec<Candidate>>,
    /// Proposed ready slots. Dispatch still requires admission of the whole budget.
    pub(in crate::pipeline) round: BTreeSet<String>,
    pub(in crate::pipeline) budget: Budget,
}

/// An augmenting path can leave a later stage on its second choice even
/// when swapping two equal candidates would honor the original order. Fix
/// the best feasible choice of each earlier stage before considering the
/// next. Every successful swap preserves cardinality and all earlier picks.
fn stabilize(plans: &[Plan<'_>], selected: &mut [Option<Target>]) {
    for (i, (_, choices)) in plans.iter().enumerate() {
        let Some(current) = selected[i].take() else {
            continue;
        };
        let mut pick = current;
        for c in choices.iter().filter(|c| c.eligible) {
            if c.target == pick {
                break;
            }
            // An earlier swap may have released this grant entirely. Take
            // the free use before considering another displacement, so the
            // next stage sees the reduced capacity even when no owner moved.
            if c.has_capacity(selected) {
                pick = c.target.clone();
                break;
            }
            let mut seen = [false; MAX_STAGES];
            seen[..=i].fill(true);
            if (i + 1..selected.len()).rev().any(|j| {
                !seen[j]
                    && selected[j].as_ref() == Some(&c.target)
                    && reserve(j, plans, selected, &mut seen)
            }) {
                pick = c.target.clone();
                break;
            }
        }
        selected[i] = Some(pick);
    }
}

/// A temporarily offline worker is unknown, never a confirmed zero. Extend
/// the matching through retryable targets so a ready stage cannot consume a
/// later stage's last use while its own alternative is offline. The real
/// eligibility flags are left intact. A hypothetical choice cannot run.
fn extend(plans: &[Plan<'_>], selected: &mut [Option<Target>]) -> usize {
    if selected.iter().all(Option::is_some) {
        return 0;
    }
    let mut possible = plans.to_vec();
    for (_, choices) in &mut possible {
        for c in choices {
            c.eligible |= c.retryable;
        }
    }
    let mut shortfall = 0;
    for (i, (_, choices)) in possible.iter().enumerate() {
        // A permanent incompatibility such as a missing GPU has its own
        // reason. Report a budget deficit only for known grant contention.
        if selected[i].is_none()
            && choices.iter().any(|c| c.eligible || c.remaining == Some(0))
            && !reserve(i, &possible, selected, &mut [false; MAX_STAGES])
        {
            shortfall += 1;
        }
    }
    shortfall
}

/// Rank all stages against one observation, both in preview and during
/// dispatch. The ready set alone competes for this round's parallel slots.
pub(in crate::pipeline) fn select<'a>(
    dev: &Device,
    snapshot: &Snapshot,
    mission: &str,
    stages: impl Iterator<Item = &'a Stage>,
    progress: &BTreeMap<String, Progress>,
    reservations: BTreeMap<String, usize>,
    slots: usize,
) -> Selection {
    let mut ready = Vec::new();
    let mut future = Vec::new();
    let mut incompatible = Vec::new();
    for stage in stages {
        let previous = progress.get(&stage.id);
        let attempts = previous.map_or(&[][..], |p| p.attempts.as_slice());
        let mut choices = rank(dev, snapshot, mission, stage, attempts);
        // A pinned comparison is meaningful only if every requested input
        // can run. Preserve normal best-effort scheduling for unpinned work.
        if (stage.requires.snapshot.is_some()
            || stage.digest.is_some()
            || snapshot.links.contains_key(&stage.id)
            || stage
                .targets
                .iter()
                .any(|target| snapshot.requires_inputs(target)))
            && !choices
                .iter()
                .any(|c| c.eligible || c.retryable || c.remaining == Some(0))
        {
            incompatible.push(stage.id.clone());
        }
        // Keep a still-feasible finite placement on the next pass. This
        // is a preference only. Never pin stale grants, pool data or load.
        if attempts.is_empty()
            && let Some(prior) = previous.and_then(|p| p.candidates.iter().find(|c| c.eligible))
            && choices.iter().any(|c| {
                c.eligible
                    && c.target == prior.target
                    && c.remaining.is_some()
                    && c.quota == prior.quota
            })
        {
            for c in &mut choices {
                if c.eligible && c.target != prior.target {
                    c.rank.0 = 1;
                }
            }
        }
        let is_ready = stage.needs.iter().all(|id| {
            progress
                .get(id)
                .is_some_and(|p| p.state == Phase::Succeeded)
        });
        let plans = if is_ready { &mut ready } else { &mut future };
        plans.push((stage.id.as_str(), choices));
    }
    let mut allocation = assign(snapshot, ready, future, reservations, slots);
    if !incompatible.is_empty() {
        if !allocation.budget.insufficient() {
            allocation.budget.status = "incompatible";
        }
        allocation.budget.incompatible = incompatible;
    }
    allocation
}

pub(super) fn assign<'a>(
    snapshot: &Snapshot,
    mut plans: Vec<Plan<'a>>,
    mut future: Vec<Plan<'a>>,
    reservations: BTreeMap<String, usize>,
    slots: usize,
) -> Selection {
    plans.sort_by_key(|(_, choices)| choices.iter().filter(|c| c.eligible).count());
    let ready = plans.len();
    future.sort_by_key(|(_, choices)| choices.iter().filter(|c| c.eligible || c.retryable).count());
    plans.extend(future);
    let required = plans.len();
    let mut selected = Vec::<Option<Target>>::with_capacity(required);
    for i in 0..required {
        let choices = &mut plans[i].1;
        for c in choices.iter_mut().filter(|c| c.eligible) {
            let device = &c.target.device;
            let reserved = reservations.get(device).copied().unwrap_or_default()
                + selected
                    .iter()
                    .flatten()
                    .filter(|t| &t.device == device)
                    .count();
            score_load(c, &snapshot.nodes[device].capabilities, reserved);
        }
        choices.sort_by_key(|c| c.rank);
        selected.push(None);
        reserve(i, &plans, &mut selected, &mut [false; MAX_STAGES]);
    }
    stabilize(&plans, &mut selected);
    let shortfall = extend(&plans, &mut selected);
    let mut available = slots;
    let mut dispatch = BTreeSet::new();
    let mut result = BTreeMap::new();
    let mut unassigned = Vec::new();
    for (i, ((id, mut choices), pick)) in plans.into_iter().zip(&selected).enumerate() {
        for c in choices.iter_mut().filter(|c| c.eligible) {
            if pick.as_ref() != Some(&c.target) && !c.has_capacity(&selected) {
                c.eligible = false;
                c.reason = "budget reserved for another stage".into();
                c.retryable = true;
            }
        }
        let chosen = choices.iter().find(|c| c.eligible);
        debug_assert!(chosen.is_none_or(|c| Some(&c.target) == pick.as_ref()));
        if chosen.is_none() {
            unassigned.push(id.to_owned());
        }
        if i < ready && available > 0 {
            dispatch.insert(id.to_owned());
            available -= usize::from(chosen.is_some());
        }
        result.insert(id.to_owned(), choices);
    }
    let status = if shortfall > 0 {
        "insufficient"
    } else if unassigned.is_empty() {
        "sufficient"
    } else {
        "unconfirmed"
    };
    Selection {
        choices: result,
        round: dispatch,
        budget: Budget {
            status,
            required,
            matched: required - unassigned.len(),
            unassigned,
            incompatible: Vec::new(),
            shortfall,
        },
    }
}
