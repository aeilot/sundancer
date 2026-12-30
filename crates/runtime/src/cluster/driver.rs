//! Node-owned reconciliation. One scheduling turn per job, highest priority
//! first, least recently served within each priority. Only a committed Assign
//! is dispatchable. A missing answer never releases an in-flight slot.
use super::*;
use std::cmp::Reverse;
use std::sync::Mutex;
use tokio::time::Instant;

/// Avoid waiting out the same transport failure once per queued job, or
/// once per sample in a busy job. Never cache replies or admission decisions.
#[derive(Default)]
struct Backoff(Mutex<BTreeMap<String, Instant>>);

impl Backoff {
    async fn call(
        &self,
        links: &Connections<'_>,
        id: &str,
        method: &str,
        args: Value,
        seconds: u64,
    ) -> Result<Value> {
        let failed = || self.0.lock().unwrap_or_else(|e| e.into_inner());
        if failed()
            .get(id)
            .is_some_and(|until| *until > Instant::now())
        {
            bail!(Refusal("NOT_READY"));
        }
        let reply = timeout(Duration::from_secs(seconds), rpc(links, id, method, args)).await;
        if reply.as_ref().is_err()
            || matches!(&reply, Ok(Err(e)) if crate::client::failure_code(e).is_none())
        {
            failed().insert(id.to_owned(), Instant::now() + Duration::from_secs(8));
        } else {
            failed().remove(id);
        }
        reply?
    }
}

#[derive(Deserialize)]
struct Offer {
    eligible: bool,
    code: String,
    rank: (u8, u64),
    pool: Option<String>,
    queued: Option<u64>,
    free: Option<u64>,
    remaining: Option<u32>,
}

async fn observe(
    ctx: &Context,
    links: &Connections<'_>,
    job: &Job,
    backoff: &Backoff,
) -> Vec<Event> {
    let m = &job.manifest;
    let mut active = vec![];
    for (i, a) in job.active() {
        let step = worker::Step {
            key: m.key.clone(),
            digest: m.digest.clone(),
            index: i,
            number: job.samples[i].len(),
            start: a.outcome.phase == Phase::Assigned && !job.cancel,
            cancel: job.cancel,
        };
        active.push((a.clone(), step));
    }
    let checks = stream::iter(
        active
            .into_iter()
            .map(|(a, step)| async move {
                let pending = |reason| {
                    (a.waiting != reason).then(|| Event::Pending {
                        index: step.index,
                        attempt: a.attempt.clone(),
                        reason,
                    })
                };
                if ctx.dev.member(&a.device).is_err() {
                    return pending(Some(Wait::Permission));
                }
                let outcome = match backoff
                    .call(links, &a.device, "cluster.step", json!(step), 4)
                    .await
                {
                    Ok(value) => match serde_json::from_value::<Outcome>(value) {
                        Ok(value) if value.valid() => value,
                        _ => Outcome::phase(Phase::NeedsReview),
                    },
                    Err(e) => match crate::client::failure_code(&e) {
                        Some("DENIED" | "EXPIRED" | "BUDGET_EXCEEDED") => {
                            return pending(Some(Wait::Permission));
                        }
                        Some("NO_QUORUM") => return pending(Some(Wait::Quorum)),
                        Some("NO_CAPACITY") => return pending(Some(Wait::Capacity)),
                        Some("CONFLICT" | "INTEGRITY" | "NOT_FOUND") => {
                            Outcome::phase(Phase::NeedsReview)
                        }
                        _ => return pending(Some(Wait::Unreachable)),
                    },
                };
                if outcome == a.outcome || outcome.phase == Phase::Assigned {
                    return pending(None);
                }
                Some(Event::Observe {
                    index: step.index,
                    attempt: a.attempt,
                    outcome,
                })
            })
            .collect::<Vec<_>>(),
    )
    .buffered(8);
    futures_util::pin_mut!(checks);
    let mut events = vec![];
    let mut bytes = 0;
    while let Some(event) = checks.next().await {
        if let Some(event) = event {
            bytes += serde_json::to_vec(&event).unwrap().len();
            if bytes > 40 * 1024 {
                break;
            }
            events.push(event);
        }
    }
    events
}

