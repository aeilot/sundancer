//! Optional estimates for shared queues. The controller can neither
//! move an accepted task nor assume the worker will admit a predicted slot.
use super::*;

mod multi;
mod parallel;
mod refine;
mod slots;

struct Lane {
    active: usize,
    remaining: usize,
    service: u64,
}

/// An ordinary online run need not have a preflight. Wait until all workers
/// have delivered verified results before looking for comparable history.
#[derive(Default)]
pub(super) struct Online {
    programs: BTreeMap<String, plan::ProgramInfo>,
    latest: HashMap<String, u64>,
    expected: Option<HashMap<String, u64>>,
}

impl Online {
    pub(super) fn estimate(&self, device: &str) -> Option<u64> {
        self.expected.as_ref()?.get(device).copied()
    }
}

#[derive(Default)]
pub(super) struct Allocation {
    pub(super) limits: Vec<usize>,
    order: Order,
}

#[derive(Default)]
enum Order {
    #[default]
    Balanced,
    Pair(Vec<slots::Starts>),
    Sequence(Vec<Vec<usize>>),
    Longest(Vec<u64>),
    Waves(usize, Vec<u64>),
}

impl Allocation {
    // Rank only eligible workers. Do not wait for projected start times.
    pub(super) fn rank(&self, worker: usize, assigned: usize) -> (u128, u128) {
        let Some(&limit) = self.limits.get(worker).filter(|&&n| n > assigned) else {
            return (0, 0);
        };
        let n = (limit - assigned) as u128;
        match &self.order {
            Order::Balanced => (0, 0),
            // Break simultaneous starts by greatest remaining work.
            Order::Pair(times) => {
                let start = times[worker];
                (start.at(assigned), u128::MAX - n * start.service)
            }
            Order::Sequence(positions) => {
                let rank = positions[worker]
                    .get(assigned)
                    .copied()
                    .unwrap_or(usize::MAX);
                (rank as u128, 0)
            }
            // The next free slot on a parallel worker can launch
            // ceil(remaining / width) of that worker's tasks.
            Order::Waves(width, service) => {
                let p = u128::from(service[worker]);
                (
                    u128::MAX - n.div_ceil(*width as u128) * p,
                    u128::MAX - n * p,
                )
            }
            // Keep the busiest worker moving. Prefer shorter jobs on ties.
            Order::Longest(service) => {
                let duration = u128::from(service[worker]);
                (u128::MAX - n * duration, duration)
            }
        }
    }
}

/// After the first feasible horizon, a newly used worker wave fills
/// its device until the deadline. The cheapest assignment by time b
/// also fits from its last worker finish through b. Earlier assignments
/// cost at least as much. This lets us prune intervals of deadlines.
fn later_deadline(
    start: u128,
    minimum_cost: u128,
    incumbent: (u128, u128),
    capacity: Option<(u128, u128)>,
    price_by: impl Fn(u128) -> (u128, u128),
) -> Option<u128> {
    // With parallel workers a device deadline need not leave enough
    // global slots. Work equals the total charge minus fixed fees.
    // Prefer the earliest device deadline when several have the same
    // aggregate finish and price, as in sequential enumeration.
    let key = |deadline: u128, cost: u128| {
        let time = capacity.map_or(deadline, |(fee, slots)| {
            deadline.max((cost - fee).div_ceil(slots))
        });
        ((time * cost, time), deadline)
    };
    let mut best = (incumbent, 0);
    let mut ranges = vec![(start, incumbent.0 / minimum_cost)];
    let mut winner = None;
    while let Some((a, b)) = ranges.pop() {
        if key(a, minimum_cost) >= best {
            continue;
        }
        let (cost, last) = price_by(b);
        debug_assert!(start <= last && last <= b);
        if key(a, cost) >= best {
            continue;
        }
        let candidate = key(last, cost);
        if candidate < best {
            winner = Some(last);
            best = candidate;
        }
        if last > a {
            let mid = a + (last - a) / 2;
            ranges.push((mid, last - 1));
            if mid > a {
                ranges.push((a, mid - 1));
            }
        }
    }
    winner
}

