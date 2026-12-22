//! Two shared slots, one slot per worker. Keep the assignments from the
//! load calculation so dispatch can also use the predicted start order.
use super::Lane;
use std::cmp::Reverse;

pub(super) struct Partition {
    pub(super) time: u128,
    counts: Vec<usize>,
}

struct Search<'a> {
    lanes: &'a [Lane],
    counts: &'a [usize],
    floor: u128,
    need: u128,
    shortest: u128,
    best: u128,
    taken: Vec<usize>,
    result: Vec<usize>,
    budget: &'a mut usize,
}

impl Search<'_> {
    // Try the fullest group first. At most 256 serial lanes are on the stack.
    // Cut off a branch if taking every remaining job cannot improve it.
    fn visit(&mut self, order: &[(usize, u128)], sum: u128, left: u128) {
        let Some((&(i, unit), rest)) = order.split_first() else {
            return;
        };
        let service = u128::from(self.lanes[i].service);
        // All remaining jobs cost at least the smallest duration and at
        // most this duration. Bound how many jobs fit and how many must
        // stay on the other slot, then round down to a multiple of their GCD.
        let room = self.floor - sum;
        let fits = room / self.shortest;
        let excluded = left.saturating_sub(room).div_ceil(service);
        let upper = room
            .min(fits * service)
            .min(left - excluded * self.shortest);
        let ceiling = sum + upper - upper % unit;
        if ceiling <= self.best {
            return;
        }
        let mut left = left - service * self.counts[i] as u128;
        let mut next = rest;
        let max = (room / service).min(self.counts[i] as u128) as usize;
        for n in (0..=max).rev() {
            let time = sum + n as u128 * service;
            if *self.budget == 0 || time + left <= self.best {
                break;
            }
            *self.budget -= 1;
            self.taken[i] = n;
            if time > self.best {
                self.best = time;
                self.result.copy_from_slice(&self.taken);
            }
            if self.best < self.need {
                // For equal service times, keep all chosen tasks on the
                // first workers with room. Moving one to a later equal
                // worker cannot change the subset sum.
                if n < self.counts[i] {
                    while let Some((&(j, _), tail)) = next.split_first() {
                        if self.lanes[j].service != self.lanes[i].service {
                            break;
                        }
                        next = tail;
                        left -= service * self.counts[j] as u128;
                    }
                }
                self.visit(next, time, left);
            }
            if self.best >= self.need.min(ceiling) {
                break;
            }
        }
        self.taken[i] = 0;
    }
}

// Work never exceeds 2 × floor. Fewer than PARTS jobs can exceed
// 2 × floor / PARTS. At this scale each of those jobs is exact or
// rounds down to at least PARTS units.
const PARTS: u128 = 512;
const SCALE: u128 = PARTS * PARTS / 2;

fn rounded_prefix(
    lanes: &[Lane],
    counts: &[usize],
    large: &[(usize, u128)],
    floor: u128,
    chosen: &mut [usize],
) -> (u128, u128) {
    let scale = floor.min(SCALE);
    let units = |i: usize| (u128::from(lanes[i].service) * scale / floor) as usize;
    let total: usize = large.iter().map(|&(i, _)| counts[i] * units(i)).sum();
    let half = total / 2;
    debug_assert!(half <= SCALE as usize && lanes.len() <= 256);

    // A set bit means a subset of the jobs processed so far reaches
    // this sum. Record the first worker to reach each new sum. All
    // jobs of a worker have the same weight. The final word is padded.
    let mut bits = vec![0u64; half / 64 + 1];
    bits[0] = 1;
    let mut last = vec![0u16; 64 * bits.len()];
    let mut end = 0;
    'groups: for &(i, _) in large {
        let weight = units(i);
        debug_assert!(weight > 0);
        let (words, shift) = (weight / 64, weight % 64);
        for _ in 0..counts[i] {
            end = half.min(end + weight);
            // Descending destinations prevent reusing this job.
            for dst in (words..=end / 64).rev() {
                let src = dst - words;
                let mut moved = bits[src] << shift;
                if src > 0 && shift > 0 {
                    moved |= bits[src - 1] >> (64 - shift);
                }
                let mut new = moved & !bits[dst];
                bits[dst] |= moved;
                while new != 0 {
                    last[dst * 64 + new.trailing_zeros() as usize] = (i + 1) as u16;
                    new &= new - 1;
                }
            }
            if last[half] > 0 {
                break 'groups;
            }
        }
    }
    let mut sum = last[..=half].iter().rposition(|&i| i > 0).unwrap_or(0);
    while sum > 0 {
        let i = usize::from(last[sum]) - 1;
        chosen[i] += 1;
        sum -= units(i);
    }
    let mut a = 0;
    let mut b = 0;
    for &(i, _) in large {
        let p = u128::from(lanes[i].service);
        a += p * chosen[i] as u128;
        b += p * (counts[i] - chosen[i]) as u128;
    }
    (a, b)
}

