//! A controller and local worker share one identity. The other worker is a
//! separate process with a different home, reached over QUIC.
mod common;
use common::*;
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::symlink,
    path::Path,
    thread,
    time::{Duration, Instant},
};
use tempfile::tempdir;

fn wait_for(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !condition() {
        assert!(Instant::now() < deadline, "timeout: {what}");
        thread::sleep(Duration::from_millis(80));
    }
}

fn grant(home: &Path, owner: &str, script: &Path) {
    ok(
        home,
        &[
            "grant",
            "add",
            "--id",
            "bench",
            "--peer",
            owner,
            "--mission",
            "speed",
            "--script",
            script.to_str().unwrap(),
            "--interpreter",
            "/bin/sh",
            "--arg",
            "1..10",
            "--timeout",
            "20",
        ],
    );
}

fn count(node: &Device) -> usize {
    json(&node.home, &["job", "list", "--json"])
        .as_array()
        .unwrap()
        .iter()
        .filter(|j| j["id"].as_str().unwrap().starts_with("r-"))
        .count()
}

#[test]
fn detached_lanes_pause_resume_retry_and_recheck_evidence() {
    let root = tempdir().unwrap();
    let mut mac = Device::new(root.path(), "mac");
    let mut arch = Device::new(root.path(), "arch");
    mac.serve();
    arch.join(&mac);
    arch.serve();
    let script = root.path().join("bench.sh");
    fs::write(&script,r#"set -eu
if [ "$SUNDANCER_ATTEMPT_ID" = speed-d2-c001-r1-a1 ]; then exit 2; fi
echo '{"progress":0.25}' > "$SUNDANCER_PROGRESS_FILE"
sleep 0.15
echo do-not-transfer > "$SUNDANCER_OUTPUT_DIR/other.txt"
printf '{"schema":"sundancer.benchmark.v1","task":"%s","attempt":"%s","args":["%s"],"backend":"test","hardware":"fixture","unit":"ops/s","throughput":%s,"input":"seed-42","elapsed_seconds":0.15}\n' \
 "$SUNDANCER_TASK_ID" "$SUNDANCER_ATTEMPT_ID" "$1" "$1" > "$SUNDANCER_OUTPUT_DIR/benchmark.json"
"#).unwrap();
    for node in [&mac, &arch] {
        grant(&node.home, &mac.id, &script);
    }
    let dest = root.path().join("results");
    let m = format!("{}:bench", mac.id);
    let a = format!("{}:bench", arch.id);
    let via = format!("{}={}", arch.id, arch.addr);
    let mut args = vec![
        "matrix",
        "run",
        "--id",
        "speed",
        "--mission",
        "speed",
        "--param",
        "batch=1..3",
        "--repeats",
        "2",
        "--target",
        &m,
        "--target",
        &a,
        "--route",
        &via,
        "--each-target",
        "--per-device",
        "1",
        "--concurrency",
        "2",
        "--max-attempts",
        "2",
        "--expect",
        "benchmark.json",
        "--into",
        dest.to_str().unwrap(),
        "--no-mdns",
        "--plan",
    ];
    let plan = json(&mac.home, &args);
    assert_eq!(plan["samples"], 12);
    assert_eq!(plan["max_executions"], 24);
    assert_eq!(plan["model_calls"], 0);
    assert_eq!(plan["programs"][&mac.id]["sandbox"], false);
    assert_eq!(
        plan["programs"][&mac.id]["digest"],
        plan["programs"][&arch.id]["digest"]
    );
    assert!(!dest.exists());
    assert_eq!(count(&mac) + count(&arch), 0);
    let mut outside = args.clone();
    outside[7] = "batch=1..11";
    refused(&mac.home, &outside, "exceed grant");
    // The local refusal can arrive first. Report the earlier target's
    // argument mismatch and leave both grants available for the run.
    let missing = format!("{}:missing", mac.id);
    outside[11] = &a;
    outside[13] = &missing;
    refused(
        &mac.home,
        &outside,
        &format!("parameters exceed grant bench on {}", &arch.id[..8]),
    );
    assert_eq!(count(&mac) + count(&arch), 0);
    assert_eq!(json(&mac.home, &args), plan);
    *args.last_mut().unwrap() = "--detach";
    let started = json(&mac.home, &args);
    let status = || json(&mac.home, &["matrix", "status", "speed"]);
    wait_for("a sample on each device", || {
        count(&mac) >= 1 && count(&arch) >= 1
    });
    assert_eq!(
        json(&mac.home, &["matrix", "pause", "speed"])["paused"],
        true
    );
    wait_for("collection while paused", || {
        status()["valid"].as_u64().unwrap() >= 2
    });
    let held = status();
    assert_eq!(held["paused"], true);
    thread::sleep(Duration::from_millis(500));
    assert_eq!(held["attempts"], status()["attempts"]);
    let resumed = json(&mac.home, &["matrix", "resume", "speed"]);
    assert_eq!(resumed["job"], started["job"]);
    wait_for("background controller", || {
        dest.join("summary.json").exists()
    });
    let report = json(&mac.home, &["matrix", "report", "speed"]);
    assert_eq!(report["verified"], 12, "{report}");
    assert_eq!(report["summary"]["attempts"], 13);
    assert_eq!(report["groups"].as_array().unwrap().len(), 6);
    assert_eq!(report["comparisons"].as_array().unwrap().len(), 3);
    assert_eq!(report["comparisons"][0]["ratio"], 1.0);
    assert_eq!(report["comparisons"][0]["baseline"], mac.id);
    assert_eq!((count(&mac), count(&arch)), (6, 7));
    for sample in report["samples"].as_array().unwrap() {
        let key = sample["task"].as_str().unwrap();
        let node = if key.starts_with("d1-") { &mac } else { &arch };
        assert_eq!(sample["receipt"]["device"], node.id);
        assert_eq!(
            sample["receipt"]["program"]["digest"],
            plan["programs"][&mac.id]["digest"]
        );
        assert_eq!(sample["benchmark"]["args"], sample["args"]);
        assert!(!dest.join(key).join("other.txt").exists());
    }
    let orig = dest.join("d1-c000-r1/benchmark.json");
    fs::write(&orig, "{}").unwrap();
    let link = dest.join("d2-c000-r1/benchmark.json");
    fs::remove_file(&link).unwrap();
    symlink(&script, &link).unwrap();
    fs::remove_file(dest.join("d1-c001-r1/benchmark.json")).unwrap();
    let report = json(&mac.home, &["matrix", "report", "speed", "--write"]);
    assert_eq!(report["verified"], 9);
    assert_eq!(report["missing"], 3);
    assert_eq!(report["comparisons"].as_array().unwrap().len(), 1);
    assert_eq!(report["comparisons"][0]["args"], json!(["3"]));
    assert!(
        fs::read_to_string(dest.join("report.md"))
            .unwrap()
            .contains("3 missing")
    );
    assert_eq!(report["summary"]["valid"], 12);
    // An MCP caller cannot enumerate unrelated folders or unrecorded files.
    fs::write(dest.join("d1-c000-r2/private.txt"), "IGNORE_ME").unwrap();
    for (dir, err) in [(&dest, false), (&mac.home, true)] {
        let rpc = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"run_results","arguments":{"into":dir}}});
        let out = sd(&mac.home, &["mcp"], Some(&format!("{rpc}\n")));
        let response: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(response["result"]["isError"], err, "{response}");
        assert!(!response.to_string().contains("IGNORE_ME"));
        if !err {
            assert_eq!(
                response["result"]["structuredContent"]["files"]
                    .as_array()
                    .unwrap()
                    .len(),
                9
            );
        }
    }
}

