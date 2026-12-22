//! Shared jobs on workers with more than one local slot. Each worker
//! still has one grant limit and a single place in the dispatch order.
use super::{Allocation, Lane, Order, search};
use std::{
    cmp::Reverse,
    collections::{BTreeSet, BinaryHeap},
};

struct Queue<'a> {
    workers: &'a [Lane],
    per_device: usize,
    slots: usize,
    tasks: usize,
    fee: u32,
}

struct Forecast {
    cost: u64,
    // Device and aggregate capacity used by the initial price search.
    relaxed: u64,
    // Fixed-count bounds that also account for whole tasks.
    lower: u64,
    upper: u64,
    // Earliest time when a faster worker can take a job from a slower one.
    next_discount: u64,
}

pub(super) fn improve(
    workers: &[Lane],
    per_device: usize,
    slots: usize,
    tasks: usize,
    fee: u32,
    plan: &mut Allocation,
) {
    // If all the chosen workers can keep their slots, the initial
    // allocation already achieves its lower bound.
    if plan
        .limits
        .iter()
        .map(|&n| n.min(per_device))
        .sum::<usize>()
        <= slots
    {
        return;
    }
    let queue = Queue {
        workers,
        per_device,
        slots,
        tasks,
        fee,
    };
    let mut by_speed: Vec<_> = (0..workers.len()).collect();
    by_speed.sort_by_key(|&i| workers[i].service);
    let mut time = queue.balanced(&plan.limits);
    let mut projected = queue.forecast(&by_speed, &plan.limits);
    // The initial search minimizes the product using device limits
    // and total capacity. Stop if that optimistic estimate is attained.
    if time == projected.relaxed {
        return;
    }
    let short = tasks <= super::refine::MAX_TASKS;
    if short && let Some((end, new)) = queue.choose(&by_speed, time, projected.cost, &plan.limits) {
        time = end;
        projected = queue.forecast(&by_speed, &new.limits);
        *plan = new;
    }

    // Skip a second price search if the current charge and
    // finish earn at least sqrt(128/129) of the relaxed ROI bound.
    // A strict improvement in order can follow from the bound alone.
    let close = if short {
        0
    } else {
        projected.relaxed + projected.relaxed / 128
    };
    if time > projected.upper
        && (projected.upper <= close || projected.upper < projected.next_discount)
    {
        plan.order = queue.waves();
        return;
    }
    // Replaying one launch per job still costs little on a medium
    // queue. Reserve it for larger gaps above 8,192 launches.
    if tasks > 8_192 && time <= close {
        return;
    }
    if time > projected.lower + projected.lower / 512 {
        let previous = std::mem::replace(&mut plan.order, queue.waves());
        let finish = queue.replay(plan).0;
        if finish < time {
            time = finish;
        } else {
            plan.order = previous;
        }
    }
    if time > close && time >= projected.next_discount {
        queue.discount(&by_speed, plan, time, projected.cost);
    }
}

