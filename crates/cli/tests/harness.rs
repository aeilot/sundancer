//! Exercise the installed interface with fresh stdio sessions, isolated homes
//! and real workers on loopback. No model, clipboard or external network.
mod common;
use common::*;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    time::{Duration, Instant},
};
use sundancer_runtime::Ledger;
use tempfile::tempdir;

fn response(ctl: &Device, read_only: bool, method: &str, params: Value) -> Value {
    let args: &[&str] = if read_only {
        &["mcp", "--read-only"]
    } else {
        &["mcp"]
    };
    let request = json!({"jsonrpc":"2.0","id":17,"method":method,"params":params});
    let out = sd(&ctl.home, args, Some(&format!("{request}\n")));
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let reply: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(reply["id"], 17);
    reply
}

fn rpc(ctl: &Device, read_only: bool, method: &str, params: Value) -> Value {
    let mut reply = response(ctl, read_only, method, params);
    assert!(reply.get("error").is_none(), "{reply}");
    reply["result"].take()
}

fn invalid(ctl: &Device, read_only: bool, name: &str, args: Value, reason: &str) {
    let reply = response(
        ctl,
        read_only,
        "tools/call",
        json!({"name":name,"arguments":args}),
    );
    assert_eq!(reply["error"]["code"], -32602, "{reply}");
    assert!(
        reply["error"]["message"].as_str().unwrap().contains(reason),
        "{reply}"
    );
    assert!(reply.get("result").is_none());
}