#[test]
fn checked_product_and_duplicate_dimensions_are_rejected_before_expansion() {
    let root = tempdir().unwrap();
    let node = Device::new(root.path(), "mac");
    let t = format!("{}:g", node.id);
    for (one, two, reason) in [
        ("a=1..9000", "b=1..9000", "matrix too large"),
        ("a=1", "a=2", "duplicate parameter"),
        (
            "n=-9223372036854775808..9223372036854775807",
            "b=1",
            "invalid range",
        ),
        ("n=1,1", "b=1", "duplicate value"),
    ] {
        refused(
            &node.home,
            &[
                "matrix",
                "run",
                "--id",
                "a",
                "--mission",
                "a",
                "--param",
                one,
                "--param",
                two,
                "--target",
                &t,
                "--into",
                root.path().to_str().unwrap(),
                "--plan",
            ],
            reason,
        );
    }
}

#[test]
fn a_revoked_stream_stops_after_reconnect_without_resubmitting() {
    let root = tempdir().unwrap();
    let mut mac = Device::new(root.path(), "mac");
    let mut arch = Device::new(root.path(), "arch");
    mac.serve();
    arch.join(&mac);
    arch.serve();
    let script = root.path().join("progress.sh");
    let update = root.path().join("update");
    let done = root.path().join("finish");
    fs::write(
        &script,
        format!(
            r#"set -eu
echo '{{"progress":0.1}}' > "$SUNDANCER_PROGRESS_FILE"
while [ ! -f '{update}' ]; do sleep 0.1; done
echo '{{"progress":0.7}}' > "$SUNDANCER_PROGRESS_FILE"
while [ ! -f '{done}' ]; do sleep 0.1; done
echo complete > "$SUNDANCER_OUTPUT_DIR/result.txt"
"#,
            update = update.display(),
            done = done.display()
        ),
    )
    .unwrap();
    grant(&arch.home, &mac.id, &script);
    let dest = root.path().join("progress");
    ok(
        &mac.home,
        &[
            "matrix",
            "run",
            "--id",
            "progress",
            "--mission",
            "speed",
            "--target",
            &format!("{}:bench", arch.id),
            "--param",
            "n=1",
            "--route",
            &format!("{}={}", arch.id, arch.addr),
            "--expect",
            "result.txt",
            "--into",
            dest.to_str().unwrap(),
            "--no-mdns",
            "--detach",
        ],
    );
    let status = || json(&mac.home, &["matrix", "status", "progress"]);
    wait_for("first pushed event", || {
        let s = status();
        s["recent"][0]["cursor"].is_i64() && s["recent"][0]["progress"]["progress"] == 0.1
    });
    let seq = status()["recent"][0]["cursor"].as_i64().unwrap();
    arch.stop();
    fs::write(&update, "").unwrap();
    arch.serve();
    wait_for("progress across node restart", || {
        let s = status();
        s["recent"][0]["cursor"].as_i64().is_some_and(|n| n > seq)
            && s["recent"][0]["progress"]["progress"] == 0.7
    });
    ok(&arch.home, &["grant", "revoke", "bench"]);
    wait_for("stream revoked", || status()["blocked"] == 1);
    fs::write(&done, "").unwrap();
    wait_for("local job finished", || {
        json(&arch.home, &["job", "list", "--json"])[0]["state"] == "succeeded"
    });
    assert_eq!(status()["attempts"], 1);
    assert_eq!(status()["problems"][0]["reason"], "DENIED");
    assert_eq!(count(&arch), 1);
    assert!(!dest.join("c000-r1/result.txt").exists());
}

