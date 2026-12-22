//! One slot per worker, more than two shared slots. Compare feasible
//! dispatch sequences for short queues, allowing one job per free worker.
use super::Lane;
use std::cmp::Reverse;

// Cap stack depth and avoid a table of start positions for large matrices.
pub(super) const MAX_TASKS: usize = 64;

pub(super) struct Plan {
    pub(super) time: u128,
    // Dispatch positions for each worker. Once the remaining chains
    // fit on separate slots the suffix needs no further ordering.
    pub(super) positions: Vec<Vec<usize>>,
}

// The shared-queue path accepts at most 64 jobs with durations up to
// u32::MAX. All event times and sums of remaining service fit in u64.
// Products with the charge are still computed in u128.
struct Search<'a> {
    lanes: &'a [Lane],
    slots: usize,
    floor: u64,
    order: Vec<usize>,
    remaining: Vec<usize>,
    available: Vec<u64>,
    path: Vec<usize>,
    best: Vec<usize>,
    time: u64,
    budget: &'a mut usize,
}

impl Search<'_> {
    // Every controller slot is busy. For any job duration p, at most
    // floor(room / p) more jobs of length >= p can fit in its spare time.
    // Count demand from longest to shortest, ignoring worker conflicts.
    fn fits(&self, now: u64) -> bool {
        let mut room = [0; MAX_TASKS];
        let mut busy = 0;
        let mut least = u64::MAX;
        let mut most = 0;
        for &i in &self.order {
            let end = self.available[i];
            if end > now {
                let left = self.time - 1 - end;
                least = least.min(left);
                most = most.max(left);
                room[busy] = left;
                busy += 1;
            }
        }
        debug_assert_eq!(busy, self.slots);
        let mut jobs = 0;
        for &i in &self.order {
            if self.remaining[i] == 0 {
                continue;
            }
            jobs += self.remaining[i];
            let p = self.lanes[i].service;
            let load = jobs.div_ceil(self.slots) as u64 * p;
            if load <= least {
                continue;
            }
            if load > most || room[..busy].iter().map(|&r| r / p).sum::<u64>() < jobs as u64 {
                return false;
            }
        }
        true
    }

    // Decisions at the same time form a set. Taking a job leaves all
    // the other ready workers in the same order, so skip the workers
    // passed over by the previous choice until the next completion.
    fn visit(&mut self, mut now: u64, mut skip: usize) {
        let mut busy = 0;
        let mut next = u64::MAX;
        let mut bound = self.floor;
        let mut open = 0;
        for &i in &self.order {
            let end = self.available[i];
            let n = self.remaining[i];
            if end > now {
                busy += 1;
                next = next.min(end);
            }
            if n > 0 || end > now {
                open += 1;
            }
            bound = bound.max(end.max(now) + n as u64 * self.lanes[i].service);
        }
        if bound >= self.time {
            return;
        }
        // Every unfinished worker can now keep a dedicated slot. The
        // longest remaining worker chain determines the finish time.
        if open <= self.slots {
            self.time = bound;
            self.best.clone_from(&self.path);
            return;
        }
        if busy == self.slots && self.time != u64::MAX && !self.fits(now) {
            return;
        }
        if busy == self.slots {
            now = next;
            busy = self.available.iter().filter(|&&end| end > now).count();
            skip = 0;
        }
        let mut ready = Vec::with_capacity(open - busy);
        let mut soon = u64::MAX;
        for &i in &self.order {
            let n = self.remaining[i];
            if self.available[i] > now {
                soon = soon.min(self.available[i]);
            } else if n > 0 {
                let p = self.lanes[i].service;
                ready.push((Reverse(p * n as u64), p, i));
                soon = soon.min(now + p);
            }
        }
        ready.sort_unstable();
        let free = self.slots - busy;
        let mut last = ready.len().saturating_sub(free);
        // No skipped worker can start before the next possible completion.
        // Remaining loads are sorted. If too many workers must start now,
        // this branch cannot beat the incumbent.
        if last > 0 {
            let urgent = |i: usize| {
                let (Reverse(work), _, _) = ready[i];
                soon + work >= self.time
            };
            if urgent(0) {
                if skip != 0 || urgent(free) {
                    return;
                }
                last = 0;
            }
        }
        for choice in skip..=last {
            let (work, p, i) = ready[choice];
            if choice > skip && (ready[choice - 1].0, ready[choice - 1].1) == (work, p) {
                continue;
            }
            // Always complete the first greedy pass. Only the search
            // for improvements may consume the shared plan budget.
            if self.time != u64::MAX {
                if *self.budget == 0 {
                    return;
                }
                *self.budget -= 1;
            }
            let saved = self.available[i];
            self.available[i] = now + p;
            self.remaining[i] -= 1;
            self.path.push(i);
            self.visit(now, choice);
            self.path.pop();
            self.available[i] = saved;
            self.remaining[i] += 1;
            if self.time <= bound {
                return;
            }
        }
    }
}

