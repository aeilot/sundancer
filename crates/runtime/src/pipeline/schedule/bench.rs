//! Fixed observations exercise the same rank and reservation code as drive.
use super::*;
use std::{hint::black_box, time::Instant};

fn fixture(n: usize, remaining: u32) -> (Snapshot, Vec<Target>) {
    let mut snapshot = Snapshot::default();
    let targets = (0..n)
        .map(|i| {
            let device = format!("{i:064x}");
            let grant = ProgramInfo {
                grant: "cpu".into(),
                mission: "lab".into(),
                digest: "a".repeat(64),
                snapshot: None,
                args: vec![],
                timeout_secs: None,
                expires_ms: i64::MAX,
                pool: "cpu".into(),
                outputs: vec![],
                file_policy: Default::default(),
                max_runs: Some(remaining),
                remaining_runs: Some(remaining),
                os: "linux".into(),
                arch: "x86_64".into(),
                backend: "native".into(),
                sandbox: false,
            };
            snapshot.nodes.insert(
                device.clone(),
                Node {
                    capabilities: json!({"parallelism":4,"resources":{"load_1m":0}}),
                    grants: BTreeMap::from([(
                        ("cpu".into(), None),
                        Lookup::Script(Box::new(grant)),
                    )]),
                },
            );
            Target {
                device,
                grant: "cpu".into(),
                agent: None,
            }
        })
        .collect();
    (snapshot, targets)
}

fn stage(i: usize, targets: &[Target]) -> Stage {
    serde_json::from_value(json!({"id":format!("s{i}"),"targets":targets})).unwrap()
}

fn decide(
    dev: &Device,
    snapshot: &Snapshot,
    stages: &[Stage],
    slots: usize,
) -> BTreeMap<String, Vec<Candidate>> {
    let selection = select(
        dev,
        snapshot,
        "lab",
        stages.iter(),
        &BTreeMap::new(),
        BTreeMap::new(),
        slots,
    );
    // Measure placement even when admission would reject the entire plan.
    selection
        .choices
        .into_iter()
        .filter(|(id, _)| selection.round.contains(id))
        .collect()
}

// Each bit is one device. The reference explores assignment and omission
// of every stage, independently of the scheduler's stage and target order.
fn optimum(masks: &[u8], left: [u8; 4]) -> usize {
    let Some((&options, tail)) = masks.split_first() else {
        return 0;
    };
    let mut best = optimum(tail, left);
    for i in 0..left.len() {
        if options & (1 << i) != 0 && left[i] > 0 {
            let mut next = left;
            next[i] -= 1;
            best = best.max(1 + optimum(tail, next));
        }
    }
    best
}

fn configure(stages: &mut [Stage], targets: &[Target], mut code: usize) -> [u8; 4] {
    let width = (1 << targets.len()) - 1;
    std::array::from_fn(|i| {
        let mask = (code % width + 1) as u8;
        code /= width;
        stages[i].targets = targets
            .iter()
            .enumerate()
            .filter(|(j, _)| mask & (1 << j) != 0)
            .map(|(_, t)| t.clone())
            .collect();
        mask
    })
}

#[test]
fn reassigns_only_tentative_choices_even_with_one_free_slot() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dev = Device::open(&tmp.path().join("controller"))?;
    let (snapshot, targets) = fixture(3, 1);
    let stages = [
        stage(0, &[targets[0].clone(), targets[2].clone()]),
        stage(1, &targets[..2]),
        stage(2, &targets[..2]),
    ];
    let all = decide(&dev, &snapshot, &stages, 3);
    let first = decide(&dev, &snapshot, &stages, 1);
    assert_eq!(first.len(), 1);
    for result in [&all, &first] {
        let pick = result["s0"].iter().find(|c| c.eligible).unwrap();
        assert_eq!(pick.target, targets[2]);
        assert!(!result["s0"][0].eligible && result["s0"][0].retryable);
    }
    let picked: BTreeSet<_> = all
        .values()
        .map(|choices| &choices.iter().find(|c| c.eligible).unwrap().target.device)
        .collect();
    assert_eq!(picked.len(), 3);
    Ok(())
}

