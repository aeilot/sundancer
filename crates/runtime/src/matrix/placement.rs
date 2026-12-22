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
fn split(lanes: &[Lane], slots: usize, pending: usize) -> Vec<usize> {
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
    // a maliciously large value. Offline runs have at most 1024 tasks.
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
    let mut limits: Vec<_> = lanes.iter().map(|l| l.active).collect();
    let mut left = pending;
    for i in order {
        let n = available(&lanes[i], low).min(left);
        limits[i] += n;
        left -= n;
    }
    debug_assert_eq!(left, 0);
    limits
}

impl Runner<'_> {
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
        Ok(split(
            &lanes,
            self.settings.worker_limit(&self.spec),
            pending,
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
    fn minimizing_time_alone_can_waste_worker_seconds() {
        // Filling the slow slot at t=2 and five fast slots by t=3 costs 7.
        // Six fast slots by t=3 cost 6 and leave the slow grant unspent.
        assert_eq!(split(&[lane(1, 6), lane(2, 1)], 2, 6), [6, 0]);
        assert_eq!(split(&[lane(1, 5), lane(2, 1)], 2, 6), [5, 1]);
        assert!(split(&[lane(1, 4), lane(2, 1)], 2, 6).is_empty());
        let mut slow = lane(u64::MAX, 8);
        slow.active = 2;
        assert_eq!(split(&[lane(1, 8), slow], 1, 7), [7, 2]);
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
                                let counts = split(&lanes, slots, n);
                                assert_eq!(counts[0] + counts[1], n);
                                assert!(counts[0] <= first && counts[1] <= second);
                                missed += usize::from(objective(counts[0], counts[1]) != best);
                                cases += 1;
                            }
                        }
                    }
                }
            }
        }
        println!("offline cases={cases} suboptimal_time_or_cost={missed}");
        assert_eq!(missed, 0);
    }
}