#[test]
fn execution_budget_counts_new_attempts_and_filters_the_worker_manifest() {
    let root = tempdir().unwrap();
    let mut mac = Device::new(root.path(), "mac");
    let mut arch = Device::new(root.path(), "arch");
    mac.serve();
    arch.join(&mac);
    arch.serve();
    let script = root.path().join("private.sh");
    fs::write(
        &script,
        r#"set -eu
echo public > "$SUNDANCER_OUTPUT_DIR/result.txt"
echo hidden > "$SUNDANCER_OUTPUT_DIR/hidden.txt"
ln "$SUNDANCER_OUTPUT_DIR/hidden.txt" "$SUNDANCER_OUTPUT_DIR/hard.txt"
"#,
    )
    .unwrap();
    ok(
        &arch.home,
        &[
            "grant",
            "add",
            "--peer",
            &mac.id,
            "--id",
            "g",
            "--mission",
            "caps",
            "--script",
            script.to_str().unwrap(),
            "--interpreter",
            "/bin/sh",
            "--max-runs",
            "1",
            "--output",
            "result.txt",
            "--output",
            "hard.txt",
        ],
    );
    let submit = |attempt: &str| {
        mac.remote(
            &arch,
            &[
                "submit",
                "--mission",
                "caps",
                "--grant",
                "g",
                "--task",
                "t",
                "--attempt",
                attempt,
            ],
        )
    };
    ok(&mac.home, &strs(&submit("first")));
    let wait = mac.remote(
        &arch,
        &[
            "wait",
            "--mission",
            "caps",
            "--attempt",
            "first",
            "--timeout",
            "10",
        ],
    );
    let state = json(&mac.home, &strs(&wait));
    assert_eq!(state["artifacts"].as_array().unwrap().len(), 1, "{state}");
    assert_eq!(state["artifacts"][0]["name"], "result.txt");
    assert_eq!(
        json(&mac.home, &strs(&submit("first")))["state"],
        "succeeded"
    );
    refused(&mac.home, &strs(&submit("second")), "BUDGET_EXCEEDED");
    assert_eq!(count(&arch), 1);
}

