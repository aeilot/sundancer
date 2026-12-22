//! Compare the time-horizon planner with independent enumeration, including
//! work already assigned to the slowest device and zero remaining grants.
use super::{Allocation, Lane, allocate, split};
use std::{collections::HashMap, hint::black_box, time::Instant};

fn verify(lanes: &[Lane; 3], slots: usize, n: usize) {
    let objective = |counts: &[usize], price: Option<u32>| {
        let mut end = 0;
        let mut cost = 0;
        for (&count, lane) in counts.iter().zip(lanes) {
            end = end.max(count.div_ceil(slots) as u64 * lane.service);
            cost += count as u64 * (lane.service + u64::from(price.unwrap_or_default()));
        }
        if price.is_some() {
            (end * cost, end)
        } else {
            (end, cost)
        }
    };
    let [a, b, c] = lanes;
    let mut choices = Vec::new();
    for x in 0..=a.remaining.min(n) {
        for y in 0..=b.remaining.min(n - x) {
            if n - x - y <= c.remaining {
                choices.push([a.active + x, b.active + y, c.active + n - x - y]);
            }
        }
    }
    for price in [None, Some(0), Some(1), Some(10)] {
        let best = choices.iter().map(|v| objective(v, price)).min().unwrap();
        let actual = split(lanes, slots, n, price);
        assert!(choices.iter().any(|v| v.as_slice() == actual));
        assert_eq!(objective(&actual, price), best);
    }
}

#[test]
#[ignore = "compare every feasible split on three partially occupied devices"]
fn bench_pinned() {
    let mut cases = 0;
    for rates in 0..4usize.pow(3) {
        for pins in 0..3usize.pow(3) {
            for grants in 0..3usize.pow(3) {
                let lanes = std::array::from_fn(|i| Lane {
                    service: 1 + (rates / 4usize.pow(i as u32) % 4) as u64,
                    active: pins / 3usize.pow(i as u32) % 3,
                    remaining: grants / 3usize.pow(i as u32) % 3,
                });
                for slots in 1..=3 {
                    for n in 1..=lanes.iter().map(|l| l.remaining).sum() {
                        verify(&lanes, slots, n);
                        cases += 1;
                    }
                }
            }
        }
    }
    assert_eq!(cases, 419_904);
    println!("pinned cases={cases} objectives={}", cases * 4);
}

#[test]
#[ignore = "cost planning latency at the matrix input limits"]
fn bench_horizon() {
    for (label, rates) in [("equal", [100, 100]), ("unequal", [100, 400])] {
        let lanes: Vec<_> = (0..128)
            .map(|i| Lane {
                active: 0,
                remaining: 100_000,
                service: rates[i % 2],
            })
            .collect();
        let mut times = [0; 101];
        for t in &mut times {
            let start = Instant::now();
            let plan = split(black_box(&lanes), 1, 100_000, Some(10));
            *t = start.elapsed().as_nanos();
            assert_eq!(plan.iter().sum::<usize>(), 100_000);
        }
        times.sort_unstable();
        println!(
            "horizon {label} tasks=100000 devices=128 p50_ns={} p95_ns={}",
            times[50], times[95]
        );
    }
}

#[test]
#[ignore = "irregular worker prices and grant limits on long shared queues"]
fn bench_large_shared_horizons() {
    const TASKS: usize = 100_000;
    const DEVICES: usize = 128;
    for slots in [2, 8] {
        let mut seed = 45_937_999u64;
        let mut random = |limit: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as usize % limit
        };
        let mut times = Vec::with_capacity(600);
        for sample in 0..700 {
            let lanes: Vec<_> = (0..DEVICES)
                .map(|i| Lane {
                    active: 0,
                    service: match sample % 4 {
                        0 => 1 + random(100),
                        1 => 100 + random(3901),
                        2 => 995 + random(11),
                        _ => 100 + random(200_000),
                    } as u64,
                    remaining: if i + 1 == DEVICES {
                        TASKS
                    } else {
                        random(2 * TASKS / DEVICES + 1)
                    },
                })
                .collect();
            let fee = [0, 10, 1000, 100_000][random(4)];
            let start = Instant::now();
            let plan = black_box(allocate(&lanes, 1, TASKS, Some(fee), slots, true));
            let elapsed = start.elapsed().as_nanos();
            assert_eq!(plan.limits.iter().sum::<usize>(), TASKS);
            assert!(
                plan.limits
                    .iter()
                    .zip(&lanes)
                    .all(|(&n, l)| n <= l.remaining)
            );
            if sample >= 100 {
                times.push(elapsed);
            }
        }
        times.sort_unstable();
        println!(
            "mixed tasks={TASKS} devices={DEVICES} slots={slots} p50_ns={} p95_ns={} p99_ns={}",
            times[299], times[569], times[593]
        );
    }
}