fn call(ctl: &Device, name: &str, args: Value) -> Value {
    let mut reply = rpc(
        ctl,
        false,
        "tools/call",
        json!({"name":name,"arguments":args}),
    );
    assert_eq!(reply["isError"], false, "{name}: {reply}");
    let text: Value = serde_json::from_str(reply["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(text, reply["structuredContent"]);
    reply["structuredContent"].take()
}

fn denied(ctl: &Device, name: &str, args: Value, reason: &str) {
    let reply = rpc(
        ctl,
        false,
        "tools/call",
        json!({"name":name,"arguments":args}),
    );
    assert_eq!(reply["isError"], true, "{name}: {reply}");
    assert!(
        reply["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains(reason),
        "{reply}"
    );
    assert!(reply.get("structuredContent").is_none());
}

fn done(ctl: &Device, task: Value) -> Value {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        let status = call(ctl, "task_status", task.clone());
        if status["terminal"] == true {
            return status;
        }
        assert!(Instant::now() < until, "{status}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn catalog_and_call_enforce_the_same_read_only_boundary() {
    let dir = tempdir().unwrap();
    let ctl = Device::new(dir.path(), "ctl");
    let writes = [
        "start_task",
        "cancel_task",
        "submit_cluster_job",
        "cancel_cluster_job",
        "start_workflow",
        "start_matrix",
        "start_pipeline",
        "cancel_pipeline",
        "resume_pipeline",
    ];
    for read_only in [false, true] {
        let catalog = rpc(&ctl, read_only, "tools/list", json!({}));
        let mut names = BTreeSet::new();
        for tool in catalog["tools"].as_array().unwrap() {
            let name = tool["name"].as_str().unwrap();
            assert!(names.insert(name));
            assert_eq!(tool["annotations"]["readOnlyHint"], !writes.contains(&name));
            assert_eq!(tool["inputSchema"]["additionalProperties"], false);
            for key in tool["inputSchema"]["required"].as_array().unwrap() {
                assert!(
                    tool["inputSchema"]["properties"]
                        .get(key.as_str().unwrap())
                        .is_some()
                );
            }
        }
        assert_eq!(names.len(), if read_only { 18 } else { 27 });
        for name in writes {
            assert_eq!(names.contains(name), !read_only);
        }
    }
    for name in writes {
        invalid(&ctl, true, name, json!({}), "read-only");
    }
    let init = rpc(
        &ctl,
        false,
        "initialize",
        json!({"protocolVersion":"unsupported"}),
    );
    assert_eq!(init["protocolVersion"], "2025-06-18");
    assert_eq!(init["serverInfo"]["version"], env!("CARGO_PKG_VERSION"));
    let devices = call(&ctl, "list_devices", json!({}));
    assert_eq!(devices["devices"][0]["alias"], "@local");
    assert_eq!(devices["controller"], ctl.id);
    invalid(
        &ctl,
        false,
        "list_devices",
        json!({"peer":"x"}),
        "unknown field",
    );
    denied(
        &ctl,
        "list_programs",
        json!({"device":"@missing"}),
        "unknown or ambiguous",
    );
    invalid(
        &ctl,
        false,
        "start_task",
        json!({"device":"@local","command":"echo"}),
        "unknown field",
    );
    invalid(
        &ctl,
        false,
        "read_file",
        json!({"device":"@local","path":"x","share":"s","into":"/tmp"}),
        "unknown field",
    );
    invalid(&ctl, false, "fetch", json!({}), "unknown tool");
    invalid(
        &ctl,
        false,
        "list_tasks",
        json!({"device":"@local","offset":-1}),
        "invalid",
    );
}

#[test]
fn agent_reconnects_to_a_single_authorized_task_and_reads_only_its_outputs() {
    let root = tempdir().unwrap();
    let mut ctl = Device::new(root.path(), "ctl");
    let mut worker = Device::new(root.path(), "worker");
    let other = Device::new(root.path(), "other");
    ctl.serve();
    worker.join(&ctl);
    other.join(&ctl);
    worker.serve();
    let script = root.path().join("private-source.sh");
    fs::write(
        &script,
        r#"set -eu
printf '{"progress":1.0,"completed":1,"total":1}' > "$SUNDANCER_PROGRESS_FILE"
printf '%s\n' "$1" > "$SUNDANCER_OUTPUT_DIR/report.txt"
printf 'not shared' > "$SUNDANCER_OUTPUT_DIR/private.txt"
printf 'private log\n'
"#,
    )
    .unwrap();
    ok(
        &worker.home,
        &[
            "grant",
            "add",
            "--id",
            "check",
            "--mission",
            "ci",
            "--peer",
            &ctl.id,
            "--script",
            script.to_str().unwrap(),
            "--interpreter",
            "/bin/sh",
            "--arg",
            "mac,linux",
            "--output",
            "report.txt",
            "--max-runs",
            "1",
            "--timeout",
            "10",
        ],
    );
    fs::write(
        ctl.home.join("runtime/names.json"),
        json!({(worker.id.clone()):"arch"}).to_string(),
    )
    .unwrap();
    let target = json!({"device":"@arch","via":worker.addr});
    let outsider = json!({"device":worker.id,"via":worker.addr});
    let programs = call(&ctl, "list_programs", target.clone());
    assert_eq!(programs["device"], worker.id);
    assert_eq!(programs["capabilities"]["sandbox"], false);
    assert_eq!(
        programs["programs"][0]["args"][0]["choice"],
        json!(["mac", "linux"])
    );
    assert_eq!(programs["programs"][0]["remaining_runs"], 1);
    assert!(!programs.to_string().contains("private-source"));
    assert_eq!(
        call(&other, "list_programs", outsider.clone())["programs"],
        json!([])
    );
    let mut key = target.clone();
    key["mission"] = json!("ci");
    key["task"] = json!("build");
    let mut start = key.clone();
    start["grant"] = json!("check");
    start["args"] = json!(["unapproved"]);
    denied(&ctl, "start_task", start.clone(), "DENIED");
    start["args"] = json!(["linux"]);
    let first = call(&ctl, "start_task", start.clone());
    assert_eq!(first["attempt_id"], "direct-build-1");
    // Drop the MCP process and restart the worker. Recovery requires no local run database.
    worker.stop();
    worker.serve();
    let receipt = done(&ctl, key.clone());
    assert_eq!(receipt["state"], "succeeded");
    assert_eq!(receipt["exit_code"], 0);
    assert_eq!(receipt["metrics"]["progress"]["completed"], 1);
    assert_eq!(receipt["program_digest"], programs["programs"][0]["digest"]);
    assert_eq!(receipt["artifacts"].as_array().unwrap().len(), 1);
    assert!(!receipt.to_string().contains("private"));
    assert_eq!(
        call(&ctl, "start_task", start.clone())["state"],
        "succeeded"
    );
    let tasks = call(&ctl, "list_tasks", target.clone());
    assert_eq!(tasks["tasks"][0]["task"], "build");
    assert_eq!(tasks["tasks"][0]["state"], "succeeded");
    assert_eq!(tasks["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(
        call(&ctl, "list_programs", target.clone())["programs"][0]["remaining_runs"],
        0
    );
    start["args"] = json!(["mac"]);
    denied(&ctl, "start_task", start.clone(), "CONFLICT");
    start["task"] = json!("new-task");
    denied(&ctl, "start_task", start, "BUDGET_EXCEEDED");
    assert_eq!(
        json(&worker.home, &["job", "list", "--json"])
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let mut read = key.clone();
    read["name"] = json!("report.txt");
    let file = call(&ctl, "read_result", read.clone());
    assert_eq!(file["encoding"], "utf-8");
    assert_eq!(file["content"], "linux\n");
    assert_eq!(file["digest"], receipt["artifacts"][0]["digest"]);
    let mut forbidden = read.clone();
    forbidden["name"] = json!("private.txt");
    denied(&ctl, "read_result", forbidden.clone(), "not found");
    forbidden["name"] = json!("../report.txt");
    denied(&ctl, "read_result", forbidden, "invalid result name");
    assert_eq!(call(&other, "list_tasks", outsider)["tasks"], json!([]));
    let mut stolen = read.clone();
    stolen["device"] = json!(worker.id);
    denied(&other, "read_result", stolen, "NOT_FOUND");

    let output = root.path().join("download");
    json(
        &ctl.home,
        &[
            "task",
            "--device",
            "@arch",
            "--via",
            &worker.addr,
            "fetch",
            "--mission",
            "ci",
            "build",
            "--into",
            output.to_str().unwrap(),
        ],
    );
    assert_eq!(fs::read(output.join("report.txt")).unwrap(), b"linux\n");
    assert!(!output.join("private.txt").exists());
    // Same size, different content. A previously successful read must not mask it.
    let job = Ledger::job_id(&ctl.id, "ci", "direct-build-1");
    let out = Ledger::open(&worker.home).unwrap().outputs(&job).unwrap();
    fs::write(out.join("report.txt"), "other\n").unwrap();
    denied(&ctl, "read_result", read.clone(), "digest mismatch");
    ok(&worker.home, &["grant", "revoke", "check"]);
    denied(&ctl, "read_result", read, "DENIED");
    denied(&ctl, "task_status", key, "DENIED");
    assert_eq!(call(&ctl, "list_tasks", target)["tasks"], json!([]));
}

#[tokio::test]
async fn evicted_transports_free_worker_sessions_while_the_pool_is_live() {
    let root = tempdir().unwrap();
    let mut ctl = Device::new(root.path(), "ctl");
    ctl.serve();
    let mut workers = [Device::new(root.path(), "a"), Device::new(root.path(), "b")];
    for worker in &mut workers {
        worker.join(&ctl);
        worker.serve();
    }
    let dev = sundancer_beacon::Device::open(&ctl.home).unwrap();
    // Force an eviction on every read. Both nodes accept at most 64 active
    // sessions, so relying on their idle timeout stalls a long-lived reader.
    let pool = sundancer_runtime::harness::Connections::new(&dev, 1);
    for round in 1..=70 {
        for worker in &workers {
            let h = pool
                .open(&worker.id, Some(worker.addr.clone()))
                .await
                .unwrap_or_else(|e| panic!("round {round}: {e:#}"));
            assert_eq!(h.capabilities().await.unwrap()["endpoint"], worker.id);
            h.release();
        }
    }
    pool.close().await;
}

#[tokio::test]
async fn pooled_connections_recheck_live_programs_grants_and_membership() {
    let root = tempdir().unwrap();
    let mut ctl = Device::new(root.path(), "ctl");
    let mut worker = Device::new(root.path(), "worker");
    ctl.serve();
    worker.join(&ctl);
    worker.serve();
    let script = root.path().join("check.sh");
    fs::write(&script, "exit 0\n").unwrap();
    ok(
        &worker.home,
        &[
            "grant",
            "add",
            "--id",
            "check",
            "--mission",
            "ci",
            "--peer",
            &ctl.id,
            "--script",
            script.to_str().unwrap(),
            "--interpreter",
            "/bin/sh",
            "--max-runs",
            "1",
        ],
    );
    let dev = sundancer_beacon::Device::open(&ctl.home).unwrap();
    let pool = sundancer_runtime::harness::Connections::new(&dev, 1);
    let route = Some(worker.addr.clone());
    let first = pool.open(&worker.id, route.clone()).await.unwrap();
    assert_eq!(
        first.programs().await.unwrap()["programs"][0]["grant"],
        "check"
    );
    first.release();
    assert!(pool.open(&ctl.id, route.clone()).await.is_err());
    ok(&worker.home, &["grant", "revoke", "check"]);
    let second = pool.open(&worker.id, route.clone()).await.unwrap();
    assert_eq!(second.programs().await.unwrap()["programs"], json!([]));
    second.release();
    let third = pool.open(&worker.id, route.clone()).await.unwrap();
    let refused = third
        .start("ci", "blocked", "check", vec![])
        .await
        .unwrap_err();
    assert!(format!("{refused:#}").contains("DENIED"));
    drop(third);
    assert!(
        Ledger::open(&worker.home)
            .unwrap()
            .queued()
            .unwrap()
            .is_empty()
    );
    let last = pool.open(&worker.id, route.clone()).await.unwrap();
    last.release();
    ok(&ctl.home, &["fleet", "remove", &worker.id]);
    assert!(pool.open(&worker.id, route).await.is_err());
    pool.close().await;
}

#[test]
fn shared_files_are_paged_verified_and_scoped_to_the_granted_peer() {
    let dir = tempdir().unwrap();
    let mut owner = Device::new(dir.path(), "owner");
    let ctl = Device::new(dir.path(), "ctl");
    let other = Device::new(dir.path(), "other");
    owner.serve();
    ctl.join(&owner);
    other.join(&owner);
    let src = dir.path().join("src");
    fs::create_dir_all(&src).unwrap();
    for n in 0..50 {
        fs::write(src.join(format!("data{n:02}")), b"shared").unwrap();
    }
    fs::write(src.join("raw.bin"), [0, 0xff, 1]).unwrap();
    fs::write(src.join("large"), vec![1u8; 128 * 1024 + 1]).unwrap();
    let external = dir.path().join("secret-location");
    fs::write(&external, "private dataset").unwrap();
    ok(
        &owner.home,
        &[
            "snapshot",
            "create",
            "--name",
            "demo",
            "--file",
            &format!("tree={}", src.display()),
            "--external",
            &format!("hidden={}", external.display()),
            "--verify-external",
        ],
    );
    let grant = |peer: &Device| {
        json(
            &owner.home,
            &["snapshot", "share", "demo", "--peer", &peer.id],
        )
    };
    let share = grant(&ctl);
    let list = json!({"device":owner.id,"via":owner.addr,"share":share["id"]});
    let page = call(&ctl, "list_files", list.clone());
    assert_eq!(page["files"].as_array().unwrap().len(), 50);
    assert_eq!(page["manifest"], share["manifest"]);
    assert_eq!(page["next_offset"], 50);
    assert!(!page.to_string().contains("hidden"));
    assert!(!page.to_string().contains("secret-location"));
    let mut next = list.clone();
    next["offset"] = page["next_offset"].clone();
    let tail = call(&ctl, "list_files", next);
    assert_eq!(tail["files"].as_array().unwrap().len(), 2);
    assert!(tail["next_offset"].is_null());
    let mut read = list.clone();
    let file = |name: &str| {
        let mut req = list.clone();
        req["path"] = json!(name);
        req
    };
    let text = call(&ctl, "read_file", file("tree/data00"));
    assert_eq!(text["content"], "shared");
    assert_eq!(text["digest"], page["files"][0]["digest"]);
    let raw = call(&ctl, "read_file", file("tree/raw.bin"));
    assert_eq!(raw["encoding"], "base64");
    assert_eq!(raw["content"], "AP8B");
    assert!(
        !ctl.home
            .join("strata/objects")
            .join(raw["digest"].as_str().unwrap())
            .exists()
    );
    denied(&ctl, "read_file", file("tree/large"), "inline limit");
    denied(&ctl, "read_file", file("hidden"), "not found");
    for bad in [
        "../private",
        "/etc/hosts",
        "tree//data00",
        "tree/../data00",
        "tree/.private",
    ] {
        denied(&ctl, "read_file", file(bad), "invalid snapshot path");
    }
    denied(&other, "list_files", list.clone(), "DENIED");
    denied(&other, "read_file", file("tree/raw.bin"), "DENIED");
    // Pairing or owning the node never makes snapshots readable by default.
    read["path"] = json!("tree/data00");
    read["device"] = json!("@local");
    read.as_object_mut().unwrap().remove("via");
    denied(&owner, "read_file", read.clone(), "DENIED");
    let local = grant(&owner);
    read["share"] = local["id"].clone();
    assert_eq!(call(&owner, "read_file", read.clone())["content"], "shared");
    let object = owner
        .home
        .join("strata/objects")
        .join(text["digest"].as_str().unwrap());
    fs::remove_file(&object).unwrap();
    fs::write(&object, "edited").unwrap();
    denied(&owner, "read_file", read, "digest mismatch");
    denied(&ctl, "read_file", file("tree/data00"), "digest mismatch");
    ok(
        &owner.home,
        &["snapshot", "revoke", share["id"].as_str().unwrap()],
    );
    denied(&ctl, "list_files", list.clone(), "DENIED");
    denied(&ctl, "read_file", file("tree/raw.bin"), "DENIED");
}

#[test]
fn direct_queue_cancellation_survives_restart_and_never_launches_the_waiting_program() {
    let root = tempdir().unwrap();
    let mut ctl = Device::new(root.path(), "ctl");
    ctl.serve_with(&["--slots", "cpu=1"]);
    let script = root.path().join("wait.sh");
    fs::write(&script, "set -eu\nsleep 45\n").unwrap();
    ok(
        &ctl.home,
        &[
            "grant",
            "add",
            "--mission",
            "ci",
            "--peer",
            &ctl.id,
            "--id",
            "wait",
            "--script",
            script.to_str().unwrap(),
            "--interpreter",
            "/bin/sh",
            "--pool",
            "cpu",
            "--timeout",
            "50",
            "--max-runs",
            "2",
        ],
    );
    let key = |task: &str| json!({"device":"@local","mission":"ci","task":task});
    let start = |ctl: &Device, task: &str| {
        let mut req = key(task);
        req["grant"] = json!("wait");
        call(ctl, "start_task", req)
    };
    let active = start(&ctl, "first");
    assert_eq!(active["terminal"], false);
    let queued = json(
        &ctl.home,
        &[
            "task",
            "start",
            "--mission",
            "ci",
            "--grant",
            "wait",
            "--id",
            "second",
        ],
    );
    assert_eq!(queued["state"], "queued");
    assert_eq!(
        call(
            &ctl,
            "list_tasks",
            json!({"device":"@local","mission":"unrelated"})
        )["tasks"],
        json!([])
    );
    let page = call(&ctl, "list_tasks", json!({"device":"@local","offset":1}));
    assert_eq!(page["tasks"][0]["task"], "first");
    let mut req = key("first");
    req["name"] = json!("report.txt");
    denied(&ctl, "read_result", req, "still active");
    let stopped = call(&ctl, "cancel_task", key("second"));
    assert_eq!(stopped["state"], "cancelled");
    assert_eq!(stopped["terminal"], true);
    call(&ctl, "cancel_task", key("first"));
    assert_eq!(done(&ctl, key("first"))["state"], "cancelled");
    ctl.stop();
    ctl.serve_with(&["--slots", "cpu=1"]);
    assert_eq!(start(&ctl, "second")["state"], "cancelled");
    assert_eq!(
        call(&ctl, "cancel_task", key("second"))["state"],
        "cancelled"
    );
    assert_eq!(
        json(&ctl.home, &["job", "list", "--json"])
            .as_array()
            .unwrap()
            .len(),
        1
    );
    denied(&ctl, "task_status", key(&"x".repeat(56)), "task must be");
}

#[test]
fn local_binary_results_and_large_downloads_use_the_same_receipt() {
    let dir = tempdir().unwrap();
    let mut ctl = Device::new(dir.path(), "ctl");
    ctl.serve();
    let script = dir.path().join("write.sh");
    fs::write(
        &script,
        r#"set -eu
printf '\000\377\001' > "$SUNDANCER_OUTPUT_DIR/raw.bin"
dd if=/dev/zero of="$SUNDANCER_OUTPUT_DIR/large" bs=1024 count=129 2>/dev/null
exit 7
"#,
    )
    .unwrap();
    ok(
        &ctl.home,
        &[
            "grant",
            "add",
            "--mission",
            "ci",
            "--id",
            "write",
            "--peer",
            &ctl.id,
            "--script",
            script.to_str().unwrap(),
            "--interpreter",
            "/bin/sh",
            "--output",
            "raw.bin",
            "--output",
            "large",
        ],
    );
    json(
        &ctl.home,
        &[
            "task",
            "start",
            "--mission",
            "ci",
            "--grant",
            "write",
            "--id",
            "failed",
        ],
    );
    let mut key = json!({"device":"@local","mission":"ci","task":"failed"});
    let status = done(&ctl, key.clone());
    assert_eq!(status["state"], "failed");
    assert_eq!(status["exit_code"], 7);
    key["name"] = json!("raw.bin");
    let data = call(&ctl, "read_result", key.clone());
    assert_eq!(data["encoding"], "base64");
    assert_eq!(data["content"], "AP8B");
    key["name"] = json!("large");
    denied(&ctl, "read_result", key, "inline limit");
    let into = dir.path().join("results");
    json(
        &ctl.home,
        &[
            "task",
            "fetch",
            "--mission",
            "ci",
            "failed",
            "--into",
            into.to_str().unwrap(),
        ],
    );
    assert_eq!(fs::read(into.join("raw.bin")).unwrap(), [0, 255, 1]);
    assert_eq!(fs::metadata(into.join("large")).unwrap().len(), 129 * 1024);
}

#[test]
fn pool_inventory_and_read_only_checks_agree_across_mcp_and_cli() {
    let root = tempdir().unwrap();
    let mut owner = Device::new(root.path(), "owner");
    let mut worker = Device::new(root.path(), "worker");
    owner.serve();
    worker.join(&owner);
    worker.serve_with(&["--slots", "gpu=2"]);
    let file = root.path().join("private-script.sh");
    fs::write(&file, "exit 0\n").unwrap();
    ok(
        &worker.home,
        &[
            "grant",
            "add",
            "--mission",
            "lab",
            "--id",
            "test",
            "--peer",
            &owner.id,
            "--script",
            file.to_str().unwrap(),
            "--interpreter",
            "/bin/sh",
            "--pool",
            "gpu",
            "--max-runs",
            "1",
        ],
    );
    let programs = call(
        &owner,
        "list_programs",
        json!({"device":worker.id,"via":worker.addr}),
    );
    let check = json!({"mission":"lab","grant":"test","digest":programs["programs"][0]["digest"]});
    let plan = root.path().join("check.json");
    fs::write(&plan, check.to_string()).unwrap();
    let cli = json(
        &owner.home,
        &["pool", "check", "--file", plan.to_str().unwrap()],
    );
    assert_eq!(cli["summary"]["online"], 2, "{cli}");
    assert_eq!(cli["preferred"], worker.id, "{cli}");
    let row = cli["devices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["device"] == worker.id)
        .unwrap();
    assert_eq!(row["candidate"]["free"], 2);
    assert_eq!(row["candidate"]["code"], "available");
    assert!(!cli.to_string().contains("private-script"));
    let mcp = rpc(
        &owner,
        true,
        "tools/call",
        json!({"name":"inspect_pool","arguments":{"check":check,"limit":1}}),
    );
    let page = &mcp["structuredContent"];
    assert_eq!(page["preferred"], worker.id, "{mcp}");
    assert_eq!(page["next_offset"], 1);
    assert_eq!(page["devices"].as_array().unwrap().len(), 1);
    invalid(&owner, true, "inspect_pool", json!({"limit":0}), "invalid");
    invalid(
        &owner,
        true,
        "inspect_pool",
        json!({"command":"oops"}),
        "unknown field",
    );
    let fresh = call(&owner, "list_programs", json!({"device":worker.id}));
    assert_eq!(fresh["programs"][0]["remaining_runs"], 1);
    ok(&worker.home, &["grant", "revoke", "test"]);
    let after = call(&owner, "inspect_pool", json!({"check":check}));
    assert!(after["preferred"].is_null());
    denied(
        &owner,
        "start_task",
        json!({"device":worker.id,"mission":"lab","task":"after-preview","grant":"test"}),
        "DENIED",
    );
    worker.stop();
    let partial = json(&owner.home, &["pool", "--json"]);
    assert_eq!(partial["summary"]["online"], 1);
    assert_eq!(partial["summary"]["registered"], 2);
}

#[test]
fn real_slot_pressure_and_same_named_tasks_stay_scoped_to_the_worker() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let mut owner = Device::new(dir, "controller");
    let mut a = Device::new(dir, "a");
    let mut b = Device::new(dir, "b");
    owner.serve();
    let script = dir.join("gate.sh");
    fs::write(
        &script,
        format!(
            "set -eu\nwhile [ ! -e '{0}/go' ]; do [ -d '{0}' ] || exit 1; sleep 0.1; done\n",
            dir.display()
        ),
    )
    .unwrap();
    let mut check = Value::Null;
    for d in [&mut a, &mut b] {
        d.join(&owner);
        d.serve_with(&["--slots", "gpu=1"]);
        ok(
            &d.home,
            &[
                "grant",
                "add",
                "--mission",
                "lab",
                "--id",
                "same",
                "--peer",
                &owner.id,
                "--script",
                script.to_str().unwrap(),
                "--interpreter",
                "/bin/sh",
                "--pool",
                "gpu",
                "--timeout",
                "30",
                "--max-runs",
                "3",
            ],
        );
        let p = call(&owner, "list_programs", json!({"device":d.id,"via":d.addr}));
        check = json!({"mission":"lab","grant":"same","digest":p["programs"][0]["digest"]});
    }
    // Two stale local nicknames must never merge actual worker identities.
    fs::write(
        owner.home.join("runtime/names.json"),
        json!({
            (a.id.clone()):"same-host",(b.id.clone()):"same-host"
        })
        .to_string(),
    )
    .unwrap();
    let key = |d: &Device| json!({"device":d.id,"mission":"lab","task":"identical"});
    let start = |d: &Device| {
        let mut req = key(d);
        req["grant"] = json!("same");
        let receipt = call(&owner, "start_task", req);
        let mut reference = key(d);
        reference["kind"] = json!("task");
        assert_eq!(receipt["ref"], reference);
        reference
    };
    let first = start(&a);
    let wait_for = |state: &str| {
        let until = Instant::now() + Duration::from_secs(12);
        loop {
            let snapshot = call(&owner, "inspect_pool", json!({"check":check}));
            let rows = snapshot["devices"].as_array().unwrap();
            let row = rows.iter().find(|row| row["device"] == a.id).unwrap();
            if row["candidate"]["code"] == state {
                return snapshot;
            }
            assert!(Instant::now() < until, "{snapshot}");
            std::thread::sleep(Duration::from_millis(80));
        }
    };
    let full = wait_for("busy");
    assert_eq!(full["preferred"], b.id);
    assert_eq!(full["summary"]["eligible"], 2);
    let named = full["devices"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["alias"] == "@same-host")
        .map(|d| d["device"].as_str().unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(named, BTreeSet::from([a.id.as_str(), b.id.as_str()]));
    let second = start(&b);
    fs::write(dir.join("go"), "").unwrap();
    assert_eq!(done(&owner, key(&a))["ref"], first);
    assert_eq!(done(&owner, key(&b))["ref"], second);
    wait_for("available");
    let recent = || call(&owner, "list_activity", json!({"mission":"lab"}));
    let page = recent();
    let items = page["items"].as_array().unwrap();
    assert_eq!(items.len(), 2, "{page}");
    for reference in [&first, &second] {
        assert!(items.iter().any(|row| row["ref"] == *reference));
        let p = call(
            &owner,
            "list_programs",
            json!({"device":reference["device"]}),
        );
        assert_eq!(p["programs"][0]["remaining_runs"], 2);
    }
    ok(&a.home, &["grant", "revoke", "same"]);
    let revoked = recent();
    assert_eq!(revoked["items"].as_array().unwrap().len(), 1);
    assert_eq!(revoked["items"][0]["ref"], second);
    b.stop();
    let offline = recent();
    assert_eq!(offline["items"], json!([]));
    assert!(
        offline["unavailable"]
            .as_array()
            .unwrap()
            .contains(&json!(b.id))
    );
}

#[test]
fn a_slow_endpoint_does_not_hide_the_rest_of_an_eight_or_nine_device_pool() {
    let root = tempdir().unwrap();
    let mut owner = Device::new(root.path(), "controller");
    owner.serve();
    let mut workers = Vec::new();
    for i in 1..=7 {
        let mut d = Device::new(root.path(), &format!("worker-{i}"));
        d.join(&owner);
        d.serve_with(&["--slots", "cpu=1"]);
        workers.push(d);
    }
    let remember = |d: &Device| {
        sundancer_beacon::Device::open(&owner.home)
            .unwrap()
            .remember(&d.id, &[d.addr.parse().unwrap()])
            .unwrap();
    };
    for d in &workers {
        remember(d);
    }
    let started = Instant::now();
    let full = json(&owner.home, &["pool", "--json"]);
    assert_eq!(full["summary"]["online"], 8, "{full}");
    assert_eq!(full["summary"]["cluster_capable"], 8);
    eprintln!(
        "first eight-device probe {:.3}s",
        started.elapsed().as_secs_f64()
    );
    workers[1].stop();
    let started = Instant::now();
    let partial = json(&owner.home, &["pool", "--json"]);
    eprintln!(
        "seven online and one offline {:.3}s",
        started.elapsed().as_secs_f64()
    );
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(partial["summary"]["registered"], 8);
    assert_eq!(partial["summary"]["online"], 7);
    let row = partial["devices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["device"] == workers[1].id)
        .unwrap();
    assert!(row["resources"].is_null());
    let mut extra = Device::new(root.path(), "extra");
    extra.join(&owner);
    extra.serve();
    remember(&extra);
    workers[1].serve();
    let all = call(&owner, "inspect_pool", json!({}));
    assert_eq!(all["summary"]["online"], 9);
    let nine = json(&owner.home, &["pool", "--json"]);
    assert_eq!(nine["summary"]["registered"], 9);
    assert_eq!(nine["summary"]["online"], 9);
    let ids = all["devices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["device"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert!(ids.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(ids.contains(&extra.id.as_str()));
    assert_eq!(all["summary"]["running"]["total"], 0);
    assert_eq!(all["summary"]["queued"]["total"], 0);
}