impl Queue<'_> {
    fn waves(&self) -> Order {
        Order::Waves(
            self.per_device,
            self.workers.iter().map(|w| w.service).collect(),
        )
    }

    fn choose(
        &self,
        by_speed: &[usize],
        time: u64,
        cost: u64,
        counts: &[usize],
    ) -> Option<(u64, Allocation)> {
        let key = |t: u64, c: u64| (u128::from(t) * u128::from(c), t);
        let mut best = key(time, cost);
        let mut selected = None;
        // Keep counts fixed, then allow changes if some grants have
        // room. Compare each against the same time and price limits.
        let fixed = self
            .workers
            .iter()
            .zip(counts)
            .all(|(w, &c)| c == w.remaining);
        for limits in [Some(counts), None] {
            if fixed && limits.is_none() {
                break;
            }
            let trial = self.propose(by_speed, limits);
            let (end, price) = self.replay(&trial);
            if end <= time && price <= cost && key(end, price) < best {
                best = key(end, price);
                selected = Some((end, trial));
            }
        }
        selected
    }

    // A feasible order can take longer than the price search predicted.
    // Use that extra time for cheaper work only if replay still finishes
    // by the same deadline, with a strictly smaller bill.
    fn discount(&self, by_speed: &[usize], plan: &mut Allocation, time: u64, cost: u64) {
        let mut left = self.tasks;
        let mut limits = vec![0; self.workers.len()];
        for &i in by_speed {
            let w = &self.workers[i];
            let waves = (time / w.service).min(left as u64) as usize;
            let take = left.min(w.remaining).min(self.per_device * waves);
            limits[i] = take;
            left -= take;
            if left == 0 {
                break;
            }
        }
        debug_assert_eq!(left, 0);
        let trial = Allocation {
            limits,
            order: self.waves(),
        };
        let (end, price) = self.replay(&trial);
        if end <= time && price < cost {
            *plan = trial;
        }
    }

    // Starting from the load-balancing policy, each free slot goes to
    // the least occupied worker, breaking ties by declaration order.
    // A worker keeps its current slots while it has more jobs to launch.
    // We only have to simulate the times it gains another slot.
    fn balanced(&self, limits: &[usize]) -> u64 {
        let mut lanes = vec![Vec::<(u64, usize)>::new(); self.workers.len()];
        let mut end = vec![0; self.slots];
        let mut free = 0;
        for depth in 0..self.per_device {
            let mut changed = false;
            for (i, worker) in self.workers.iter().enumerate() {
                let state = &mut lanes[i];
                if limits[i] <= depth || state.len() != depth {
                    continue;
                }
                let p = worker.service;
                let now = end[free];
                // Once any slot has run out of work, this worker cannot
                // use another. That slot may already be serving a peer.
                if state.iter().any(|&(t, _)| t <= now) {
                    continue;
                }
                // Existing slots keep jobs starting exactly at 'now'.
                // Only redistribute jobs due to start strictly later.
                let remaining = if depth == 0 {
                    limits[i] as u64
                } else {
                    state.iter().map(|&(t, _)| (t - now - 1) / p).sum()
                };
                if remaining == 0 {
                    continue;
                }
                for (t, _) in state.iter_mut() {
                    *t = now + 1 + (*t - now - 1) % p;
                }
                // All next releases are in (now, now+p]. Their order
                // repeats because the service time is the same.
                state.sort_unstable();
                state.push((now + p, free));
                let rest = remaining - 1;
                for (j, (t, slot)) in state.iter_mut().enumerate() {
                    *t += p * rest.saturating_sub(j as u64).div_ceil(depth as u64 + 1);
                    end[*slot] = *t;
                }
                changed = true;
                free = (0..self.slots).min_by_key(|&a| end[a]).unwrap();
            }
            if !changed {
                break;
            }
        }
        *end.iter().max().unwrap()
    }

    // With fixed counts, rotate each worker's launches among its slots.
    // The next available lane has the longest remaining work on that
    // device. Each waiting lane has at most as much left as every running
    // lane had at its last start, or it would have kept a slot. Hence
    // shared capacity plus one job per occupied slot bounds the finish.
    fn forecast(&self, by_speed: &[usize], limits: &[usize]) -> Forecast {
        let mut peak = 0;
        let mut work = 0;
        let mut tail = 0;
        let mut slowest = 0;
        let mut fastest = u64::MAX;
        let mut next_discount = u64::MAX;
        let mut jobs = 0;
        let mut left = self.slots;
        let mut waves = 0;
        for &i in by_speed.iter().rev() {
            let n = limits[i];
            let p = self.workers[i].service;
            let cap = self.workers[i].remaining;
            if cap > 0 {
                fastest = p;
            }
            if n < cap && p < slowest {
                next_discount = next_discount.min(p * (n / self.per_device + 1) as u64);
            }
            if n > 0 {
                slowest = slowest.max(p);
            }
            jobs += n;
            waves = waves.max(jobs.div_ceil(self.slots) as u64 * p);
            peak = peak.max(n.div_ceil(self.per_device) as u64 * p);
            work += n as u64 * p;
            let count = left.min(n).min(self.per_device);
            tail += count as u64 * p;
            left -= count;
        }
        let relaxed = peak
            .max(work.div_ceil(self.slots as u64))
            .max(fastest * jobs.div_ceil(self.slots) as u64);
        Forecast {
            cost: work + jobs as u64 * u64::from(self.fee),
            relaxed,
            lower: relaxed.max(waves),
            upper: peak.max((work + tail) / self.slots as u64),
            next_discount,
        }
    }

    fn propose(&self, by_speed: &[usize], limits: Option<&[usize]>) -> Allocation {
        let mut lanes = Vec::with_capacity(self.tasks);
        let mut owner = Vec::with_capacity(self.tasks);
        for &i in by_speed {
            let worker = &self.workers[i];
            let cap = limits.map_or(worker.remaining, |c| c[i]);
            // With equal durations, starts on a device can rotate among
            // its slots. The j-th slot can receive ceil((cap-j)/s) jobs.
            // No job ever needs a slot outside the fastest 'tasks' slots.
            for j in 0..self.per_device.min(cap).min(self.tasks - lanes.len()) {
                lanes.push(Lane {
                    active: 0,
                    remaining: (cap - j).div_ceil(self.per_device),
                    service: worker.service,
                });
                owner.push(i);
            }
        }
        let split = search(&lanes, 1, self.tasks, Some(self.fee), self.slots, true);
        let mut order = Vec::with_capacity(self.tasks);
        let mut limits = vec![0; self.workers.len()];
        for (i, &n) in split.limits.iter().enumerate() {
            limits[owner[i]] += n;
            for j in 0..n {
                order.push((split.rank(i, j), i, j));
            }
        }
        order.sort_unstable();
        let mut positions = vec![vec![]; limits.len()];
        for (pos, (_, i, _)) in order.into_iter().enumerate() {
            positions[owner[i]].push(pos);
        }
        Allocation {
            limits,
            order: Order::Sequence(positions),
        }
    }

    // Replay the per-device order after merging. A worker can
    // take its next launch on any free slot. Durations and fees fit
    // u32, so 100,000 durations and charges fit u64.
    fn replay(&self, plan: &Allocation) -> (u64, u64) {
        let mut busy = BinaryHeap::<Reverse<(u64, usize)>>::new();
        let mut active = vec![0; self.workers.len()];
        let mut used = active.clone();
        let mut now = 0;
        let mut finish = 0;
        let mut cost = self.tasks as u64 * u64::from(self.fee);
        // Keep one entry per eligible worker. A completion changes
        // the load tie-break even if the worker was already eligible.
        let mut ready = BTreeSet::new();
        for (i, &count) in plan.limits.iter().enumerate() {
            if count > 0 {
                ready.insert((plan.rank(i, 0), 0, i));
            }
        }
        for _ in 0..self.tasks {
            while busy.len() == self.slots || ready.is_empty() {
                let &Reverse((end, _)) = busy.peek().expect("unfinished work requires a busy slot");
                now = end;
                while busy.peek().is_some_and(|&Reverse((end, _))| end == now) {
                    let Reverse((_, i)) = busy.pop().unwrap();
                    active[i] -= 1;
                    if used[i] < plan.limits[i] {
                        let rank = plan.rank(i, used[i]);
                        if active[i] + 1 < self.per_device {
                            ready.remove(&(rank, active[i] + 1, i));
                        }
                        ready.insert((rank, active[i], i));
                    }
                }
            }
            let (_, _, i) = ready.pop_first().unwrap();
            let duration = self.workers[i].service;
            active[i] += 1;
            used[i] += 1;
            if used[i] < plan.limits[i] && active[i] < self.per_device {
                ready.insert((plan.rank(i, used[i]), active[i], i));
            }
            cost += duration;
            finish = finish.max(now + duration);
            busy.push(Reverse((now + duration, i)));
        }
        (finish, cost)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matrix::placement::allocate;

    #[test]
    fn two_slow_jobs_can_start_together_on_one_worker() {
        let workers = [(200, 1), (200, 1), (400, 2)].map(|(service, remaining)| Lane {
            active: 0,
            remaining,
            service,
        });
        let make = |fee, fresh| allocate(&workers, 2, 4, fee, 3, fresh);
        let queue = Queue {
            workers: &workers,
            per_device: 2,
            slots: 3,
            tasks: 4,
            fee: 10,
        };
        let before = make(Some(10), false);
        assert_eq!(queue.replay(&before), (600, 1240));
        assert!(matches!(make(None, true).order, Order::Balanced));
        let plan = make(Some(10), true);
        assert_eq!(plan.limits, [1, 1, 2]);
        assert_eq!(queue.replay(&plan), (400, 1240));
        let first = (0..3)
            .filter(|&i| plan.rank(i, 0) < plan.rank(2, 1))
            .count();
        assert!(first <= 2);
    }

    #[test]
    fn compressed_finish_and_wave_bounds_agree_with_event_replay() {
        for rates in [[1, 1, 1], [1, 2, 5], [u64::from(u32::MAX), 3, 7]] {
            let workers = rates.map(|service| Lane {
                active: 0,
                remaining: 5,
                service,
            });
            let mut by_speed = [0, 1, 2];
            by_speed.sort_by_key(|&i| rates[i]);
            for (per_device, slots) in [(2, 2), (2, 3), (3, 4), (3, 8)] {
                for counts in 1..216 {
                    let limits = vec![counts % 6, counts / 6 % 6, counts / 36];
                    let queue = Queue {
                        workers: &workers,
                        per_device,
                        slots,
                        tasks: limits.iter().sum(),
                        fee: 10,
                    };
                    let Forecast {
                        lower: low,
                        upper: high,
                        ..
                    } = queue.forecast(&by_speed, &limits);
                    let mut plan = Allocation {
                        limits,
                        order: Order::Balanced,
                    };
                    let time = queue.replay(&plan).0;
                    assert_eq!(time, queue.balanced(&plan.limits));
                    assert!(time >= low);
                    plan.order = Order::Waves(per_device, rates.to_vec());
                    assert!((low..=high).contains(&queue.replay(&plan).0));
                }
            }
        }
    }

    #[test]
    fn large_queues_keep_the_same_counts_and_prioritize_long_waves() {
        let workers = [(1, 25_000), (1, 25_000), (2, 50_000)].map(|(service, remaining)| Lane {
            active: 0,
            remaining,
            service,
        });
        let queue = Queue {
            workers: &workers,
            per_device: 2,
            slots: 3,
            tasks: 100_000,
            fee: 10,
        };
        let plan = |fresh| allocate(&workers, 2, 100_000, Some(10), 3, fresh);
        let baseline = plan(false);
        assert!(matches!(baseline.order, Order::Balanced));
        let improved = plan(true);
        assert!(matches!(improved.order, Order::Waves(..)));
        assert_eq!(baseline.limits, improved.limits);
        assert_eq!(queue.balanced(&baseline.limits), 62_500);
        assert_eq!(queue.replay(&improved), (50_000, 1_150_000));
    }

    #[test]
    fn a_missed_deadline_can_free_cheaper_capacity() {
        // At five seconds the cheapest assignment needs six 3-second
        // jobs. They must all overlap at the midpoint. The last worker
        // needs both its slots throughout, exceeding the global cap.
        // At six seconds it can take two more jobs and cut the charge.
        for scale in [1usize, 16] {
            let workers = [
                (1000, 3),
                (3000, 3),
                (1000, 1),
                (3000, 2),
                (3000, 3),
                (1000, 20),
            ]
            .map(|(service, uses)| Lane {
                active: 0,
                remaining: uses * scale,
                service,
            });
            let queue = Queue {
                workers: &workers,
                per_device: 2 * scale,
                slots: 7 * scale,
                tasks: 20 * scale,
                fee: 10,
            };
            let plan = |fresh| {
                allocate(
                    &workers,
                    queue.per_device,
                    queue.tasks,
                    Some(10),
                    queue.slots,
                    fresh,
                )
            };
            let before = queue.replay(&plan(false));
            let after = plan(true);
            assert_eq!(before.1, 32_200 * scale as u64);
            assert_eq!(after.limits[5], 12 * scale);
            assert_eq!(queue.replay(&after), (6000, 28_200 * scale as u64));
            assert!(before.0 >= 6000);
        }
    }

    #[test]
    fn projection_respects_shared_grants_and_full_width_times() {
        let lanes: Vec<_> = (0..128)
            .map(|i| Lane {
                active: 0,
                remaining: if i % 3 == 0 { 3 } else { 2 },
                service: u64::from(u32::MAX) - i,
            })
            .collect();
        for slots in [2, 3, 63, 127, 255] {
            let queue = Queue {
                workers: &lanes,
                per_device: 2,
                slots,
                tasks: 256,
                fee: u32::MAX,
            };
            let base = allocate(&lanes, 2, 256, Some(u32::MAX), slots, false);
            let plan = allocate(&lanes, 2, 256, Some(u32::MAX), slots, true);
            assert_eq!(plan.limits.iter().sum::<usize>(), 256);
            assert!(
                lanes
                    .iter()
                    .zip(&plan.limits)
                    .all(|(w, &n)| n <= w.remaining)
            );
            let (time, cost) = queue.replay(&base);
            let (end, price) = queue.replay(&plan);
            assert!(end <= time && price <= cost);
        }
        let long = allocate(&lanes, 2, 257, Some(0), 2, true);
        assert_eq!(long.limits.iter().sum::<usize>(), 257);
        assert!(!matches!(long.order, Order::Sequence(_)));
        assert!(
            allocate(&lanes, 2, 1000, Some(0), 2, true)
                .limits
                .is_empty()
        );
    }
}
