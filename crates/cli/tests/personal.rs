//! Two real nodes with isolated homes. No existing fleet or model account.
mod common;
use common::*;
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use tempfile::tempdir;

fn submit(device: &Device, args: &[&str], script: &str) -> Value {
    let out = sd(&device.home, args, Some(script));
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn done(device: &Device, args: &[&str]) -> Value {
    let until = Instant::now() + Duration::from_secs(15);
    loop {
        let result = json(&device.home, args);
        if result["terminal"] == true {
            return result;
        }
        assert!(Instant::now() < until, "{result}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn one_connection_covers_multiple_commands_but_only_for_the_selected_peer() {
    let root = tempdir().unwrap();
    let mut mac = Device::new(root.path(), "mac");
    let mut worker = Device::new(root.path(), "worker");
    let other = Device::new(root.path(), "other");
    mac.serve();
    worker.join(&mac);
    other.join(&mac);
    worker.serve();
    ok(&mac.home, &["personal", "name", &worker.id, "lab"]);
    assert!(
        !sd(&mac.home, &["personal", "name", &other.id, "lab"], None)
            .status
            .success()
    );
    assert!(
        !sd(&mac.home, &["personal", "name", &mac.id, "laptop"], None)
            .status
            .success()
    );
    ok(&mac.home, &["model", "codex", "fixture-model"]);
    ok(&mac.home, &["effort", "codex", "medium"]);
    let prefs = json(&mac.home, &["personal", "preferences"]);
    assert_eq!(prefs["source"], "saved");
    assert_eq!(prefs["model"], "fixture-model");
    assert_eq!(prefs["effort"], "medium");
    assert_eq!(prefs["agent"], "codex");
    ok(&mac.home, &["model", "claude", "sonnet"]);
    ok(&mac.home, &["effort", "claude", "high"]);
    let claude = json(&mac.home, &["personal", "preferences", "--agent", "claude"]);
    assert_eq!(claude["agent"], "claude");
    assert_eq!(claude["model"], "sonnet");
    assert_eq!(claude["effort"], "high");
    assert_eq!(prefs, json(&mac.home, &["personal", "preferences"]));
    assert!(
        prefs["models"]
            .as_array()
            .unwrap()
            .contains(&"default".into())
    );
    assert!(
        prefs["levels"]
            .as_array()
            .unwrap()
            .contains(&"medium".into())
    );
    let run = [
        "personal",
        "run",
        "--device",
        &worker.id,
        "--via",
        &worker.addr,
        "--id",
        "probe",
    ];
    let script = "printf 'hello\\n'\nprintf 'warning\\n' >&2";
    assert!(!sd(&mac.home, &run, Some(script)).status.success());
    let trust = ["personal", "connect", &mac.id, "--trust"];
    ok(&worker.home, &trust);
    let inspect = [
        "task",
        "--device",
        &worker.id,
        "--via",
        &worker.addr,
        "programs",
    ];
    let catalog = json(&mac.home, &inspect);
    let epoch = catalog["capabilities"]["personal"].as_str().unwrap();
    assert!(!sd(&other.home, &run, Some(script)).status.success());
    let task = submit(&mac, &run, script);
    let status = [
        "task",
        "--device",
        &worker.id,
        "--via",
        &worker.addr,
        "status",
        "--mission",
        "personal",
        "probe",
    ];
    assert_eq!(done(&mac, &status)["state"], "succeeded");
    let logs = [
        "personal",
        "logs",
        "--device",
        &worker.id,
        "--via",
        &worker.addr,
        "probe",
    ];
    let live = json(&mac.home, &logs);
    assert_eq!(live["stdout"], "hello\n");
    assert_eq!(live["stderr"], "warning\n");
    ok(&worker.home, &trust);
    assert_eq!(json(&mac.home, &inspect)["capabilities"]["personal"], epoch);
    assert!(!sd(&other.home, &logs, None).status.success());
    assert!(
        json(&mac.home, &inspect)["programs"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(submit(&mac, &run, script)["attempt_id"], task["attempt_id"]);
    assert!(!sd(&mac.home, &run, Some("echo changed")).status.success());
    let mut second = run;
    second[7] = "second";
    submit(&mac, &second, "uname -s");
    ok(&worker.home, &["personal", "revoke", &mac.id]);
    refused(&mac.home, &status, "DENIED");
    refused(&mac.home, &logs, "DENIED");
    ok(&worker.home, &trust);
    let mut stale = run.to_vec();
    stale[7] = "after-revoke";
    stale.extend(["--epoch", epoch]);
    assert!(!sd(&mac.home, &stale, Some(script)).status.success());
    assert!(!sd(&mac.home, &run, Some(script)).status.success());
}

#[test]
fn local_script_runs_once_and_keeps_the_directory_literal() {
    let root = tempdir().unwrap();
    let mut mac = Device::new(root.path(), "mac");
    mac.serve();
    let cwd = root.path().join("my 'project' $DIR");
    fs::create_dir(&cwd).unwrap();
    let run = [
        "personal",
        "run",
        "--id",
        "local",
        "--directory",
        cwd.to_str().unwrap(),
        "--output",
        "report.txt",
    ];
    let script = "echo run >> count\npwd > \"$SUNDANCER_OUTPUT_DIR/report.txt\"\ncat count";
    submit(&mac, &run, script);
    submit(&mac, &run, script);
    let receipt = done(&mac, &["task", "status", "--mission", "personal", "local"]);
    assert_eq!(receipt["exit_code"], 0);
    assert_eq!(receipt["artifacts"].as_array().unwrap().len(), 2);
    assert_eq!(fs::read_to_string(cwd.join("count")).unwrap(), "run\n");
    let result = json(
        &mac.home,
        &[
            "task",
            "read-result",
            "--mission",
            "personal",
            "local",
            "report.txt",
        ],
    );
    assert!(
        result["content"]
            .as_str()
            .unwrap()
            .contains("my 'project' $DIR")
    );
    let mut changed = run;
    changed[7] = "different.txt";
    assert!(!sd(&mac.home, &changed, Some(script)).status.success());
}

#[test]
fn nearby_connection_requires_both_devices_and_survives_restart() {
    let root = tempdir().unwrap();
    let mut mac = Device::new(root.path(), "controller");
    let mut worker = Device::new(root.path(), "worker");
    mac.serve();
    worker.serve();
    let mut pair = Command::new(env!("CARGO_BIN_EXE_sundancer"))
        .env("SUNDANCER_HOME", &mac.home)
        .args(["personal", "pair"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(pair.stdout.take().unwrap()).lines();
    let mut next = || serde_json::from_str::<Value>(&lines.next().unwrap().unwrap()).unwrap();
    assert_eq!(next()["state"], "waiting");
    let mut join = Command::new(env!("CARGO_BIN_EXE_sundancer"))
        .env("SUNDANCER_HOME", &worker.home)
        .args([
            "personal", "connect", &mac.id, "--via", &mac.addr, "--trust",
        ])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    assert_eq!(next()["device"], worker.id);
    assert_eq!(
        json(&worker.home, &["personal", "list"])["controllers"],
        serde_json::json!([])
    );
    writeln!(pair.stdin.take().unwrap(), "{}", worker.id).unwrap();
    assert!(join.wait().unwrap().success());
    assert_eq!(next()["state"], "paired");
    assert!(pair.wait().unwrap().success());
    worker.serve();
    let trusted = json(&worker.home, &["personal", "list"]);
    assert_eq!(trusted["controllers"][0], mac.id);
    let catalog = json(
        &mac.home,
        &[
            "task",
            "--device",
            &worker.id,
            "--via",
            &worker.addr,
            "programs",
        ],
    );
    assert!(catalog["capabilities"]["personal"].is_string());
}

#[test]
fn a_worker_rejoining_the_fleet_needs_fresh_trust() {
    let root = tempdir().unwrap();
    let mut mac = Device::new(root.path(), "mac");
    let mut worker = Device::new(root.path(), "worker");
    mac.serve();
    worker.join(&mac);
    worker.serve();
    let trust = ["personal", "connect", &mac.id, "--trust"];
    ok(&worker.home, &trust);
    let run = [
        "personal",
        "run",
        "--device",
        &worker.id,
        "--via",
        &worker.addr,
        "--id",
        "original",
    ];
    submit(&mac, &run, "echo private");
    let status = [
        "task",
        "--device",
        &worker.id,
        "--via",
        &worker.addr,
        "status",
        "--mission",
        "personal",
        "original",
    ];
    assert_eq!(done(&mac, &status)["state"], "succeeded");
    ok(&mac.home, &["fleet", "remove", &worker.id]);
    worker.join(&mac);
    assert_eq!(
        json(&worker.home, &["personal", "list"])["controllers"],
        serde_json::json!([])
    );
    refused(&mac.home, &status, "DENIED");
    let mut next = run;
    next[7] = "after";
    assert!(!sd(&mac.home, &next, Some("echo after")).status.success());
    ok(&worker.home, &trust);
    refused(&mac.home, &status, "DENIED");
    submit(&mac, &next, "echo after");
}

#[test]
fn opening_an_existing_ledger_preserves_ordinary_grants_and_their_limits() {
    let root = tempdir().unwrap();
    let mut mac = Device::new(root.path(), "mac");
    mac.serve();
    ok(
        &mac.home,
        &[
            "grant",
            "add",
            "--peer",
            &mac.id,
            "--mission",
            "personal",
            "--id",
            "personal-r-legacy",
            "--script",
            &script(),
            "--interpreter",
            "/bin/sh",
            "--max-runs",
            "2",
        ],
    );
    let db = rusqlite::Connection::open(mac.home.join("runtime/runtime.db")).unwrap();
    assert!(!db.table_exists(None, "personal_controllers").unwrap());
    let before = json(&mac.home, &["task", "programs"]);
    assert_eq!(before["programs"][0]["grant"], "personal-r-legacy");
    assert_eq!(before["programs"][0]["remaining_runs"], 2);
    assert!(!db.table_exists(None, "personal_commands").unwrap());
    submit(&mac, &["personal", "run", "--id", "fresh"], "echo ok");
    let status = ["task", "status", "--mission", "personal", "fresh"];
    assert_eq!(done(&mac, &status)["state"], "succeeded");
    let count: i64 = db
        .query_row("SELECT count(*) FROM personal_commands", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1);
    assert_eq!(
        db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
            .unwrap(),
        12
    );
    mac.serve();
    assert_eq!(
        json(&mac.home, &["task", "programs"])["programs"],
        before["programs"]
    );
    assert_eq!(json(&mac.home, &status)["state"], "succeeded");
}

#[test]
fn personal_jobs_survive_a_listener_restart_and_support_cancellation() {
    let root = tempdir().unwrap();
    let mut mac = Device::new(root.path(), "mac");
    mac.serve();
    let script = format!("echo ready\n{}", wait_for_gate(root.path(), "release"));
    let run = ["personal", "run", "--id", "long"];
    let status = ["task", "status", "--mission", "personal", "long"];
    let start = submit(&mac, &run, &script);
    let until = Instant::now() + Duration::from_secs(10);
    while json(&mac.home, &status)["state"] != "running" {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(50));
    }
    mac.serve();
    let replay = submit(&mac, &run, &script);
    assert_eq!(start["attempt_id"], replay["attempt_id"]);
    ok(
        &mac.home,
        &["task", "cancel", "--mission", "personal", "long"],
    );
    assert_eq!(done(&mac, &status)["state"], "cancelled");
    assert_eq!(submit(&mac, &run, &script)["state"], "cancelled");
}

#[test]
fn personal_flow_pins_devices_and_inputs_and_keeps_one_id() {
    use serde_json::json;
    let root = tempdir().unwrap();
    let mut mac = Device::new(root.path(), "controller with spaces");
    let mut peer = Device::new(root.path(), "peer");
    mac.serve();
    peer.join(&mac);
    peer.serve();
    ok(&peer.home, &["personal", "connect", &mac.id, "--trust"]);
    let catalog = json(
        &mac.home,
        &[
            "task", "--device", &peer.id, "--via", &peer.addr, "programs",
        ],
    );
    let epoch = &catalog["capabilities"]["personal"];
    let local = |script: &str| {
        json!({"device":mac.id,"epoch":"local","title":"Local","script":script,
        "outputs":[],"needs":[],"inputs":[]})
    };
    let remote = |script: &str| {
        json!({"device":peer.id,"epoch":epoch,"title":"Remote","script":script,
        "outputs":[],"needs":[],"inputs":[]})
    };
    let start = |id: &str, steps: &Value| {
        submit(&mac, &["personal", "flow", "start", id], &steps.to_string())
    };
    let wait = |id: &str| done(&mac, &["personal", "flow", "status", id]);
    let id = "flow-00000000000000000000000000000001";
    let mut steps = json!([
        remote("printf '10\\n20\\n30\\n'"),
        local("printf '$(exit 19)\\n'"),
        local(
            r#"test "$(cat "$SUNDANCER_INPUT_DIR/second")" = '$(exit 19)' || exit 22
awk '{s+=$1} END {print s}' "$SUNDANCER_INPUT_DIR/first""#
        ),
        remote(r#"test "$(cat "$SUNDANCER_INPUT_DIR/sum.txt")" = 60 && printf 'ok\n'"#)
    ]);
    steps[2]["inputs"] = json!([{"from":1,"artifact":"stdout.txt","alias":"first"},{"from":2,"artifact":"stdout.txt","alias":"second"}]);
    steps[2]["needs"] = json!([1, 2]);
    steps[3]["inputs"] = json!([{"from":3,"artifact":"stdout.txt","alias":"sum.txt"}]);
    steps[3]["needs"] = json!([3]);
    start(id, &steps);
    let status = wait(id);
    assert_eq!(status["state"], "succeeded", "{status}");
    assert_eq!(start(id, &steps), status);
    let mut changed = steps.clone();
    changed[0]["script"] = json!("exit 8");
    assert!(
        !sd(
            &mac.home,
            &["personal", "flow", "start", id],
            Some(&changed.to_string())
        )
        .status
        .success()
    );
    let id = "flow-00000000000000000000000000000002";
    let mut failed = json!([local("exit 11"), remote("exit 0")]);
    failed[1]["needs"] = json!([1]);
    start(id, &failed);
    let status = wait(id);
    assert_eq!(status["state"], "failed", "{status}");
    assert_eq!(status["results"][1]["state"], "blocked");
    assert!(status["results"][1]["grant"].is_null());
    let id = "flow-00000000000000000000000000000003";
    let mut stop = json!([remote("sleep 30"), local("exit 0")]);
    stop[1]["needs"] = json!([1]);
    start(id, &stop);
    let until = Instant::now() + Duration::from_secs(15);
    while json(&mac.home, &["personal", "flow", "status", id])["results"][0]["receipt"].is_null() {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(100));
    }
    ok(&mac.home, &["personal", "flow", "cancel", id]);
    let status = wait(id);
    assert_eq!(status["state"], "cancelled", "{status}");
    assert_eq!(status["results"][0]["receipt"]["state"], "cancelled");
    assert!(status["results"][1]["receipt"].is_null());
    ok(&peer.home, &["personal", "revoke", &mac.id]);
    ok(&peer.home, &["personal", "connect", &mac.id, "--trust"]);
    let id = "flow-00000000000000000000000000000004";
    start(id, &json!([local("echo no"), remote("echo no")]));
    let status = wait(id);
    assert_eq!(status["state"], "failed", "{status}");
    assert!(
        status["results"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["grant"].is_null())
    );
}
