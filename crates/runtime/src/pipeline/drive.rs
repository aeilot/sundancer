use super::{
    execute::{Dispatch, Next},
    *,
};
use futures_util::{StreamExt, stream};
use std::time::Duration;
use tokio::time::sleep;

/// Return the set of newly assigned stages. Nothing has been sent to a
/// worker yet. The caller checkpoints all assignments before dispatch.
async fn place(dev: &Device, p: &mut Pipeline, stop: bool) -> BTreeSet<String> {
    let mut fresh = BTreeSet::new();
    let mut slots = p.spec.parallelism;
    let mut reservations = BTreeMap::new();

    for s in p.stages.values().filter(|s| s.state == Phase::Running) {
        let target = &s.attempts.last().unwrap().target;
        *reservations.entry(target.device.clone()).or_default() += 1;
        slots = slots.saturating_sub(1);
    }
    let ready = p.spec.stages.iter().filter(|s| {
        !stop
            && slots > 0
            && matches!(p.stages[&s.id].state, Phase::Pending | Phase::Waiting)
            && s.needs
                .iter()
                .all(|id| p.stages[id].state == Phase::Succeeded)
    });
    let snapshot = schedule::observe(dev, &p.spec.mission, ready.clone()).await;
    let plans = ready
        .map(|stage| {
            let choices = schedule::rank(
                dev,
                &snapshot,
                &p.spec.mission,
                stage,
                &p.stages[&stage.id].attempts,
            );
            (stage.id.as_str(), choices)
        })
        .collect();
    let mut assigned = schedule::assign(&snapshot, plans, reservations, slots);
    for stage in &p.spec.stages {
        if !matches!(p.stages[&stage.id].state, Phase::Pending | Phase::Waiting) {
            continue;
        }
        let mut waiting = false;
        let mut blocked = false;
        for dep in &stage.needs {
            let state = p.stages[dep].state;
            if state != Phase::Succeeded {
                waiting = true;
                blocked |= state.terminal();
            }
        }
        let s = p.stages.get_mut(&stage.id).unwrap();
        if stop {
            s.state = Phase::Cancelled;
            s.reason = "cancelled before dispatch".into();
        } else if blocked {
            s.state = Phase::Skipped;
            s.reason = "dependency did not succeed".into();
        } else if waiting {
            s.reason = "waiting for dependencies".into();
        } else if let Some(choices) = assigned.remove(&stage.id) {
            s.candidates = choices;
            if let Some(c) = s.candidates.iter().find(|c| c.eligible) {
                s.state = Phase::Running;
                s.reason = c.reason.clone();
                s.attempts.push(Attempt {
                    id: format!(
                        "{}-{}",
                        if stage.analysis.is_some() { "ac" } else { "p" },
                        uuid::Uuid::new_v4().simple()
                    ),
                    target: c.target.clone(),
                    state: "dispatching".into(),
                    reason: c.reason.clone(),
                    created_ms: now_ms(),
                    receipt: None,
                    program_digest: c.program_digest.clone(),
                });
                fresh.insert(stage.id.clone());
            } else if s.candidates.iter().any(|c| c.retryable) {
                s.state = Phase::Waiting;
                s.reason = "waiting for an eligible worker".into();
            } else {
                s.state = Phase::Failed;
                s.reason = "no compatible authorized target".into();
            }
        }
    }
    fresh
}

fn update(progress: &mut Progress, max_attempts: usize, attempt: Attempt, next: Next, stop: bool) {
    *progress.attempts.last_mut().unwrap() = attempt;
    let (phase, reason) = match next {
        Next::Unsent => {
            progress.attempts.pop();
            (
                Phase::Waiting,
                "disconnected before submission, choosing again",
            )
        }
        Next::Offline => (
            Phase::Running,
            "awaiting the original worker, no new attempt",
        ),
        Next::Poll => (Phase::Running, "waiting for the worker receipt"),
        Next::Success => (Phase::Succeeded, "receipt verified"),
        Next::Cancelled => (Phase::Cancelled, "cancelled"),
        Next::Review(reason) => (Phase::NeedsReview, reason),
        Next::Retry(_) if stop => (Phase::Cancelled, "cancelled before retry"),
        Next::Retry(reason) if progress.attempts.len() < max_attempts => (Phase::Pending, reason),
        Next::Retry(reason) | Next::Failed(reason) => (Phase::Failed, reason),
    };
    progress.state = phase;
    progress.reason = reason.into();
}

pub async fn drive(dev: &Device, id: &str) -> Result<Pipeline> {
    let db = Pipelines::open(dev.home())?;
    let _lease = db.controller(id)?;
    let mut p = db.get(id)?;
    let mut pause = Duration::from_millis(200);
    while !p.state.terminal() {
        let before = serde_json::to_vec(&p.stages)?;
        let fresh = place(dev, &mut p, db.cancelling(id)?).await;
        if !fresh.is_empty() {
            db.checkpoint(&mut p)?;
        }
        let updates: Vec<_> = stream::iter(
            p.spec
                .stages
                .iter()
                .filter(|s| p.stages[&s.id].state == Phase::Running)
                .map(|s| async {
                    let mut a = p.stages[&s.id].attempts.last().unwrap().clone();
                    let dispatch = Dispatch {
                        dev,
                        db: &db,
                        pipeline: &p,
                        stage: s,
                        fresh: fresh.contains(&s.id),
                    };
                    let next = dispatch.step(&mut a).await;
                    (&s.id, s.max_attempts, a, next)
                }),
        )
        .buffer_unordered(p.spec.parallelism)
        .collect()
        .await;
        let stop = db.cancelling(id)?;
        for (id, max, attempt, next) in updates {
            update(p.stages.get_mut(id).unwrap(), max, attempt, next, stop);
        }
        if before != serde_json::to_vec(&p.stages)? || !fresh.is_empty() {
            db.checkpoint(&mut p)?;
            pause = Duration::from_millis(200);
        } else {
            pause = (pause * 2).min(Duration::from_secs(5));
        }
        if !p.state.terminal() {
            sleep(pause).await;
        }
    }
    Ok(p)
}
