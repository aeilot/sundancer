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
    let plans = stages
        .iter()
        .map(|s| (s.id.as_str(), rank(dev, snapshot, "lab", s, &[])))
        .collect();
    assign(snapshot, plans, BTreeMap::new(), slots)
}

// Independent exhaustive reference. Each bit is one device with one use.
fn optimum(masks: &[u8], used: u8) -> usize {
    let Some((&options, tail)) = masks.split_first() else {
        return 0;
    };
    let mut best = optimum(tail, used);
    for bit in [1, 2, 4, 8] {
        if options & !used & bit != 0 {
            best = best.max(1 + optimum(tail, used | bit));
        }
    }
    best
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
    for mut code in 0..cases {
        let masks: [u8; 4] = std::array::from_fn(|_| {
            let m = (code % 15 + 1) as u8;
            code /= 15;
            m
        });
        for (s, mask) in stages.iter_mut().zip(masks) {
            s.targets = targets
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, t)| t.clone())
                .collect();
        }
        let result = decide(&dev, &snapshot, &stages, 4);
        let mut selected = BTreeSet::new();
        for s in &stages {
            if let Some(c) = result[&s.id].iter().find(|c| c.eligible) {
                assert!(s.targets.contains(&c.target) && selected.insert(&c.target.device));
            }
        }
        let max = optimum(&masks, 0);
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

// Six unit-duration stages, two slots, one ample grant. All candidates tie,
// so the same ordered() used by drive determines every dispatch. Enumerate
// every edge subset under a fixed topological labelling. The reference
// explores every possible pair, independently of the controller priority.
fn ready(needs: &[u8; 6], done: u8) -> u8 {
    let mut mask = 0;
    for (i, deps) in needs.iter().enumerate() {
        if deps & !done == 0 {
            mask |= 1 << i;
        }
    }
    mask & !done
}

fn minimum_rounds(needs: &[u8; 6], done: u8) -> usize {
    let available = ready(needs, done);
    match available.count_ones() {
        0 => 0,
        1 | 2 => 1 + minimum_rounds(needs, done | available),
        _ => {
            1 + (1..=available)
                .filter(|p| p & !available == 0 && p.count_ones() == 2)
                .map(|pair| minimum_rounds(needs, done | pair))
                .min()
                .unwrap()
        }
    }
}

fn rounds(needs: &[u8; 6], order: &[usize]) -> usize {
    let mut done = 0;
    let mut count = 0;
    while done != 63 {
        let available = ready(needs, done);
        for i in order.iter().filter(|&&i| available & (1 << i) != 0).take(2) {
            done |= 1 << i;
        }
        count += 1;
    }
    count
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
    let (mut original, mut actual, mut best, mut missed) = (0, 0, 0, 0);
    for mut edges in 0u16..(1 << 15) {
        let needs: [u8; 6] = std::array::from_fn(|i| {
            let deps = edges as u8 & ((1 << i) - 1);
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
        let optimal = minimum_rounds(&needs, 0);
        let used = rounds(&needs, &order);
        assert!(used >= optimal);
        original += rounds(&needs, &[0, 1, 2, 3, 4, 5]);
        actual += used;
        best += optimal;
        missed += usize::from(used != optimal);
    }
    println!(
        "dag cases=32768 input_order={original} rounds={actual} optimum={best} suboptimal_cases={missed}"
    );
    assert_eq!(missed, 0);
}