#[test]
fn swapped_grants_preserve_the_first_feasible_assignment() {
    // Enumerate complete assignments in preference order, independently of
    // the scheduler's augmenting paths. Stages are already in scarcity order.
    fn feasible(options: &[Vec<usize>], left: [u32; 6], picked: &mut Vec<usize>) -> bool {
        let Some((row, tail)) = options.split_first() else {
            return true;
        };
        for &grant in row {
            if left[grant] > 0 {
                let mut next = left;
                next[grant] -= 1;
                picked.push(grant);
                if feasible(tail, next, picked) {
                    return true;
                }
                picked.pop();
            }
        }
        false
    }

    let (snapshot, worker) = fixture(1, 1);
    let ids = ["s1", "s2", "s3", "s4", "s5"];
    // All 2 × 2 × 2 × 6 × 6 target orders on one worker. Each grant
    // has one use, with at most one grant offering an additional use.
    for mut code in 0..288 {
        let mut options = [
            vec![0, 1],
            vec![1, 2],
            vec![1, 3],
            vec![3, 4, 5],
            vec![0, 4, 3],
        ];
        for row in &mut options {
            for i in 1..row.len() {
                row.swap(i, code % (i + 1));
                code /= i + 1;
            }
        }
        for extra in 0..=6 {
            let left = std::array::from_fn(|i| 1 + u32::from(i == extra));
            let mut expected = Vec::new();
            assert!(feasible(&options, left, &mut expected));
            let plans = ids
                .into_iter()
                .zip(&options)
                .map(|(id, row)| {
                    let choices = row
                        .iter()
                        .map(|&g| {
                            let mut target = worker[0].clone();
                            target.grant = g.to_string();
                            Candidate {
                                eligible: true,
                                remaining: Some(left[g]),
                                ..Candidate::blocked(&target, "", false)
                            }
                        })
                        .collect();
                    (id, choices)
                })
                .collect();
            let allocation =
                budget::assign(&snapshot, plans, Vec::new(), BTreeMap::new(), ids.len());
            assert!(!allocation.budget.insufficient());
            for (id, grant) in ids.into_iter().zip(expected) {
                let pick = allocation.choices[id].iter().find(|c| c.eligible).unwrap();
                assert_eq!(
                    pick.target.grant,
                    grant.to_string(),
                    "{options:?}, {left:?}"
                );
            }
        }
    }
}

#[test]
fn a_longer_chain_wins_only_after_scarcity_and_before_declaration_order() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dev = Device::open(&tmp.path().join("controller"))?;
    let (snapshot, targets) = fixture(2, 8);
    let mut stages: Vec<_> = (0..5).map(|i| stage(i, &targets)).collect();
    stages[1].needs.push("s2".into());
    stages[2].needs.push("s3".into());
    stages[4].targets.truncate(1);
    let spec = Spec {
        id: "dag".into(),
        mission: "lab".into(),
        parallelism: 2,
        stages,
    };
    let ready: Vec<_> = ordered(&spec)
        .into_iter()
        .filter(|s| s.needs.is_empty())
        .cloned()
        .collect();
    assert_eq!(ready[0].id, "s3");
    let result = decide(&dev, &snapshot, &ready, 2);
    assert!(result.contains_key("s4") && result.contains_key("s3"));
    assert_eq!(result["s3"][0].target, targets[1]);
    Ok(())
}

#[test]
#[ignore = "exhaustive placement and release timing benchmark"]
fn bench_scheduler() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dev = Device::open(&tmp.path().join("controller"))?;
    let (snapshot, targets) = fixture(4, 1);
    let mut stages: Vec<_> = (0..4).map(|i| stage(i, &targets)).collect();
    let cases = 15usize.pow(4);
    let (mut assigned, mut best, mut missed) = (0, 0, 0);
    for code in 0..cases {
        let masks = configure(&mut stages, &targets, code);
        let result = decide(&dev, &snapshot, &stages, 4);
        let mut selected = BTreeSet::new();
        for s in &stages {
            if let Some(c) = result[&s.id].iter().find(|c| c.eligible) {
                assert!(s.targets.contains(&c.target) && selected.insert(&c.target.device));
            }
        }
        let max = optimum(&masks, [1; 4]);
        assert!(selected.len() <= max);
        assigned += selected.len();
        best += max;
        missed += usize::from(selected.len() < max);
    }
    println!(
        "placement cases={cases} assigned={assigned} optimum={best} suboptimal_cases={missed}"
    );
    assert_eq!(missed, 0);
    for (n, width, slots) in [(1, 1, 1), (8, 4, 4), (32, 8, 8)] {
        let (snapshot, targets) = fixture(width, 32);
        let stages: Vec<_> = (0..n).map(|i| stage(i, &targets)).collect();
        for _ in 0..100 {
            assert_eq!(decide(&dev, &snapshot, &stages, slots).len(), slots);
        }
        let mut times = Vec::with_capacity(1000);
        for _ in 0..1000 {
            let start = Instant::now();
            let result = black_box(decide(&dev, &snapshot, &stages, slots));
            times.push(start.elapsed().as_nanos());
            drop(result);
        }
        times.sort_unstable();
        println!(
            "ready={n} targets={width} slots={slots} p50_ns={} p95_ns={}",
            times[499], times[949]
        );
    }
    Ok(())
}