/// Enumerate launch orders without using the planner's horizon or
/// pruning logic. A state describes the first free global slot. For
/// identical counts and remaining durations, an earlier time dominates.
fn shared_times<const N: usize>(rates: [u64; N], slots: usize) -> Vec<HashMap<[usize; N], u64>> {
    let mut times = vec![HashMap::<[usize; N], u64>::new(); 13];
    let mut states = HashMap::from([(([0; N], [0u64; N]), 0)]);
    for ends in times.iter_mut().skip(1) {
        let mut next = HashMap::new();
        for ((counts, active), now) in states {
            for (i, &service) in rates.iter().enumerate() {
                let mut tally = counts;
                tally[i] += 1;
                // May leave a slot idle until the chosen worker is ready.
                let start = now + active[i];
                let mut left = active.map(|t| t.saturating_sub(active[i]));
                left[i] = service;
                let end = ends.entry(tally).or_insert(u64::MAX);
                *end = (*end).min(start + left.iter().max().unwrap());
                let busy = left.iter().filter(|&&t| t > 0);
                let delta = if busy.clone().count() == slots {
                    *busy.min().unwrap()
                } else {
                    0
                };
                let residual = left.map(|t| t.saturating_sub(delta));
                let arrival = next.entry((tally, residual)).or_insert(u64::MAX);
                *arrival = (*arrival).min(start + delta);
            }
        }
        states = next;
    }
    times
}

// Launch the highest-priority eligible worker whenever a slot opens.
fn dispatched<const N: usize>(plan: &Allocation, rates: [u64; N], slots: usize) -> u64 {
    let mut used = [0; N];
    let mut done = [0; N];
    let mut now = 0;
    while used.as_slice() != plan.limits {
        let busy = done.iter().filter(|&&t| t > now);
        if busy.clone().count() < slots
            && let Some(i) = (0..N)
                .filter(|&i| used[i] < plan.limits[i] && done[i] <= now)
                .min_by_key(|&i| plan.rank(i, used[i]))
        {
            used[i] += 1;
            done[i] = now + rates[i];
        } else {
            now = *busy.min().unwrap();
        }
    }
    *done.iter().max().unwrap()
}

fn compare_orders<const N: usize>(
    rates: [u64; N],
    slots: usize,
    n: usize,
    plans: &HashMap<[usize; N], u64>,
    caps: [usize; N],
) -> usize {
    let lanes: [Lane; N] = std::array::from_fn(|i| Lane {
        service: rates[i],
        active: 0,
        remaining: caps[i],
    });
    let legal = |v: &[usize; N]| (0..N).all(|i| v[i] <= caps[i]);
    for price in [0, 1, 10, 100] {
        let key = |v: &[usize; N]| {
            let cost = (0..N)
                .map(|i| v[i] as u64 * (rates[i] + u64::from(price)))
                .sum::<u64>();
            (plans[v] * cost, plans[v])
        };
        let best = plans.keys().filter(|v| legal(v)).map(key).min().unwrap();
        let plan = allocate(&lanes, 1, n, Some(price), slots, true);
        assert_eq!(dispatched(&plan, rates, slots), best.1);
        let counts: [usize; N] = plan.limits.try_into().unwrap();
        assert!(legal(&counts));
        assert_eq!(key(&counts), best, "{rates:?} {caps:?} {n} {price}");
    }
    4
}

#[test]
#[ignore = "compare shared-slot costs to all legal dispatch orders"]
fn bench_shared_slots() {
    let mut cases = 0;
    for a in 1..=8 {
        for b in a..=8 {
            for c in b..=8 {
                let rates = [a, b, c];
                for (n, plans) in shared_times(rates, 2).iter().enumerate().skip(1) {
                    assert_eq!(plans.len(), (n + 1) * (n + 2) / 2);
                    for caps in [
                        [n, n, n],
                        [1, n, n],
                        [2, 3, n],
                        [n, 2, 1],
                        [n / 2, n / 3, n],
                        [n, n / 2, n / 3],
                    ] {
                        cases += compare_orders(rates, 2, n, plans, caps);
                    }
                }
            }
        }
    }
    assert_eq!(cases, 34_560);
    println!("shared objectives={cases}");
}