fn dispatch(
    lanes: &[Lane],
    counts: &[usize],
    slots: usize,
    floor: u128,
    budget: &mut usize,
) -> Plan {
    let mut order = (0..lanes.len())
        .filter(|&i| counts[i] > 0)
        .collect::<Vec<_>>();
    order.sort_by_key(|&i| Reverse(lanes[i].service));
    debug_assert!(floor <= u128::from(u64::MAX));
    let mut search = Search {
        order,
        lanes,
        slots,
        floor: floor as u64,
        remaining: counts.to_vec(),
        available: vec![0; lanes.len()],
        path: Vec::with_capacity(MAX_TASKS),
        best: Vec::new(),
        time: u64::MAX,
        budget,
    };
    search.visit(0, 0);
    let mut positions = vec![vec![]; lanes.len()];
    for (pos, i) in search.best.into_iter().enumerate() {
        positions[i].push(pos);
    }
    Plan {
        time: u128::from(search.time),
        positions,
    }
}

/// With three or more slots, replacing one short job by a longer job
/// can let a different worker start sooner. Try these neighbors only
/// when the cheapest split misses the bound and budget remains.
pub(super) fn plan(
    lanes: &[Lane],
    counts: &mut [usize],
    slots: usize,
    floor: u128,
    work: u128,
    cost: &mut u128,
    budget: &mut usize,
) -> Plan {
    debug_assert!(counts.iter().sum::<usize>() <= MAX_TASKS);
    let mut best = dispatch(lanes, counts, slots, floor, budget);
    if best.time == floor || *budget == 0 {
        return best;
    }
    let mut best_cost = *cost;
    let mut change = None;
    'outer: for (from, sender) in lanes.iter().enumerate() {
        if counts[from] == 0 {
            continue;
        }
        for (to, receiver) in lanes.iter().enumerate() {
            if counts[to] >= receiver.remaining || from == to || sender.service > receiver.service {
                continue;
            }
            let extra = u128::from(receiver.service - sender.service);
            let price = *cost + extra;
            let lower = floor
                .max((work + extra).div_ceil(slots as u128))
                .max((counts[to] + 1) as u128 * u128::from(receiver.service));
            let key = (best.time * best_cost, best.time);
            if (lower * price, lower) >= key {
                continue;
            }
            if *budget == 0 {
                break 'outer;
            }
            *budget -= 1;
            counts[from] -= 1;
            counts[to] += 1;
            let other = dispatch(lanes, counts, slots, lower, budget);
            counts[from] += 1;
            counts[to] -= 1;
            if (other.time * price, other.time) < key {
                best = other;
                change = Some((from, to));
                best_cost = price;
            }
        }
    }
    if let Some((from, to)) = change {
        counts[from] -= 1;
        counts[to] += 1;
        *cost = best_cost;
    }
    best
}
