// M5 acceptance with replayed agent CLIs: a quota-exhausted agent hands an
// analysis to another without touching the experiment, and saved script
// workflows rerun (also via MCP) without a single model call.
mod common;
use common::*;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tempfile::tempdir;

fn wait_for(what: &str, mut check: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(30);
    while !check() {
        assert!(Instant::now() < until, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(100));
    }
}

struct Agents {
    claude: PathBuf,
    codex: PathBuf,
    calls: PathBuf,
}

impl Agents {
    /// Fake CLIs that log each call, save the prompt and replay events.
    /// Claude refuses for quota; Codex answers.
    fn new(root: &Path) -> Self {
        let calls = root.join("agent-calls.log");
        let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
        let claude = root.join("fake-claude");
        fs::write(
            &claude,
            format!(
                r#"#!/bin/sh
echo claude >> {calls}
cat > {root}/claude-prompt.txt
reset=$(( $(date +%s) + 3600 ))
echo '{{"type":"system","subtype":"init","session_id":"s-claude"}}'
echo '{{"type":"rate_limit_event","rate_limit_info":{{"status":"rejected","resetsAt":'$reset',"rateLimitType":"five_hour"}},"session_id":"s-claude"}}'
echo '{{"type":"result","subtype":"success","is_error":true,"api_error_status":429,"result":"usage limit reached","session_id":"s-claude","uuid":"r-claude","usage":{{"input_tokens":0,"output_tokens":0}}}}'
"#,
                calls = calls.display(),
                root = root.display()
            ),
        )
        .unwrap();
        let codex = root.join("fake-codex");
        fs::write(
            &codex,
            format!(
                "#!/bin/sh\nprintf 'codex:%s\\n' \"$*\" >> {calls}\ncat > {root}/codex-prompt.txt\ncat {fixtures}/codex-success.jsonl\n",
                calls = calls.display(),
                root = root.display(),
            ),
        )
        .unwrap();
        for f in [&claude, &codex] {
            Command::new("chmod").arg("+x").arg(f).status().unwrap();
        }
        Self {
            claude,
            codex,
            calls,
        }
    }

