//! Compare the time-horizon planner with independent enumeration, including
//! work already assigned to the slowest device and zero remaining grants.
use super::{Lane, split};
use std::{hint::black_box, time::Instant};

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