/// Place longer tasks first on the lighter slot. For a run of identical
/// durations, fill the gap first. After that the two slots alternate.
/// Each worker after the optional prefix costs one step even with 100,000 jobs.
fn longest_first(
    lanes: &[Lane],
    counts: &[usize],
    order: &[(usize, u128)],
    floor: u128,
    prefix: usize,
) -> Partition {
    let (large, tail) = order.split_at(prefix);
    let mut chosen = vec![0; lanes.len()];
    let (mut a, mut b) = if large.is_empty() {
        (0, 0)
    } else {
        rounded_prefix(lanes, counts, large, floor, &mut chosen)
    };
    for &(i, _) in tail {
        let service = u128::from(lanes[i].service);
        let n = counts[i];
        let fill = a.abs_diff(b).div_ceil(service).min(n as u128) as usize;
        let light = fill + (n - fill) / 2;
        chosen[i] = if a <= b { light } else { n - light };
        a += service * chosen[i] as u128;
        b += service * (n - chosen[i]) as u128;
    }
    Partition {
        time: floor.max(a).max(b),
        counts: chosen,
    }
}

/// At least `work - floor` must fit on one slot for the rest to fit on
/// the other. If the search budget runs out, compare feasible schedules
/// using the durations of whole groups on both slots.
pub(super) fn partition(
    lanes: &[Lane],
    counts: &[usize],
    floor: u128,
    work: u128,
    budget: &mut usize,
) -> Option<Partition> {
    if work <= floor {
        return None;
    }
    let need = work - floor;
    // A whole worker often fits, including in very large matrices.
    if let Some(i) = lanes
        .iter()
        .zip(counts)
        .position(|(lane, &n)| (need..=floor).contains(&(u128::from(lane.service) * n as u128)))
    {
        let mut chosen = vec![0; lanes.len()];
        chosen[i] = counts[i];
        return Some(Partition {
            time: floor,
            counts: chosen,
        });
    }
    let mut order: Vec<_> = (0..lanes.len())
        .filter(|&i| counts[i] > 0)
        .map(|i| (i, 0))
        .collect();
    order.sort_by_key(|&(i, _)| Reverse(lanes[i].service));
    // The greedy split often reaches the lower bound immediately.
    let greedy = longest_first(lanes, counts, &order, floor, 0);
    if greedy.time == floor {
        return Some(greedy);
    }
    // At least one slot must take half the jobs, rounded up. If
    // even the shortest such half leaves the rest within the time
    // bound, this split is optimal. Count whole groups at a time.
    let mut taken = vec![0; lanes.len()];
    let tasks = counts.iter().sum::<usize>();
    let mut jobs = tasks.div_ceil(2);
    let mut load = 0;
    for &(i, _) in order.iter().rev() {
        taken[i] = jobs.min(counts[i]);
        jobs -= taken[i];
        load += taken[i] as u128 * u128::from(lanes[i].service);
        if jobs == 0 {
            break;
        }
    }
    if load >= need {
        return Some(Partition {
            time: floor.max(load),
            counts: taken,
        });
    }
    taken.fill(0);
    // At each depth use the GCD of this and all shorter jobs.
    let mut unit = 0u64;
    for (i, g) in order.iter_mut().rev() {
        let mut b = lanes[*i].service;
        while b != 0 {
            (unit, b) = (b, unit % b);
        }
        *g = u128::from(unit);
    }
    let mut search = Search {
        lanes,
        counts,
        floor,
        need,
        shortest: u128::from(lanes[order.last().unwrap().0].service),
        best: work - greedy.time,
        taken,
        result: greedy.counts,
        budget,
    };
    search.visit(&order, 0, work);
    let best = Partition {
        time: floor.max(work - search.best),
        counts: search.result,
    };
    // Rounded jobs weigh at least PARTS units or are exact. If the last job
    // to finish belongs to the greedy suffix, its excess over half the
    // work is at most half its duration, again at most floor / PARTS.
    if *budget == 0 && best.time > floor {
        let large = if tasks < PARTS as usize && floor <= SCALE {
            order.len()
        } else if best.time > floor + floor / PARTS {
            order.partition_point(|&(i, _)| u128::from(lanes[i].service) * PARTS > 2 * floor)
        } else {
            return Some(best);
        };
        let other = longest_first(lanes, counts, &order, floor, large);
        if other.time < best.time {
            return Some(other);
        }
    }
    Some(best)
}