#[test]
fn remaining_grant_budget_is_checked_before_launch_and_used_to_split_a_matrix() {
    let root = tempdir().unwrap();
    let mut mac = Device::new(root.path(), "mac");
    let mut arch = Device::new(root.path(), "arch");
    mac.serve();
    arch.join(&mac);
    arch.serve();
    let script = root.path().join("script.sh");
    fs::write(&script, "echo \"$1\" > \"$SUNDANCER_OUTPUT_DIR/row\"\n").unwrap();
    for (dev, cap) in [(&mac, "1"), (&arch, "3")] {
        ok(
            &dev.home,
            &[
                "grant",
                "add",
                "--peer",
                &mac.id,
                "--id",
                "lim",
                "--mission",
                "shared",
                "--script",
                script.to_str().unwrap(),
                "--interpreter",
                "/bin/sh",
                "--arg",
                "1..5",
                "--output",
                "row",
                "--max-runs",
                cap,
            ],
        );
    }
    let local = format!("{}:lim", mac.id);
    let worker = format!("{}:lim", arch.id);
    let route = format!("{}={}", arch.id, arch.addr);
    let dest = root.path().join("results");
    let mut args = [
        "matrix",
        "run",
        "--mission",
        "shared",
        "--id",
        "split",
        "--target",
        &local,
        "--target",
        &worker,
        "--route",
        &route,
        "--param",
        "i=1..5",
        "--expect",
        "row",
        "--no-mdns",
        "--into",
        dest.to_str().unwrap(),
        "--concurrency",
        "1",
        "--plan",
    ];
    refused(&mac.home, &args, "4 remaining");
    args[13] = "i=1..4";
    let plan = json(&mac.home, &args);
    assert_eq!(plan["programs"][&mac.id]["remaining_runs"], 1);
    assert_eq!(plan["programs"][&arch.id]["remaining_runs"], 3);
    let index = args.len() - 1;
    args[index] = "--detach";
    fs::create_dir(&dest).unwrap();
    fs::write(dest.join("report.md"), "personal notes").unwrap();
    refused(&mac.home, &args, "already contains report.md");
    assert_eq!(
        fs::read_to_string(dest.join("report.md")).unwrap(),
        "personal notes"
    );
    refused(&mac.home, &["matrix", "status", "split"], "unknown run");
    let dest = root.path().join("separate");
    args[18] = dest.to_str().unwrap();
    let start = json(&mac.home, &args);
    wait_for("four samples", || dest.join("summary.json").exists());
    let report = json(&mac.home, &["matrix", "report", "split"]);
    assert_eq!(report["verified"], 4, "{report}");
    assert_eq!((count(&mac), count(&arch)), (1, 3));
    assert_eq!(json(&mac.home, &args)["job"], start["job"]);
    args[5] = "fresh";
    args[index] = "--plan";
    refused(&mac.home, &args, "0 remaining");
    assert_eq!((count(&mac), count(&arch)), (1, 3));
}

