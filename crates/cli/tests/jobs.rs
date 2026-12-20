// Each invocation is a new process. The CLI client never owns the workload.
use std::{
    fs,
    path::Path,
    process::{Command, Output},
    thread,
    time::{Duration, Instant},
};
use sundancer_ignition::Store;
use tempfile::tempdir;

fn invoke(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sundancer"))
        .current_dir(dir)
        .env("SUNDANCER_HOME", dir.join("store"))
        .arg("job")
        .args(args)
        .output()
        .unwrap()
}

fn run(dir: &Path, args: &[&str]) -> String {
    let output = invoke(dir, args);
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn finished(dir: &Path, id: &str) -> String {
    let until = Instant::now() + Duration::from_secs(8);
    loop {
        let state = run(dir, &["status", id]);
        if !state.contains(" running ") && !state.contains(" starting ") {
            return state;
        }
        assert!(Instant::now() < until, "{state}");
        thread::sleep(Duration::from_millis(80));
    }
}

#[test]
fn reconnect_during_and_after_execution() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let args = [
        "start",
        "--id",
        "stable",
        "--",
        "/bin/sh",
        "-c",
        "echo begin; for i in 1 2 3 4 5; do test -f proceed && break; sleep 1; done; echo end >&2; exit 17",
    ];
    let first = run(dir, &args);
    assert!(first.contains(" running "));
    assert_eq!(run(dir, &["list"]), first);
    assert_eq!(run(dir, &args), first);
    fs::write(dir.join("proceed"), []).unwrap();
    let result = finished(dir, "stable");
    assert!(result.contains(" failed  rev=3") && result.contains("exit=17"));
    assert_eq!(run(dir, &args), result);
    assert_eq!(run(dir, &["logs", "stable"]), "begin\n");
    assert_eq!(run(dir, &["logs", "stable", "--stderr"]), "end\n");
    assert!(
        !invoke(dir, &["start", "--id", "stable", "--", "/bin/true"])
            .status
            .success()
    );
}

#[test]
fn concurrent_submission_runs_only_once() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let args = [
        "start",
        "--id",
        "same",
        "--",
        "/bin/sh",
        "-c",
        "echo once >> marker",
    ];
    thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| run(dir, &args));
        }
    });
    assert!(finished(dir, "same").contains(" succeeded "));
    assert_eq!(fs::read_to_string(dir.join("marker")).unwrap(), "once\n");
}

#[test]
fn timeout_and_cancel_are_distinct() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    run(
        dir,
        &[
            "start",
            "--id",
            "timer",
            "--timeout",
            "1",
            "--",
            "/bin/sleep",
            "6",
        ],
    );
    run(dir, &["start", "--id", "stop", "--", "/bin/sleep", "6"]);
    run(dir, &["cancel", "stop"]);
    assert!(finished(dir, "stop").contains(" cancelled "));
    assert!(finished(dir, "timer").contains(" timed_out "));
    assert!(run(dir, &["cancel", "stop"]).contains(" cancelled "));
}

#[test]
fn direct_argv_and_launch_failure() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let out = run(dir, &["start", "--", "/bin/echo", "$HOME; echo 你好"]);
    let id = out.split_whitespace().next().unwrap();
    assert!(finished(dir, id).contains("exit=0"));
    assert_eq!(run(dir, &["logs", id]), "$HOME; echo 你好\n");
    let error = run(dir, &["start", "--id", "bad", "--", "./missing-executable"]);
    assert!(error.contains(" failed  rev=2"));
    assert!(
        !invoke(dir, &["start", "--id", "../bad", "--", "/bin/true"])
            .status
            .success()
    );
    assert!(
        !invoke(dir, &["start", "--timeout", "0", "--", "/bin/true"])
            .status
            .success()
    );
}

