//! Optional estimates for shared queues. The controller can neither
//! move an accepted task nor assume the worker will admit a predicted slot.
use super::*;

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

/// For equal jobs a worker can finish floor(time / service) waves. Find
/// the minimum feasible finish time, then fill the cheapest slots available
/// by that time. The returned limits include already pinned work.
fn split_capped(
    lanes: &[Lane],
    slots: usize,
    pending: usize,
    attempt_ms: Option<u32>,
    concurrency: usize,
) -> Vec<usize> {
    if pending == 0 || lanes.iter().map(|l| l.remaining).sum::<usize>() < pending {
        return vec![];
    }
    let finish = |l: &Lane, n: usize| n.div_ceil(slots) as u128 * u128::from(l.service);
    let available = |l: &Lane, time: u128| {
        let done = time / u128::from(l.service) * slots as u128;
        done.saturating_sub(l.active as u128)
            .min(l.remaining as u128) as usize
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
        if lanes.iter().map(|l| available(l, mid)).sum::<usize>() >= pending {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    let mut order: Vec<_> = (0..lanes.len()).collect();
    order.sort_by_key(|&i| (lanes[i].service, lanes[i].active));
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
    // A wall time beyond u32 ms is outside the useful range for recent
    // history. Don't multiply arbitrary peer-supplied u64 values together.
    let price = attempt_ms.filter(|_| lanes.iter().all(|l| l.service <= u32::MAX.into()));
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
    let mut best = Vec::new();
    let mut best_key = (u128::MAX, u128::MAX);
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
        let Some(floor) = minimum_cost else {
            return limits;
        };
        let time = if shared {
            let work = cost - tasks as u128 * u128::from(price.unwrap_or_default());
            low.max(work.div_ceil(concurrency as u128))
        } else {
            low
        };
        let key = (time * cost, time);
        if key < best_key {
            best_key = key;
            best.clone_from(&limits);
        }
        if next == u128::MAX || next * floor >= best_key.0 {
            return best;
        }
        debug_assert!(next > low);
        low = next;
    }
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
    ) -> Result<Vec<usize>> {
        if service.is_empty() {
            return Ok(vec![]);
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
        Ok(split_capped(
            &lanes,
            self.settings.worker_limit(&self.spec),
            pending,
            self.settings.roi_attempt_ms,
            self.settings.concurrency,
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