#[test]
fn resume_keeps_a_live_foreground_controller_and_leaves_completed_runs_alone() {
    use std::process::{Command, Stdio};
    let root = tempdir().unwrap();
    let mut mac = Device::new(root.path(), "mac");
    mac.serve();
    let gate = root.path().join("release");
    let script = root.path().join("foreground.sh");
    fs::write(
        &script,
        format!("while [ ! -f '{}' ]; do sleep 0.1; done\necho ok > \"$SUNDANCER_OUTPUT_DIR/status.txt\"\n",gate.display()),
    ).unwrap();
    grant(&mac.home, &mac.id, &script);
    let driver = Command::new(env!("CARGO_BIN_EXE_sundancer"))
        .env("SUNDANCER_HOME", &mac.home)
        .args([
            "matrix",
            "run",
            "--id",
            "fg",
            "--mission",
            "speed",
            "--param",
            "n=1..2",
            "--target",
            &format!("{}:bench", mac.id),
            "--expect",
            "status.txt",
            "--per-device",
            "1",
            "--into",
        ])
        .arg(root.path().join("files"))
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    wait_for("first worker job", || count(&mac) == 1);
    ok(&mac.home, &["matrix", "pause", "fg"]);
    let resume = || json(&mac.home, &["matrix", "resume", "fg"]);
    thread::scope(|scope| {
        let requests = [scope.spawn(resume), scope.spawn(resume)];
        for request in requests {
            let state = request.join().unwrap();
            assert_eq!(state["foreground"], true, "{state}");
            assert!(state["job"].is_null());
        }
    });
    fs::write(gate, "continue").unwrap();
    let output = driver.wait_with_output().unwrap();
    assert!(output.status.success());
    let summary: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(summary["valid"], 2);
    assert_eq!(resume()["state"], "complete");
    let jobs = json(&mac.home, &["job", "list", "--json"]);
    assert_eq!(jobs.as_array().unwrap().len(), 2, "{jobs}");
    assert_eq!(count(&mac), 2);
}

#[test]
fn a_new_private_address_resumes_the_same_stream_and_process_without_multicast() {
    let root = tempdir().unwrap();
    let mut mac = Device::new(root.path(), "mac");
    let mut arch = Device::new(root.path(), "arch");
    mac.serve();
    arch.join(&mac);
    arch.serve();
    let verify_route = |worker: &Device| {
        let reply = json(
            &mac.home,
            &[
                "remote",
                "--to",
                &worker.id,
                "--via",
                &worker.addr,
                "--no-mdns",
                "ping",
            ],
        );
        assert_eq!(reply["endpoint"], worker.id);
    };
    verify_route(&arch);
    let script = root.path().join("portable.sh");
    let finish = root.path().join("done");
    let update = root.path().join("moved");
    fs::write(
        &script,
        format!(
            r#"set -eu
echo '{{"progress":0.2}}' > "$SUNDANCER_PROGRESS_FILE"
while [ ! -f '{}' ]; do sleep 0.1; done
echo '{{"progress":0.8}}' > "$SUNDANCER_PROGRESS_FILE"
while [ ! -f '{}' ]; do sleep 0.1; done
echo "$$" > "$SUNDANCER_OUTPUT_DIR/result.txt"
"#,
            update.display(),
            finish.display()
        ),
    )
    .unwrap();
    grant(&arch.home, &mac.id, &script);
    let dest = root.path().join("roam");
    ok(
        &mac.home,
        &[
            "matrix",
            "run",
            "--id",
            "roam",
            "--mission",
            "speed",
            "--target",
            &format!("{}:bench", arch.id),
            "--param",
            "n=1",
            "--expect",
            "result.txt",
            "--into",
            dest.to_str().unwrap(),
            "--no-mdns",
            "--detach",
        ],
    );
    let status = || json(&mac.home, &["matrix", "status", "roam"]);
    wait_for("first event on original address", || {
        // A status snapshot can expose progress before the first stream
        // cursor has been persisted. Wait for both before switching ports.
        let recent = &status()["recent"][0];
        recent["progress"]["progress"] == 0.2 && recent["cursor"].as_i64().is_some_and(|n| n > 0)
    });
    let seq = status()["recent"][0]["cursor"].as_i64().unwrap();
    let before = json(&arch.home, &["job", "list", "--json"]);
    let pid = before[0]["pid"].as_u64().unwrap();
    let old = std::mem::take(&mut arch.addr);
    arch.stop();
    // Hold the old port so the OS cannot accidentally reuse it.
    let _port = std::net::UdpSocket::bind(&old).unwrap();
    fs::write(update, "").unwrap();
    arch.serve();
    assert_ne!(old, arch.addr);
    verify_route(&arch);
    wait_for("event from the new address", || {
        let recent = &status()["recent"][0];
        recent["cursor"].as_i64().is_some_and(|n| n > seq) && recent["progress"]["progress"] == 0.8
    });
    fs::write(finish, "").unwrap();
    wait_for("original job's receipt", || status()["valid"] == 1);
    let report = json(&mac.home, &["matrix", "report", "roam"]);
    assert_eq!(report["verified"], 1);
    let task = report["samples"][0]["task"].as_str().unwrap();
    assert_eq!(
        fs::read_to_string(dest.join(task).join("result.txt"))
            .unwrap()
            .trim(),
        pid.to_string()
    );
    assert_eq!(count(&arch), 1);
    assert_eq!(status()["attempts"], 1);
    for device in [&mac, &arch] {
        assert_eq!(
            json(&device.home, &["quota", "show"])["requests"]["attempts"],
            0
        );
    }
}

