//! Real detached controllers, loopback workers and deterministic provider
//! transcripts. None of these tests contact a model or a user agent config.
mod common;
#[path = "pipeline/inputs.rs"]
mod inputs;
use common::*;
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use tempfile::tempdir;

fn program(worker: &Device, ctl: &Device, grant: &str, body: &str) -> Value {
    program_with_budget(worker, ctl, grant, body, 3)
}

fn program_with_budget(worker: &Device, ctl: &Device, grant: &str, body: &str, runs: u32) -> Value {
    let script = worker.home.join(format!("{grant}.sh"));
    fs::write(&script, body).unwrap();
    json(
        &worker.home,
        &[
            "grant",
            "add",
            "--peer",
            &ctl.id,
            "--mission",
            "lab",
            "--id",
            grant,
            "--script",
            script.to_str().unwrap(),
            "--interpreter",
            "/bin/sh",
            "--output",
            "data.txt",
            "--max-runs",
            &runs.to_string(),
        ],
    )
}

fn input(dev: &Device, args: &[&str], value: &Value) -> Value {
    let result = sd(&dev.home, args, Some(&value.to_string()));
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&result.stdout).unwrap()
}

fn wait(dev: &Device, id: &str, check: impl Fn(&Value) -> bool) -> Value {
    let until = Instant::now() + Duration::from_secs(40);
    loop {
        let event = json(&dev.home, &["pipeline", "status", id]);
        if check(&event) {
            return event;
        }
        assert!(
            Instant::now() < until,
            "timed out waiting for {id}: {event}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn finish(dev: &Device, id: &str) -> Value {
    wait(dev, id, |p| {
        !matches!(p["state"].as_str(), Some("pending" | "running" | "waiting"))
    })
}

fn mcp(dev: &Device, mode: Option<&str>, tool: &str, args: Value) -> Value {
    let mut command = vec!["mcp"];
    command.extend(mode);
    input(
        dev,
        &command,
        &json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
        "params":{"name":tool,"arguments":args}}),
    )
}

const SCRIPT: &str = "echo private-data > \"$SUNDANCER_OUTPUT_DIR/data.txt\"\n";