#[test]
#[ignore = "verify that the first dispatch preserves an optimal completion with unequal budgets"]
fn bench_limited_grants() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dev = Device::open(&tmp.path().join("controller"))?;
    let (mut snapshot, targets) = fixture(3, 3);
    let mut stages: Vec<_> = (0..4).map(|i| stage(i, &targets)).collect();
    let mut cases = 0;
    let mut chains = 0;
    for mut code in 0..27 {
        let mut limits = [0; 4];
        for (target, n) in targets.iter().zip(&mut limits) {
            *n = code % 3 + 1;
            code /= 3;
            let grants = &mut snapshot.nodes.get_mut(&target.device).unwrap().grants;
            let Lookup::Script(info) = grants.values_mut().next().unwrap() else {
                unreachable!()
            };
            info.remaining_runs = Some(u32::from(*n));
        }
        for options in 0..7usize.pow(4) {
            let masks = configure(&mut stages, &targets, options);
            let best = optimum(&masks, limits);
            let result = decide(&dev, &snapshot, &stages, 1);
            assert_eq!(result.len(), 1);
            let (id, choices) = result.first_key_value().unwrap();
            let picked = choices.iter().find(|c| c.eligible).unwrap();
            let i = stages.iter().position(|s| &s.id == id).unwrap();
            let j = targets.iter().position(|t| t == &picked.target).unwrap();
            assert_ne!(masks[i] & (1 << j), 0);
            let mut left = limits;
            left[j] -= 1;
            let mut others = masks;
            others[i] = 0;
            assert_eq!(1 + optimum(&others, left), best);
            cases += 1;
            // Only the first stage is ready. It observes all three grants,
            // so the remaining stages need no extra network probes.
            if stages[0].targets.len() == 3 {
                let mut graph = stages.clone();
                for s in &mut graph[1..] {
                    s.needs = vec!["s0".to_string()];
                }
                let allocation = select(
                    &dev,
                    &snapshot,
                    "lab",
                    graph.iter(),
                    &BTreeMap::new(),
                    BTreeMap::new(),
                    1,
                );
                assert_eq!(allocation.budget.insufficient(), best < stages.len());
                let pick = allocation.choices["s0"]
                    .iter()
                    .find(|c| c.eligible)
                    .unwrap();
                let mut left = limits;
                left[targets.iter().position(|t| t == &pick.target).unwrap()] -= 1;
                assert_eq!(1 + optimum(&masks[1..], left), best);
                chains += 1;
            }
        }
    }
    println!(
        "limited grant cases={cases} first_dispatch_preserved_optimum={cases} single_root_cases={chains}"
    );
    Ok(())
}

// Equal durations, one ample grant. All candidates tie, so the same
// ordered() used by drive determines every dispatch. The reference
// enumerates full batches independently of the controller's priority.
fn ready(needs: &[u32], done: u32) -> u32 {
    let mut mask = 0;
    for (i, deps) in needs.iter().enumerate() {
        if deps & !done == 0 {
            mask |= 1 << i;
        }
    }
    mask & !done
}

fn minimum_rounds(needs: &[u32], done: u32, slots: usize, memo: &mut [usize]) -> usize {
    if memo[done as usize] > 0 {
        return memo[done as usize];
    }
    let available = ready(needs, done);
    let answer = match available.count_ones() {
        0 => 0,
        n if n as usize <= slots => 1 + minimum_rounds(needs, done | available, slots, memo),
        _ => {
            let lower = (needs.len() - done.count_ones() as usize).div_ceil(slots);
            let mut best = needs.len();
            for batch in 1..=available {
                if batch & !available == 0 && batch.count_ones() as usize == slots {
                    best = best.min(1 + minimum_rounds(needs, done | batch, slots, memo));
                    if best == lower {
                        break;
                    }
                }
            }
            best
        }
    };
    memo[done as usize] = answer;
    answer
}

