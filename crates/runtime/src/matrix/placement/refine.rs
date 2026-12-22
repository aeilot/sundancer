//! Replay whole tasks on serial workers. Keep the existing order unless
//! a faster order or a more efficient allocation passes the price check.
use super::{Allocation, Lane, Order};
use std::{cmp::Reverse, collections::BinaryHeap};

pub(super) const MAX_TASKS: usize = 256;

struct Queue<'a> {
    lanes: &'a [Lane],
    counts: &'a [usize],
    slots: usize,
    floor: u64,
}

#[derive(Clone, Copy)]
enum Priority<'a> {
    Current(&'a Order),
    LookAhead,
    Longer,
    Shorter,
}

// At most 256 tasks, each at most u32::MAX milliseconds. Even doubled
// loads and worker charges including the common fee fit u64.
pub(super) fn improve(
    lanes: &[Lane],
    by_speed: &[usize],
    slots: usize,
    estimate: u128,
    fee: u32,
    plan: &mut Allocation,
) {
    let (time, work) = reorder(lanes, by_speed, slots, estimate, plan);
    let mut jobs = 0usize;
    let mut workers = 0;
    let mut peak = 0;
    let mut next = u64::MAX;
    let mut slowest = 0;
    for &i in by_speed.iter().rev() {
        let n = plan.limits[i];
        let p = lanes[i].service;
        if n > 0 {
            jobs += n;
            workers += 1;
            peak = peak.max(n as u64 * p);
            slowest = slowest.max(p);
        }
        if n < lanes[i].remaining && p < slowest {
            next = next.min((n + 1) as u64 * p);
        }
    }
    if workers <= slots || jobs <= slots + 1 {
        return;
    }
    let fixed = jobs as u64 * u64::from(fee);
    let mut incumbent = (time, work + fixed);
    // Replaying the order can expose room for another cheap task.
    // Also try freeing one task from the longest serial queue. This
    // can require a more expensive worker, so bound the premium below.
    for (horizon, buy_time) in [(next, false), (peak - 1, true)] {
        if horizon > incumbent.0 {
            continue;
        }
        let mut left = jobs;
        let mut limits = vec![0; lanes.len()];
        let mut load = 0;
        let mut work = 0;
        for &i in by_speed {
            let p = lanes[i].service;
            let n = lanes[i]
                .remaining
                .min((horizon / p).min(left as u64) as usize);
            // All remaining jobs are at least this long. At least one
            // slot must run ceil(left / slots) of them.
            load = load.max(p * left.div_ceil(slots) as u64);
            limits[i] = n;
            work += p * n as u64;
            load = load.max(p * n as u64);
            left -= n;
            if left == 0 {
                break;
            }
        }
        let lower = load.max(work.div_ceil(slots as u64));
        let cost = work + fixed;
        if left > 0
            || (!buy_time && cost >= incumbent.1)
            || limits == plan.limits
            || !worthwhile(incumbent, (lower, cost))
        {
            continue;
        }
        let mut trial = Allocation {
            limits,
            order: Order::Longest(lanes.iter().map(|l| l.service).collect()),
        };
        let (finish, _) = reorder(lanes, by_speed, slots, lower.into(), &mut trial);
        if worthwhile(incumbent, (finish, cost)) {
            incumbent = (finish, cost);
            *plan = trial;
        }
    }
}

// Only the earlier deadline may buy a faster finish. Cap the extra
// charge at 2% and require at least 1% more ROI. Compare squared scores
// in u128 to keep the boundary exact. Never accept a slower order.
fn worthwhile((time, cost): (u64, u64), (other, price): (u64, u64)) -> bool {
    if other > time {
        return false;
    }
    if price <= cost {
        return other < time || price < cost;
    }
    100 * price <= 102 * cost
        && 10_201 * u128::from(price) * u128::from(other)
            <= 10_000 * u128::from(cost) * u128::from(time)
}