fn allocate(
    lanes: &[Lane],
    slots: usize,
    pending: usize,
    attempt_ms: Option<u32>,
    concurrency: usize,
    fresh: bool,
) -> Allocation {
    let mut plan = search(lanes, slots, pending, attempt_ms, concurrency, fresh);
    if fresh
        && slots > 1
        && concurrency < slots * lanes.len()
        && pending > concurrency
        && !plan.limits.is_empty()
        && let Some(fee) = attempt_ms
        && lanes
            .iter()
            .all(|l| l.active == 0 && l.service <= u32::MAX.into())
    {
        parallel::improve(lanes, slots, concurrency, pending, fee, &mut plan);
    }
    plan
}

/// A worker can finish floor(time / service) waves. Start at the first
/// plausible deadline, filling the cheapest slots available by that time.
/// The returned limits include already pinned work.
fn search(
    lanes: &[Lane],
    slots: usize,
    pending: usize,
    attempt_ms: Option<u32>,
    concurrency: usize,
    fresh: bool,
) -> Allocation {
    if pending == 0 || lanes.iter().map(|l| l.remaining).sum::<usize>() < pending {
        return Allocation::default();
    }
    let finish = |l: &Lane, n: usize| n.div_ceil(slots) as u128 * u128::from(l.service);
    let available = |l: &Lane, time: u128| {
        let done = time / u128::from(l.service) * slots as u128;
        done.saturating_sub(l.active as u128)
            .min(l.remaining as u128) as usize
    };
    let mut order: Vec<_> = (0..lanes.len()).collect();
    order.sort_by_key(|&i| (lanes[i].service, lanes[i].active));
    // A wall time beyond u32 ms is outside the useful range for recent
    // history. Don't multiply arbitrary peer-supplied u64 values together.
    let price = attempt_ms.filter(|_| lanes.iter().all(|l| l.service <= u32::MAX.into()));
    // On a fresh run of single-slot workers, skip deadlines at which
    // even the cheapest assignment exceeds total slot capacity.
    let limited = slots == 1
        && concurrency >= 2
        && lanes.len() > concurrency
        && price.is_some()
        && lanes.iter().all(|l| l.active == 0);
    let fits = |t: u128| {
        if !limited {
            return lanes.iter().map(|l| available(l, t)).sum::<usize>() >= pending;
        }
        let mut left = pending;
        let mut work = 0;
        for &i in &order {
            let lane = &lanes[i];
            let n = available(lane, t).min(left);
            work += n as u128 * u128::from(lane.service);
            left -= n;
            if left == 0 || work > concurrency as u128 * t {
                break;
            }
        }
        left == 0 && work <= concurrency as u128 * t
    };
    // Durations originate in worker receipts. Use wide products even for
    // a maliciously large value. A matrix has at most 100,000 tasks.
    let mut low = lanes.iter().map(|l| finish(l, l.active)).max().unwrap();
    let mut high = lanes
        .iter()
        .map(|l| finish(l, l.active + pending))
        .max()
        .unwrap();
    while low < high {
        let mid = (low + high) / 2;
        if fits(mid) {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    // Per-device slots may share a tighter controller limit. Even the
    // fastest worker needs this many waves. Also charge the aggregate
    // work bound below when comparing different mixes of devices.
    let tasks = pending + lanes.iter().map(|l| l.active).sum::<usize>();
    let shared = concurrency < slots * lanes.len();
    if shared {
        let fastest = order
            .iter()
            .map(|&i| &lanes[i])
            .find(|l| l.active + l.remaining > 0)
            .unwrap();
        low = low.max(tasks.div_ceil(concurrency) as u128 * u128::from(fastest.service));
    }
    let unit = |l: &Lane| u128::from(l.service) + u128::from(price.unwrap_or_default());
    // Relax time completely. Even a later horizon cannot beat this cost
    // while respecting existing assignments and the remaining grants.
    let minimum_cost = price.map(|_| {
        let mut left = pending;
        let mut floor = 0;
        for &i in &order {
            let lane = &lanes[i];
            let count = left.min(lane.remaining);
            left -= count;
            floor += (lane.active + count) as u128 * unit(lane);
        }
        floor
    });
    let mut limits = vec![0; lanes.len()];
    // Share one search budget across deadlines. With more than two
    // slots each branch checks every worker for the next free slot.
    let mut budget = if limited && concurrency > 2 {
        4096 / lanes.len()
    } else {
        4096
    };
    let mut best = Allocation::default();
    let mut best_key = (u128::MAX, u128::MAX);
    // A few nearby deadlines are cheap to check directly. Only switch
    // to interval pruning once later costs are determined by the
    // cheapest capacity at a deadline and the global work bound.
    let parallel = slots > 1
        && fresh
        && shared
        && pending > refine::MAX_TASKS
        && price.is_some()
        && tasks == pending;
    let mut direct = if (limited && tasks > multi::MAX_TASKS) || parallel {
        8
    } else {
        usize::MAX
    };
    loop {
        let mut left = pending;
        let mut cost = 0u128;
        let mut next = u128::MAX;
        for &i in &order {
            let lane = &lanes[i];
            let count = available(lane, low).min(left);
            limits[i] = lane.active + count;
            cost += limits[i] as u128 * unit(lane);
            left -= count;
            // Price is nondecreasing in service time. Cost can improve
            // only when a cheaper lane gains room for another wave.
            if left > 0 && count < lane.remaining {
                next = next.min(finish(lane, limits[i] + 1));
            }
        }
        debug_assert_eq!(left, 0);
        let Some(cost_floor) = minimum_cost else {
            return Allocation {
                limits,
                ..Default::default()
            };
        };
        let work = cost - tasks as u128 * u128::from(price.unwrap_or_default());
        let bound = low.max(work.div_ceil(concurrency as u128));
        if (bound * cost, bound) < best_key {
            let (time, order) = if !limited {
                (bound, Order::Balanced)
            } else if concurrency == 2 {
                match slots::partition(lanes, &limits, bound, work, &mut budget) {
                    Some(p) => (p.time, Order::Pair(p.starts(lanes, &limits))),
                    None => (bound, Order::Balanced),
                }
            } else if tasks <= multi::MAX_TASKS {
                let plan = multi::plan(
                    lanes,
                    &mut limits,
                    concurrency,
                    bound,
                    work,
                    &mut cost,
                    &mut budget,
                );
                (plan.time, Order::Sequence(plan.positions))
            } else {
                // Keep the large-queue plan proportional to worker count.
                (
                    bound,
                    Order::Longest(lanes.iter().map(|l| l.service).collect()),
                )
            };
            let key = (time * cost, time);
            if key < best_key {
                best_key = key;
                best.limits.clone_from(&limits);
                best.order = order;
            }
        }
        if direct == 0 || next == u128::MAX || next * cost_floor >= best_key.0 {
            break;
        }
        debug_assert!(next > low);
        direct -= 1;
        if direct > 0 {
            low = next;
            continue;
        }
        // Past the first horizon the added wave fills one device until
        // the deadline. On two slots the rest fits on the other slot.
        // Large matrices also check the aggregate time bound.
        // Pick the best remaining deadline, then construct its order once.
        let price_by = |time: u128| {
            let mut price = 0;
            let mut last = 0;
            let mut left = pending;
            for &i in &order {
                let lane = &lanes[i];
                let n = available(lane, time).min(left);
                last = last.max(finish(lane, n));
                price += n as u128 * unit(lane);
                left -= n;
                if left == 0 {
                    break;
                }
            }
            (price, last)
        };
        let capacity = parallel.then_some((
            tasks as u128 * u128::from(price.unwrap_or_default()),
            concurrency as u128,
        ));
        let Some(time) = later_deadline(next, cost_floor, best_key, capacity, price_by) else {
            break;
        };
        low = time;
    }
    if !fresh {
        // Recovery and retests may already have arbitrary progress.
        // Preserve the original counts and do not assume a launch order.
        best.order = Order::Balanced;
    } else if limited
        && concurrency > 2
        && tasks <= refine::MAX_TASKS
        && let Some(fee) = price
    {
        refine::improve(lanes, &order, concurrency, best_key.1, fee, &mut best);
    }
    best
}

impl Runner<'_> {
    /// Online allocations are hints. Only leave a free slot idle for an
    /// acknowledged, running job. A disconnected, queued or overdue worker
    /// cannot indefinitely prevent other workers from taking new work.
    pub(super) fn wait_for_plan(
        &self,
        device: &str,
        used: &HashMap<String, u32>,
        limits: &[usize],
        service: &[u64],
    ) -> Result<Option<Duration>> {
        let outstanding = |i: usize| {
            (used.get(&self.spec.targets[i].device).copied().unwrap_or(0) as usize) < limits[i]
        };
        if self
            .spec
            .targets
            .iter()
            .enumerate()
            .any(|(i, t)| t.device == device && outstanding(i))
        {
            return Ok(None);
        }
        let now = now_ms();
        let mut stmt = self.runs.db.prepare(
            "SELECT device,updated_ms FROM run_attempts WHERE run=?1 AND state='running'",
        )?;
        let mut rows = stmt.query([&self.spec.run])?;
        let mut delay = None;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            let Some(i) = self.spec.targets.iter().position(|t| t.device == id) else {
                continue;
            };
            if !outstanding(i)
                || self
                    .down_until
                    .get(&id)
                    .is_some_and(|until| Instant::now() < *until)
            {
                continue;
            }
            let age = now.saturating_sub(row.get(1)?);
            let limit = service[i].saturating_add(250).min(30_000);
            if age < 0 || age as u64 >= limit {
                continue;
            }
            let left = Duration::from_millis(limit - age as u64);
            delay = Some(delay.map_or(left, |d: Duration| d.min(left)));
        }
        Ok(delay)
    }

    pub(super) fn learn(&mut self, receipt: &Receipt) {
        if self.settings.offline || self.spec.each_target || self.spec.targets.len() < 2 {
            return;
        }
        let online = &mut self.online;
        let id = &receipt.device;
        // A receipt without a prior capacity check cannot tell us how many
        // uses of a capped grant are left. Never hold a slot on that basis.
        if receipt.program.max_runs.is_some()
            || receipt.elapsed_ms.unwrap_or_default() == 0
            || online
                .programs
                .get(id)
                .is_some_and(|p| p != &receipt.program)
        {
            online.expected = Some(HashMap::new());
            return;
        }
        online
            .latest
            .insert(id.clone(), receipt.elapsed_ms.unwrap());
        if online.expected.is_none() {
            online
                .programs
                .entry(id.clone())
                .or_insert_with(|| receipt.program.clone());
            if online.programs.len() == self.spec.targets.len() {
                // Estimates are advisory. Failure to read old evidence must
                // not invalidate the current run's verified receipt.
                let times = self
                    .runs
                    .paired_timings(&self.spec, &online.programs)
                    .unwrap_or_default();
                online.expected = Some(
                    self.spec
                        .targets
                        .iter()
                        .map(|t| t.device.clone())
                        .zip(times)
                        .collect(),
                );
            }
        }
    }

    /// A slow idle worker can lengthen the tail if faster occupied slots
    /// can finish the entire backlog sooner. Bound the wait from the last
    /// transition to running, never from the current poll or progress event.
    pub(super) fn defer(
        &self,
        device: &str,
        load: &HashMap<String, usize>,
    ) -> Result<Option<Duration>> {
        let Some(estimate) = self.online.estimate(device) else {
            return Ok(None);
        };
        let slow = estimate.min(self.online.latest[device]);
        let slots = self.settings.worker_limit(&self.spec);
        if !load
            .iter()
            .any(|(id, n)| *n >= slots && self.online.estimate(id).is_some_and(|t| t < slow))
        {
            return Ok(None);
        }
        let mut stmt = self.runs.db.prepare(
            "SELECT device,updated_ms FROM run_attempts WHERE run=?1 AND state='running'",
        )?;
        let mut rows = stmt.query([&self.spec.run])?;
        let mut capacity = 0;
        let mut wait_ms = 2000;
        let now = now_ms();
        while let Some(row) = rows.next()? {
            let id = row.get::<_, String>(0)?;
            if self
                .down_until
                .get(&id)
                .is_some_and(|until| Instant::now() < *until)
                || load.get(&id).copied().unwrap_or_default() < slots
            {
                continue;
            }
            let Some(time) = self.online.estimate(&id) else {
                continue;
            };
            let fast = time.max(self.online.latest[&id]);
            let age = now.saturating_sub(row.get(1)?);
            // Allow one sampling tick of jitter, at most a watch interval.
            let limit = fast.saturating_add(250).min(2000);
            if fast >= slow || age < 0 || age as u64 >= limit {
                continue;
            }
            let age = age as u64;
            capacity += (slow.saturating_sub(fast.saturating_sub(age)) / fast).min(1024);
            wait_ms = wait_ms.min(limit - age);
        }
        if capacity == 0 {
            return Ok(None);
        }
        // Limit the indexed scan even if a peer reported an extreme time.
        let overflow = self.runs.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM run_tasks WHERE run=?1 AND state='pending' LIMIT 1 OFFSET ?2)",
            params![self.spec.run, capacity.min(1024)], |r| r.get::<_,bool>(0),
        )?;
        Ok((!overflow).then(|| Duration::from_millis(wait_ms)))
    }

    pub(super) fn preload(
        &self,
        load: &HashMap<String, usize>,
        used: &HashMap<String, u32>,
        service: &[u64],
    ) -> Result<Allocation> {
        if service.is_empty() {
            return Ok(Allocation::default());
        }
        let pending = self.runs.db.query_row(
            "SELECT count(*) FROM run_tasks WHERE run=?1 AND state='pending'",
            [&self.spec.run],
            |r| r.get::<_, usize>(0),
        )?;
        let lanes: Vec<_> = self
            .spec
            .targets
            .iter()
            .zip(service)
            .map(|(t, &service)| {
                let id = &t.device;
                let remaining = if self
                    .down_until
                    .get(id)
                    .is_some_and(|until| Instant::now() < *until)
                {
                    0
                } else {
                    self.programs[id]
                        .remaining_runs
                        .map_or(pending, |cap| {
                            cap.saturating_sub(used.get(id).copied().unwrap_or(0)) as usize
                        })
                        .min(pending)
                };
                Lane {
                    active: load.get(id).copied().unwrap_or(0),
                    remaining,
                    service,
                }
            })
            .collect();
        Ok(allocate(
            &lanes,
            self.settings.worker_limit(&self.spec),
            pending,
            self.settings.roi_attempt_ms,
            self.settings.concurrency,
            load.is_empty() && used.is_empty(),
        ))
    }
}