    fn calls(&self) -> Vec<String> {
        fs::read_to_string(&self.calls)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn cmd(&self, home: &Path, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_sundancer"));
        c.env("SUNDANCER_HOME", home)
            .env("SUNDANCER_CLAUDE_BIN", &self.claude)
            .env("SUNDANCER_CODEX_BIN", &self.codex)
            .args(args);
        c
    }

    fn json(&self, home: &Path, args: &[&str]) -> Value {
        let out = self.cmd(home, args).output().unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

fn pair() -> (tempfile::TempDir, Device, Device) {
    let temp = tempdir().unwrap();
    let mut ctl = Device::new(temp.path(), "ctl");
    let mut arch = Device::new(temp.path(), "arch");
    ctl.serve();
    arch.join(&ctl);
    arch.serve();
    (temp, ctl, arch)
}

fn jobs(dev: &Device) -> usize {
    json(&dev.home, &["job", "list", "--json"])
        .as_array()
        .unwrap()
        .len()
}

#[test]
fn an_exhausted_agent_hands_analysis_over_without_restarting_the_experiment() {
    let (temp, ctl, arch) = pair();
    let root = temp.path();
    let agents = Agents::new(root);
    let gate = root.join("gate");
    fs::create_dir(&gate).unwrap();
    let script = root.join("bench.sh");
    fs::write(
        &script,
        format!(
            "{}\necho \"n,v\\n$1,$(($1*$1))\" > \"$SUNDANCER_OUTPUT_DIR/r.csv\"\n",
            wait_for_gate(&gate, "go")
        ),
    )
    .unwrap();
    ok(
        &arch.home,
        &[
            "grant",
            "add",
            "--id",
            "g",
            "--peer",
            &ctl.id,
            "--mission",
            "m5",
            "--script",
            script.to_str().unwrap(),
            "--interpreter",
            "/bin/sh",
            "--arg",
            "1..4",
            "--timeout",
            "90",
        ],
    );
    let results = root.join("results");
    let target = format!("{}:g", arch.id);
    let route = format!("{}={}", arch.id, arch.addr);
    let mut matrix = agents
        .cmd(
            &ctl.home,
            &[
                "matrix",
                "run",
                "--id",
                "r1",
                "--mission",
                "m5",
                "--param",
                "n=1..4",
                "--expect",
                "r.csv",
                "--target",
                &target,
                "--route",
                &route,
                "--into",
                results.to_str().unwrap(),
                "--no-mdns",
            ],
        )
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    wait_for("the experiment to start", || jobs(&arch) == 4);

    // Claude is out of quota mid-experiment; Codex takes over the analysis.
    let a = agents.json(
        &ctl.home,
        &[
            "analyze",
            "--run",
            "r1",
            "--question",
            "Which n is fastest?",
        ],
    );
    assert_eq!(a["agent"], "codex", "{a}");
    assert_eq!(a["handoffs"], 1);
    assert_eq!(a["steps"][0]["agent"], "claude");
    assert_eq!(a["steps"][0]["status"], "exhausted");
    assert_eq!(a["output"]["findings"][0], "b");
    assert_eq!(a["submitted"], 0);
    let handed = fs::read_to_string(root.join("codex-prompt.txt")).unwrap();
    assert!(handed.contains("handoff note") && handed.contains("\"from\":\"claude\""));
    assert!(handed.contains("Which n is fastest?"));
    let calls = agents.calls();
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert_eq!(calls[0], "claude");
    assert!(
        calls[1]
            .starts_with("codex:exec -s read-only --json --skip-git-repo-check --output-schema ")
    );

    // The experiment was not restarted or resubmitted.
    assert_eq!(jobs(&arch), 4);
    assert!(
        matrix.try_wait().unwrap().is_none(),
        "matrix runner stopped"
    );

    // The refusal was recorded: the next analysis skips Claude entirely.
    let q = agents.json(&ctl.home, &["quota", "show"]);
    let claude = q["pools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["pool"] == "claude")
        .unwrap()
        .clone();
    assert_eq!(claude["availability"], "exhausted", "{q}");
    let b = agents.json(
        &ctl.home,
        &["analyze", "--run", "r1", "--question", "Again?"],
    );
    assert_eq!(
        (b["agent"].as_str(), b["handoffs"].as_u64()),
        (Some("codex"), Some(0))
    );
    assert_eq!(agents.calls().iter().filter(|c| *c == "claude").count(), 1);

    // The experiment finishes on its own, each sample once.
    fs::write(gate.join("go"), "").unwrap();
    let out = matrix.wait_with_output().unwrap();
    assert!(out.status.success());
    let summary: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (summary["valid"].as_u64(), summary["attempts"].as_u64()),
        (Some(4), Some(4))
    );
    assert_eq!(jobs(&arch), 4);
}

#[test]
fn saved_script_workflows_rerun_without_inference_also_from_an_mcp_session() {
    let (temp, ctl, arch) = pair();
    let root = temp.path();
    let agents = Agents::new(root);
    let script = root.join("sq.sh");
    fs::write(
        &script,
        "echo \"$1,$(($1*$1))\" > \"$SUNDANCER_OUTPUT_DIR/r.csv\"\n",
    )
    .unwrap();
    ok(
        &arch.home,
        &[
            "grant",
            "add",
            "--id",
            "g",
            "--peer",
            &ctl.id,
            "--mission",
            "m5",
            "--script",
            script.to_str().unwrap(),
            "--interpreter",
            "/bin/sh",
            "--arg",
            "1..9",
        ],
    );
    let target = format!("{}:g", arch.id);
    let route = format!("{}={}", arch.id, arch.addr);
    let first = root.join("first");
    agents.json(
        &ctl.home,
        &[
            "matrix",
            "run",
            "--id",
            "base",
            "--mission",
            "m5",
            "--param",
            "n=1..3",
            "--expect",
            "r.csv",
            "--target",
            &target,
            "--route",
            &route,
            "--into",
            first.to_str().unwrap(),
            "--no-mdns",
        ],
    );
    let saved = agents.json(
        &ctl.home,
        &["workflow", "save", "squares", "--from", "base"],
    );
    assert_eq!(saved["version"], 1);

    // Explicitly select a new, independently authorized grant for this run.
    ok(
        &arch.home,
        &[
            "grant",
            "add",
            "--id",
            "renewed",
            "--peer",
            &ctl.id,
            "--mission",
            "m5",
            "--script",
            script.to_str().unwrap(),
            "--interpreter",
            "/bin/sh",
            "--arg",
            "1..9",
            "--max-runs",
            "6",
            "--output",
            "r.csv",
        ],
    );
    let again = root.join("again");
    let rerun = agents.json(
        &ctl.home,
        &[
            "workflow",
            "run",
            "squares",
            "--id",
            "again",
            "--grant",
            "renewed",
            "--roi",
            "--repeats",
            "2",
            "--into",
            again.to_str().unwrap(),
            "--route",
            &route,
            "--no-mdns",
        ],
    );
    assert_eq!(rerun["summary"]["valid"], 6, "{rerun}");
    let runs = sundancer_runtime::matrix::Runs::open(&ctl.home).unwrap();
    assert_eq!(runs.settings("again").unwrap().roi_attempt_ms, Some(10));
    assert_eq!(rerun["version"], 1);
    let shown = agents.json(&ctl.home, &["workflow", "show", "squares"]);
    assert_eq!(shown["spec"]["repeats"], 1);
    assert_eq!(shown["spec"]["targets"][0]["grant"], "g");
    let repeated = agents.json(&ctl.home, &["matrix", "report", "again"]);
    assert!(
        repeated["samples"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| { s["receipt"]["program"]["grant"] == "renewed" })
    );
    assert_eq!(repeated["summary"]["devices"][0]["valid"], 6);
    // The earlier run's results are still there to compare.
    assert_eq!(json(&ctl.home, &["matrix", "status", "base"])["valid"], 3);
    assert!(first.join("summary.json").exists());

    // From an existing agent session over MCP: start, then close the session.
    let mut mcp = agents
        .cmd(&ctl.home, &["mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut tx = mcp.stdin.take().unwrap();
    let mut rx = BufReader::new(mcp.stdout.take().unwrap());
    let mut rpc = |id: u64, method: &str, params: Value| -> Value {
        let msg = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
        writeln!(tx, "{msg}").unwrap();
        let mut line = String::new();
        rx.read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["id"], id);
        v["result"].clone()
    };
    let init = rpc(
        1,
        "initialize",
        json!({"protocolVersion":"2025-06-18","capabilities":{},
        "clientInfo":{"name":"test","version":"0"}}),
    );
    assert_eq!(init["serverInfo"]["name"], "sundancer");
    let names: Vec<String> = rpc(2, "tools/list", json!({}))["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_owned())
        .collect();
    assert!(names.contains(&"start_workflow".to_owned()));
    let via = json!({ arch.id.clone(): arch.addr.clone() });
    let mcp_into = root.join("mcp");
    let start = json!({"name":"start_workflow","arguments":{"name":"squares","run":"via-mcp",
        "into":mcp_into.to_str().unwrap(),"routes":via,"offline":true,"per_device":1,"roi_attempt_ms":0}});
    let mut invalid = start.clone();
    invalid["arguments"]["retest"] = json!({"top":1,"repeats":2});
    let rejected = rpc(5, "tools/call", invalid);
    assert_eq!(rejected["isError"], true);
    assert!(rejected.to_string().contains("benchmark.json"));
    assert!(!mcp_into.exists());
    let started = rpc(3, "tools/call", start.clone());
    assert_eq!(started["isError"], false, "{started}");
    assert_eq!(runs.settings("via-mcp").unwrap().roi_attempt_ms, Some(0));
    let mut repriced = start.clone();
    repriced["arguments"]["roi_attempt_ms"] = json!(10);
    let refused = rpc(6, "tools/call", repriced);
    assert_eq!(refused["isError"], true, "{refused}");
    assert!(
        refused
            .to_string()
            .contains("cannot change the ROI objective")
    );
    // Asking again starts nothing new.
    let twice = rpc(4, "tools/call", start);
    assert_eq!(
        twice["structuredContent"]["job"],
        started["structuredContent"]["job"]
    );
    drop(tx);
    mcp.wait().unwrap();

    // The run continues after the session closed.
    wait_for("the MCP-started run", || {
        let s = json(&ctl.home, &["matrix", "status", "via-mcp"]);
        s["valid"] == 3 && s["offline"]["ready"] == true
    });
    assert_eq!(
        json(&ctl.home, &["job", "list", "--json"])
            .as_array()
            .unwrap()
            .iter()
            .filter(|j| j["id"].as_str().unwrap().starts_with("workflow-"))
            .count(),
        1
    );
    // Not one model call anywhere: no agent CLI ran, no turn was recorded.
    assert!(agents.calls().is_empty(), "{:?}", agents.calls());
    let q = agents.json(&ctl.home, &["quota", "show"]);
    assert_eq!(q["turns"], 0);
    assert_eq!(q["requests"]["attempts"], 0);
}

#[test]
fn quota_probes_are_read_only_coalesced_and_drop_ambient_keys() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let home = root.join("home");
    let cli = root.join("codex");
    fs::write(&cli,r#"#!/bin/sh
set -e
[ "$*" = "app-server --listen stdio://" ]
[ -z "$OPENAI_API_KEY$CODEX_API_KEY$ANTHROPIC_API_KEY" ]
echo started >> "$0.calls"
IFS= read -r hello
case "$hello" in *'"method":"initialize"'*) ;; *) exit 1;; esac
echo '{"id":1,"result":{}}'
IFS= read -r ready
IFS= read -r request
case "$ready" in *'"method":"initialized"'*) ;; *) exit 2;; esac
case "$request" in *'"method":"account/rateLimits/read"'*) ;; *) exit 3;; esac
echo '{"method":"notification"}'
echo '{"id":2,"result":{"rateLimits":{"primary":{"usedPercent":42,"windowDurationMins":300,"resetsAt":4102444800},"secondary":{"usedPercent":100,"windowDurationMins":10080,"resetsAt":4102444800}}}}'
if IFS= read -r extra; then echo "unexpected call" >> "$0.calls"; fi
"#).unwrap();
    fs::set_permissions(&cli, fs::Permissions::from_mode(0o700)).unwrap();
    let refresh = || {
        let output = Command::new(env!("CARGO_BIN_EXE_sundancer"))
            .env("SUNDANCER_HOME", &home)
            .env("SUNDANCER_CODEX_BIN", &cli)
            .env("SUNDANCER_CODEX_POOL", "fixture")
            .env("CODEX_API_KEY", "test-only")
            .env("OPENAI_API_KEY", "test-only")
            .env("ANTHROPIC_API_KEY", "test-only")
            .args(["quota", "refresh"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let v: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(v["model_calls"], 0);
        v
    };
    // Initializing the identity and probe database is not an inference request.
    assert_eq!(json(&home, &["quota", "show"])["requests"]["attempts"], 0);
    let responses = thread::scope(|scope| {
        let tasks: Vec<_> = (0..6).map(|_| scope.spawn(refresh)).collect();
        tasks
            .into_iter()
            .map(|task| task.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(
        responses
            .iter()
            .filter(|v| v["source"] == "codex:app-server")
            .count(),
        1
    );
    let cached = refresh();
    assert_eq!(cached["source"], "cache");
    assert_eq!(cached["windows"].as_array().unwrap().len(), 2);
    assert_eq!(
        fs::read_to_string(root.join("codex.calls")).unwrap(),
        "started\n"
    );
    let line = r#"{"transcript_path":"/private/should-not-persist","rate_limits":{"five_hour":{"used_percentage":7,"resets_at":4102444800}}}"#;
    let response = sd(&home, &["quota", "claude-status"], Some(line));
    assert!(response.status.success());
    let result: Value = serde_json::from_slice(&response.stdout).unwrap();
    assert_eq!(result["windows"][0]["used_pct"], 7.0);
    assert_eq!(result["model_calls"], 0);
    let q = json(&home, &["quota", "show"]);
    assert_eq!(q["turns"], 0);
    assert_eq!(q["requests"]["attempts"], 0);
    assert!(
        q["pools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["pool"] == "fixture" && p["availability"] == "exhausted")
    );
    let bytes = fs::read(home.join("pilot/pilot.db")).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("should-not-persist"));
}