fn rounds(needs: &[u32], order: &[usize], slots: usize) -> usize {
    let mut done = 0u32;
    let mut count = 0;
    while (done.count_ones() as usize) < needs.len() {
        let available = ready(needs, done);
        let before = done;
        for i in order
            .iter()
            .filter(|&&i| available & (1 << i) != 0)
            .take(slots)
        {
            done |= 1 << i;
        }
        assert_ne!(before, done);
        count += 1;
    }
    count
}

fn unit_spec(needs: &[u32], declared: &[usize], parallelism: usize) -> Spec {
    let (_, targets) = fixture(1, needs.len() as u32);
    Spec {
        id: "parallel".into(),
        mission: "lab".into(),
        parallelism,
        stages: declared
            .iter()
            .map(|&i| {
                let mut s = stage(i, &targets);
                s.needs = (0..i)
                    .filter(|j| needs[i] & (1 << j) != 0)
                    .map(|j| format!("s{j}"))
                    .collect();
                s
            })
            .collect(),
    }
}

fn unit_schedule(needs: &[u32], declared: &[usize], parallelism: usize) -> (usize, usize) {
    let spec = unit_spec(needs, declared, parallelism);
    let run = |order: Vec<&Stage>| {
        let indices: Vec<_> = order
            .iter()
            .map(|s| declared[spec.stages.iter().position(|t| t.id == s.id).unwrap()])
            .collect();
        rounds(needs, &indices, spec.parallelism)
    };
    (run(labels(&spec).0), run(ordered(&spec)))
}

#[test]
fn parent_masks_preserve_named_dependencies_at_the_stage_limit() {
    let mut needs = [0u32; MAX_STAGES];
    needs[12] = 0b111;
    needs[18] = (1 << 12) | 1;
    needs[31] = (1 << 18) | (1 << 15);
    let declared: Vec<_> = (0..MAX_STAGES).rev().collect();
    let spec = unit_spec(&needs, &declared, 4);
    let (stages, parents) = labels(&spec);
    for (i, stage) in stages.iter().enumerate() {
        let recovered: BTreeSet<_> = bits(parents[i])
            .map(|j| {
                assert!(j < i);
                &stages[j].id
            })
            .collect();
        assert_eq!(recovered, stage.needs.iter().collect());
    }
    let independent = unit_spec(&[0; MAX_STAGES], &declared, 4);
    assert!(
        ordered(&independent)
            .iter()
            .zip(&independent.stages)
            .all(|(a, b)| a.id == b.id)
    );
}

fn three_slot_schedule(needs: &[u32; 12]) -> (usize, usize, usize) {
    let (initial, used) = unit_schedule(needs, &std::array::from_fn::<_, 12, _>(|i| i), 3);
    let optimal = minimum_rounds(needs, 0, 3, &mut [0; 4096]);
    (initial, used, optimal)
}

#[test]
fn free_choice_among_roots_can_cost_a_wave_on_three_slots() {
    let needs = [0, 0, 1, 0, 2, 24, 35, 32, 0, 272, 515, 16];
    assert_eq!(three_slot_schedule(&needs), (5, 4, 4));
}

#[test]
fn a_common_tail_leaves_only_ten_waves_for_thirty_predecessors() {
    // Tasks 0..30 fit in ten consecutive groups of three. All must
    // precede 30, and only 31 depends on 30. Searching for an impossible
    // eleven-wave schedule used to consume the whole budget.
    let needs = [
        0, 0, 0, 0, 0, 0, 3, 2, 8, 209, 240, 38, 138, 3072, 272, 736, 22144, 2102, 75520, 128,
        33828, 940084, 1626208, 142441, 8720838, 12585754, 14368044, 22874207, 73310224, 43143680,
        1073741823, 1073741824,
    ];
    let declared = [
        10, 0, 1, 3, 15, 6, 22, 4, 13, 7, 20, 5, 17, 18, 29, 19, 16, 14, 12, 21, 27, 26, 23, 28, 8,
        24, 9, 25, 11, 2, 30, 31,
    ];
    assert_eq!(unit_schedule(&needs, &declared, 3), (13, 12));
}

