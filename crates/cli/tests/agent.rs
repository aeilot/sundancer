//! No subscriptions involved. Two private homes, real QUIC and CLI processes.
//! Give each node only its own replay executable.
mod common;
use common::*;
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
use sundancer_beacon::{Device as Identity, Dial};
use tempfile::tempdir;

fn fake(root: &Path, name: &str, fixture: &str) -> PathBuf {
    let path = root.join(name);
    let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    fs::write(
        &path,
        format!(
            r#"#!/bin/sh
[ -z "$OPENAI_API_KEY$CODEX_API_KEY$ANTHROPIC_API_KEY$ANTHROPIC_AUTH_TOKEN" ] || exit 17
# One record per launch. A system prompt can contain newlines.
printf '%s\000' "$*" >> "$0.calls"
cat > "$0.prompt"
cat "{fixtures}/{fixture}.jsonl"
"#
        ),
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    path
}

fn allow(arch: &Device, mac: &Device) -> Value {
    json(
        &arch.home,
        &[
            "agent",
            "allow",
            "--peer",
            &mac.id,
            "--agent",
            "claude",
            "--mission",
            "bench",
            "--calls",
            "1",
        ],
    )
}

#[test]
fn codex_on_mac_hands_off_to_claude_on_arch_with_one_call_and_no_raw_files() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let codex = fake(root, "codex", "codex-usage-limit");
    let claude = fake(root, "claude", "claude-success");
    let mut mac = Device::new(root, "mac");
    let mut arch = Device::new(root, "arch");
    mac.serve();
    arch.join(&mac);
    arch.serve_with_env(
        &[],
        &[
            ("SUNDANCER_CLAUDE_BIN", &claude),
            ("SUNDANCER_CLAUDE_POOL", Path::new("shared-account")),
        ],
    );
    let script = root.join("run.sh");
    fs::write(
        &script,
        "echo private-raw-result > \"$SUNDANCER_OUTPUT_DIR/data.csv\"\n",
    )
    .unwrap();
    ok(
        &arch.home,
        &[
            "grant",
            "add",
            "--peer",
            &mac.id,
            "--mission",
            "bench",
            "--id",
            "g",
            "--script",
            script.to_str().unwrap(),
            "--interpreter",
            "/bin/sh",
            "--arg",
            "1..1",
            "--output",
            "data.csv",
            "--max-runs",
            "1",
        ],
    );
    let results = root.join("results");
    let run = json(
        &mac.home,
        &[
            "matrix",
            "run",
            "--id",
            "one",
            "--mission",
            "bench",
            "--target",
            &format!("{}:g", arch.id),
            "--route",
            &format!("{}={}", arch.id, arch.addr),
            "--param",
            "n=1..1",
            "--expect",
            "data.csv",
            "--into",
            results.to_str().unwrap(),
            "--no-mdns",
        ],
    );
    assert_eq!(run["valid"], 1, "{run}");
    let remote = format!("claude@{}", arch.id);
    let args = [
        "analyze",
        "--run",
        "one",
        "--question",
        "Are results complete?",
        "--results",
        results.to_str().unwrap(),
        "--agent",
        &remote,
    ];
    // A script grant alone never authorizes spending.
    refused(&mac.home, &args, "DENIED");
    assert!(!root.join("claude.calls").exists());
    assert_eq!(
        json(&mac.home, &["quota", "show"])["requests"]["attempts"],
        0
    );
    let grant = allow(&arch, &mac);

    // Opt both sides into a single subscription. A new machine must not
    // bypass the controller's known weekly limit, even with a live grant.
    ok(
        &mac.home,
        &[
            "quota",
            "record",
            "--pool",
            "shared-account",
            "--window",
            "seven_day",
            "--used-pct",
            "100",
            "--state",
            "exhausted",
        ],
    );
    let shared = Command::new(env!("CARGO_BIN_EXE_sundancer"))
        .env("SUNDANCER_HOME", &mac.home)
        .env("SUNDANCER_CLAUDE_POOL", "shared-account")
        .args(args)
        .output()
        .unwrap();
    assert!(!shared.status.success());
    assert!(String::from_utf8_lossy(&shared.stderr).contains("none available"));
    assert!(!root.join("claude.calls").exists());
    assert_eq!(json(&arch.home, &["agent", "list"])[0]["remaining"], 1);

    // Distinct pools are eligible for an independently authorized handoff.
    let answer = Command::new(env!("CARGO_BIN_EXE_sundancer"))
        .env("SUNDANCER_HOME", &mac.home)
        .env("OPENAI_API_KEY", "fixture")
        .env("CODEX_API_KEY", "fixture")
        .env("ANTHROPIC_API_KEY", "fixture")
        .env("ANTHROPIC_AUTH_TOKEN", "fixture")
        .env("SUNDANCER_CODEX_BIN", &codex)
        .env("SUNDANCER_CLAUDE_BIN", "/nonexistent/local-claude")
        .env_remove("SUNDANCER_CLAUDE_POOL")
        .args(&args[..7])
        .args(["--agent", "codex", "--agent", &remote])
        .output()
        .unwrap();
    assert!(
        answer.status.success(),
        "{}",
        String::from_utf8_lossy(&answer.stderr)
    );
    let a: Value = serde_json::from_slice(&answer.stdout).unwrap();
    assert_eq!(a["agent"], remote);
    assert_eq!(a["steps"][0]["status"], "exhausted");
    assert_eq!(a["steps"][1]["status"], "completed");
    assert!(a["steps"][1]["session"].is_null());
    assert_eq!(a["handoffs"], 1);
    assert_eq!(a["output"]["findings"][0], "a");
    assert_eq!(a["attempts_before"], 1);
    assert_eq!(a["attempts_after"], 1);
    let prompt = fs::read_to_string(root.join("claude.prompt")).unwrap();
    assert!(
        prompt.contains("Are results complete?")
            && prompt.contains("exhausted")
            && prompt.contains("\"verified\":1"),
        "{prompt}"
    );
    assert!(
        !prompt.contains("private-raw-result")
            && !prompt.contains("data.csv")
            && !prompt.contains("https://")
            && !prompt.contains(root.to_str().unwrap()),
        "{prompt}"
    );
    assert!(
        fs::read_to_string(root.join("codex.prompt"))
            .unwrap()
            .contains("private-raw-result")
    );
    let receipt = a["steps"][1]["receipt"].as_str().unwrap();
    assert!(receipt.starts_with("ac-"));
    let read = [
        "agent",
        "result",
        "--from",
        &arch.id,
        "--id",
        receipt,
        "--via",
        &arch.addr,
        "--no-mdns",
    ];
    let response = json(&mac.home, &read);
    assert_eq!(response["outcome"]["output"], a["output"]);
    assert!(response["outcome"]["session"].is_null());
    refused(&mac.home, &args, "BUDGET_EXCEEDED");
    let grants = json(&arch.home, &["agent", "list"]);
    assert_eq!(grants[0]["calls"], 1);
    assert_eq!(grants[0]["remaining"], 0);
    let usage = json(&mac.home, &["quota", "show"]);
    assert_eq!(
        usage["requests"],
        json!({"attempts":2,"reported":1,"unreported":1,"unresolved":0})
    );
    assert_eq!(usage["requests"], a["requests"]);
    assert_eq!(usage["usage"]["input"], 1200);
    assert_eq!(usage["usage"]["cached_input"], 800);
    assert!(
        usage["pools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["pool"] == remote)
    );
    assert_eq!(json(&arch.home, &["quota", "show"])["turns"], 1);
    ok(
        &arch.home,
        &["agent", "revoke", grant["id"].as_str().unwrap()],
    );
    refused(&mac.home, &read, "DENIED");
    for file in ["codex.calls", "claude.calls"] {
        let calls = fs::read_to_string(root.join(file)).unwrap();
        assert_eq!(calls.split_terminator('\0').count(), 1);
        if file == "claude.calls" {
            assert!(
                calls.contains("--tools ")
                    && calls.contains("--strict-mcp-config")
                    && calls.contains("--no-session-persistence")
            );
        } else {
            for flag in [
                "-s read-only",
                "--ephemeral",
                "--ignore-user-config",
                "--disable shell_tool",
                "--disable unified_exec",
                "--disable multi_agent",
            ] {
                assert!(calls.contains(flag), "{calls}");
            }
        }
    }
}

#[test]
fn replay_conflict_and_recovery_do_not_spend_a_second_turn() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let claude = fake(root, "claude", "claude-success");
    let mut mac = Device::new(root, "mac");
    let mut arch = Device::new(root, "arch");
    let other = Device::new(root, "unrelated");
    mac.serve();
    arch.join(&mac);
    other.join(&mac);
    arch.serve_with_env(&[], &[("SUNDANCER_CLAUDE_BIN", &claude)]);
    let grant = allow(&arch, &mac);
    let mut call = json!({"id":"ac-request-1","mission_id":"bench","grant_id":grant["id"],
        "agent":"claude","question":"complete?","brief":{"valid":1},"timeout_secs":10});
    let host = Identity::open(&mac.home).unwrap();
    let dial = Dial {
        via: Some(arch.addr.clone()),
        no_mdns: true,
        ..Default::default()
    };
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let session = dial.node(&host, arch.id.parse().unwrap()).await.unwrap();
        let mut illegal = call.clone();
        illegal["command"] = json!("no");
        assert!(
            session
                .call("pilot.submit", illegal)
                .await
                .unwrap_err()
                .to_string()
                .contains("INVALID_ARGUMENT")
        );
        let mut wrong = call.clone();
        wrong["mission_id"] = json!("another");
        assert!(
            session
                .call("pilot.submit", wrong)
                .await
                .unwrap_err()
                .to_string()
                .contains("DENIED")
        );
        // The controller persisted the request but drops its connection before
        // any usage arrives. Only a receipt query may settle this reservation.
        sundancer_runtime::pilot::quota::Quota::open(&mac.home)
            .unwrap()
            .begin_request(
                "ac-request-1",
                "analysis-test",
                &format!("claude@{}", arch.id),
                "remote",
            )
            .unwrap();
        let first = session.call("pilot.submit", call.clone()).await.unwrap();
        assert_eq!(first["state"], "pending");
        session.close().await;
        let session = dial.node(&host, arch.id.parse().unwrap()).await.unwrap();
        for _ in 0..100 {
            let v = session.call("pilot.submit", call.clone()).await.unwrap();
            if v["state"] == "finished" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert_eq!(
            session.call("pilot.submit", call.clone()).await.unwrap()["state"],
            "finished"
        );
        call["question"] = json!("changed");
        assert!(
            session
                .call("pilot.submit", call.clone())
                .await
                .unwrap_err()
                .to_string()
                .contains("CONFLICT")
        );
        call["id"] = json!("request-2");
        assert!(
            session
                .call("pilot.submit", call.clone())
                .await
                .unwrap_err()
                .to_string()
                .contains("BUDGET_EXCEEDED")
        );
        session.close().await;
    });
    arch.serve_with_env(&[], &[("SUNDANCER_CLAUDE_BIN", &claude)]);
    let read = [
        "agent",
        "result",
        "--from",
        &arch.id,
        "--id",
        "ac-request-1",
        "--via",
        &arch.addr,
        "--no-mdns",
    ];
    let pending = json(&mac.home, &["quota", "show"]);
    assert_eq!(pending["requests"]["unresolved"], 1);
    assert_eq!(pending["unresolved"][0]["id"], "ac-request-1");
    assert_eq!(pending["turns"], 0);
    for _ in 0..2 {
        assert_eq!(json(&mac.home, &read)["state"], "finished");
        let q = json(&mac.home, &["quota", "show"]);
        assert_eq!(
            q["requests"],
            json!({"attempts":1,"reported":1,"unreported":0,"unresolved":0})
        );
        assert_eq!(q["turns"], 1);
        assert_eq!(q["usage"]["input"], 1200);
        assert_eq!(q["unresolved"], json!([]));
    }
    refused(&other.home, &read, "DENIED");
    assert_eq!(
        fs::read_to_string(root.join("claude.calls"))
            .unwrap()
            .split_terminator('\0')
            .count(),
        1
    );
}

