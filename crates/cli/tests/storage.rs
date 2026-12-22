//! Cache retention must never restore a grant or make a completed launch run twice.
mod common;
use common::*;
use std::{
    fs,
    time::{Duration, Instant},
};
use tempfile::tempdir;

#[test]
fn pruning_protects_active_work_and_preserves_replay_and_results_after_restart() {
    let root = tempdir().unwrap();
    let mut node = Device::new(root.path(), "worker");
    node.serve();
    let home = node.home.clone();
    let (script, gate, started) = gate_script(root.path());
    fs::write(&script, format!(
        "set -eu\nmkdir -p build/obj\necho binary > build/obj/x\necho ran >> '{}'\n{}\necho success > \"$SUNDANCER_OUTPUT_DIR/result.txt\"\n",
        started.display(),wait_for_gate(&gate, "release")
    )).unwrap();
    ok(
        &home,
        &[
            "snapshot",
            "create",
            "--name",
            "src",
            "--file",
            &format!("run.sh={script}"),
        ],
    );
    ok(
        &home,
        &[
            "grant",
            "add",
            "--id",
            "build",
            "--mission",
            "demo",
            "--peer",
            &node.id,
            "--snapshot",
            "src",
            "--run",
            "run.sh",
            "--interpreter",
            "/bin/sh",
            "--output",
            "result.txt",
            "--max-runs",
            "1",
            "--timeout",
            "30",
        ],
    );
    let start = [
        "task",
        "start",
        "--mission",
        "demo",
        "--grant",
        "build",
        "--id",
        "once",
    ];
    let task = json(&home, &start);
    let deadline = Instant::now() + Duration::from_secs(20);
    while !started.is_file() {
        assert!(Instant::now() < deadline, "task did not start {task}");
        std::thread::sleep(Duration::from_millis(25));
    }
    let attempt = fs::read_dir(home.join("runtime/attempts"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let work = attempt.join("work");
    let prune = ["storage", "prune", "--older-than", "0d"];
    assert_eq!(json(&home, &prune)["projects"][0]["protected_attempts"], 1);
    assert!(work.join("build/obj/x").is_file());
    fs::write(gate.join("release"), "").unwrap();
    loop {
        let status = json(&home, &["task", "status", "--mission", "demo", "once"]);
        if status["state"] == "succeeded" {
            break;
        }
        assert!(Instant::now() < deadline, "{status}");
        std::thread::sleep(Duration::from_millis(25));
    }
    let read = [
        "task",
        "read-result",
        "--mission",
        "demo",
        "once",
        "result.txt",
    ];
    let result = json(&home, &read);
    let logs = home.join("jobs").join(attempt.file_name().unwrap());
    fs::write(logs.join("logs.lock"), "").unwrap();
    fs::write(logs.join("stdout.log.1"), "rotated").unwrap();
    refused(&home, &["storage", "prune"], "--dry-run");
    refused(
        &home,
        &["storage", "prune", "--older-than", "-1d"],
        "unexpected",
    );
    refused(
        &home,
        &["storage", "retention", "--older-than", "0d"],
        "automatic",
    );
    assert_eq!(
        json(&home, &["storage", "prune", "--dry-run"])["eligible"]["files"],
        0
    );
    assert_eq!(
        json(
            &home,
            &[
                "storage",
                "prune",
                "--mission",
                "other",
                "--older-than",
                "0d"
            ]
        )["removed"]["files"],
        0
    );
    let preview = json(&home, &["storage", "inspect", "--older-than", "0d"]);
    assert!(
        preview["eligible"]["bytes"].as_u64().unwrap() > 0,
        "{preview}"
    );
    assert_eq!(preview["projects"][0]["indexed_output_bytes"], 8);
    assert!(work.is_dir());
    let applied = json(&home, &prune);
    assert_eq!(applied["removed"], preview["eligible"]);
    assert!(!work.exists());
    assert!(logs.join("stdout.log.1").is_file());
    assert_eq!(
        json(
            &home,
            &["storage", "prune", "--older-than", "0d", "--include-logs"]
        )["removed"]["bytes"],
        7
    );
    assert!(logs.join("stdout.log").is_file());
    assert_eq!(json(&home, &prune)["removed"]["files"], 0);
    node.stop();
    node.serve();
    assert_eq!(json(&home, &start)["attempt_id"], task["attempt_id"]);
    assert_eq!(json(&home, &read), result);
    ok(&home, &["snapshot", "verify", "src", "--exact"]);
    let mut retry = start;
    retry[7] = "another";
    refused(&home, &retry, "BUDGET_EXCEEDED");
    assert_eq!(fs::read_to_string(started).unwrap(), "ran\n");
    assert_eq!(
        json(&home, &["task", "programs"])["programs"][0]["remaining_runs"],
        0
    );
}