#[test]
fn a_graph_reuses_ids_only_after_verifying_outputs_and_refuses_tampered_reads() {
    let tmp = tempdir().unwrap();
    let mut d = Device::new(tmp.path(), "local");
    d.serve();
    let grant = program(&d, &d, "ok", SCRIPT);
    let target = json!({"device":"@local","grant":"ok"});
    let mut graph = json!({"id":"work","mission":"lab","stages":[
        {"id":"second","needs":["first"],"targets":[target],"expect":["data.txt"]},
        {"id":"first","targets":[target],"digest":grant["digest"],"expect":["data.txt"],"requires":{"runtime":"sh","min_cpus":1}}
    ]});
    let preview = mcp(
        &d,
        Some("--read-only"),
        "preview_pipeline",
        json!({"spec":graph}),
    );
    assert_eq!(
        preview["result"]["structuredContent"]["stages"]["first"]["preferred"]["device"], d.id,
        "{preview}"
    );
    assert!(ok(&d.home, &["job", "list"]).is_empty());
    let denied = mcp(
        &d,
        Some("--read-only"),
        "start_pipeline",
        json!({"spec":graph}),
    );
    assert_eq!(denied["error"]["code"], -32602);
    let response = mcp(&d, None, "start_pipeline", json!({"spec":graph}));
    assert_eq!(response["result"]["isError"], false, "{response}");
    let result = finish(&d, "work");
    assert_eq!(result["state"], "succeeded", "{result}");
    let first = &result["stages"]["first"]["attempts"][0];
    let second = &result["stages"]["second"]["attempts"][0];
    assert!(first["created_ms"].as_i64().unwrap() < second["created_ms"].as_i64().unwrap());
    assert_eq!(first["receipt"]["verified"], true);
    assert_eq!(second["receipt"]["artifacts"][0]["size"], 13);
    let repeated = input(&d, &["pipeline", "start", "-"], &graph);
    assert_eq!(repeated["job"], result["job"]);
    assert_eq!(
        json(&d.home, &["task", "list"])["tasks"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    graph["parallelism"] = json!(1);
    assert!(
        !sd(
            &d.home,
            &["pipeline", "start", "-"],
            Some(&graph.to_string())
        )
        .status
        .success()
    );
    let activity = json(&d.home, &["activity", "--mission", "lab"]);
    assert_eq!(activity["items"].as_array().unwrap().len(), 1);
    assert_eq!(activity["items"][0]["tasks"].as_array().unwrap().len(), 2);
    assert!(
        activity["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["kind"] == "pipeline" && i["artifacts"].as_array().unwrap().len() == 2),
        "{activity}"
    );
    let read = ["pipeline", "read", "work", "second", "data.txt"];
    assert_eq!(json(&d.home, &read)["content"], "private-data\n");
    let out = tmp.path().join("verified");
    let fetch = [
        "pipeline",
        "fetch",
        "work",
        "second",
        "data.txt",
        "--into",
        out.to_str().unwrap(),
    ];
    assert_eq!(json(&d.home, &fetch)["verified"], true);
    let exported = out.join("data.txt");
    assert_eq!(fs::read_to_string(&exported).unwrap(), "private-data\n");
    fs::write(&exported, "kept").unwrap();
    refused(&d.home, &fetch, "could not publish result");
    assert_eq!(fs::read_to_string(&exported).unwrap(), "kept");
    let file = d
        .home
        .join("runtime/pipelines")
        .join(second["id"].as_str().unwrap())
        .join("data.txt");
    fs::write(file, "changed").unwrap();
    refused(&d.home, &read, "digest mismatch");
    refused(&d.home, &fetch, "digest mismatch");
    assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
}

#[test]
fn rejects_cycles_and_blocks_downstream_work_on_invalid_or_missing_results() {
    let tmp = tempdir().unwrap();
    let mut d = Device::new(tmp.path(), "local");
    d.serve();
    program(&d, &d, "empty", "exit 0\n");
    let target = json!({"device":"@local","grant":"empty"});
    let mut graph = json!({"id":"bad","mission":"lab","stages":[
        {"id":"a","needs":["b"],"targets":[target],"expect":["data.txt"]},
        {"id":"b","needs":["a"],"targets":[target]}]});
    assert!(
        !sd(
            &d.home,
            &["pipeline", "start", "-"],
            Some(&graph.to_string())
        )
        .status
        .success()
    );
    assert!(ok(&d.home, &["job", "list"]).is_empty());
    graph["stages"][0]["needs"] = json!([]);
    input(&d, &["pipeline", "start", "-"], &graph);
    let result = finish(&d, "bad");
    assert_eq!(result["state"], "failed", "{result}");
    assert_eq!(result["stages"]["b"]["state"], "skipped");
    assert_eq!(result["stages"]["b"]["attempts"], json!([]));
}

fn replay(root: &Path, name: &str, fixture: &str) -> PathBuf {
    let bin = root.join(name);
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    fs::write(
        &bin,
        format!(
            r#"#!/bin/sh
echo called >> "$0.calls"
cat >> "$0.prompt"
cat "{dir}/{fixture}.jsonl"
"#
        ),
    )
    .unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
    bin
}

fn allow(worker: &Device, ctl: &Device, agent: &str) -> Value {
    json(
        &worker.home,
        &[
            "agent",
            "allow",
            "--peer",
            &ctl.id,
            "--agent",
            agent,
            "--mission",
            "lab",
            "--calls",
            "2",
        ],
    )["id"]
        .clone()
}

#[test]
fn explicit_agent_budget_hands_off_on_quota_then_passes_only_a_checked_answer() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let codex = replay(root, "codex", "codex-usage-limit");
    let claude = replay(root, "claude", "claude-success");
    let mut mac = Device::new(root, "mac");
    let mut arch = Device::new(root, "arch");
    mac.serve_with_env(&[], &[("SUNDANCER_CODEX_BIN", &codex)]);
    arch.join(&mac);
    arch.serve_with_env(&[], &[("SUNDANCER_CLAUDE_BIN", &claude)]);
    ok(&mac.home, &strs(&mac.remote(&arch, &["ping"])));
    program(&mac, &mac, "ok", SCRIPT);
    let local = json!({"device":"@local","agent":"codex","grant":allow(&mac,&mac,"codex")});
    let remote = json!({"device":arch.id,"agent":"claude","grant":allow(&arch,&mac,"claude")});
    // Both are authorized. Prefer a confirmed window over an unknown one.
    ok(
        &mac.home,
        &[
            "quota",
            "record",
            "--pool",
            "codex",
            "--window",
            "test",
            "--state",
            "allowed",
            "--used-pct",
            "25",
        ],
    );
    let graph = json!({"id":"agents","mission":"lab","stages":[
        {"id":"measure","targets":[{"device":"@local","grant":"ok"}],"expect":["data.txt"]},
        {"id":"write","needs":["measure"],"analysis":{"question":"Was the job successful?"},"targets":[local,remote],"max_attempts":2},
        {"id":"review","needs":["write"],"analysis":{"question":"Check the answer"},"targets":[remote]}
    ]});
    assert!(
        !sd(
            &mac.home,
            &["pipeline", "start", "-"],
            Some(&graph.to_string())
        )
        .status
        .success()
    );
    let response = mcp(&mac, None, "start_pipeline", json!({"spec":graph}));
    assert_eq!(response["result"]["isError"], true);
    assert!(!root.join("codex.calls").exists());
    input(&mac, &["pipeline", "start", "--allow-agents", "-"], &graph);
    let result = finish(&mac, "agents");
    assert_eq!(result["state"], "succeeded", "{result}");
    let steps = &result["stages"]["write"]["attempts"];
    assert_eq!(steps[0]["receipt"]["status"], "exhausted");
    assert_eq!(steps[1]["receipt"]["answer"]["summary"], "ok");
    assert_eq!(
        result["stages"]["review"]["attempts"][0]["receipt"]["answer"]["summary"],
        "ok"
    );
    assert_eq!(
        fs::read_to_string(root.join("codex.calls"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    assert_eq!(
        fs::read_to_string(root.join("claude.calls"))
            .unwrap()
            .lines()
            .count(),
        2
    );
    let usage = json(&mac.home, &["quota", "show"]);
    assert_eq!(usage["requests"]["attempts"], 3, "{usage}");
    assert_eq!(usage["requests"]["unresolved"], 0);
    assert_eq!(usage["usage"]["input"], 2400);
    // Re-reading the same receipt must not charge the controller twice.
    let request = steps[1]["id"].as_str().unwrap();
    let receipt = json(
        &mac.home,
        &["agent", "result", "--from", &arch.id, "--id", request],
    );
    assert_eq!(receipt["outcome"]["output"]["summary"], "ok");
    assert_eq!(
        json(&mac.home, &["quota", "show"])["requests"],
        usage["requests"]
    );
    assert_eq!(json(&mac.home, &["quota", "show"])["usage"], usage["usage"]);
    assert_eq!(
        json(&arch.home, &["quota", "show"])["requests"]["attempts"],
        2
    );
    let text = fs::read_to_string(root.join("claude.prompt")).unwrap();
    assert!(
        text.contains("verified_files")
            && text.contains("\"summary\":\"ok\"")
            && !text.contains("private-data"),
        "{text}"
    );
}

#[test]
fn restart_both_processes_without_migrating_an_accepted_task_to_a_newly_available_peer() {
    let tmp = tempdir().unwrap();
    let mut mac = Device::new(tmp.path(), "mac");
    let mut arch = Device::new(tmp.path(), "arch");
    mac.serve();
    arch.join(&mac);
    arch.serve();
    ok(&mac.home, &strs(&mac.remote(&arch, &["ping"])));
    program(&mac, &mac, "slow", &format!("sleep 3\n{SCRIPT}"));
    let graph = json!({"id":"recover","mission":"lab","stages":[
        {"id":"test","targets":[{"device":mac.id,"grant":"slow"},{"device":arch.id,"grant":"new"}],
        "max_attempts":2,"expect":["data.txt"]}
    ]});
    let start = input(&mac, &["pipeline", "start", "-"], &graph);
    let running = wait(&mac, "recover", |p| {
        p["stages"]["test"]["attempts"][0]["state"] == "running"
    });
    let id = &running["stages"]["test"]["attempts"][0]["id"];
    let job = start["job"].as_str().unwrap();
    ok(&mac.home, &["job", "cancel", job]);
    ok(&mac.home, &["job", "wait", job]);
    mac.stop();
    program(&arch, &mac, "new", SCRIPT);
    let resumed = json(&mac.home, &["pipeline", "resume", "recover"]);
    assert_ne!(resumed["job"], start["job"]);
    let pinned = wait(&mac, "recover", |p| {
        p["stages"]["test"]["reason"]
            .as_str()
            .unwrap_or_default()
            .contains("original worker")
    });
    assert_eq!(&pinned["stages"]["test"]["attempts"][0]["id"], id);
    assert!(ok(&arch.home, &["job", "list"]).is_empty());
    mac.serve();
    let result = finish(&mac, "recover");
    assert_eq!(result["state"], "succeeded", "{result}");
    let attempts = &result["stages"]["test"]["attempts"];
    assert_eq!(attempts.as_array().unwrap().len(), 1);
    assert_eq!(attempts[0]["id"], *id);
    assert_eq!(
        json(&mac.home, &["task", "list"])["tasks"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(ok(&arch.home, &["job", "list"]).is_empty());
}

#[test]
fn offline_before_dispatch_uses_a_permitted_alternative_and_pinned_stages_wait() {
    let tmp = tempdir().unwrap();
    let mut mac = Device::new(tmp.path(), "mac");
    let mut arch = Device::new(tmp.path(), "arch");
    mac.serve();
    arch.join(&mac);
    arch.serve();
    ok(&mac.home, &strs(&mac.remote(&arch, &["ping"])));
    program(&mac, &mac, "local", SCRIPT);
    program(&arch, &mac, "remote", SCRIPT);
    mac.stop();
    let local = json!({"device":mac.id,"grant":"local"});
    let remote = json!({"device":arch.id,"grant":"remote"});
    let graph = json!({"id":"choose","mission":"lab","stages":[
        {"id":"movable","targets":[local,remote],"expect":["data.txt"]},
        {"id":"pinned","targets":[local],"expect":["data.txt"]}]});
    input(&mac, &["pipeline", "start", "-"], &graph);
    let off = wait(&mac, "choose", |p| {
        p["stages"]["movable"]["state"] == "succeeded"
    });
    assert_eq!(
        off["stages"]["movable"]["attempts"][0]["target"]["device"],
        arch.id
    );
    assert_eq!(off["stages"]["pinned"]["state"], "waiting");
    assert_eq!(off["stages"]["pinned"]["attempts"], json!([]));
    mac.serve();
    let done = finish(&mac, "choose");
    assert_eq!(done["state"], "succeeded", "{done}");
    assert_eq!(
        done["stages"]["pinned"]["attempts"][0]["target"]["device"],
        mac.id
    );
}

#[test]
fn queued_stages_hold_their_slots_and_can_be_cancelled_before_launch() {
    let tmp = tempdir().unwrap();
    let mut d = Device::new(tmp.path(), "local");
    d.serve_with(&["--slots", "default=1"]);
    program(&d, &d, "holder", "sleep 20\n");
    program(&d, &d, "work", SCRIPT);
    let hold = json!({"device":"@local", "mission":"lab", "task":"hold"});
    let mut request = hold.clone();
    request["grant"] = json!("holder");
    let started = mcp(&d, None, "start_task", request);
    assert_eq!(
        started["result"]["structuredContent"]["state"], "running",
        "{started}"
    );
    let target = json!({"device":"@local","grant":"work"});
    let graph = json!({"id":"queued","mission":"lab","parallelism":2,"stages":[
        {"id":"first","targets":[target]},
        {"id":"second","targets":[target]},
        {"id":"third","targets":[target]}]});
    input(&d, &["pipeline", "start", "-"], &graph);
    let pending = wait(&d, "queued", |p| {
        p["stages"]
            .as_object()
            .unwrap()
            .values()
            .filter(|s| s["attempts"][0]["state"] == "queued")
            .count()
            == 2
    });
    assert_eq!(pending["stages"]["third"]["attempts"], json!([]));
    ok(&d.home, &["pipeline", "cancel", "queued"]);
    let end = finish(&d, "queued");
    assert_eq!(end["state"], "cancelled", "{end}");
    assert_eq!(end["stages"]["third"]["attempts"], json!([]));
    for id in ["first", "second"] {
        let attempts = &end["stages"][id]["attempts"];
        assert_eq!(attempts.as_array().unwrap().len(), 1);
        assert_eq!(
            attempts[0]["id"],
            pending["stages"][id]["attempts"][0]["id"]
        );
        assert_eq!(attempts[0]["state"], "cancelled");
    }
    mcp(&d, None, "cancel_task", hold);
    // Only the occupying task ever reached the process supervisor.
    assert_eq!(
        json(&d.home, &["job", "list", "--json"])
            .as_array()
            .unwrap()
            .iter()
            .filter(|j| j["id"].as_str().is_some_and(|s| s.starts_with("r-")))
            .count(),
        1
    );
}

#[test]
fn cancellation_skips_future_stages_and_never_retries_the_interrupted_job() {
    let tmp = tempdir().unwrap();
    let mut d = Device::new(tmp.path(), "one");
    d.serve();
    program(&d, &d, "long", "sleep 15\n");
    let target = json!({"device":"@local","grant":"long"});
    let graph = json!({"id":"stop","mission":"lab","stages":[
        {"id":"step","max_attempts":3,"targets":[target]},
        {"id":"later","needs":["step"],"targets":[target]}]});
    input(&d, &["pipeline", "start", "-"], &graph);
    wait(&d, "stop", |p| {
        p["stages"]["step"]["attempts"][0]["state"] == "running"
    });
    let result = mcp(&d, None, "cancel_pipeline", json!({"id":"stop"}));
    assert_eq!(
        result["result"]["structuredContent"]["cancel_requested"],
        true
    );
    let end = finish(&d, "stop");
    assert_eq!(end["state"], "cancelled", "{end}");
    assert_eq!(
        end["stages"]["step"]["attempts"].as_array().unwrap().len(),
        1
    );
    assert_eq!(end["stages"]["later"]["attempts"], json!([]));
}

#[test]
fn only_a_confirmed_failure_can_spend_an_explicit_retry_and_bad_resources_never_run() {
    let tmp = tempdir().unwrap();
    let mut d = Device::new(tmp.path(), "one");
    d.serve();
    program(&d, &d, "failure", "exit 17\n");
    program(&d, &d, "ok", SCRIPT);
    let primary = json!({"device":"@local","grant":"failure"});
    let backup = json!({"device":"@local","grant":"ok"});
    let graph = json!({"id":"retry","mission":"lab","stages":[
        {"id":"step","max_attempts":2,"targets":[primary,backup],"expect":["data.txt"]},
        {"id":"impossible","requires":{"min_cpus":4000000},"targets":[backup]}]});
    input(&d, &["pipeline", "start", "-"], &graph);
    let result = finish(&d, "retry");
    assert_eq!(result["state"], "failed", "{result}");
    assert_eq!(result["stages"]["impossible"]["attempts"], json!([]));
    assert_eq!(result["stages"]["step"]["state"], "succeeded");
    let attempts = &result["stages"]["step"]["attempts"];
    assert_eq!(attempts[0]["receipt"]["exit_code"], 17);
    assert_eq!(attempts[1]["receipt"]["grant"], "ok");
}

#[test]
fn activity_groups_pipeline_attempts_and_keeps_unrelated_direct_tasks() {
    let tmp = tempdir().unwrap();
    let mut d = Device::new(tmp.path(), "controller");
    d.serve();
    program(&d, &d, "cpu", SCRIPT);
    let task = "p-1234567890abcdef1234567890abcdef";
    ok(
        &d.home,
        &[
            "task",
            "start",
            "--mission",
            "lab",
            "--id",
            task,
            "--grant",
            "cpu",
        ],
    );
    let graph = json!({"id":"batch","mission":"lab","stages":[
        {"id":"first","targets":[{"device":"@local","grant":"cpu"}]}
    ]});
    input(&d, &["pipeline", "start", "-"], &graph);
    assert_eq!(finish(&d, "batch")["state"], "succeeded");
    let feed = json(&d.home, &["activity", "--mission", "lab"]);
    let items = feed["items"].as_array().unwrap();
    assert_eq!(items.len(), 2, "{feed}");
    assert!(items.iter().any(|i| i["kind"] == "task" && i["id"] == task));
    assert!(
        items
            .iter()
            .any(|i| i["kind"] == "pipeline" && i["tasks"][0]["stage"] == "first")
    );
    assert!(
        json(&d.home, &["activity", "--mission", "other"])["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn simultaneous_siblings_do_not_reserve_the_same_last_attempt() {
    let tmp = tempdir().unwrap();
    let mut d = Device::new(tmp.path(), "controller");
    d.serve();
    program(&d, &d, "one", SCRIPT);
    program(&d, &d, "spare", SCRIPT);
    let target = json!({"device":"@local","grant":"one"});
    let graph = json!({"id":"siblings","mission":"lab","parallelism":4,"stages":[
        {"id":"d","targets":[target,{"device":"@local","grant":"spare"}],"expect":["data.txt"]},
        {"id":"a","targets":[target]},
        {"id":"b","targets":[target]},
        {"id":"c","targets":[target]}
    ]});
    let preview = input(&d, &["pipeline", "preview", "-"], &graph);
    assert_eq!(preview["stages"]["d"]["preferred"]["grant"], "spare");
    input(&d, &["pipeline", "start", "-"], &graph);
    let result = finish(&d, "siblings");
    assert_eq!(result["state"], "succeeded", "{result}");
    assert_eq!(
        result["stages"]["d"]["attempts"][0]["target"]["grant"],
        "spare"
    );
    assert_eq!(result["stages"]["d"]["candidates"][0]["eligible"], false);
}

#[test]
fn a_dependency_keeps_the_last_use_of_its_only_grant() {
    let tmp = tempdir().unwrap();
    let mut d = Device::new(tmp.path(), "controller");
    d.serve();
    let [a, b, c] = ["a", "b", "c"].map(|grant| {
        program_with_budget(&d, &d, grant, SCRIPT, 1);
        json!({"device":"@local","grant":grant})
    });
    let graph = json!({"id":"dependent","mission":"lab","parallelism":2,"stages":[
        {"id":"root","targets":[a,b,c],"expect":["data.txt"]},
        {"id":"middle","targets":[a,b],"needs":["root"],"expect":["data.txt"]},
        {"id":"last","targets":[b],"needs":["middle"],"expect":["data.txt"]}
    ]});
    let preview = input(&d, &["pipeline", "preview", "-"], &graph);
    assert_eq!(preview["stages"]["root"]["preferred"]["grant"], "c");
    input(&d, &["pipeline", "start", "-"], &graph);
    let result = finish(&d, "dependent");
    assert_eq!(result["state"], "succeeded", "{result}");
    for (stage, grant) in [("root", "c"), ("middle", "a"), ("last", "b")] {
        let attempts = result["stages"][stage]["attempts"].as_array().unwrap();
        assert_eq!(attempts.len(), 1);
        assert_eq!(attempts[0]["target"]["grant"], grant);
        assert_eq!(attempts[0]["receipt"]["verified"], true);
    }
}

#[test]
fn a_single_slot_preserves_a_feasible_assignment_across_dispatches() {
    let tmp = tempdir().unwrap();
    let mut d = Device::new(tmp.path(), "controller");
    d.serve();
    let [a, b, c] = ["a", "b", "c"].map(|grant| {
        program_with_budget(&d, &d, grant, SCRIPT, 1);
        json!({"device":"@local","grant":grant})
    });
    let graph = json!({"id":"serial","mission":"lab","parallelism":1,"stages":[
        {"id":"first","targets":[a,c],"expect":["data.txt"]},
        {"id":"second","targets":[a,b],"expect":["data.txt"]},
        {"id":"third","targets":[a,b],"expect":["data.txt"]}
    ]});
    let preview = input(&d, &["pipeline", "preview", "-"], &graph);
    assert_eq!(preview["stages"]["first"]["preferred"]["grant"], "c");
    assert!(ok(&d.home, &["job", "list"]).is_empty());
    input(&d, &["pipeline", "start", "-"], &graph);
    let result = finish(&d, "serial");
    assert_eq!(result["state"], "succeeded", "{result}");
    for (stage, grant) in [("first", "c"), ("second", "a"), ("third", "b")] {
        let attempts = result["stages"][stage]["attempts"].as_array().unwrap();
        assert_eq!(attempts.len(), 1);
        assert_eq!(attempts[0]["target"]["grant"], grant);
        assert_eq!(attempts[0]["receipt"]["verified"], true);
    }
}

#[test]
fn a_dependency_is_not_another_grant_budget() {
    let tmp = tempdir().unwrap();
    let mut d = Device::new(tmp.path(), "controller");
    d.serve();
    for (grant, limit) in [("single", 1), ("enough", 2)] {
        program_with_budget(&d, &d, grant, SCRIPT, limit);
        let target = json!({"device":"@local","grant":grant});
        let graph = json!({"id":grant,"mission":"lab","parallelism":1,"stages":[
            {"id":"second","needs":["first"],"targets":[target],"expect":["data.txt"]},
            {"id":"first","targets":[target],"max_attempts":2,"expect":["data.txt"]}
        ]});
        let preview = input(&d, &["pipeline", "preview", "-"], &graph);
        assert_eq!(preview["max_task_attempts"], 3);
        let budget = &preview["budget"];
        assert_eq!(budget["required"], 2);
        assert_eq!(budget["matched"], limit);
        assert_eq!(preview["stages"]["first"]["preferred"]["grant"], grant);
        if limit == 1 {
            assert_eq!(budget["status"], "insufficient");
            assert_eq!(budget["shortfall"], 1);
            assert_eq!(budget["unassigned"], json!(["second"]));
            assert!(preview["stages"]["second"]["preferred"].is_null());
            let denied = sd(
                &d.home,
                &["pipeline", "start", "-"],
                Some(&graph.to_string()),
            );
            assert!(!denied.status.success());
            assert!(String::from_utf8_lossy(&denied.stderr).contains("insufficient grant budget"));
            let response = mcp(&d, None, "start_pipeline", json!({"spec":graph}));
            assert_eq!(response["result"]["isError"], true, "{response}");
            assert!(response.to_string().contains("insufficient grant budget"));
            assert!(ok(&d.home, &["job", "list"]).is_empty());
            assert_eq!(json(&d.home, &["pipeline", "list"]), json!([]));
            assert_eq!(
                input(&d, &["pipeline", "preview", "-"], &graph)["stages"]["first"]["candidates"]
                    [0]["remaining"],
                1
            );
        } else {
            assert_eq!(budget["status"], "sufficient");
            assert_eq!(budget["shortfall"], 0);
            let started = input(&d, &["pipeline", "start", "-"], &graph);
            let result = finish(&d, grant);
            assert_eq!(result["state"], "succeeded", "{result}");
            let again = input(&d, &["pipeline", "start", "-"], &graph);
            assert_eq!(again["job"], started["job"]);
            assert_eq!(again["state"], "succeeded");
            let mut new_plan = graph;
            new_plan["id"] = json!("fresh");
            let spent = input(&d, &["pipeline", "preview", "-"], &new_plan);
            assert_eq!(spent["budget"]["shortfall"], 2, "{spent}");
        }
    }
}

#[test]
fn a_grant_freed_by_a_swap_goes_to_only_one_later_stage() {
    let tmp = tempdir().unwrap();
    let mut worker = Device::new(tmp.path(), "controller");
    worker.serve();
    let [a, b, c, d, e, f] = ["a", "b", "c", "d", "e", "f"].map(|grant| {
        program_with_budget(&worker, &worker, grant, SCRIPT, 1);
        json!({"device":"@local","grant":grant})
    });
    // The first augmenting path gives stages 1–5 B,C,D,E,A. Moving stage
    // 1 back to A frees B. Both 2 and 3 prefer B, but just one can use it.
    let graph = json!({"id":"swap","mission":"lab","parallelism":5,"stages":[
        {"id":"one","expect":["data.txt"],"targets":[a,b]},
        {"id":"two","expect":["data.txt"],"targets":[b,c]},
        {"id":"three","expect":["data.txt"],"targets":[b,d]},
        {"id":"four","expect":["data.txt"],"targets":[d,e,f]},
        {"id":"five","expect":["data.txt"],"targets":[a,e,d]}
    ]});
    let preview = input(&worker, &["pipeline", "preview", "-"], &graph);
    assert_eq!(preview["budget"]["matched"], 5);
    let picks = ["one", "two", "three", "four", "five"].map(|id| {
        preview["stages"][id]["preferred"]["grant"]
            .as_str()
            .unwrap()
    });
    assert_eq!(picks, ["a", "b", "d", "f", "e"]);
    input(&worker, &["pipeline", "start", "-"], &graph);
    let result = finish(&worker, "swap");
    assert_eq!(result["state"], "succeeded", "{result}");
    for (id, stage) in result["stages"].as_object().unwrap() {
        let attempts = stage["attempts"].as_array().unwrap();
        assert_eq!(attempts.len(), 1);
        assert_eq!(attempts[0]["target"], preview["stages"][id]["preferred"]);
        assert_eq!(attempts[0]["receipt"]["verified"], true);
    }
    let programs = json(&worker.home, &["task", "--device", "@local", "programs"]);
    let grants = programs["programs"].as_array().unwrap();
    assert_eq!(grants.len(), 6);
    for grant in grants {
        let unused = u64::from(grant["grant"] == "c");
        assert_eq!(grant["remaining_runs"], unused);
    }
}

#[test]
fn preview_and_dispatch_match_across_future_only_grants() {
    let tmp = tempdir().unwrap();
    let mut d = Device::new(tmp.path(), "controller");
    d.serve();
    for slots in [1, 2, 4] {
        let [a, b, c, e] = ["a", "b", "c", "d"].map(|g| {
            let grant = format!("{g}{slots}");
            program_with_budget(&d, &d, &grant, SCRIPT, 1);
            json!({"device":"@local","grant":grant})
        });
        let id = format!("allocation{slots}");
        // Only root is ready. C and D are invisible to a ready-only probe.
        let mut stages = vec![
            json!({"id":"root","targets":[a,b]}),
            json!({"id":"x","needs":["root"],"targets":[a,c]}),
            json!({"id":"y","needs":["root"],"targets":[b,e]}),
            json!({"id":"z","needs":["root"],"targets":[e]}),
        ];
        stages.rotate_left(slots % 4);
        for stage in &mut stages {
            stage["expect"] = json!(["data.txt"]);
        }
        let graph = json!({"id":id,"mission":"lab","parallelism":slots,"stages":stages});
        let preview = input(&d, &["pipeline", "preview", "-"], &graph);
        assert_eq!(preview["budget"]["status"], "sufficient");
        assert_eq!(preview["budget"]["matched"], 4);
        input(&d, &["pipeline", "start", "-"], &graph);
        let result = finish(&d, &id);
        assert_eq!(result["state"], "succeeded", "{result}");
        for (name, grant) in [("root", "a"), ("x", "c"), ("y", "b"), ("z", "d")] {
            let choice = &preview["stages"][name]["preferred"];
            assert_eq!(choice["grant"], format!("{grant}{slots}"));
            let attempts = result["stages"][name]["attempts"].as_array().unwrap();
            assert_eq!(attempts.len(), 1);
            assert_eq!(attempts[0]["target"], *choice);
            assert_eq!(attempts[0]["receipt"]["verified"], true);
        }
    }
}

#[test]
fn activity_pages_past_an_entire_page_of_pipeline_children() {
    let tmp = tempdir().unwrap();
    let mut d = Device::new(tmp.path(), "controller");
    d.serve();
    program_with_budget(&d, &d, "cpu", SCRIPT, 53);
    let task = "p-1234567890abcdef1234567890abcdef";
    ok(
        &d.home,
        &[
            "task",
            "start",
            "--mission",
            "lab",
            "--id",
            task,
            "--grant",
            "cpu",
        ],
    );
    let stages: Vec<_> = (0..26)
        .map(|index| {
            json!({
                "id":format!("stage{index}"), "targets":[{"device":"@local","grant":"cpu"}]
            })
        })
        .collect();
    for id in ["first-batch", "second-batch"] {
        let graph = json!({"id":id,"mission":"lab","parallelism":8,"stages":stages});
        input(&d, &["pipeline", "start", "-"], &graph);
        let state = finish(&d, id);
        assert_eq!(state["state"], "succeeded", "{state}");
    }
    let first = json(&d.home, &["task", "list"]);
    assert_eq!(first["tasks"].as_array().unwrap().len(), 50);
    assert!(
        first["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["task"] != task)
    );
    let feed = json(&d.home, &["activity", "--mission", "lab", "--limit", "3"]);
    assert_eq!(feed["unavailable"], json!([]));
    let items = feed["items"].as_array().unwrap();
    assert_eq!(items.len(), 3, "{feed}");
    assert_eq!(items.iter().filter(|i| i["kind"] == "pipeline").count(), 2);
    assert_eq!(items[2]["id"], task);
    assert_eq!(items[2]["kind"], "task");
    assert_eq!(items[2]["device"], d.id);
}

#[test]
fn matching_script_bytes_do_not_replace_a_pinned_input_snapshot() {
    let tmp = tempdir().unwrap();
    let mut d = Device::new(tmp.path(), "controller");
    d.serve();
    let runner = tmp.path().join("ci.sh");
    let config = tmp.path().join("version");
    fs::write(
        &runner,
        "cat version > \"$SUNDANCER_OUTPUT_DIR/data.txt\"\n",
    )
    .unwrap();
    let [first, second] = ["old", "new"].map(|name| {
        fs::write(&config, name).unwrap();
        let snap = json(
            &d.home,
            &[
                "snapshot",
                "create",
                "--file",
                &format!("ci.sh={}", runner.display()),
                "--file",
                &format!("version={}", config.display()),
            ],
        );
        let id = snap["id"].as_str().unwrap();
        json(
            &d.home,
            &[
                "grant",
                "add",
                "--peer",
                &d.id,
                "--mission",
                "lab",
                "--id",
                name,
                "--snapshot",
                id,
                "--run",
                "ci.sh",
                "--interpreter",
                "/bin/sh",
                "--output",
                "data.txt",
                "--max-runs",
                "1",
            ],
        );
        id.to_owned()
    });
    assert_ne!(first, second);
    let mut graph = json!({"id":"pinned","mission":"lab","stages":[
        {"id":"ci","requires":{"snapshot":second},"targets":[{"device":"@local","grant":"old"}],
         "expect":["data.txt"]}
    ]});
    let preview = input(&d, &["pipeline", "preview", "-"], &graph);
    let stage = &preview["stages"]["ci"];
    assert!(stage["preferred"].is_null());
    assert_eq!(stage["candidates"][0]["reason"], "snapshot mismatch");
    assert_eq!(preview["budget"]["status"], "incompatible");
    assert_eq!(preview["budget"]["incompatible"], json!(["ci"]));
    assert_eq!(preview["budget"]["shortfall"], 0);
    assert!(
        !sd(
            &d.home,
            &["pipeline", "start", "-"],
            Some(&graph.to_string())
        )
        .status
        .success()
    );
    graph["stages"][0]["targets"] =
        json!([{"device":"@local","grant":"old"},{"device":"@local","grant":"new"}]);
    let preview = input(&d, &["pipeline", "preview", "-"], &graph);
    assert_eq!(preview["stages"]["ci"]["preferred"]["grant"], "new");
    input(&d, &["pipeline", "start", "-"], &graph);
    let result = finish(&d, "pinned");
    assert_eq!(result["state"], "succeeded", "{result}");
    assert_eq!(
        result["stages"]["ci"]["attempts"][0]["receipt"]["program_snapshot"],
        second
    );
    assert_eq!(
        json(&d.home, &["pipeline", "read", "pinned", "ci", "data.txt"])["content"],
        "new"
    );
    graph["stages"][0]["requires"]["snapshot"] = json!(first);
    let next = input(&d, &["pipeline", "preview", "-"], &graph);
    assert_eq!(next["stages"]["ci"]["preferred"]["grant"], "old");
    graph["stages"][0]["requires"]["snapshot"] = json!("mutable-label");
    assert!(
        !sd(
            &d.home,
            &["pipeline", "preview", "-"],
            Some(&graph.to_string())
        )
        .status
        .success()
    );
}