#[test]
fn local_draft_never_runs_or_grants_and_malformed_decisions_still_count() {
    let dir = tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let node = Device::new(&root, "local");
    let fake = root.join("drafter");
    let source = format!("touch '{}'\n", root.join("started").display());
    let valid = json!({
        "source": source,"outputs":["value.txt"],
        "summary":"Write the argument.","parameters":["n"]
    });
    let draft = |response: Value, serial: &str| {
        let event = json!({"type":"result","subtype":"success","is_error":false,
            "session_id":"draft","uuid":serial,"structured_output":response,
            "usage":{"input_tokens":77,"output_tokens":9}});
        fs::write(&fake, format!(
            "#!/bin/sh\nset -e\n[ -z \"$ANTHROPIC_API_KEY\" ]\ncat > \"$0.prompt\"\ncat <<'END'\n{event}\nEND\n"
        )).unwrap();
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o700)).unwrap();
        Command::new(env!("CARGO_BIN_EXE_sundancer"))
            .env("SUNDANCER_HOME", &node.home)
            .env("SUNDANCER_CLAUDE_BIN", &fake)
            .env("ANTHROPIC_API_KEY", "fixture")
            .args([
                "draft",
                "--language",
                "sh",
                "--agent",
                "claude",
                "--goal",
                "Write a number",
            ])
            .output()
            .unwrap()
    };
    let mut unexpected = valid.clone();
    unexpected["grant"] = json!(true);
    let failed = draft(unexpected, "bad");
    assert!(!failed.status.success());
    assert!(!node.home.join("drafts").exists());
    let output = draft(valid, "ok");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let saved: Value = serde_json::from_slice(&output.stdout).unwrap();
    let id = saved["id"].as_str().unwrap();
    let path = node.home.join("drafts").join(id).join("experiment.sh");
    let drafts = json(&node.home, &["drafts"]);
    assert_eq!(drafts.as_array().unwrap().len(), 1);
    assert_eq!(drafts[0]["id"], id);
    assert!(drafts[0].get("source").is_none());
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(json(&node.home, &["grant", "list"]), json!([]));
    let request = [
        "grant",
        "add",
        "--mission",
        "m",
        "--peer",
        &node.id,
        "--draft",
        id,
    ];
    refused(&node.home, &request, "--interpreter");
    let mut args = request.to_vec();
    args.extend(["--interpreter", "/bin/sh"]);
    let mut conflict = args.clone();
    conflict.extend(["--script", path.to_str().unwrap()]);
    assert!(!sd(&node.home, &conflict, None).status.success());
    ok(&node.home, &args);
    assert!(!root.join("started").exists());
    assert_eq!(json(&node.home, &["quota", "show"])["usage"]["input"], 154);
    assert_eq!(json(&node.home, &["quota", "show"])["turns"], 2);
    let original = path.with_extension("original");
    fs::rename(&path, &original).unwrap();
    std::os::unix::fs::symlink(&original, &path).unwrap();
    refused(&node.home, &args, "draft source missing");
    args[7] = "../../outside";
    refused(&node.home, &args, "invalid draft ID");
    assert_eq!(
        json(&node.home, &["grant", "list"])
            .as_array()
            .unwrap()
            .len(),
        1
    );
}