impl Runs {
    /// Compare only matching inputs already verified by this controller.
    /// Never run calibration tasks or let historical data grant a new target.
    pub(super) fn paired_timings(
        &self,
        spec: &Spec,
        programs: &BTreeMap<String, plan::ProgramInfo>,
    ) -> Result<Vec<u64>> {
        let Some(first) = programs.values().next() else {
            return Ok(vec![]);
        };
        if programs
            .values()
            .any(|p| p.digest != first.digest || p.snapshot != first.snapshot)
        {
            return Ok(vec![]);
        }
        let mut query = self.db.prepare(
            "SELECT t.args, r.receipt FROM run_receipts r
             JOIN run_tasks t ON t.run=r.run AND t.task=r.task
             WHERE r.rowid > (SELECT max(rowid)-512 FROM run_receipts)
               AND r.run!=?1 AND t.state='valid' ORDER BY r.rowid DESC",
        )?;
        let mut rows = query.query([&spec.run])?;
        let mut by_args = BTreeMap::new();
        let now = now_ms();
        while let Some(row) = rows.next()? {
            let Ok(receipt) = serde_json::from_str::<Receipt>(&row.get::<_, String>(1)?) else {
                continue;
            };
            let Some(ms) = receipt.elapsed_ms.filter(|&n| n > 0) else {
                continue;
            };
            if !(now - 86_400_000..=now).contains(&receipt.collected_ms)
                || !programs
                    .get(&receipt.device)
                    .is_some_and(|p| p.matches(receipt.program))
            {
                continue;
            }
            let Ok(args) = serde_json::from_str::<Vec<String>>(&row.get::<_, String>(0)?) else {
                continue;
            };
            if args.len() == spec.params.len()
                && args
                    .iter()
                    .zip(&spec.params)
                    .all(|(arg, (_, values))| values.contains(arg))
                && let Some(i) = spec.targets.iter().position(|t| t.device == receipt.device)
            {
                let times = by_args
                    .entry(args)
                    .or_insert_with(|| vec![0; spec.targets.len()]);
                if times[i] == 0 {
                    times[i] = ms;
                }
            }
        }
        // Average over the same set on every worker. A single observation or
        // unmatched inputs leave the original least-loaded policy intact.
        let mut totals = vec![0u128; spec.targets.len()];
        let mut matched = 0;
        for times in by_args.values().filter(|v| !v.contains(&0)) {
            matched += 1;
            for (total, ms) in totals.iter_mut().zip(times) {
                *total += u128::from(*ms);
            }
        }
        if matched < 2 {
            return Ok(vec![]);
        }
        Ok(totals.into_iter().map(|t| (t / matched) as u64).collect())
    }
}