#[test]
#[ignore = "compare three slots with exhaustive four-worker dispatch"]
fn bench_three_slots() {
    let mut cases = 0;
    for code in 0..6usize.pow(4) {
        let rates: [u64; 4] = std::array::from_fn(|i| 1 + (code / 6usize.pow(i as u32) % 6) as u64);
        if !rates.is_sorted() {
            continue;
        }
        for (n, plans) in shared_times(rates, 3).iter().enumerate().skip(1) {
            assert_eq!(plans.len(), (n + 1) * (n + 2) * (n + 3) / 6);
            for caps in [
                [n; 4],
                [1, 1, 1, n],
                [1, n, n, n],
                [n, 1, n, n],
                [n, n, 1, n],
                [n, n, n, 1],
                [1, 2, 3, 4],
                [4, 3, 2, 1],
            ] {
                if caps.iter().sum::<usize>() >= n {
                    cases += compare_orders(rates, 3, n, plans, caps);
                }
            }
        }
    }
    assert_eq!(cases, 46_368);
    println!("three slots objectives={cases}");
}

#[test]
fn the_first_free_slot_can_go_back_to_a_short_job() {
    // Three long jobs started together leave four serial jobs at the end.
    // Running two short jobs on each side of the third long job saves 2.
    let rates = [5, 5, 5, 1];
    let lanes: [Lane; 4] = std::array::from_fn(|i| Lane {
        service: rates[i],
        active: 0,
        remaining: [1, 1, 1, 4][i],
    });
    let plan = allocate(&lanes, 1, 7, Some(1), 3, true);
    assert_eq!(plan.limits, [1, 1, 1, 4]);
    assert_eq!(dispatched(&plan, rates, 3), 7);
}

#[test]
fn an_extra_worker_second_can_buy_an_earlier_finish() {
    let rates = [2, 3, 3, 3];
    let lanes = rates.map(|service| Lane {
        service,
        active: 0,
        remaining: 9,
    });
    // At t=8 the cheapest assignment is 4/2/2/1, which needs 9.
    // At a high attempt price one extra unit of worker time is worth it.
    let plan = allocate(&lanes, 1, 9, Some(100), 3, true);
    assert_eq!(plan.limits, [3, 2, 2, 2]);
    assert_eq!(dispatched(&plan, rates, 3), 8);
}

#[test]
fn finish_the_cheapest_mix_before_spending_an_extra_unit() {
    let rates = [5, 11, 11, 10, 12];
    let lanes: [Lane; 5] = std::array::from_fn(|i| Lane {
        service: rates[i],
        active: 0,
        remaining: [4, 5, 4, 3, 10][i],
    });
    // At least six jobs take 10 or more. To finish before 30, each
    // slot would need exactly two such jobs and at most one short one.
    // That accounts for at most nine jobs. The cheapest ten cost 83.
    let plan = allocate(&lanes, 1, 10, Some(0), 3, true);
    let charge: u64 = rates
        .iter()
        .zip(&plan.limits)
        .map(|(p, &n)| p * n as u64)
        .sum();
    assert_eq!(charge, 83);
    assert_eq!(dispatched(&plan, rates, 3), 30);
}

fn fresh<const N: usize>(
    rates: [u64; N],
    caps: [usize; N],
    n: usize,
    slots: usize,
    fee: u32,
) -> Allocation {
    let lanes: [Lane; N] = std::array::from_fn(|i| Lane {
        service: rates[i],
        remaining: caps[i],
        active: 0,
    });
    allocate(&lanes, 1, n, Some(fee), slots, true)
}

#[test]
fn leave_room_for_a_chain_before_starting_a_long_job() {
    // At t=94 the workers can finish only 94 + 11 + 5 jobs. Starting
    // all five long jobs at once forces two chains to share the last
    // slot until t=63, leaving at most 63 + 2 * 32 = 127 units for 150.
    let rates = [67, 80, 91, 5, 63, 78, 1];
    let plan = fresh(rates, [31, 4, 14, 11, 8, 9, 111], 111, 6, 1000);
    assert_eq!(plan.limits, [1, 1, 1, 11, 1, 1, 95]);
    assert_eq!(dispatched(&plan, rates, 6), 95);
}

#[test]
fn improve_an_existing_sequence_after_the_search_budget_runs_out() {
    let rates = [17, 8, 25, 3, 27, 9];
    let plan = fresh(rates, [4, 4, 1, 2, 3, 3], 14, 3, 10);
    assert_eq!(plan.limits, [3, 4, 1, 2, 1, 3]);
    assert_eq!(dispatched(&plan, rates, 3), 57);
}