type Pool = (String, Option<String>);

async fn choose(
    links: &Connections<'_>,
    m: &Manifest,
    index: usize,
    reserved: &BTreeMap<Pool, u64>,
    backoff: &Backoff,
) -> Result<Pool, Wait> {
    let mut offers = stream::iter(
        m.workers
            .iter()
            .map(|id| async move {
                let query = worker::Probe {
                    key: m.key.clone(),
                    digest: m.digest.clone(),
                    index,
                };
                let r = backoff
                    .call(links, id, "cluster.probe", json!(query), 2)
                    .await;
                (id, r)
            })
            .collect::<Vec<_>>(),
    )
    .buffer_unordered(8);
    let mut best = None;
    let mut reason = Wait::Unreachable;
    while let Some((id, reply)) = offers.next().await {
        let value = match reply {
            Ok(value) => value,
            Err(e) => {
                reason = reason.max(match crate::client::failure_code(&e) {
                    Some("UNSUPPORTED") => Wait::Unsupported,
                    Some("NOT_FOUND") if m.requires_snapshot => Wait::Inputs,
                    Some("DENIED" | "NOT_FOUND" | "EXPIRED") => Wait::Permission,
                    _ => Wait::Unreachable,
                });
                continue;
            }
        };
        let Ok(offer) = serde_json::from_value::<Offer>(value) else {
            continue;
        };
        if !offer.eligible {
            reason = reason.max(match offer.code.as_str() {
                "load" => Wait::Capacity,
                "inputs_required" => Wait::Inputs,
                "spent" | "denied" => Wait::Permission,
                _ => Wait::NoMatch,
            });
            continue;
        }
        let pool = (id.clone(), offer.pool);
        let used = reserved.get(&pool).copied().unwrap_or(0);
        if offer
            .free
            .is_some_and(|free| free.saturating_sub(offer.queued.unwrap_or_default()) <= used)
            || offer.remaining.is_some_and(|n| u64::from(n) <= used)
        {
            reason = Wait::Capacity;
            continue;
        }
        let rank = (offer.rank.0, offer.rank.1.saturating_add(used * 1000), pool);
        if best.as_ref().is_none_or(|b| &rank < b) {
            best = Some(rank);
        }
    }
    best.map(|(_, _, pool)| pool).ok_or(reason)
}