#[test]
fn resuming_a_collection_conflict_only_fetches_the_original_attempt() {
    collection_conflict(1, 1);
}

#[test]
fn a_parallel_batch_recovers_one_blocked_copy_and_preserves_the_other_receipts() {
    collection_conflict(4, 2);
}

fn collection_conflict(total: usize, slots: usize) {
    let root = tempdir().unwrap();
    let mut node = Device::new(root.path(), "local");
    node.serve_with(&["--slots", "default=2"]);
    let script = root.path().join("artifact.sh");
    let launches = root.path().join("launches");
    fs::write(&script,format!(
        "echo \"$SUNDANCER_ATTEMPT_ID\" >> '{}'\nprintf 'verified\\n' > \"$SUNDANCER_OUTPUT_DIR/out.txt\"\n",launches.display()
    )).unwrap();
    ok(
        &node.home,
        &[
            "grant",
            "add",
            "--peer",
            &node.id,
            "--mission",
            "audit",
            "--id",
            "once",
            "--max-runs",
            &total.to_string(),
            "--script",
            script.to_str().unwrap(),
            "--interpreter",
            "/bin/sh",
            "--arg",
            "1..4",
            "--output",
            "out.txt",
        ],
    );
    let dest = root.path().join("download");
    let artifact = dest.join("c000-r1/out.txt");
    fs::create_dir_all(artifact.parent().unwrap()).unwrap();
    fs::write(&artifact, "user-data\n").unwrap();
    let result = sd(
        &node.home,
        &[
            "matrix",
            "run",
            "--id",
            "clash",
            "--mission",
            "audit",
            "--param",
            if total == 1 { "p=1" } else { "p=1..4" },
            "--concurrency",
            &slots.to_string(),
            "--max-attempts",
            "1",
            "--expect",
            "out.txt",
            "--target",
            &format!("{}:once", node.id),
            "--no-mdns",
            "--into",
            dest.to_str().unwrap(),
        ],
        None,
    );
    assert!(!result.status.success());
    let summary: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(summary["valid"], total - 1, "{summary}");
    assert_eq!(summary["attempts"], total);
    let issue = &summary["problems"][0];
    assert_eq!(issue["recovery"], "collect_existing", "{summary}");
    assert_eq!(issue["attempt"], "clash-c000-r1-a1");
    assert_eq!(fs::read_to_string(&artifact).unwrap(), "user-data\n");
    fs::rename(&artifact, root.path().join("kept")).unwrap();
    let resume = || json(&node.home, &["matrix", "resume", "clash"]);
    let recovery = resume();
    assert_eq!(recovery["resuming_collections"], 1, "{recovery}");
    wait_for("saved output", || artifact.is_file());
    wait_for("verified receipt", || {
        json(&node.home, &["matrix", "status", "clash"])["valid"] == total
    });
    assert_eq!(resume()["state"], "complete");
    assert_eq!(fs::read_to_string(&artifact).unwrap(), "verified\n");
    assert_eq!(
        fs::read_to_string(root.path().join("kept")).unwrap(),
        "user-data\n"
    );
    let launched = fs::read_to_string(launches).unwrap();
    let mut ids = launched.lines().collect::<Vec<_>>();
    ids.sort_unstable();
    let expected = (0..total)
        .map(|i| format!("clash-c{i:03}-r1-a1"))
        .collect::<Vec<_>>();
    assert_eq!(ids, expected);
    let report = json(&node.home, &["matrix", "report", "clash"]);
    assert_eq!(report["verified"], total, "{report}");
    let status = json(&node.home, &["matrix", "status", "clash"]);
    assert_eq!(status["attempts"], total);
    assert_eq!(status["retried"], 0);
    let programs = json(&node.home, &["task", "--device", "@local", "programs"]);
    assert_eq!(programs["programs"][0]["remaining_runs"], 0);
}