fn gated_schedule(
    prefix: usize,
    suffix: &[u32],
    declared: &[usize],
    width: usize,
) -> (usize, usize) {
    let mut needs = vec![0; prefix];
    needs.extend(suffix.iter().map(|&deps| {
        if deps == 0 {
            (1 << prefix) - 1
        } else {
            deps << prefix
        }
    }));
    let order: Vec<_> = (0..prefix)
        .chain(declared.iter().map(|i| i + prefix))
        .collect();
    unit_schedule(&needs, &order, width)
}

#[test]
fn shared_descendants_need_capacity_after_the_last_prerequisite() {
    // Ten roots must finish before any of the next fourteen stages.
    // On three slots this takes at least 4 + 5 waves. The numbered
    // suffix fits in groups of three. Its longest chain has length four.
    let suffix = [0, 0, 0, 7, 0, 0, 13, 49, 2, 110, 68, 384, 2048, 2304];
    let order = [4, 8, 11, 2, 12, 10, 7, 1, 13, 5, 3, 6, 0, 9];
    assert_eq!(gated_schedule(10, &suffix, &order, 3), (10, 9));
}

// With w slots, q roots and w+1 leaves we need at least three waves
// when w < q < 2w. Fill wave one with the parents of any one leaf that
// fits, then extra roots. Wave two takes the other roots and that leaf.
// The remaining w leaves fill wave three.
fn wide_dag(width: usize, roots: usize) -> Vec<u32> {
    let heavy = (1 << (width + 1)) - 1;
    let mut needs = vec![0u32; roots];
    needs.resize(roots + width, heavy);
    needs.push(((1 << roots) - 1) ^ heavy);
    needs
}

#[test]
fn only_one_leaf_can_fill_the_second_wave() {
    for width in 3..=14 {
        for roots in width + 2..(2 * width).min(MAX_STAGES - width) {
            let needs = wide_dag(width, roots);
            let order: Vec<_> = (0..needs.len()).collect();
            assert_eq!(
                unit_schedule(&needs, &order, width),
                (4, 3),
                "width={width} roots={roots}"
            );
        }
    }
}

// The first two waves can finish 2w roots. The next wave fits the rest
// plus two leaves needing those 2w roots and any single-parent leaves.
// The last w leaves share overlapping windows of 2w parents.
fn overlapping_windows(width: usize, easy: usize) -> Vec<u32> {
    let roots = 3 * width - 2 - easy;
    let mut needs = vec![0; roots];
    for i in 0..width {
        let start = width + i;
        needs.push((start..start + 2 * width).fold(0, |m, j| m | (1 << (j % roots))));
    }
    needs.extend([(1 << (2 * width)) - 1; 2]);
    needs.resize(4 * width, 1);
    needs
}

#[test]
fn equivalent_prefixes_do_not_use_up_the_search_budget() {
    for (width, easy) in [(6, 0), (7, 2)] {
        let mut needs = overlapping_windows(width, easy);
        for waves in [4, 5] {
            if waves == 5 {
                // A common barrier adds exactly one wave.
                needs.push((1 << needs.len()) - 1);
            }
            let order: Vec<_> = (0..needs.len()).collect();
            assert_eq!(unit_schedule(&needs, &order, width), (waves + 1, waves));
        }
    }
}

#[test]
#[ignore = "vary the number of roots and overlapping parent windows"]
fn stress_layered_dags() {
    for pattern in ["random", "two-waves", "one-wave", "mixed", "half"] {
        let mut seed = 9300589u32;
        let mut draw = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as usize
        };
        let mut saved = 0;
        for trial in 0..40_000 {
            let width = 4 + draw() % 5;
            let waves = 4 + draw() % (MAX_STAGES / width - 3);
            let roots = width + draw() % ((waves - 2) * width);
            let n = waves * width;
            let mut needs = vec![0u32; n];
            for (i, mask) in needs.iter_mut().enumerate().skip(roots) {
                // In declaration order, each full wave depends only on
                // roots from earlier waves. Volume proves that it is optimal.
                let available = roots.min(i / width * width);
                let count = match pattern {
                    "random" => 1 + draw() % available,
                    "two-waves" => available.min(2 * width),
                    "one-wave" => width,
                    "mixed" => width / 2 + draw() % (width / 2),
                    _ => width / 2,
                };
                while (mask.count_ones() as usize) < count {
                    *mask |= 1 << (draw() % available);
                }
            }
            let mut order: Vec<_> = (0..n).collect();
            for i in (1..n).rev() {
                order.swap(i, draw() % (i + 1));
            }
            let (initial, used) = unit_schedule(&needs, &order, width);
            assert_eq!(used, waves, "pattern={pattern} width={width} trial={trial}");
            saved += initial - used;
        }
        println!("dag pattern={pattern} cases=40000 saved={saved} suboptimal_cases=0");
    }
}

