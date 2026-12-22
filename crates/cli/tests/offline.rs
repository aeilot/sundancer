//! The worker must advance its entire approved queue with no controller
//! process and no quorum. A fresh controller only collects existing results.
mod common;
use common::*;
use std::{
    fs,
    process::Command,
    thread,
    time::{Duration, Instant},
};

fn wait_for(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(25);
    while !f() {
        assert!(Instant::now() < end, "timeout waiting for {what}");
        thread::sleep(Duration::from_millis(70));
    }
}

fn disconnect(raft: bool, revoke: bool) {
    let root = tempfile::tempdir().unwrap();
    let mut mac = Device::new(root.path(), "mac");
    let mut arch = Device::new(root.path(), "arch");
    mac.serve();
    arch.join(&mac);
    arch.serve(); // Deliberately no --slots. The run itself limits concurrency.
    let script = root.path().join("queue.sh");
    let gate = root.path().join("continue");
    let log = root.path().join("events");
    fs::write(
        &script,
        format!(
            r#"set -eu
echo "start $1" >> '{log}'
while [ ! -f '{gate}' ]; do sleep 0.04; done
sleep 0.08
echo "$1" > "$SUNDANCER_OUTPUT_DIR/value.txt"
echo "end $1" >> '{log}'
"#,
            log = log.display(),
            gate = gate.display()
        ),
    )
    .unwrap();
    ok(
        &arch.home,
        &[
            "grant",
            "add",
            "--mission",
            "batch",
            "--peer",
            &mac.id,
            "--id",
            "only",
            "--script",
            script.to_str().unwrap(),
            "--interpreter",
            "/bin/sh",
            "--arg",
            "1..4",
            "--max-runs",
            "4",
            "--output",
            "value.txt",
            "--timeout",
            "35",
        ],
    );
    let route = format!("{}={}", arch.id, arch.addr);
    if raft {
        ok(
            &mac.home,
            &[
                "mission", "create", "--id", "batch", "--member", &arch.id, "--route", &route,
            ],
        );
    }
    let dest = root.path().join("results");
    let target = format!("{}:only", arch.id);
    let args = [
        "matrix",
        "run",
        "--id",
        "away",
        "--mission",
        "batch",
        "--param",
        "n=1..4",
        "--target",
        &target,
        "--route",
        &route,
        "--offline",
        "--concurrency",
        "4",
        "--per-device",
        "1",
        "--max-attempts",
        "1",
        "--no-mdns",
        "--expect",
        "value.txt",
        "--into",
        dest.to_str().unwrap(),
    ];
    let mut driver = Command::new(env!("CARGO_BIN_EXE_sundancer"))
        .env("SUNDANCER_HOME", &mac.home)
        .args(args)
        .spawn()
        .unwrap();
    let controller = mac.home.clone();
    let status = || json(&controller, &["matrix", "status", "away"]);
    let events = || fs::read_to_string(&log).unwrap_or_default();
    wait_for("all worker acknowledgements", || {
        assert!(driver.try_wait().unwrap().is_none());
        let s = sd(&mac.home, &["matrix", "status", "away"], None);
        s.status.success()
            && serde_json::from_slice::<serde_json::Value>(&s.stdout).unwrap()["offline"]["ready"]
                == true
    });
    wait_for("first script", || !events().is_empty());
    assert_eq!(status()["offline"]["received"], 4);
    assert_eq!(events(), "start 1\n");
    driver.kill().unwrap();
    driver.wait().unwrap();
    mac.stop();
    arch.stop();
    if revoke {
        ok(&arch.home, &["grant", "revoke", "only"]);
    }
    arch.serve();
    fs::write(gate, "").unwrap();
    let expected = if revoke {
        "start 1\nend 1\n"
    } else {
        "start 1\nend 1\nstart 2\nend 2\nstart 3\nend 3\nstart 4\nend 4\n"
    };
    wait_for("offline completion", || events().len() >= expected.len());
    assert_eq!(events(), expected);
    assert_eq!(status()["valid"], 0);
    mac.serve();
    let mut different = args;
    let i = args.iter().position(|a| *a == "--per-device").unwrap();
    different[i + 1] = "2";
    refused(&mac.home, &different, "cannot change an offline queue");
    json(&mac.home, &["matrix", "resume", "away"]);
    wait_for("collection", || dest.join("summary.json").exists());
    let report = json(&mac.home, &["matrix", "report", "away"]);
    assert_eq!(report["verified"], if revoke { 0 } else { 4 }, "{report}");
    assert_eq!(report["summary"]["attempts"], 4);
    assert_eq!(report["summary"]["blocked"], if revoke { 4 } else { 0 });
    assert_eq!(events(), expected);
    for dev in [&mac, &arch] {
        assert_eq!(
            json(&dev.home, &["quota", "show"])["requests"]["attempts"],
            0
        );
    }
}