#[test]
fn lost_supervisor_does_not_trigger_reexecution() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let args = [
        "start",
        "--id",
        "lost",
        "--",
        "/bin/sh",
        "-c",
        "echo once >> marker; sleep 1; echo done > done",
    ];
    run(dir, &args);
    let store = Store::open(dir.join("store")).unwrap();
    let job = store.status("lost").unwrap();
    assert!(job.active());
    let status = Command::new("/bin/kill")
        .args(["-KILL", &job.supervisor_pid.to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    let until = Instant::now() + Duration::from_secs(5);
    while !dir.join("done").exists() {
        assert!(Instant::now() < until);
        thread::sleep(Duration::from_millis(50));
    }
    assert!(run(dir, &args).contains(" unknown "));
    assert_eq!(fs::read_to_string(dir.join("marker")).unwrap(), "once\n");
}

#[test]
fn rotated_binary_logs_are_ordered_bounded_and_can_be_tailed_across_segments() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let data: Vec<u8> = (0..(4096 * 99 + 401)).map(|i| (i % 251) as u8).collect();
    let errors: Vec<u8> = (0..(4096 * 74)).map(|i| (i % 191) as u8).collect();
    fs::write(dir.join("data"), &data).unwrap();
    fs::write(dir.join("errors"), &errors).unwrap();
    let args = [
        "start",
        "--id",
        "noisy",
        "--log-bytes",
        "4096",
        "--timeout",
        "15",
        "--",
        "/bin/sh",
        "-c",
        "cat data & cat errors >&2; wait",
    ];
    run(dir, &args);
    let done = run(dir, &["wait", "noisy", "--json"]);
    let job: serde_json::Value = serde_json::from_str(&done).unwrap();
    assert_eq!(job["state"], "succeeded", "{done}");
    assert!(job["detail"].is_null(), "{done}");
    for (stream, bytes, keep) in [("stdout", &data, 4096 + 401), ("stderr", &errors, 8192)] {
        let mut logs = vec!["logs", "noisy"];
        if stream == "stderr" {
            logs.push("--stderr");
        }
        let full = invoke(dir, &logs);
        assert!(full.status.success());
        let retained = &bytes[bytes.len() - keep..];
        assert_eq!(job[format!("{stream}_dropped_bytes")], bytes.len() - keep);
        assert_eq!(full.stdout.len(), keep);
        assert_eq!(full.stdout, retained);
        for length in [0, 1, 4097, 16384] {
            let n = length.to_string();
            let mut request = logs.clone();
            request.extend(["--tail-bytes", &n]);
            let out = invoke(dir, &request);
            assert!(out.status.success());
            assert_eq!(out.stdout, retained[keep.saturating_sub(length)..]);
        }
        for suffix in [".log", ".log.1"] {
            let file = dir.join(format!("store/jobs/noisy/{stream}{suffix}"));
            assert!(fs::metadata(file).unwrap().len() <= 4096);
        }
    }
    let mut changed = args;
    changed[4] = "8192";
    let conflict = invoke(dir, &changed);
    assert!(!conflict.status.success());
    assert!(String::from_utf8_lossy(&conflict.stderr).contains("conflicting specification"));
}

#[test]
fn cancellation_stops_a_noisy_process_group_that_ignores_term() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    // Both members ignore TERM. The background child would write a marker
    // after cancellation if only the foreground shell received SIGKILL.
    run(
        dir,
        &[
            "start",
            "--id",
            "tree",
            "--log-bytes",
            "16384",
            "--timeout",
            "10",
            "--",
            "/bin/sh",
            "-c",
            r#"
        trap '' TERM
        (touch ready; sleep 2; echo leaked > escaped) &
        while :; do
            echo 012345678901234567890123456789
            echo abcdefghijklmnopqrstuvwxyz >&2
        done
    "#,
        ],
    );
    let end = Instant::now() + Duration::from_secs(6);
    while !dir.join("ready").exists() {
        assert!(Instant::now() < end);
        thread::sleep(Duration::from_millis(20));
    }
    run(dir, &["cancel", "tree"]);
    let record = finished(dir, "tree");
    assert!(
        record.contains(" cancelled ") && record.contains("signal=9"),
        "{record}"
    );
    assert!(!record.contains("log capture incomplete"), "{record}");
    thread::sleep(Duration::from_millis(1850));
    assert!(!dir.join("escaped").exists(), "descendant survived SIGKILL");
    for stream in ["stdout", "stderr"] {
        for suffix in [".log", ".log.1"] {
            let file = dir.join(format!("store/jobs/tree/{stream}{suffix}"));
            if let Ok(meta) = fs::metadata(file) {
                assert!(meta.len() <= 16384);
            }
        }
    }
}