/// Each worker has at most two groups of tasks, one on each slot.
#[derive(Clone, Copy, Default)]
pub(super) struct Starts {
    first: u128,
    count: usize,
    second: u128,
    pub(super) service: u128,
}

impl Starts {
    pub(super) fn at(&self, assigned: usize) -> u128 {
        if assigned < self.count {
            self.first + assigned as u128 * self.service
        } else {
            self.second + (assigned - self.count) as u128 * self.service
        }
    }
}

impl Partition {
    /// Two-processor open shop. Run the pivot first on slot A and last
    /// on B. Every other worker runs on B before A. Its smaller group
    /// is no longer than either pivot group, so the two cannot overlap
    /// when B runs from the left and A is aligned with the right edge.
    /// For a >= b, previous groups only increase A's lead over B.
    /// For a < b the same argument works backwards from the end.
    pub(super) fn starts(&self, lanes: &[Lane], limits: &[usize]) -> Vec<Starts> {
        let length = |i: usize| u128::from(lanes[i].service);
        let b = |i: usize| length(i) * self.counts[i] as u128;
        let a = |i: usize| length(i) * (limits[i] - self.counts[i]) as u128;
        let mut order: Vec<_> = (0..lanes.len()).filter(|&i| limits[i] > 0).collect();
        let &pivot = order
            .iter()
            .max_by_key(|&&i| (a(i).min(b(i)), a(i) + b(i)))
            .unwrap();
        order.sort_by_key(|&i| (a(i) < b(i), Reverse(a(i) + b(i))));
        let mut times = vec![Starts::default(); lanes.len()];
        times[pivot] = Starts {
            first: 0,
            count: limits[pivot] - self.counts[pivot],
            second: self.time - b(pivot),
            service: length(pivot),
        };
        let mut on_a = self.time - order.iter().map(|&i| a(i)).sum::<u128>() + a(pivot);
        let mut on_b = 0;
        for i in order {
            if i == pivot {
                continue;
            }
            debug_assert!(on_b + b(i) <= on_a);
            times[i] = Starts {
                first: on_b,
                count: self.counts[i],
                second: on_a,
                service: length(i),
            };
            on_a += a(i);
            on_b += b(i);
        }
        times
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grouped_placement_matches_one_job_at_a_time() {
        let lanes = [101, 51, 50, 49, 21, 21, 3].map(|service| Lane {
            service,
            active: 0,
            remaining: 100_000,
        });
        let order: Vec<_> = (0..lanes.len()).map(|i| (i, 0)).collect();
        for counts in [
            [1, 1, 1, 1, 1, 1, 1],
            [3, 2, 9, 1, 8, 4, 12],
            [1001, 999, 2000, 31, 1, 1968, 94_000],
        ] {
            let grouped = longest_first(&lanes, &counts, &order, 0, 0);
            let mut loads = [0u128; 2];
            let mut greedy = [0u128; 2];
            for (i, lane) in lanes.iter().enumerate() {
                let duration = u128::from(lane.service);
                loads[0] += grouped.counts[i] as u128 * duration;
                loads[1] += (counts[i] - grouped.counts[i]) as u128 * duration;
                for _ in 0..counts[i] {
                    greedy[usize::from(greedy[0] > greedy[1])] += duration;
                }
                // Either slot can win a tie.
                assert_eq!(loads[0].abs_diff(loads[1]), greedy[0].abs_diff(greedy[1]));
            }
            assert_eq!(grouped.time, greedy[0].max(greedy[1]));
        }
    }
    #[test]
    fn subsets_beat_longest_first_even_with_large_durations() {
        for factor in [1u64, 300_000_000] {
            let lanes = [8, 7, 6, 5, 4, 2].map(|v| Lane {
                service: factor * v,
                active: 0,
                remaining: 1,
            });
            let counts = [1; 6];
            let floor = u128::from(factor) * 16;
            let order: Vec<_> = (0..lanes.len()).map(|i| (i, 0)).collect();
            let greedy = longest_first(&lanes, &counts, &order, floor, 0);
            assert_eq!(greedy.time, 17 * u128::from(factor));
            let mut budget = 1;
            let best = partition(&lanes, &counts, floor, 2 * floor, &mut budget).unwrap();
            assert_eq!(budget, 0);
            assert_eq!(best.time, floor);
            let a: u128 = lanes
                .iter()
                .zip(&best.counts)
                .map(|(l, &n)| u128::from(l.service) * n as u128)
                .sum();
            assert_eq!(a, floor);
        }
    }

    #[test]
    fn forced_fallback_stays_within_the_time_bound() {
        // Exhaustively score every partition of ten tasks, including
        // cases whose durations require scaling and straddle word boundaries.
        let mut seed = 11u32;
        for range in [16, 127, 100_000, u32::MAX] {
            for _ in 0..48 {
                let lengths = [(); 10].map(|_| {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    u128::from(1 + seed % range)
                });
                let lanes = lengths.map(|p| Lane {
                    service: p as u64,
                    active: 0,
                    remaining: 1,
                });
                let work = lengths.iter().sum::<u128>();
                let floor = work.div_ceil(2).max(*lengths.iter().max().unwrap());
                let exact = (0..1 << lengths.len())
                    .map(|mask: usize| {
                        let mut a = 0u128;
                        for (i, p) in lengths.iter().enumerate() {
                            if mask & (1 << i) != 0 {
                                a += p;
                            }
                        }
                        a.max(work - a)
                    })
                    .min()
                    .unwrap();
                let p = partition(&lanes, &[1; 10], floor, work, &mut 0).unwrap();
                let a: u128 = lengths
                    .iter()
                    .zip(&p.counts)
                    .map(|(t, &n)| t * n as u128)
                    .sum();
                assert_eq!(a.max(work - a), p.time);
                assert!(p.counts.iter().all(|&n| n <= 1));
                assert!(exact <= p.time && PARTS * p.time <= (PARTS + 1) * exact);
            }
        }
    }

    #[test]
    fn rounding_is_bounded_at_the_large_job_cutoff() {
        let rate = u64::from(u32::MAX);
        let lanes = [(); 3].map(|_| Lane {
            service: rate,
            active: 0,
            remaining: 100_000,
        });
        for n in [PARTS as usize - 1, PARTS as usize, 100_000] {
            let counts = [n / 3, n / 3, n - 2 * (n / 3)];
            let work = u128::from(rate) * n as u128;
            let floor = work.div_ceil(2);
            if n == PARTS as usize - 1 {
                let split = longest_first(&lanes, &counts, &[(0, 0), (1, 0), (2, 0)], floor, 3);
                assert_eq!(split.time, u128::from(rate) * n.div_ceil(2) as u128);
            }
            let plan = partition(&lanes, &counts, floor, work, &mut 0).unwrap();
            assert_eq!(plan.time, u128::from(rate) * n.div_ceil(2) as u128);
            assert!(plan.counts.iter().zip(counts).all(|(&a, n)| a <= n));
        }
    }
}