#[test]
fn preloaded_work_survives_both_restarts() {
    disconnect(false, false)
}
#[test]
fn committed_work_continues_without_quorum() {
    disconnect(true, false)
}
#[test]
fn revoked_grant_blocks_already_queued_work() {
    disconnect(false, true)
}

#[test]
fn asynchronous_admission_respects_both_run_and_pool_limits() {
    for (mode, pool, per_device, global) in [
        ("offline", 4, 2, 4),
        ("offline", 2, 4, 4),
        ("online", 2, 4, 4),
        ("online", 4, 2, 4),
        ("online", 4, 4, 2),
    ] {
        let root = tempfile::tempdir().unwrap();
        let mut node = Device::new(root.path(), "worker");
        node.serve_with(&["--slots", &format!("cpu={pool}")]);
        let script = root.path().join("work.sh");
        let log = root.path().join("events");
        fs::write(
            &script,
            format!(
                r#"set -eu
echo "start $1" >> '{log}'
sleep 0.12
echo "$1" > "$SUNDANCER_OUTPUT_DIR/value.txt"
echo "end $1" >> '{log}'
"#,
                log = log.display()
            ),
        )
        .unwrap();
        ok(
            &node.home,
            &[
                "grant",
                "add",
                "--mission",
                "batch",
                "--peer",
                &node.id,
                "--id",
                "limited",
                "--script",
                script.to_str().unwrap(),
                "--interpreter",
                "/bin/sh",
                "--pool",
                "cpu",
                "--arg",
                "1..8",
                "--max-runs",
                "8",
                "--output",
                "value.txt",
                "--timeout",
                "15",
            ],
        );
        let target = format!("{}:limited", node.id);
        let dest = root.path().join("results");
        let cap = per_device.to_string();
        let concurrency = global.to_string();
        let mut args = vec![
            "matrix",
            "run",
            "--id",
            "capped",
            "--mission",
            "batch",
            "--target",
            &target,
            "--param",
            "n=1..8",
            "--expect",
            "value.txt",
            "--concurrency",
            &concurrency,
            "--per-device",
            &cap,
            "--into",
            dest.to_str().unwrap(),
        ];
        if mode == "offline" {
            args.push("--offline");
        }
        let result = json(&node.home, &args);
        assert_eq!(result["valid"], 8, "{result}");
        assert_eq!(result["attempts"], 8);
        let report = json(&node.home, &["matrix", "report", "capped"]);
        assert_eq!(report["verified"], 8, "{report}");
        let mut active = std::collections::BTreeSet::new();
        let mut seen = std::collections::BTreeSet::new();
        let mut peak = 0;
        let events = fs::read_to_string(log).unwrap();
        for line in events.lines() {
            let (event, id) = line.split_once(' ').unwrap();
            match event {
                "start" => assert!(seen.insert(id) && active.insert(id)),
                "end" => assert!(active.remove(id)),
                _ => panic!("unexpected event {line}"),
            }
            peak = peak.max(active.len());
        }
        assert_eq!(seen.len(), 8);
        assert!(active.is_empty());
        assert_eq!(
            peak, 2,
            "{mode} pool={pool} run={per_device} global={global}\n{events}"
        );
    }
}
