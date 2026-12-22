use super::{
    execute::{Dispatch, Next},
    *,
};
use futures_util::{StreamExt, stream};
use std::time::Duration;
use tokio::time::sleep;

/// Return the set of newly assigned stages. Nothing has been sent to a
/// worker yet. The caller checkpoints all assignments before dispatch.
async fn place(
    dev: &Device,
    p: &mut Pipeline,
    order: &[usize],
    stop: bool,
    connections: &crate::harness::Connections<'_>,
) -> BTreeSet<String> {
    let mut fresh = BTreeSet::new();
    let mut slots = p.spec.parallelism;
    let mut reservations = BTreeMap::new();

    for s in p.stages.values().filter(|s| s.state == Phase::Running) {
        let target = &s.attempts.last().unwrap().target;
        *reservations.entry(target.device.clone()).or_default() += 1;
        slots = slots.saturating_sub(1);
    }
    let candidates = if stop || slots == 0 { &[] } else { order };
    let ready = candidates.iter().map(|&i| &p.spec.stages[i]).filter(|s| {
        matches!(p.stages[&s.id].state, Phase::Pending | Phase::Waiting)
            && s.needs
                .iter()
                .all(|id| p.stages[id].state == Phase::Succeeded)
    });
    let snapshot = schedule::observe(dev, &p.spec.mission, ready.clone(), connections).await;
    let plans: Vec<_> = ready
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
    let future = schedule::later(
        dev,
        &snapshot,
        &p.spec.mission,
        &plans,
        p.spec.stages.iter().filter(|s| {
            matches!(p.stages[&s.id].state, Phase::Pending | Phase::Waiting)
                && s.needs.iter().all(|id| {
                    let state = p.stages[id].state;
                    !state.terminal() || state == Phase::Succeeded
                })
        }),
    );
    let mut assigned = schedule::assign(&snapshot, plans, future, reservations, slots);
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
        Next::Poll(_) => (Phase::Running, "waiting for the worker receipt"),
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
    // Dependencies stay fixed. Reuse only their priority between passes,
    // never the set of ready stages or the worker observations.
    let order: Vec<_> = schedule::ordered(&p.spec)
        .into_iter()
        .map(|s| p.spec.stages.iter().position(|t| t.id == s.id).unwrap())
        .collect();
    let wake = std::sync::Arc::new(tokio::sync::Notify::new());
    let mut watches = BTreeMap::<String, crate::events::Watch>::new();
    let connections = crate::harness::Connections::new(dev, MAX_CANDIDATES);
    let mut pause = Duration::from_millis(200);
    while !p.state.terminal() {
        let before = serde_json::to_vec(&p.stages)?;
        let cancelling = db.cancelling(id)?;
        watches.retain(|id, watch| {
            // Terminal events only trigger a full receipt check. Never
            // release a dependency based on a progress notification.
            if cancelling {
                return false;
            }
            loop {
                match watch.read() {
                    Ok(None) => return true,
                    Ok(Some(e)) if !crate::terminal(&e.state) => {
                        p.stages
                            .get_mut(id)
                            .unwrap()
                            .attempts
                            .last_mut()
                            .unwrap()
                            .state = e.state;
                    }
                    _ => return false,
                }
            }
        });
        let fresh = place(dev, &mut p, &order, cancelling, &connections).await;
        if !fresh.is_empty() {
            db.checkpoint(&mut p)?;
        }
        let updates: Vec<_> = stream::iter(
            p.spec
                .stages
                .iter()
                .filter(|s| p.stages[&s.id].state == Phase::Running && !watches.contains_key(&s.id))
                .map(|s| async {
                    let mut a = p.stages[&s.id].attempts.last().unwrap().clone();
                    let dispatch = Dispatch {
                        dev,
                        connections: &connections,
                        db: &db,
                        pipeline: &p,
                        stage: s,
                        fresh: fresh.contains(&s.id),
                        wake: &wake,
                    };
                    let next = dispatch.step(&mut a).await;
                    (&s.id, s.max_attempts, a, next)
                }),
        )
        .buffer_unordered(p.spec.parallelism)
        .collect()
        .await;
        let stop = db.cancelling(id)?;
        let mut completed = false;
        let mut submitted = false;
        for (id, max, attempt, mut next) in updates {
            if let Next::Poll(watch) = &mut next {
                if let Some(watch) = watch.take() {
                    watches.insert(id.clone(), watch);
                } else {
                    submitted |= fresh.contains(id);
                }
            }
            update(p.stages.get_mut(id).unwrap(), max, attempt, next, stop);
            completed |= p.stages[id].state.terminal();
        }
        if before != serde_json::to_vec(&p.stages)? || !fresh.is_empty() {
            db.checkpoint(&mut p)?;
            // A finished sibling can release a slot or unlock a dependency.
            // Do not sleep between waves. Only fresh acknowledgements get
            // a short first poll, never a failed or ambiguous submission.
            if completed && p.stages.values().any(|s| s.state == Phase::Pending) {
                continue;
            }
            pause = Duration::from_millis(if submitted { 100 } else { 200 });
        } else {
            pause = (pause * 2).min(Duration::from_secs(5));
        }
        if !p.state.terminal() {
            tokio::select! {
                _ = wake.notified() => {}
                _ = sleep(pause) => {}
            }
        }
    }
    connections.close().await;
    Ok(p)
}