async fn round(
    ctx: &Context,
    links: &Connections<'_>,
    mut jobs: Vec<Job>,
    cursors: &mut BTreeMap<Key, usize>,
    backoff: &Backoff,
) -> bool {
    jobs.sort_by_key(|j| {
        (
            Reverse(j.manifest.priority),
            j.last_turn,
            j.manifest.created_ms,
        )
    });
    let mut reserved = BTreeMap::new();
    let mut changed = false;
    let mut leaders = BTreeMap::new();
    let mut turns = Vec::with_capacity(jobs.len());
    for job in jobs {
        let m = &job.manifest;
        if !m.voters.is_empty() {
            let Some(group) = ctx.groups.get(&m.key.mission) else {
                continue;
            };
            if !group.raft.is_leader() || voters(&group) != m.voters {
                continue;
            }
            // Recheck authority once per mission before asking workers to
            // act. An isolated old leader may still believe it is leader.
            if !leaders.contains_key(&m.key.mission) {
                let check = group
                    .raft
                    .ensure_linearizable(openraft::ReadPolicy::ReadIndex);
                let ready = matches!(timeout(Duration::from_secs(2), check).await, Ok(Ok(_)));
                leaders.insert(m.key.mission.clone(), ready);
            }
            if !leaders[&m.key.mission] {
                continue;
            }
        }
        // Deliver all assignments from the previous pass first. Polling
        // only this job would let it grab a slot already committed to a
        // later job, leaving other workers idle behind a full local queue.
        let events = observe(ctx, links, &job, backoff).await;
        turns.push((job, events));
    }
    for (job, mut events) in turns {
        let m = &job.manifest;
        let active = job.active().count()
            - events
                .iter()
                .filter(|e| matches!(e, Event::Observe{outcome, ..} if !outcome.active()))
                .count();
        let mut target = None;
        if active < m.max_parallel {
            let pending: Vec<_> = job.pending().collect();
            if !pending.is_empty() {
                let cursor = cursors.entry(m.key.clone()).or_default();
                let index = pending[*cursor % pending.len()];
                match choose(links, m, index, &reserved, backoff).await {
                    Ok(pool) => {
                        *cursor = 0;
                        let device = pool.0.clone();
                        target = Some(pool);
                        events.push(Event::Assign { index, device });
                    }
                    Err(wait) => {
                        // A different argument list can match a different
                        // grant. Merely waiting for a slot must not reorder
                        // the samples of an otherwise eligible job.
                        if wait == Wait::NoMatch {
                            *cursor = cursor.wrapping_add(1);
                        }
                        if job.blocked != Some(wait) {
                            events.push(Event::Wait(Some(wait)));
                        }
                    }
                }
            }
        }
        if events.is_empty() {
            continue;
        }
        let update = Change::Update {
            key: m.key.clone(),
            revision: job.revision,
            at_ms: now_ms(),
            events,
        };
        if matches!(propose(ctx, update).await, Ok(true)) {
            changed = true;
            if let Some(pool) = target {
                *reserved.entry(pool).or_default() += 1;
            }
        }
    }
    changed
}

fn active(ctx: &Context) -> Result<Vec<Job>> {
    let mut jobs = store::jobs(&ctx.cluster.db(), true, None)?;
    // A legacy local job may not bypass a newly created replicated mission.
    jobs.retain(|j| ctx.groups.get(&j.manifest.key.mission).is_none());
    for g in ctx.groups.all() {
        jobs.extend(store::jobs(&g.store.db(), true, Some(&g.mission))?);
    }
    Ok(jobs)
}

pub(crate) async fn run(ctx: Arc<Context>) {
    let links = Connections::new(&ctx.dev, 32);
    let mut exits = ctx.exits.subscribe();
    let mut cursors = BTreeMap::new();
    let backoff = Backoff::default();
    let mut next_refresh = Instant::now() + Duration::from_secs(12);
    let mut provisioning = tokio::task::JoinSet::new();
    loop {
        let mut interval = Duration::from_secs(2);
        while provisioning.try_join_next().is_some() {}
        if let Ok(jobs) = active(&ctx) {
            cursors.retain(|k, _| jobs.iter().any(|j| &j.manifest.key == k));
            if !jobs.is_empty() {
                if Instant::now() >= next_refresh && provisioning.is_empty() {
                    next_refresh = Instant::now() + Duration::from_secs(12);
                    let me = ctx.dev.id().to_string();
                    let keys = jobs
                        .iter()
                        .filter(|j| j.manifest.key.by == me && j.pending().next().is_some())
                        .map(|j| j.manifest.key.clone())
                        .collect::<Vec<_>>();
                    let ctx = ctx.clone();
                    provisioning.spawn(async move {
                        stream::iter(keys)
                            .for_each_concurrent(2, |key| {
                                let ctx = &ctx;
                                async move {
                                    if let Ok(pin) = ctx.cluster.pinned(&key) {
                                        worker::provision(ctx, &pin, true).await;
                                    }
                                }
                            })
                            .await;
                    });
                }
                let changed = round(&ctx, &links, jobs, &mut cursors, &backoff).await;
                interval = Duration::from_millis(if changed { 25 } else { 350 });
            }
        }
        tokio::select! {
            _=tokio::time::sleep(interval)=>{},
            _=ctx.cluster.wake.notified()=>{},
            _=exits.recv()=>{},
        }
    }
}