#[test]
#[ignore = "measure priority construction separately from placement and dispatch"]
fn bench_ordering() {
    for (width, needs) in [
        (2, vec![0, 0, 0, 0, 0, 16, 32, 64]),
        (6, overlapping_windows(6, 0)),
        (7, overlapping_windows(7, 2)),
        (7, wide_dag(7, 13)),
        (10, wide_dag(10, 19)),
        (14, wide_dag(14, 17)),
    ] {
        let n = needs.len();
        let order: Vec<_> = (0..n).collect();
        let spec = unit_spec(&needs, &order, width);
        let (_, waves) = unit_schedule(&needs, &order, width);
        for _ in 0..100 {
            black_box(ordered(&spec));
        }
        let mut times = Vec::with_capacity(1000);
        for _ in 0..1000 {
            let start = Instant::now();
            let result = black_box(ordered(&spec));
            times.push(start.elapsed().as_nanos());
            drop(result);
        }
        times.sort_unstable();
        println!(
            "ordering stages={n} slots={width} waves={waves} p50_ns={} p95_ns={}",
            times[499], times[949]
        );
    }
}

#[test]
#[ignore = "vary the parent sets of leaves that can run in wave two"]
fn stress_wide_dags() {
    for (pattern, candidates) in [("single", 1), ("shared", 2), ("overlap", 3), ("random", 3)] {
        let mut seed = 346291u32;
        let mut draw = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as usize
        };
        let mut saved = 0;
        for trial in 0..20_000 {
            let width = 7 + draw() % 5;
            let n = (3 * width).min(MAX_STAGES);
            let roots = n - width - 1;
            let mut needs = vec![0u32; n];
            for (i, mask) in needs.iter_mut().enumerate().skip(roots) {
                if i < n - candidates || pattern == "random" {
                    let count = if i < n - candidates { width + 1 } else { width };
                    while (mask.count_ones() as usize) < count {
                        *mask |= 1 << (draw() % roots);
                    }
                } else {
                    *mask = ((1 << width) - 1) << (roots - width);
                    if pattern == "overlap" {
                        let offset = n - 1 - i;
                        *mask ^= (1 << (roots - 1 - offset)) | (1 << offset);
                    }
                }
            }
            let mut order: Vec<_> = (0..n).collect();
            for i in (1..n).rev() {
                order.swap(i, draw() % (i + 1));
            }
            let (initial, used) = unit_schedule(&needs, &order, width);
            assert_eq!(used, 3, "pattern={pattern} width={width} trial={trial}");
            saved += initial - used;
        }
        println!("dag pattern={pattern} cases=20000 saved={saved} suboptimal_cases=0");
    }
}

// Plant full waves by allowing edges only from earlier groups. The volume
// bound is attained by the original grouping. Appending a barrier and its
// child adds exactly two serial waves to that bound.
fn grouped_dags(prefix: usize, n: usize, width: usize, tail: bool, cases: usize) {
    assert!(prefix + n + usize::from(tail) * 2 <= MAX_STAGES);
    let mut seed = 347u32;
    let mut draw = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as usize
    };
    let mut saved = 0;
    for trial in 0..cases {
        let density = 2 + draw() % 87;
        let mut needs: Vec<u32> = (0..n)
            .map(|i| {
                (0..i / width * width)
                    .filter(|_| draw() % 100 < density)
                    .fold(0, |mask, j| mask | (1 << j))
            })
            .collect();
        let mut declared: Vec<_> = (0..n).collect();
        for i in (1..n).rev() {
            declared.swap(i, draw() % (i + 1));
        }
        if tail {
            needs.extend([(1 << n) - 1, 1 << n]);
            declared.extend([n, n + 1]);
        }
        let (initial, used) = gated_schedule(prefix, &needs, &declared, width);
        assert_eq!(
            used,
            prefix.div_ceil(width) + n.div_ceil(width) + usize::from(tail) * 2,
            "prefix={prefix} suffix={n} width={width} trial={trial}"
        );
        saved += initial - used;
    }
    println!(
        "dag prefix={prefix} groups={} tail={tail} slots={width} cases={cases} saved={saved} suboptimal_cases=0",
        n.div_ceil(width)
    );
}