fn reorder(
    lanes: &[Lane],
    by_speed: &[usize],
    slots: usize,
    estimate: u128,
    plan: &mut Allocation,
) -> (u64, u64) {
    let mut jobs = 0usize;
    let (mut floor, mut work, mut active) = (0, 0, 0);
    for &i in by_speed.iter().rev() {
        let n = plan.limits[i];
        if n > 0 {
            let p = lanes[i].service;
            active += 1;
            jobs += n;
            work += n as u64 * p;
            // At least one slot gets this many jobs of length >= p.
            floor = floor.max(n.max(jobs.div_ceil(slots)) as u64 * p);
        }
    }
    floor = floor.max(work.div_ceil(slots as u64));
    if active <= slots {
        return (floor, work);
    }
    // A short queue already has an executable time. The large-queue
    // estimate may only be a lower bound, so always replay that order.
    let close = floor + floor / 512;
    if matches!(plan.order, Order::Sequence(_)) && estimate <= close.into() {
        return (estimate as u64, work);
    }
    let queue = Queue {
        lanes,
        counts: &plan.limits,
        slots,
        floor,
    };
    let mut path = Vec::with_capacity(jobs);
    let mut best = Vec::new();
    let mut time = queue.ranked(Priority::Current(&plan.order), u64::MAX, &mut path);
    for rule in [Priority::LookAhead, Priority::Longer, Priority::Shorter] {
        if time <= close {
            break;
        }
        let other = queue.ranked(rule, time, &mut path);
        if other < time {
            time = other;
            std::mem::swap(&mut best, &mut path);
        }
    }
    // Only pay for balancing when the time bound leaves appreciable room.
    if time > floor + floor / 128 {
        // Best fit can crowd a slot even when the time bound itself is
        // unattainable. Try packing halfway to the current finish. Group
        // equal durations by increasing chain length on this second pass.
        for pass in 0..2 {
            if pass != 0 && time <= floor + floor / 64 {
                break;
            }
            let groups = if pass == 0 {
                queue.balance(by_speed, floor)
            } else {
                let mut order = by_speed.to_vec();
                order.sort_unstable_by_key(|&i| {
                    (queue.duration(i), Reverse(queue.counts[i]), Reverse(i))
                });
                queue.balance(&order, floor + (time - floor) / 2)
            };
            for rule in [Pick::Work, Pick::Long, Pick::Short, Pick::Alternate] {
                let other = queue.packed(&groups, rule, time, &mut path);
                if other < time {
                    time = other;
                    std::mem::swap(&mut best, &mut path);
                    if time == floor {
                        break;
                    }
                }
            }
        }
    }
    if !best.is_empty() {
        let mut positions = vec![Vec::new(); lanes.len()];
        for (index, i) in best.into_iter().enumerate() {
            positions[i].push(index);
        }
        plan.order = Order::Sequence(positions);
    }
    (time, work)
}

#[derive(Clone, Copy)]
enum Pick {
    Work,
    Long,
    Short,
    Alternate,
}