#[cfg(test)]
mod oracle;

#[cfg(test)]
fn split_capped(
    lanes: &[Lane],
    slots: usize,
    pending: usize,
    price: Option<u32>,
    concurrency: usize,
) -> Vec<usize> {
    allocate(lanes, slots, pending, price, concurrency, true).limits
}

#[cfg(test)]
fn split(lanes: &[Lane], slots: usize, pending: usize, price: Option<u32>) -> Vec<usize> {
    split_capped(lanes, slots, pending, price, slots * lanes.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lane(service: u64, remaining: usize) -> Lane {
        Lane {
            active: 0,
            remaining,
            service,
        }
    }

    #[test]
    fn a_shared_slot_cannot_run_on_two_devices_at_once() {
        let lanes = [lane(100, 8), lane(200, 8)];
        assert_eq!(split(&lanes, 2, 8, Some(10)), [6, 2]);
        assert_eq!(split_capped(&lanes, 2, 8, Some(10), 2), [8, 0]);
        let lanes = [lane(100, 8), lane(101, 8)];
        assert_eq!(split_capped(&lanes, 2, 3, Some(10), 2), [3, 0]);
        let lanes = [lane(100, 3), lane(101, 8)];
        assert_eq!(split_capped(&lanes, 2, 5, Some(10), 2), [3, 2]);
    }

    #[test]
    fn price_intervals_preserve_the_earliest_minimum() {
        // Every subset of the internal cut points describes a different
        // staircase of decreasing charges, including flat runs and ties.
        for mask in 0u32..256 {
            let mut prices = vec![(20, 4)];
            for i in 0..8 {
                let (price, since) = *prices.last().unwrap();
                prices.push(if mask & (1 << i) != 0 {
                    (price - 2, i + 5)
                } else {
                    (price, since)
                });
            }
            for incumbent in [(72, 3), (84, 6), (120, 8), (180, 12)] {
                let price_by = |deadline: u128| prices[(deadline.min(12) - 4) as usize];
                for capacity in [None, Some((0, 2)), Some((2, 3)), Some((1, 4))] {
                    let (target, deadline) = (4..=12)
                        .map(|d| {
                            let price: u128 = price_by(d).0;
                            let t = capacity.map_or(d, |(fee, k)| d.max((price - fee).div_ceil(k)));
                            ((t * price, t), d)
                        })
                        .min()
                        .unwrap();
                    let found =
                        later_deadline(4, prices.last().unwrap().0, incumbent, capacity, price_by);
                    assert_eq!(found, (target < incumbent).then_some(deadline));
                }
            }
        }
    }

    #[test]
    fn large_shared_queues_can_stop_using_an_expensive_worker() {
        let n = 100_000;
        let lanes = [10, 1000, 1001, 1002, 1003].map(|p| lane(p, n));
        for slots in 2..5 {
            // One 1,000 ms task only saves 10 ms on the bottleneck
            // worker while adding at least 990 ms of billable time.
            assert_eq!(split_capped(&lanes, 1, n, Some(10), slots), [n, 0, 0, 0, 0]);
        }
    }

    #[test]
    fn shared_roi_needs_room_for_whole_tasks() {
        let lanes = [lane(4, 1), lane(4, 4), lane(8, 4)];
        // Both plans finish at 12. The cheaper one avoids the slow worker.
        assert_eq!(split_capped(&lanes, 1, 4, Some(1), 2), [1, 3, 0]);
        assert_eq!(split_capped(&lanes, 1, 4, None, 2), [1, 2, 1]);
        let slower = slots::partition(&lanes, &[1, 2, 1], 10, 20, &mut 4096).unwrap();
        assert_eq!(slower.time, 12);
        // The shortest two jobs already prove the optimum without searching.
        let lanes = [lane(3, 1), lane(4, 1), lane(5, 1)];
        let mut budget = 1;
        let plan = slots::partition(&lanes, &[1, 1, 1], 6, 12, &mut budget).unwrap();
        assert_eq!(plan.time, 7);
        assert_eq!(budget, 1);
    }

    #[test]
    fn the_shortest_half_can_certify_an_optimal_partition() {
        let lanes = [3, 3, 2, 2, 2].map(|t| lane(t, 1));
        let counts = [1; 5];
        let better = slots::partition(&lanes, &counts, 6, 12, &mut 4096).unwrap();
        assert_eq!(better.time, 6);
        let mut starts: Vec<_> = better
            .starts(&lanes, &counts)
            .iter()
            .map(|s| s.at(0))
            .collect();
        starts.sort_unstable();
        assert_eq!(starts, [0, 0, 2, 3, 4]);
    }

    #[test]
    fn equivalent_loads_leave_room_to_find_the_best_partition() {
        let counts = [7, 5, 8, 8, 12, 3];
        let lanes = [47, 35, 39, 39, 39, 52].map(|t| lane(t, 43));
        let work = lanes
            .iter()
            .zip(counts)
            .map(|(l, n)| u128::from(l.service) * n as u128)
            .sum::<u128>();
        let plan = slots::partition(&lanes, &counts, work.div_ceil(2), work, &mut 4096).unwrap();
        assert_eq!(plan.time, 876);
    }

    #[test]
    fn two_slots_start_a_long_job_before_the_short_queue() {
        let lanes = [lane(2, 1), lane(2, 1), lane(4, 1)];
        let plan = allocate(&lanes, 1, 3, Some(1), 2, true);
        assert_eq!(plan.limits, [1, 1, 1]);
        assert_eq!(plan.rank(2, 0).0, 0);
        assert_eq!(plan.rank(0, 0).0 + plan.rank(1, 0).0, 2);
        assert!(matches!(
            allocate(&lanes, 1, 3, None, 2, true).order,
            Order::Balanced
        ));
        assert!(matches!(
            allocate(&lanes, 1, 3, Some(1), 3, true).order,
            Order::Balanced
        ));
    }

    #[test]
    fn minimizing_time_alone_can_waste_worker_seconds() {
        // Filling the slow slot at t=2 and five fast slots by t=3 costs 7.
        // Six fast slots by t=3 cost 6 and leave the slow grant unspent.
        assert_eq!(split(&[lane(1, 6), lane(2, 1)], 2, 6, None), [6, 0]);
        assert_eq!(split(&[lane(1, 5), lane(2, 1)], 2, 6, None), [5, 1]);
        assert!(split(&[lane(1, 4), lane(2, 1)], 2, 6, None).is_empty());
        let mut slow = lane(u64::MAX, 8);
        slow.active = 2;
        assert_eq!(split(&[lane(1, 8), slow], 1, 7, Some(10)), [7, 2]);
    }

    #[test]
    fn roi_can_prefer_an_extra_wave_but_respects_budgets_and_pinned_work() {
        let mut lanes = [lane(100, 8), lane(400, 8)];
        assert_eq!(split(&lanes, 1, 8, None), [7, 1]);
        assert_eq!(split(&lanes, 1, 8, Some(10)), [8, 0]);
        assert_eq!(split(&lanes, 1, 8, Some(200)), [7, 1]);
        lanes[0].remaining = 7;
        assert_eq!(split(&lanes, 1, 8, Some(10)), [7, 1]);
        lanes[1].active = 2;
        assert_eq!(split(&lanes, 1, 6, Some(10)), [6, 2]);
    }

    #[test]
    #[ignore = "enumerate every feasible split under synthetic times and grant limits"]
    fn bench_offline() {
        let mut cases = 0;
        let mut missed = 0;
        for a in 1..=8 {
            for b in 1..=8 {
                let rates = [a, b];
                for slots in 1..=4 {
                    for first in 1..=8 {
                        for second in 1..=8 {
                            let lanes = [lane(a, first), lane(b, second)];
                            let objective = |x: usize, y: usize| {
                                let time = (x.div_ceil(slots) as u64 * rates[0])
                                    .max(y.div_ceil(slots) as u64 * rates[1]);
                                (time, x as u64 * rates[0] + y as u64 * rates[1])
                            };
                            for n in 1..=first + second {
                                let best = (n.saturating_sub(second)..=n.min(first))
                                    .map(|x| objective(x, n - x))
                                    .min()
                                    .unwrap();
                                let counts = split(&lanes, slots, n, None);
                                assert_eq!(counts[0] + counts[1], n);
                                assert!(counts[0] <= first && counts[1] <= second);
                                missed += usize::from(objective(counts[0], counts[1]) != best);
                                for price in [0, 1, 10] {
                                    let roi = |x: usize| {
                                        let (time, work) = objective(x, n - x);
                                        (time * (work + n as u64 * u64::from(price)), time)
                                    };
                                    let best = (n.saturating_sub(second)..=n.min(first))
                                        .map(roi)
                                        .min()
                                        .unwrap();
                                    let counts = split(&lanes, slots, n, Some(price));
                                    assert_eq!(counts[0] + counts[1], n);
                                    assert!(counts[0] <= first && counts[1] <= second);
                                    assert_eq!(roi(counts[0]), best);
                                }
                                cases += 1;
                            }
                        }
                    }
                }
            }
        }
        println!(
            "offline cases={cases} roi_cases={} suboptimal_time_or_cost={missed}",
            cases * 3
        );
        assert_eq!(missed, 0);
    }
}