#[test]
fn signal_exit_invalid_progress_and_event_replay_remain_distinct() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    run(
        dir,
        &[
            "start",
            "--id",
            "signal",
            "--",
            "/bin/sh",
            "-c",
            r#"
        echo '{"progress":2}' > "$SUNDANCER_PROGRESS_FILE"
        echo stopped >&2
        kill -TERM $$
    "#,
        ],
    );
    let waited = run(dir, &["wait", "signal", "--json"]);
    let job: serde_json::Value = serde_json::from_str(&waited).unwrap();
    assert_eq!(job["state"], "failed");
    assert_eq!(job["signal"], 15);
    assert!(job["exit_code"].is_null());
    assert!(job["progress"].is_null());
    assert_eq!(waited, run(dir, &["--json", "status", "signal"]));
    let events = run(dir, &["events", "signal", "--json"]);
    assert_eq!(
        serde_json::from_str::<Vec<serde_json::Value>>(&events)
            .unwrap()
            .len(),
        3
    );
    assert_eq!(run(dir, &["logs", "signal", "--stderr"]), "stopped\n");
    assert!(!invoke(dir, &["logs", "missing"]).status.success());
}

#[test]
fn a_detached_pipe_writer_cannot_hold_a_completed_job_open() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    run(
        dir,
        &[
            "start",
            "--id",
            "pipe",
            "--",
            "/bin/sh",
            "-c",
            "sleep 2 & echo final; exit 0",
        ],
    );
    let job = run(dir, &["wait", "pipe"]);
    assert!(
        job.contains(" succeeded ") && job.contains("log capture incomplete"),
        "{job}"
    );
    assert_eq!(run(dir, &["logs", "pipe"]), "final\n");
}

#[test]
fn job_identity_includes_working_directory_and_respects_case() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let args = ["start", "--id", "Ab", "--", "/bin/echo", "capital"];
    run(dir, &args);
    assert!(run(dir, &["wait", "Ab"]).contains(" succeeded "));
    run(dir, &["start", "--id", "ab", "--", "/bin/echo", "lower"]);
    assert!(run(dir, &["wait", "ab"]).contains(" succeeded "));
    assert_eq!(run(dir, &["logs", "Ab"]), "capital\n");
    assert_eq!(run(dir, &["logs", "ab"]), "lower\n");
    let another = dir.join("subdir");
    fs::create_dir(&another).unwrap();
    let conflict = Command::new(env!("CARGO_BIN_EXE_sundancer"))
        .env("SUNDANCER_HOME", dir.join("store"))
        .current_dir(another)
        .arg("job")
        .args(args)
        .output()
        .unwrap();
    assert!(!conflict.status.success());
    assert!(String::from_utf8_lossy(&conflict.stderr).contains("conflicting specification"));
}

#[test]
fn explicit_working_directory_is_used_and_independent_of_the_submitter() {
    let temp = tempdir().unwrap();
    let dir = temp.path();
    let work = dir.join("work");
    let elsewhere = dir.join("elsewhere");
    fs::create_dir(&work).unwrap();
    fs::create_dir(&elsewhere).unwrap();
    let work_arg = work.to_str().unwrap().to_owned();
    let args = [
        "start", "--id", "pinned", "--cwd", &work_arg, "--", "/bin/pwd",
    ];
    run(dir, &args);
    assert!(run(dir, &["wait", "pinned"]).contains(" succeeded "));
    let printed = run(dir, &["logs", "pinned"]);
    assert_eq!(
        fs::canonicalize(printed.trim()).unwrap(),
        fs::canonicalize(&work).unwrap()
    );
    // Replaying from another directory is the same job, not a conflict.
    let replay = Command::new(env!("CARGO_BIN_EXE_sundancer"))
        .env("SUNDANCER_HOME", dir.join("store"))
        .current_dir(&elsewhere)
        .arg("job")
        .args(args)
        .output()
        .unwrap();
    assert!(
        replay.status.success(),
        "{}",
        String::from_utf8_lossy(&replay.stderr)
    );
}