impl Queue<'_> {
    fn duration(&self, i: usize) -> u64 {
        self.lanes[i].service
    }

    // Keep a queue of free workers and a queue of completions. A worker
    // returns to the first only when its current task has completed.
    fn ranked(&self, rule: Priority<'_>, limit: u64, path: &mut Vec<usize>) -> u64 {
        let rank = |i: usize, n: usize| {
            let p = self.duration(i);
            let work = n as u64 * p;
            // Bias remaining work by half a job in each direction. Longer
            // favors indivisible jobs, shorter favors long serial chains.
            let value = match rule {
                Priority::Current(Order::Sequence(positions)) => {
                    let pos = positions[i]
                        .get(self.counts[i] - n)
                        .copied()
                        .unwrap_or(usize::MAX);
                    return (u64::MAX - pos as u64, Reverse(0), Reverse(i));
                }
                Priority::Longer => 2 * work + p,
                Priority::Shorter => 2 * work - p,
                _ => work,
            };
            (value, Reverse(p), Reverse(i))
        };
        let mut left = self.counts.to_vec();
        let mut ready: BinaryHeap<_> = left
            .iter()
            .enumerate()
            .filter(|&(_, &n)| n > 0)
            .map(|(i, &n)| rank(i, n))
            .collect();
        let mut busy: BinaryHeap<Reverse<(u64, usize)>> = BinaryHeap::with_capacity(self.slots);
        let mut now = 0;
        let mut finish = self.floor;
        path.clear();
        loop {
            if busy.len() == self.slots {
                let &Reverse((end, _)) = busy.peek().unwrap();
                now = end;
                while busy.peek().is_some_and(|&Reverse((t, _))| t == now) {
                    let Reverse((_, i)) = busy.pop().unwrap();
                    if left[i] > 0 {
                        ready.push(rank(i, left[i]));
                    }
                }
            }
            // All unfinished devices can now keep their own slots.
            if ready.len() + busy.len() <= self.slots {
                for &(_, _, Reverse(i)) in &ready {
                    finish = finish.max(now + self.duration(i) * left[i] as u64);
                }
                return finish;
            }
            let mut first = ready.pop().unwrap();
            // With one free slot, can the second worker wait for the first
            // job to finish? Ignore a release if that device must immediately
            // take its next job to meet the target. Try the opposite order
            // only if its shorter job leaves time for the longer chain.
            if matches!(rule, Priority::LookAhead)
                && busy.len() + 1 == self.slots
                && finish == self.floor
                && now + first.0 < self.floor
            {
                let &(second, Reverse(short), _) = ready.peek().unwrap();
                let latest = self.floor - second;
                let (_, Reverse(long), _) = first;
                if now + long > latest
                    && now + short <= self.floor - first.0
                    && busy.iter().all(|&Reverse((end, j))| {
                        end > latest || end + self.duration(j) * left[j] as u64 == self.floor
                    })
                {
                    let other = ready.pop().unwrap();
                    ready.push(first);
                    first = other;
                }
            }
            // The sequence key uses index order on ties, not duration.
            let (_, _, Reverse(i)) = first;
            let p = self.duration(i);
            finish = finish.max(now + p * left[i] as u64);
            if finish >= limit {
                return finish;
            }
            busy.push(Reverse((now + p, i)));
            left[i] -= 1;
            path.push(i);
        }
    }

    // Pack long jobs first into the fullest slot where they fit. Exchange
    // a job on the heaviest slot with a shorter one or an empty position.
    // This is only a proposal. It may still have worker conflicts.
    fn balance(&self, by_speed: &[usize], target: u64) -> Vec<Vec<usize>> {
        let mut groups = vec![Vec::new(); self.slots];
        let mut load = vec![0u64; self.slots];
        for &i in by_speed.iter().rev() {
            let p = self.duration(i);
            for _ in 0..self.counts[i] {
                let j = (0..self.slots)
                    .min_by_key(|&j| {
                        if load[j] + p <= target {
                            (false, u64::MAX - load[j])
                        } else {
                            (true, load[j])
                        }
                    })
                    .unwrap();
                groups[j].push(i);
                load[j] += p;
            }
        }
        for _ in 0..24 {
            let a = (0..self.slots).max_by_key(|&j| load[j]).unwrap();
            if load[a] <= target {
                break;
            }
            let mut best = None;
            let mut tried = [false; MAX_TASKS];
            for (x, &i) in groups[a].iter().enumerate() {
                // Repeated jobs from the same lane are identical.
                if tried[i] {
                    continue;
                }
                tried[i] = true;
                let p = self.duration(i);
                for b in 0..self.slots {
                    let gap = load[a] - load[b];
                    if gap == 0 {
                        continue;
                    }
                    for y in 0..=groups[b].len() {
                        let other = groups[b].get(y).map_or(0, |&j| self.duration(j));
                        let delta = p.saturating_sub(other);
                        if delta == 0 || delta >= gap {
                            continue;
                        }
                        let gain = (delta.min(gap - delta), gap);
                        if best.is_none_or(|(prior, _, _, _, _)| gain > prior) {
                            best = Some((gain, b, x, y, delta));
                        }
                    }
                }
            }
            let Some((_, b, x, y, delta)) = best else {
                break;
            };
            let item = groups[a].swap_remove(x);
            if y < groups[b].len() {
                let other = groups[b].swap_remove(y);
                groups[a].push(other);
            }
            groups[b].push(item);
            load[a] -= delta;
            load[b] += delta;
        }
        groups
    }

    // Replay the proposed groups without idling for busy devices. A free
    // slot may take work from another group when its own jobs are blocked.
    fn packed(&self, groups: &[Vec<usize>], rule: Pick, limit: u64, path: &mut Vec<usize>) -> u64 {
        let mut queues = groups.to_vec();
        let mut left = self.counts.to_vec();
        let mut end = vec![0; left.len()];
        let mut free = vec![0; self.slots];
        let mut retiring = vec![false; self.slots];
        let mut open = left.iter().filter(|&&n| n != 0).count();
        let mut finish = self.floor;
        path.clear();
        loop {
            let slot = (0..self.slots).min_by_key(|&j| free[j]).unwrap();
            let now = free[slot];
            if retiring[slot] {
                open -= 1;
            }
            if open <= self.slots {
                for (i, &n) in left.iter().enumerate() {
                    finish = finish.max(now.max(end[i]) + n as u64 * self.duration(i));
                }
                return finish;
            }
            let local = queues[slot]
                .iter()
                .enumerate()
                .filter(|&(_, &i)| end[i] <= now)
                .max_by_key(|&(_, &i)| {
                    let p = self.duration(i);
                    match rule {
                        Pick::Work => (p * left[i] as u64, p),
                        Pick::Long => (p, 0),
                        Pick::Short => (u64::MAX - p, 0),
                        Pick::Alternate if slot.is_multiple_of(2) => (p, 0),
                        Pick::Alternate => (u64::MAX - p, 0),
                    }
                })
                .map(|(x, &i)| (slot, x, i));
            let Some((from, x, i)) = local.or_else(|| {
                let i = (0..left.len())
                    .filter(|&i| left[i] > 0 && end[i] <= now)
                    .max_by_key(|&i| self.duration(i) * left[i] as u64)?;
                queues
                    .iter()
                    .enumerate()
                    .find_map(|(j, q)| q.iter().position(|&v| v == i).map(|x| (j, x, i)))
            }) else {
                return finish;
            };
            let p = self.duration(i);
            finish = finish.max(now + p * left[i] as u64);
            if finish >= limit {
                return finish;
            }
            queues[from].swap_remove(x);
            left[i] -= 1;
            end[i] = now + p;
            free[slot] = end[i];
            retiring[slot] = left[i] == 0;
            path.push(i);
        }
    }
}

#[test]
fn price_and_time_guards_are_inclusive_at_the_boundary() {
    assert!(worthwhile((100, 100), (100, 99)));
    assert!(!worthwhile((100, 100), (101, 50)));
    assert!(!worthwhile((100, 100), (100, 100)));
    assert!(!worthwhile((100, 100), (99, 101)));
    assert!(!worthwhile((100, 100), (50, 103)));
    let original = (10_201 * 102, 100);
    assert!(worthwhile(original, (1_000_000, 102)));
    assert!(!worthwhile(original, (1_000_001, 102)));
    let peak = MAX_TASKS as u64 * u64::from(u32::MAX);
    assert!(worthwhile((peak, 2 * peak - 1), (peak / 2, 2 * peak)));
}