#[test]
#[ignore = "exercise maximum-size graphs with a known optimal schedule"]
fn bench_full_dag() {
    for (n, width) in [(32, 4), (32, 8), (30, 3), (30, 5), (30, 6)] {
        grouped_dags(0, n, width, n == 30, 1_500);
    }
}

#[test]
#[ignore = "extended sweep for wide dependency graphs with a serial tail"]
fn stress_joined_dags() {
    for (n, width) in [
        (30, 3),
        (30, 5),
        (30, 6),
        (28, 4),
        (28, 7),
        (24, 8),
        (24, 3),
        (24, 4),
        (24, 6),
        (21, 3),
        (18, 3),
        (16, 4),
        (12, 3),
    ] {
        grouped_dags(0, n, width, true, 50_000);
    }
}

#[test]
#[ignore = "check graphs with two separate capacity constraints"]
fn stress_gated_dags() {
    // Spare slots in the last wave of the prefix cannot run suffix work.
    for (prefix, n, width) in [
        (10, 14, 3),
        (10, 17, 3),
        (10, 20, 3),
        (13, 17, 3),
        (9, 19, 4),
        (9, 23, 4),
        (11, 19, 5),
        (13, 17, 6),
        (8, 20, 7),
        (9, 23, 8),
    ] {
        grouped_dags(prefix, n, width, false, 20_000);
    }
}

#[test]
#[ignore = "compare larger seeded dependency graphs with exact schedules"]
fn bench_three_slots() {
    // Fixed seed and a mix of sparse and dense graphs for reproducibility.
    let mut seed = 21u32;
    let mut draw = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        f64::from(seed) / 4294967296.0
    };
    let mut improved = 0;
    let mut total = 0;
    for _ in 0..6_000 {
        let density = 0.035 + draw() * 0.35;
        let needs = std::array::from_fn(|i| {
            (0..i)
                .filter(|_| draw() < density)
                .fold(0, |mask, j| mask | (1 << j))
        });
        let (initial, used, best) = three_slot_schedule(&needs);
        assert_eq!(used, best, "edges={needs:?}");
        improved += initial - used;
        total += used;
    }
    println!("dag stages=12 slots=3 cases=6000 rounds={total} saved={improved} suboptimal_cases=0");
}

#[test]
#[ignore = "compare unit-time DAG priorities with the exact minimum number of rounds"]
fn bench_dag() {
    let (_, targets) = fixture(1, 6);
    let mut spec = Spec {
        id: "dag".into(),
        mission: "lab".into(),
        parallelism: 2,
        stages: (0..6).map(|i| stage(i, &targets)).collect(),
    };
    for slots in 2..=4 {
        spec.parallelism = slots;
        let (mut original, mut actual, mut best, mut missed) = (0, 0, 0, 0);
        for mut edges in 0u32..(1 << 15) {
            let needs: [u32; 6] = std::array::from_fn(|i| {
                let deps = edges & ((1 << i) - 1);
                edges >>= i;
                spec.stages[i].needs = (0..i)
                    .filter(|j| deps & (1 << j) != 0)
                    .map(|j| format!("s{j}"))
                    .collect();
                deps
            });
            let order: Vec<_> = ordered(&spec)
                .iter()
                .map(|s| spec.stages.iter().position(|t| t.id == s.id).unwrap())
                .collect();
            let optimal = minimum_rounds(&needs, 0, slots, &mut [0; 64]);
            let used = rounds(&needs, &order, slots);
            assert!(used >= optimal);
            original += rounds(&needs, &[0, 1, 2, 3, 4, 5], slots);
            actual += used;
            best += optimal;
            missed += usize::from(used != optimal);
        }
        println!(
            "dag slots={slots} cases=32768 input_order={original} rounds={actual} optimum={best} suboptimal_cases={missed}"
        );
        assert_eq!(missed, 0);
    }
}