#[test]
fn a_load_bound_can_be_unreachable_on_serial_workers() {
    // Finishing in three requires three slots with a 2 and a 1 each.
    // Only two of those 1s can run on the same worker (first or last).
    let rates = [1, 2, 2, 2, 3, 3, 3];
    let plan = fresh(rates, [8, 1, 1, 1, 1, 1, 1], 8, 5, 0);
    assert_eq!(
        plan.limits
            .iter()
            .zip(rates)
            .map(|(&n, p)| n as u64 * p)
            .sum::<u64>(),
        13
    );
    assert_eq!(dispatched(&plan, rates, 5), 4);
}

#[test]
fn replay_never_delays_the_chosen_large_split() {
    let mut seed = 34013777u64;
    let mut draw = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize % n
    };
    let mut faster = 0;
    for _ in 0..256 {
        let slots = 3 + draw(10);
        let n = 65 + draw(192);
        let rates: [_; 16] = std::array::from_fn(|_| 1 + draw(100) as u64);
        let mut caps = std::array::from_fn(|_| draw(1 + n / 8));
        caps[15] = n;
        let plan = fresh(rates, caps, n, slots, draw(1000) as u32);
        assert_eq!(plan.limits.iter().sum::<usize>(), n);
        assert!(plan.limits.iter().zip(caps).all(|(&used, cap)| used <= cap));
        let baseline = Allocation {
            order: super::Order::Longest(rates.to_vec()),
            limits: plan.limits.clone(),
        };
        let time = dispatched(&plan, rates, slots);
        let previous = dispatched(&baseline, rates, slots);
        assert!(time <= previous);
        faster += usize::from(time < previous);
    }
    assert!(faster > 0);
}

#[test]
fn release_a_slot_at_lower_cost_when_the_work_bound_is_unattainable() {
    // At 75 all seven long tasks span the midpoint and the unit
    // worker needs the whole horizon. At 76 the unit worker takes
    // one more task and the six long tasks can start together.
    let rates = [82, 64, 74, 82, 55, 57, 99, 57, 49, 55, 66, 97, 40, 1];
    let caps = [4, 0, 3, 11, 2, 5, 0, 11, 9, 7, 11, 11, 10, 82];
    let plan = fresh(rates, caps, 82, 7, 1000);
    assert_eq!(plan.limits, [0, 0, 0, 0, 1, 1, 0, 1, 1, 1, 0, 0, 1, 76]);
    assert_eq!(dispatched(&plan, rates, 7), 76);
    // No tasks are active, but a resumed run has previous attempts.
    // These do not have positions in the fresh plan.
    let lanes: [_; 14] = std::array::from_fn(|i| Lane {
        active: 0,
        remaining: caps[i],
        service: rates[i],
    });
    let resumed = allocate(&lanes, 1, 82, Some(1000), 7, false);
    assert!(matches!(resumed.order, super::Order::Balanced));
    assert_eq!(resumed.limits, [0, 0, 0, 0, 1, 1, 0, 1, 1, 1, 1, 0, 1, 75]);
}

#[test]
fn separate_equal_duration_tasks_by_their_remaining_chain() {
    // 90 units of work on ten slots. A worker can be assigned jobs
    // on different slots, but they cannot overlap.
    let rates = [
        3, 2, 2, 4, 4, 2, 4, 4, 2, 1, 3, 2, 4, 4, 1, 4, 1, 2, 2, 4, 1, 3, 4, 4, 1, 2, 3, 4, 3,
    ];
    let caps = [
        2, 1, 2, 2, 0, 1, 1, 2, 1, 1, 2, 2, 2, 2, 0, 0, 2, 2, 2, 1, 1, 2, 0, 0, 2, 2, 1, 0, 36,
    ];
    let plan = fresh(rates, caps, 36, 10, 0);
    assert_eq!(dispatched(&plan, rates, 10), 9);
    assert_eq!(
        plan.limits
            .iter()
            .zip(rates)
            .map(|(&n, p)| n as u64 * p)
            .sum::<u64>(),
        90
    );
}

#[test]
fn move_a_task_off_the_longest_queue_only_for_a_material_gain() {
    let rates = [
        100, 1411, 802, 1177, 887, 956, 1375, 871, 1297, 756, 1132, 1234, 980, 1163, 1410, 813,
    ];
    let caps = [1, 1, 4, 2, 4, 2, 3, 0, 3, 4, 3, 2, 2, 3, 1, 33];
    let plan = fresh(rates, caps, 33, 9, 0);
    let cost = plan
        .limits
        .iter()
        .zip(rates)
        .map(|(&n, p)| n as u64 * p)
        .sum::<u64>();
    assert!(cost * 100 <= 30_821 * 102);
    assert!(dispatched(&plan, rates, 9) <= 3592);
}
