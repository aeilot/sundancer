//! Validated, data-dependent second stage. The selected vectors are
//! persisted once for this run and recomputed on workflow replay.
mod common;
use common::*;
use std::{
    fs,
    path::Path,
    process::Command,
    thread,
    time::{Duration, Instant},
};

fn wait(what: &str, mut check: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(30);
    while !check() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(100));
    }
}

fn grant(dev: &Device, owner: &str, path: &Path, budget: &str) {
    ok(
        &dev.home,
        &[
            "grant",
            "add",
            "--id",
            "bench",
            "--peer",
            owner,
            "--mission",
            "study",
            "--script",
            path.to_str().unwrap(),
            "--interpreter",
            "/bin/sh",
            "--arg",
            "1..3",
            "--arg",
            "1..2",
            "--output",
            "benchmark.json",
            "--max-runs",
            budget,
            "--timeout",
            "40",
        ],
    );
}

fn script(root: &Path) {
    fs::write(root.join("run.sh"),format!(r#"set -eu
unit=ops
case "$SUNDANCER_TASK_ID" in
    top*)
        echo "$SUNDANCER_ATTEMPT_ID" >> '{root}/retested'
        while [ ! -f '{root}/go' ]; do sleep 0.03; done
        if [ -f '{root}/drift' ]; then unit=other; fi
        score=5 ;;
    *)
        score=$(($1 * 10 + $2))
        if [ -f '{root}/tie' ]; then score=1; fi
        if [ -f '{root}/reverse' ]; then score=$((100 - score)); fi
        if [ -f '{root}/mixed' ] && [ "$1" = 2 ]; then unit=milliseconds; fi ;;
esac
printf '{{"schema":"sundancer.benchmark.v1","task":"%s","attempt":"%s","args":["%s","%s"],"hardware":"fixture","backend":"native","input":"input-%s-%s","unit":"%s","throughput":%s,"elapsed_seconds":1}}\n' \
    "$SUNDANCER_TASK_ID" "$SUNDANCER_ATTEMPT_ID" "$1" "$2" "$1" "$2" "$unit" "$score" > "$SUNDANCER_OUTPUT_DIR/benchmark.json"
"#,root=root.display())).unwrap();
}

#[test]
fn selection_survives_controller_loss_and_workflow_replay_ranks_new_data() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    script(root);
    let mut mac = Device::new(root, "mac");
    let mut arch = Device::new(root, "arch");
    mac.serve();
    arch.join(&mac);
    arch.serve();
    for node in [&mac, &arch] {
        grant(node, &mac.id, &root.join("run.sh"), "36");
    }
    let dest = root.join("results");
    let m = format!("{}:bench", mac.id);
    let a = format!("{}:bench", arch.id);
    let via = format!("{}={}", arch.id, arch.addr);
    let args = [
        "matrix",
        "run",
        "--id",
        "rank",
        "--mission",
        "study",
        "--param",
        "n=1..3",
        "--param",
        "t=1..2",
        "--repeats",
        "2",
        "--top",
        "2",
        "--retest",
        "3",
        "--target",
        &m,
        "--target",
        &a,
        "--each-target",
        "--route",
        &via,
        "--no-mdns",
        "--expect",
        "benchmark.json",
        "--into",
        dest.to_str().unwrap(),
        "--max-attempts",
        "1",
        "--per-device",
        "1",
        "--offline",
    ];
    let mut preview = args.to_vec();
    preview.push("--plan");
    assert_eq!(json(&mac.home, &preview)["samples"], 36);
    let mut child = Command::new(env!("CARGO_BIN_EXE_sundancer"))
        .env("SUNDANCER_HOME", &mac.home)
        .args(args)
        .spawn()
        .unwrap();
    wait("stage two", || {
        assert!(child.try_wait().unwrap().is_none());
        root.join("retested").exists()
    });
    child.kill().unwrap();
    child.wait().unwrap();
    let status = json(&mac.home, &["matrix", "status", "rank"]);
    assert_eq!(status["retest"]["initial"], 24);
    assert_eq!(status["valid"], 24);
    assert_eq!(
        status["retest"]["winners"][0]["args"],
        serde_json::json!(["3", "2"])
    );
    fs::write(root.join("go"), "").unwrap();
    json(&mac.home, &["matrix", "resume", "rank"]);
    wait("resumed run", || dest.join("summary.json").exists());
    let report = json(&mac.home, &["matrix", "report", "rank"]);
    assert_eq!(report["verified"], 36);
    assert_eq!(report["summary"]["attempts"], 36);
    assert_eq!(report["comparisons"].as_array().unwrap().len(), 8);
    assert_eq!(report["groups"].as_array().unwrap().len(), 16);
    for group in report["groups"].as_array().unwrap().iter().skip(12) {
        assert_eq!(group["stage"], 2);
        assert_eq!(group["mean"], 5.);
        assert_eq!(group["args"][0], "3");
        assert_eq!(group["samples"].as_array().unwrap().len(), 3);
    }
    let saved = json(&mac.home, &["workflow", "save", "study", "--from", "rank"]);
    assert_eq!(saved["spec"]["retest"]["top"], 2);
    assert!(saved["spec"]["retest"].get("winners").is_none());
    fs::write(root.join("reverse"), "").unwrap();
    let replay = json(
        &mac.home,
        &[
            "workflow",
            "run",
            "study",
            "--id",
            "repeat",
            "--into",
            root.join("again").to_str().unwrap(),
            "--route",
            &via,
            "--no-mdns",
            "--offline",
        ],
    );
    assert_eq!(replay["summary"]["valid"], 36);
    assert_eq!(
        replay["summary"]["retest"]["winners"][0]["args"],
        serde_json::json!(["1", "1"])
    );
    assert_eq!(
        fs::read_to_string(root.join("retested"))
            .unwrap()
            .lines()
            .count(),
        24
    );
    for node in [&mac, &arch] {
        assert_eq!(
            json(&node.home, &["quota", "show"])["requests"]["attempts"],
            0
        );
    }
}