#[test]
fn an_offline_alternative_cannot_steal_a_dependent_stages_last_use() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dev = Device::open(&tmp.path().join("controller"))?;
    let (mut snapshot, targets) = fixture(2, 1);
    let mut stages = [stage(0, &targets), stage(1, &targets[..1])];
    stages[1].needs = vec!["s0".into()];
    let observe = |s: &Snapshot| {
        select(
            &dev,
            s,
            "lab",
            stages.iter(),
            &BTreeMap::new(),
            BTreeMap::new(),
            1,
        )
    };
    let offline = snapshot.nodes.remove(&targets[1].device).unwrap();
    let waiting = observe(&snapshot);
    assert_eq!(json!(waiting.budget)["status"], "unconfirmed");
    assert!(
        waiting.choices["s0"]
            .iter()
            .all(|c| !c.eligible && c.retryable)
    );
    assert!(waiting.choices["s1"][0].eligible);
    assert!(!waiting.round.contains("s1"));
    // Once the missing target returns the graph can complete without
    // spending another attempt, or assigning the dependency prematurely.
    snapshot.nodes.insert(targets[1].device.clone(), offline);
    let restored = observe(&snapshot);
    assert_eq!(json!(restored.budget)["status"], "sufficient");
    assert_eq!(
        restored.choices["s0"]
            .iter()
            .find(|c| c.eligible)
            .unwrap()
            .target,
        targets[1]
    );
    assert_eq!(restored.round, BTreeSet::from(["s0".to_string()]));
    Ok(())
}

#[test]
fn a_busy_worker_does_not_give_one_grant_two_independent_budgets() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dev = Device::open(&tmp.path().join("controller"))?;
    let (mut snapshot, targets) = fixture(1, 1);
    snapshot
        .nodes
        .get_mut(&targets[0].device)
        .unwrap()
        .capabilities["resources"]["load_1m"] = json!(8);
    let mut stages = [stage(0, &targets), stage(1, &targets)];
    stages[1].needs = vec!["s0".into()];
    stages[1].requires.max_load_per_cpu = Some(0.25);
    let selection = select(
        &dev,
        &snapshot,
        "lab",
        stages.iter(),
        &BTreeMap::new(),
        BTreeMap::new(),
        1,
    );
    assert!(selection.budget.insufficient());
    assert_eq!(selection.choices["s1"][0].reason, "load above limit");
    assert_eq!(selection.choices["s1"][0].remaining, Some(1));
    Ok(())
}

#[test]
fn busy_targets_preserve_feasible_placements_across_two_chains() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dev = Device::open(&tmp.path().join("controller"))?;
    let (mut snapshot, targets) = fixture(3, 1);
    // Two uses of the busy worker's grant. Only one root and the other
    // chain's dependent stage require that worker to be idle.
    let busy = snapshot.nodes.get_mut(&targets[0].device).unwrap();
    busy.capabilities["resources"]["load_1m"] = json!(8);
    let Lookup::Script(grant) = busy.grants.values_mut().next().unwrap() else {
        unreachable!()
    };
    grant.max_runs = Some(2);
    grant.remaining_runs = Some(2);
    let mut stages: Vec<_> = (0..4).map(|i| stage(i, &targets)).collect();
    stages[2].needs = vec!["s0".into()];
    stages[3].needs = vec!["s1".into()];
    stages[0].requires.max_load_per_cpu = Some(0.25);
    stages[3].requires.max_load_per_cpu = Some(0.25);

    for code in 0..7usize.pow(4) {
        let mut masks = configure(&mut stages, &targets, code);
        let mut left = [2, 1, 1, 0];
        let best = optimum(&masks, left);
        let selection = select(
            &dev,
            &snapshot,
            "lab",
            stages.iter(),
            &BTreeMap::new(),
            BTreeMap::new(),
            2,
        );
        assert_eq!(json!(selection.budget)["shortfall"], 4 - best, "{code}");
        // Fix every current choice and exhaustively complete the remaining
        // stages as if load had subsided. No earlier choice may strand a use.
        let mut picked = 0;
        for (stage, mask) in stages.iter().zip(&mut masks) {
            let Some(c) = selection.choices[&stage.id].iter().find(|c| c.eligible) else {
                continue;
            };
            let target = targets.iter().position(|t| t == &c.target).unwrap();
            assert!(target != 0 || stage.requires.max_load_per_cpu.is_none());
            assert_ne!(*mask & (1 << target), 0);
            assert!(left[target] > 0);
            left[target] -= 1;
            *mask = 0;
            picked += 1;
        }
        assert_eq!(picked + optimum(&masks, left), best, "{code}");
    }
    Ok(())
}