#[test]
fn ties_keep_matrix_order_and_changed_retest_measurements_are_not_counted() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    script(root);
    let mut dev = Device::new(root, "one");
    dev.serve();
    grant(&dev, &dev.id, &root.join("run.sh"), "5");
    for name in ["go", "tie", "drift"] {
        fs::write(root.join(name), "").unwrap();
    }
    let dest = root.join("result");
    let m = format!("{}:bench", dev.id);
    refused(
        &dev.home,
        &[
            "matrix",
            "run",
            "--id",
            "tie",
            "--mission",
            "study",
            "--param",
            "n=3,1,2",
            "--param",
            "t=1",
            "--top",
            "1",
            "--retest",
            "2",
            "--target",
            &m,
            "--expect",
            "benchmark.json",
            "--into",
            dest.to_str().unwrap(),
            "--max-attempts",
            "1",
        ],
        "samples are not valid",
    );
    let r = json(&dev.home, &["matrix", "report", "tie"]);
    assert_eq!(r["summary"]["retest"]["winners"][0]["args"][0], "3");
    assert_eq!(r["summary"]["attempts"], 5);
    assert_eq!(r["summary"]["blocked"], 2);
    assert_eq!(r["verified"], 3);
    assert_eq!(r["groups"].as_array().unwrap().len(), 3);
    assert!(
        r["samples"][3]["issue"]
            .as_str()
            .unwrap()
            .contains("differs from the initial sweep")
    );
}

#[test]
fn mixed_units_block_retests_and_preflight_counts_both_stages() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    script(root);
    let mut dev = Device::new(root, "one");
    dev.serve();
    grant(&dev, &dev.id, &root.join("run.sh"), "5");
    fs::write(root.join("mixed"), "").unwrap();
    let dest = root.join("result");
    let m = format!("{}:bench", dev.id);
    let mut args = [
        "matrix",
        "run",
        "--id",
        "bad",
        "--mission",
        "study",
        "--param",
        "n=1..3",
        "--param",
        "t=1",
        "--top",
        "1",
        "--retest",
        "3",
        "--target",
        &m,
        "--expect",
        "benchmark.json",
        "--into",
        dest.to_str().unwrap(),
        "--max-attempts",
        "1",
    ];
    refused(&dev.home, &args, "not enough executions");
    args[13] = "2";
    refused(&dev.home, &args, "samples are not valid");
    let s = json(&dev.home, &["matrix", "status", "bad"]);
    assert_eq!(s["attempts"], 3);
    assert_eq!(s["blocked"], 2);
    assert!(
        s["retest"]["issue"]
            .as_str()
            .unwrap()
            .contains("unit changed")
    );
    assert!(!root.join("retested").exists());
}
