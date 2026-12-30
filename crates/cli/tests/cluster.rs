//! Independent node processes on loopback. No host identity, model or external services.
mod common;
use common::*;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tempfile::tempdir;

fn wait(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(60);
    while !f() {
        assert!(Instant::now() < end, "timeout waiting for {what}");
        thread::sleep(Duration::from_millis(90));
    }
}

fn routes(devices: &[&Device]) {
    for d in devices {
        let dev = sundancer_beacon::Device::open(&d.home).unwrap();
        for other in devices {
            if d.id != other.id {
                dev.remember(&other.id, &[other.addr.parse().unwrap()])
                    .unwrap();
            }
        }
    }
}

fn grant(worker: &Device, owner: &Device, script: &Path) -> String {
    grant_for(worker, owner, script, "bench", "3600")
}

fn grant_for(worker: &Device, owner: &Device, script: &Path, name: &str, ttl: &str) -> String {
    ok(
        &worker.home,
        &[
            "grant",
            "add",
            "--id",
            name,
            "--ttl",
            ttl,
            "--mission",
            "lab",
            "--peer",
            &owner.id,
            "--script",
            script.to_str().unwrap(),
            "--interpreter",
            "/bin/sh",
            "--pool",
            "cpu",
            "--arg",
            "1..2000",
            "--output",
            "report.txt",
            "--timeout",
            "120",
        ],
    );
    let info = json(&owner.home, &["task", "--device", &worker.id, "programs"]);
    info["programs"][0]["digest"].as_str().unwrap().into()
}

fn spec(digest: &str, start: usize, count: usize) -> Value {
    json!({"program":{"mission":"lab","grant":"bench","digest":digest,"expect":["report.txt"],"requires":{"runtime":"sh"}},
        "samples":(start..start+count).map(|n|vec![n.to_string()]).collect::<Vec<_>>(),"max_parallel":2})
}

fn submit(d: &Device, id: &str, spec: &Value) -> Value {
    let out = sd(
        &d.home,
        &["cluster", "submit", "--id", id, "--file", "-"],
        Some(&spec.to_string()),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn inspect(d: &Device, id: &str, owner: &Device) -> Value {
    json(
        &d.home,
        &[
            "cluster",
            "inspect",
            id,
            "--mission",
            "lab",
            "--by",
            &owner.id,
        ],
    )
}

fn done(d: &Device, id: &str, owner: &Device) -> Value {
    let mut last = Value::Null;
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        let result = inspect(d, id, owner);
        if result["terminal"] == true {
            return result;
        }
        if last != result["revision"] {
            eprintln!(
                "job {id}, revision {}, state {}, waiting {}, valid {}",
                result["revision"], result["state"], result["waiting"], result["succeeded"]
            );
            last = result["revision"].clone();
        }
        assert!(Instant::now() < end, "unfinished {result}");
        thread::sleep(Duration::from_millis(120));
    }
}

fn mcp(d: &Device, ro: bool, name: &str, args: Value) -> Value {
    let cmd: &[&str] = if ro {
        &["mcp", "--read-only"]
    } else {
        &["mcp"]
    };
    let req = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}});
    let out = sd(&d.home, cmd, Some(&format!("{req}\n")));
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let message: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(message["result"]["isError"], false, "{message}");
    message["result"]["structuredContent"].clone()
}

fn script(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("test.sh");
    fs::write(
        &path,
        format!(
            r#"set -eu
echo "+$1" >> '{0}/events'
while [ ! -e '{0}/go' ]; do [ -d '{0}' ] || exit 125; sleep 0.05; done
sleep 0.05
echo "$1" > "$SUNDANCER_OUTPUT_DIR/report.txt"
echo "-$1" >> '{0}/events'
"#,
            dir.display()
        ),
    )
    .unwrap();
    path
}

fn verify(dir: &Path, n: usize, slots: usize) {
    let mut seen = BTreeSet::new();
    let mut active = BTreeSet::new();
    let mut peak = 0;
    let log = fs::read_to_string(dir.join("events")).unwrap();
    for line in log.lines() {
        if let Some(value) = line.strip_prefix('+') {
            assert!(seen.insert(value.to_string()), "duplicate start {value}");
            active.insert(value);
            peak = peak.max(active.len());
            assert!(active.len() <= slots, "overcommitted: {active:?}");
        } else {
            assert!(active.remove(&line[1..]));
        }
    }
    assert!(active.is_empty());
    assert_eq!(seen.len(), n);
    eprintln!("verified {n} starts, peak {peak}, no duplicates");
}

#[test]
fn queue_outlives_mcp_restarts_without_replaying_and_respects_shared_slots() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let mut d = Device::new(dir, "node");
    d.serve_with(&["--slots", "cpu=2"]);
    let digest = grant(&d, &d, &script(dir));
    let request = spec(&digest, 1, 10);
    let submitted = mcp(
        &d,
        false,
        "submit_cluster_job",
        json!({"id":"a","spec":request}),
    );
    assert_eq!(submitted["fresh"], true);
    wait("first launch after MCP exits", || {
        dir.join("events").exists()
    });
    assert_eq!(submit(&d, "a", &request)["fresh"], false);
    let conflict = sd(
        &d.home,
        &["cluster", "submit", "--id", "a", "--file", "-"],
        Some(&spec(&digest, 11, 10).to_string()),
    );
    assert!(String::from_utf8_lossy(&conflict.stderr).contains("CONFLICT"));
    submit(&d, "b", &spec(&digest, 11, 10));
    submit(&d, "c", &spec(&digest, 21, 10));
    assert_eq!(
        json(&d.home, &["cluster", "list", "--mission", "lab"])["jobs"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    d.stop();
    d.serve_with(&["--slots", "cpu=2"]);
    fs::write(dir.join("go"), "").unwrap();
    for id in ["a", "b", "c"] {
        let job = done(&d, id, &d);
        assert_eq!(job["succeeded"], 10, "{job}");
        assert_eq!(job["attempts"], 10);
    }
    verify(dir, 30, 2);
    let inspected = mcp(
        &d,
        true,
        "inspect_cluster_job",
        json!({"id":"a","mission":"lab","limit":1}),
    );
    assert_eq!(inspected["next_offset"], 1);
    let feed = mcp(&d, true, "list_activity", json!({"mission":"lab"}));
    assert_eq!(feed["cluster_available"], true);
    assert_eq!(feed["items"].as_array().unwrap().len(), 3);
    assert!(
        feed["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|j| j["ref"] == submitted["ref"])
    );
    assert_eq!(submitted["ref"], inspected["ref"]);
    assert_eq!(
        inspected["ref"],
        json!({"kind":"cluster","mission":"lab","by":d.id,"id":"a"})
    );
    let read = mcp(
        &d,
        true,
        "read_cluster_result",
        json!({"id":"a","mission":"lab","name":"report.txt"}),
    );
    assert_eq!(read["content"], "1\n");
    assert_eq!(read["verified"], true);
    assert_eq!(read["collection"], "inline");
    assert_eq!(inspect(&d, "a", &d)["pending_collection_count"], 10);
    let fetch = [
        "cluster",
        "fetch",
        "a",
        "--mission",
        "lab",
        "--name",
        "report.txt",
        "--into",
        dir.to_str().unwrap(),
    ];
    assert_eq!(json(&d.home, &fetch)["receipt_recorded"], true);
    assert!(!sd(&d.home, &fetch, None).status.success());
    assert_eq!(fs::read_to_string(dir.join("report.txt")).unwrap(), "1\n");
    d.serve_with(&["--slots", "cpu=2"]);
    let saved = inspect(&d, "a", &d);
    assert_eq!(saved["collected_count"], 1);
    assert_eq!(saved["pending_collection_count"], 9);
    assert_eq!(
        saved["samples"][0]["collection"]["report.txt"]["state"],
        "saved"
    );
    assert!(saved["samples"][0]["collection"]["report.txt"]["verified_ms"].is_number());
    assert_eq!(
        saved["samples"][1]["collection"]["report.txt"]["state"],
        "pending"
    );
    assert_eq!(inspect(&d, "b", &d)["collected_count"], 0);
    assert!(!saved.to_string().contains(dir.to_str().unwrap()));
    ok(&d.home, &["grant", "revoke", "bench"]);
    refused(&d.home, &fetch[..7], "DENIED");
}

#[test]
fn cancellation_before_assignment_is_durable_and_never_spends_a_use() {
    let root = tempdir().unwrap();
    let mut d = Device::new(root.path(), "node");
    d.serve_with(&["--slots", "cpu=0"]);
    let digest = grant(&d, &d, &script(root.path()));
    submit(&d, "stop", &spec(&digest, 1, 4));
    wait("capacity wait", || {
        inspect(&d, "stop", &d)["waiting"] == "capacity"
    });
    let c = mcp(
        &d,
        false,
        "cancel_cluster_job",
        json!({"mission":"lab","id":"stop"}),
    );
    assert_eq!(c["cancelled"], 4);
    d.serve_with(&["--slots", "cpu=2"]);
    assert_eq!(done(&d, "stop", &d)["attempts"], 0);
    assert!(!root.path().join("events").exists());
}

#[test]
fn a_grant_expiring_while_queued_cannot_launch_when_a_slot_opens() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let mut d = Device::new(dir, "owner");
    d.serve_with(&["--slots", "cpu=0"]);
    let digest = grant_for(&d, &d, &script(dir), "bench", "3");
    submit(&d, "expired", &spec(&digest, 1, 1));
    wait("initial approval without capacity", || {
        inspect(&d, "expired", &d)["waiting"] == "capacity"
    });
    wait("grant expiry", || {
        inspect(&d, "expired", &d)["waiting"] == "permission"
    });
    d.serve_with(&["--slots", "cpu=1"]);
    fs::write(dir.join("go"), "").unwrap();
    thread::sleep(Duration::from_millis(850));
    let job = inspect(&d, "expired", &d);
    assert_eq!(job["attempts"], 0);
    assert_eq!(job["waiting"], "permission");
    assert!(!dir.join("events").exists());
}

#[test]
fn an_offline_member_does_not_block_other_samples_and_can_join_later() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let mut owner = Device::new(dir, "owner");
    let mut remote = Device::new(dir, "worker");
    owner.serve_with(&["--slots", "cpu=1"]);
    remote.join(&owner);
    remote.serve_with(&["--slots", "cpu=1"]);
    routes(&[&owner, &remote]);
    let program = script(dir);
    let digest = grant(&remote, &owner, &program);
    grant(&owner, &owner, &program);
    remote.stop();
    fs::write(dir.join("go"), "").unwrap();
    let receipt = submit(&owner, "online", &spec(&digest, 1, 7));
    assert_eq!(receipt["pinned_remote_workers"], json!([]));
    let started = Instant::now();
    let available = done(&owner, "online", &owner);
    assert_eq!(available["succeeded"], 7);
    assert!(
        started.elapsed() < Duration::from_secs(12),
        "repeated offline dial per sample"
    );
    let mut other = spec(&digest, 8, 1);
    other["workers"] = json!([remote.id]);
    submit(&owner, "later", &other);
    wait("disconnected worker", || {
        inspect(&owner, "later", &owner)["waiting"] == "unreachable"
    });
    assert_eq!(inspect(&owner, "later", &owner)["attempts"], 0);
    remote.serve_with(&["--slots", "cpu=1"]);
    let late = done(&owner, "later", &owner);
    assert_eq!(late["succeeded"], 1);
    assert_eq!(late["samples"][0]["attempts"][0]["device"], remote.id);
    verify(dir, 8, 1);
}

fn create_group(owner: &Device, others: &[&Device]) {
    let mut args = vec![
        "mission".to_owned(),
        "create".into(),
        "--id".into(),
        "lab".into(),
    ];
    for voter in others {
        ok(
            &voter.home,
            &["mission", "allow", "--mission", "lab", "--peer", &owner.id],
        );
        args.extend([
            "--member".into(),
            voter.id.clone(),
            "--route".into(),
            format!("{}={}", voter.id, voter.addr),
        ]);
    }
    let view = json(&owner.home, &strs(&args));
    for voter in others {
        wait("voters to join", || {
            let result = sd(&voter.home, &["mission", "status", "lab"], None);
            result.status.success()
                && serde_json::from_slice::<Value>(&result.stdout).unwrap()["voters"]
                    == view["voters"]
        });
    }
    if view["leader"] != owner.id {
        let leader = others.iter().find(|d| view["leader"] == d.id).unwrap();
        ok(
            &leader.home,
            &["mission", "handoff", "lab", "--to", &owner.id],
        );
    }
    wait("owner is leader", || {
        json(&owner.home, &["mission", "status", "lab"])["leader"] == owner.id
    });
}

#[test]
fn two_submitters_can_share_one_worker_and_one_job_name_without_sharing_access() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let mut a = Device::new(dir, "a");
    let mut b = Device::new(dir, "b");
    let mut worker = Device::new(dir, "worker");
    a.serve();
    b.join(&a);
    b.serve();
    worker.join(&a);
    worker.serve_with(&["--slots", "cpu=1"]);
    routes(&[&a, &b, &worker]);
    create_group(&a, &[&b, &worker]);
    let program = script(dir);
    let digest = grant(&worker, &a, &program);
    assert_eq!(grant_for(&worker, &b, &program, "second", "3600"), digest);
    for (d, first, name) in [(&a, 1, "bench"), (&b, 5, "second")] {
        let mut request = spec(&digest, first, 4);
        request["program"]["grant"] = json!(name);
        request["workers"] = json!([worker.id]);
        let reply = submit(d, "same", &request);
        assert_eq!(reply["by"], d.id);
        assert_eq!(reply["fresh"], true);
    }
    wait("worker launch", || dir.join("events").exists());
    fs::write(dir.join("go"), "").unwrap();
    for (d, other) in [(&a, &b), (&b, &a)] {
        let job = done(d, "same", d);
        assert_eq!(job["succeeded"], 4);
        assert_eq!(job["attempts"], 4);
        let list = json(&d.home, &["cluster", "list", "--mission", "lab"]);
        assert_eq!(list["jobs"].as_array().unwrap().len(), 1);
        assert_eq!(list["jobs"][0]["by"], d.id);
        refused(
            &d.home,
            &[
                "cluster",
                "inspect",
                "same",
                "--mission",
                "lab",
                "--by",
                &other.id,
            ],
            "DENIED",
        );
    }
    verify(dir, 8, 1);
}

#[test]
fn majority_finishes_a_job_after_submitter_exit_and_an_independent_reader_needs_permission() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let mut owner = Device::new(dir, "owner");
    let mut voter = Device::new(dir, "voter");
    let mut reader = Device::new(dir, "reader");
    let mut worker = Device::new(dir, "worker");
    owner.serve();
    for d in [&mut voter, &mut reader, &mut worker] {
        d.join(&owner);
        d.serve_with(&["--slots", "cpu=1"]);
    }
    routes(&[&owner, &voter, &reader, &worker]);
    create_group(&owner, &[&voter, &reader]);
    let digest = grant(&worker, &owner, &script(dir));
    let mut request = spec(&digest, 1, 4);
    request["max_parallel"] = json!(1);
    request["workers"] = json!([worker.id]);
    request["readers"] = json!([reader.id]);
    let first = submit(&owner, "survive", &request);
    assert_eq!(first["replicated"], true);
    assert_eq!(first["pinned_remote_workers"], json!([worker.id]));
    wait("first process", || dir.join("events").exists());
    owner.stop();
    fs::write(dir.join("go"), "").unwrap();
    let completed = done(&reader, "survive", &owner);
    assert_eq!(completed["succeeded"], 4, "{completed}");
    verify(dir, 4, 1);
    refused(
        &voter.home,
        &[
            "cluster",
            "inspect",
            "survive",
            "--mission",
            "lab",
            "--by",
            &owner.id,
        ],
        "DENIED",
    );
    let read = [
        "cluster",
        "fetch",
        "survive",
        "--mission",
        "lab",
        "--by",
        &owner.id,
        "--name",
        "report.txt",
    ];
    refused(&reader.home, &read, "DENIED");
    ok(
        &worker.home,
        &[
            "cluster",
            "allow-read",
            "--grant",
            "bench",
            "--reader",
            &reader.id,
        ],
    );
    assert_eq!(json(&reader.home, &read)["content"], "1\n");
    ok(
        &worker.home,
        &[
            "cluster",
            "revoke-read",
            "--grant",
            "bench",
            "--reader",
            &reader.id,
        ],
    );
    refused(&reader.home, &read, "DENIED");
    owner.serve();
    wait("old leader catch-up", || {
        inspect(&owner, "survive", &owner)["succeeded"] == 4
    });
    assert_eq!(submit(&owner, "survive", &request)["fresh"], false);
    verify(dir, 4, 1);
}

fn snapshot_bytes(d: &Device) -> usize {
    use rusqlite::{Connection, OpenFlags};
    let db = Connection::open_with_flags(
        d.home.join("runtime/missions/lab.db"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    db.query_row(
        "SELECT coalesce(max(json_array_length(value,'$.data')),0) FROM meta WHERE key='snapshot'",
        [],
        |row| row.get(0),
    )
    .unwrap()
}

/// Full release exercise. Uses eleven isolated node processes and 1000 short
/// real shell invocations. Run explicitly to avoid loading a normal test host.
#[test]
#[ignore = "three voters, eight workers and 1000 detached jobs"]
fn thousand_samples_survive_a_minority_partition() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let mut owner = Device::new(dir, "owner");
    let mut a = Device::new(dir, "voter-a");
    let mut b = Device::new(dir, "voter-b");
    let mut workers: Vec<_> = (0..8)
        .map(|i| Device::new(dir, &format!("worker-{i}")))
        .collect();
    owner.serve();
    for d in [&mut a, &mut b].into_iter().chain(workers.iter_mut()) {
        d.join(&owner);
        d.serve_with(&["--slots", "cpu=1"]);
    }
    let fleet: Vec<_> = [&owner, &a, &b].into_iter().chain(workers.iter()).collect();
    routes(&fleet);
    let roster = sundancer_beacon::Device::open(&owner.home)
        .unwrap()
        .roster()
        .unwrap();
    for d in &fleet[1..] {
        sundancer_beacon::Device::open(&d.home)
            .unwrap()
            .reconcile(owner.id.parse().unwrap(), &roster)
            .unwrap();
    }
    create_group(&owner, &[&a, &b]);
    let program = script(dir);
    // A second process on the same worker must fail the run even when the
    // aggregate peak stays at or below eight.
    let code = fs::read_to_string(&program).unwrap();
    let guard = format!(
        r#"set -eu
worker=${{SUNDANCER_OUTPUT_DIR#*/worker-}}
slot='{0}/slot-'${{worker%%/*}}
mkdir "$slot"
trap 'rmdir "$slot"' EXIT
"#,
        dir.display()
    );
    fs::write(&program, code.replacen("set -eu", &guard, 1)).unwrap();
    let mut digest = String::new();
    for worker in &workers {
        digest = grant(worker, &owner, &program);
    }
    let all_workers: Vec<_> = workers.iter().map(|d| d.id.as_str()).collect();
    let batches = [("a", 1, 334), ("b", 335, 333), ("c", 668, 333)];
    let started = Instant::now();
    for (id, start, count) in batches {
        let mut request = spec(&digest, start, count);
        request["workers"] = json!(all_workers);
        request["readers"] = json!([a.id]);
        request["max_parallel"] = json!(4);
        let receipt = mcp(
            &owner,
            false,
            "submit_cluster_job",
            json!({"id":id,"spec":request}),
        );
        assert_eq!(receipt["fresh"], true);
    }
    let starts = || {
        fs::read_to_string(dir.join("events"))
            .unwrap_or_default()
            .lines()
            .filter(|l| l.starts_with('+'))
            .count()
    };
    wait("first wave", || starts() == 8);
    owner.cut_off(&fleet[1..]);
    for d in &fleet[1..] {
        d.cut_off(&[&owner]);
    }
    let split = Instant::now();
    fs::write(dir.join("go"), "").unwrap();
    wait("new leader", || {
        let state = json(&a.home, &["mission", "status", "lab"]);
        state["leader"] == a.id || state["leader"] == b.id
    });
    let before = starts();
    wait("first majority launch", || starts() > before);
    eprintln!(
        "first post-election start after {:.3}s",
        split.elapsed().as_secs_f64()
    );
    let mut last = 0;
    let mut healed = false;
    loop {
        let summary = json(&a.home, &["cluster", "list", "--mission", "lab"]);
        let jobs = summary["jobs"].as_array().unwrap();
        let completed: usize = jobs
            .iter()
            .map(|r| r["succeeded"].as_u64().unwrap() as usize)
            .sum();
        if completed >= last + 50 {
            last = completed;
            eprintln!(
                "{completed}/1000 at {:.2}s",
                started.elapsed().as_secs_f64()
            );
        }
        if completed >= 850 && !healed {
            let bytes = snapshot_bytes(&a);
            eprintln!("majority snapshot {bytes} bytes before healing");
            assert!(bytes > 96 * 1024);
            assert_eq!(snapshot_bytes(&owner), 0);
            let old = json(&owner.home, &["cluster", "list", "--mission", "lab"]);
            assert!(
                old["jobs"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|j| j["succeeded"] == 0)
            );
            for d in &fleet {
                d.cut_off(&[]);
            }
            healed = true;
        }
        assert!(started.elapsed() < Duration::from_secs(3600), "{summary}");
        assert!(
            jobs.iter()
                .all(|r| r["failed"] == 0 && r["needs_review"] == 0),
            "{summary}"
        );
        if completed == 1000 {
            break;
        }
        thread::sleep(Duration::from_millis(500));
    }
    verify(dir, 1000, 8);
    eprintln!("execution {:.2}s", started.elapsed().as_secs_f64());
    // Exercise the same long-lived stdio session an agent uses. Injecting
    // a test connection pool here would bypass the MCP cache and its limits.
    let mut reader = Command::new(env!("CARGO_BIN_EXE_sundancer"))
        .env("SUNDANCER_HOME", &owner.home)
        .args(["mcp", "--read-only"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut replies = BufReader::new(reader.stdout.take().unwrap()).lines();
    let mut machines = BTreeSet::new();
    for (id, start, count) in batches {
        wait("owner caught up", || {
            inspect(&owner, id, &owner)["succeeded"] == count as u64
        });
        let job = inspect(&owner, id, &owner);
        assert_eq!(job["attempts"], count as u64);
        for index in 0..count {
            let request = json!({
                "jsonrpc": "2.0", "id": start + index, "method": "tools/call",
                "params": {"name": "read_cluster_result", "arguments": {
                    "mission": "lab", "id": id, "sample": index, "name": "report.txt"
                }}
            });
            writeln!(reader.stdin.as_mut().unwrap(), "{request}").unwrap();
            let line = replies.next().unwrap().unwrap();
            let reply: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(reply["id"], start + index);
            assert_eq!(reply["result"]["isError"], false, "{line}");
            let item = &reply["result"]["structuredContent"];
            assert_eq!(item["verified"], true);
            assert_eq!(item["content"], format!("{}\n", start + index));
            machines.insert(item["device"].as_str().unwrap().to_owned());
        }
    }
    eprintln!(
        "verified 1000 outputs from {} workers in {:.2}s total",
        machines.len(),
        started.elapsed().as_secs_f64()
    );
    assert!(snapshot_bytes(&owner) > 96 * 1024);
    assert!(reader.wait().unwrap().success());
    assert_eq!(machines.len(), 8);
}

#[test]
fn losing_one_of_two_voters_stops_new_assignments_until_the_partition_heals() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let mut owner = Device::new(dir, "owner");
    let mut voter = Device::new(dir, "voter");
    owner.serve_with(&["--slots", "cpu=1"]);
    voter.join(&owner);
    voter.serve();
    routes(&[&owner, &voter]);
    create_group(&owner, &[&voter]);
    let digest = grant(&owner, &owner, &script(dir));
    let mut request = spec(&digest, 1, 3);
    request["workers"] = json!([owner.id]);
    request["max_parallel"] = json!(1);
    submit(&owner, "two", &request);
    wait("initial accepted sample", || {
        inspect(&owner, "two", &owner)["running"] == 1
    });
    owner.cut_off(&[&voter]);
    voter.cut_off(&[&owner]);
    fs::write(dir.join("go"), "").unwrap();
    wait("first process can finish without quorum", || {
        fs::read_to_string(dir.join("events"))
            .unwrap_or_default()
            .contains("-1")
    });
    wait("quorum is unconfirmed", || {
        matches!(
            inspect(&owner, "two", &owner)["scheduler"]["state"].as_str(),
            Some("quorum_unconfirmed" | "electing")
        )
    });
    let frozen = inspect(&owner, "two", &owner);
    assert_eq!(frozen["attempts"], 1);
    assert_eq!(frozen["queued"], 2);
    assert_eq!(fs::read_to_string(dir.join("events")).unwrap(), "+1\n-1\n");
    voter.cut_off(&[]);
    owner.cut_off(&[]);
    assert_eq!(done(&owner, "two", &owner)["succeeded"], 3);
    verify(dir, 3, 1);
}

#[test]
fn a_lost_worker_ack_reconciles_the_running_attempt_without_another_launch() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let mut owner = Device::new(dir, "owner");
    let mut worker = Device::new(dir, "worker");
    owner.serve();
    worker.join(&owner);
    worker.serve_with(&["--slots", "cpu=1"]);
    routes(&[&owner, &worker]);
    let digest = grant(&worker, &owner, &script(dir));
    let mut request = spec(&digest, 1, 2);
    request["workers"] = json!([worker.id]);
    request["max_parallel"] = json!(1);
    request["max_attempts"] = json!(3);
    submit(&owner, "lost", &request);
    wait("attempt started on the actual worker", || {
        dir.join("events").exists() && inspect(&owner, "lost", &owner)["running"] == 1
    });
    let first = inspect(&owner, "lost", &owner)["samples"][0]["attempts"][0]["attempt"].clone();
    owner.stop();
    // Model a crash after sending the committed assignment and before
    // persisting its reply. Only the temporary controller's observation
    // changes. The worker retains its real process, ledger and grant.
    {
        let db = rusqlite::Connection::open(owner.home.join("runtime/cluster.sqlite3")).unwrap();
        let rows = db.execute(
            "UPDATE cluster_jobs SET body=json_set(body,'$.samples[0][0].outcome.phase','assigned')
             WHERE name='lost' AND json_extract(body,'$.samples[0][0].attempt')=?1",
            [first.as_str().unwrap()],
        ).unwrap();
        assert_eq!(rows, 1);
    }
    owner.serve();
    wait("same attempt acknowledged again", || {
        let job = inspect(&owner, "lost", &owner);
        assert_eq!(job["samples"][0]["attempts"][0]["attempt"], first);
        job["running"] == 1 && job["attempts"] == 1
    });
    fs::write(dir.join("go"), "").unwrap();
    let result = done(&owner, "lost", &owner);
    assert_eq!(result["succeeded"], 2);
    assert_eq!(result["attempts"], 2);
    verify(dir, 2, 1);
}

#[test]
fn a_new_leader_completes_cancellation_without_replacing_a_disconnected_attempt() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let mut owner = Device::new(dir, "owner");
    let mut a = Device::new(dir, "a");
    let mut b = Device::new(dir, "b");
    let mut worker = Device::new(dir, "worker");
    owner.serve();
    for d in [&mut a, &mut b, &mut worker] {
        d.join(&owner);
        d.serve_with(&["--slots", "cpu=1"]);
    }
    routes(&[&owner, &a, &b, &worker]);
    create_group(&owner, &[&a, &b]);
    let digest = grant(&worker, &owner, &script(dir));
    let mut request = spec(&digest, 1, 3);
    request["max_parallel"] = json!(1);
    request["workers"] = json!([worker.id]);
    request["readers"] = json!([a.id]);
    submit(&owner, "stopping", &request);
    wait("one active attempt", || {
        dir.join("events").exists() && inspect(&owner, "stopping", &owner)["running"] == 1
    });
    owner.cut_off(&[&worker]);
    worker.cut_off(&[&owner, &a, &b]);
    let cancelled = json(
        &owner.home,
        &["cluster", "cancel", "stopping", "--mission", "lab"],
    );
    assert_eq!(cancelled["state"], "cancelling");
    wait("cancellation replicated", || {
        inspect(&a, "stopping", &owner)["cancel_requested"] == true
    });
    owner.stop();
    wait("successor with a majority", || {
        let state = json(&a.home, &["mission", "status", "lab"]);
        state["leader"] == a.id || state["leader"] == b.id
    });
    assert_eq!(inspect(&a, "stopping", &owner)["state"], "cancelling");
    worker.cut_off(&[]);
    let result = done(&a, "stopping", &owner);
    assert_eq!(result["cancelled"], 3);
    assert_eq!(result["attempts"], 1);
    owner.serve();
    wait("old leader catches up on cancelled job", || {
        inspect(&owner, "stopping", &owner)["terminal"] == true
    });
    assert_eq!(fs::read_to_string(dir.join("events")).unwrap(), "+1\n");
}

#[test]
fn cancelled_while_disconnected_keeps_the_original_attempt_and_starts_no_more() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let mut d = Device::new(dir, "owner");
    let mut worker = Device::new(dir, "worker");
    d.serve();
    worker.join(&d);
    worker.serve_with(&["--slots", "cpu=1"]);
    routes(&[&d, &worker]);
    let digest = grant(&worker, &d, &script(dir));
    let mut request = spec(&digest, 1, 3);
    request["workers"] = json!([worker.id]);
    request["max_parallel"] = json!(1);
    request["max_attempts"] = json!(3);
    submit(&d, "interrupt", &request);
    wait("running on worker", || {
        dir.join("events").exists() && inspect(&d, "interrupt", &d)["running"] == 1
    });
    d.cut_off(&[&worker]);
    worker.cut_off(&[&d]);
    wait("reason for unconfirmed active sample", || {
        inspect(&d, "interrupt", &d)["waiting"] == "unreachable"
    });
    let cancel = json(
        &d.home,
        &["cluster", "cancel", "interrupt", "--mission", "lab"],
    );
    assert_eq!(cancel["state"], "cancelling");
    assert_eq!(cancel["cancelled"], 2);
    assert_eq!(cancel["attempts"], 1);
    d.serve();
    let waiting = inspect(&d, "interrupt", &d);
    assert_eq!(waiting["state"], "cancelling");
    assert_eq!(waiting["attempts"], 1);
    d.cut_off(&[]);
    worker.cut_off(&[]);
    let result = done(&d, "interrupt", &d);
    assert_eq!(result["state"], "cancelled", "{result}");
    assert_eq!(result["cancelled"], 3);
    assert_eq!(result["attempts"], 1);
    assert_eq!(fs::read_to_string(dir.join("events")).unwrap(), "+1\n");
}

#[test]
fn only_confirmed_failures_retry_and_missing_output_does_not_block_other_samples() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let mut d = Device::new(dir, "owner");
    d.serve_with(&["--slots", "cpu=1"]);
    let program = dir.join("mixed.sh");
    fs::write(
        &program,
        format!(
            r#"set -eu
echo "$SUNDANCER_ATTEMPT_ID" >> '{}/attempts'
case "$SUNDANCER_ATTEMPT_ID" in
    *-0-1) exit 7 ;;
    *-1-1) exit 0 ;;
    *-2-1) echo "$SUNDANCER_OUTPUT_DIR" > '{0}/output'
           dd if=/dev/zero of="$SUNDANCER_OUTPUT_DIR/report.txt" bs=65536 count=3 2>/dev/null ;;
    *) echo "$1" > "$SUNDANCER_OUTPUT_DIR/report.txt" ;;
esac
"#,
            dir.display()
        ),
    )
    .unwrap();
    let digest = grant(&d, &d, &program);
    let mut request = spec(&digest, 1, 3);
    request["max_attempts"] = json!(2);
    request["max_parallel"] = json!(1);
    submit(&d, "mixed", &request);
    let result = done(&d, "mixed", &d);
    assert_eq!(result["state"], "needs_review", "{result}");
    assert_eq!(result["succeeded"], 2);
    assert_eq!(result["attempts"], 4);
    assert_eq!(
        result["samples"][0]["attempts"][0]["outcome"]["exit_code"],
        7
    );
    assert_eq!(
        result["samples"][1]["attempts"][0]["outcome"]["issue"],
        "missing_output"
    );
    let fetch = [
        "cluster",
        "fetch",
        "mixed",
        "--mission",
        "lab",
        "--name",
        "report.txt",
        "--sample",
        "2",
        "--into",
        dir.to_str().unwrap(),
    ];
    refused(&d.home, &fetch[..9], "cluster fetch");
    let collected = json(&d.home, &fetch);
    assert_eq!(collected["verified"], true);
    assert_eq!(
        fs::read(dir.join("report.txt")).unwrap(),
        vec![0u8; 3 * 65536]
    );
    let output = fs::read_to_string(dir.join("output")).unwrap();
    fs::write(
        Path::new(output.trim()).join("report.txt"),
        vec![1u8; 3 * 65536],
    )
    .unwrap();
    let recovery = dir.join("recovery");
    fs::create_dir(&recovery).unwrap();
    let mut retry = fetch;
    retry[10] = recovery.to_str().unwrap();
    refused(&d.home, &retry, "digest mismatch");
    assert_eq!(fs::read_dir(recovery).unwrap().count(), 0);
    assert_eq!(inspect(&d, "mixed", &d)["attempts"], 4);
    assert_eq!(
        fs::read_to_string(dir.join("attempts"))
            .unwrap()
            .lines()
            .count(),
        4
    );
}

#[test]
fn unavailable_snapshot_does_not_use_the_grant_and_can_recover() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let mut d = Device::new(dir, "owner");
    d.serve();
    let runner = dir.join("ci.sh");
    let input = dir.join("data");
    fs::write(&runner, "cat data > \"$SUNDANCER_OUTPUT_DIR/report.txt\"\n").unwrap();
    fs::write(&input, "test-input").unwrap();
    let snap = json(
        &d.home,
        &[
            "snapshot",
            "create",
            "--file",
            &format!("ci.sh={}", runner.display()),
            "--external",
            &format!("data={}", input.display()),
            "--verify-external",
        ],
    );
    let snapshot = snap["id"].as_str().unwrap();
    ok(
        &d.home,
        &[
            "grant",
            "add",
            "--peer",
            &d.id,
            "--mission",
            "lab",
            "--id",
            "bench",
            "--snapshot",
            snapshot,
            "--run",
            "ci.sh",
            "--interpreter",
            "/bin/sh",
            "--output",
            "report.txt",
            "--max-runs",
            "1",
        ],
    );
    let programs = || json(&d.home, &["task", "--device", &d.id, "programs"]);
    let request = json!({"program":{"mission":"lab","grant":"bench","digest":programs()["programs"][0]["digest"],
        "expect":["report.txt"],"requires":{"snapshot":snapshot}}});
    fs::rename(&input, dir.join("away")).unwrap();
    submit(&d, "offline", &request);
    wait("waiting for snapshot input", || {
        inspect(&d, "offline", &d)["waiting"] == "inputs"
    });
    assert_eq!(programs()["programs"][0]["remaining_runs"], 1);
    assert_eq!(inspect(&d, "offline", &d)["attempts"], 0);
    fs::rename(dir.join("away"), &input).unwrap();
    assert_eq!(done(&d, "offline", &d)["succeeded"], 1);
    assert_eq!(
        json(
            &d.home,
            &[
                "cluster",
                "fetch",
                "offline",
                "--mission",
                "lab",
                "--name",
                "report.txt"
            ]
        )["content"],
        "test-input"
    );
}

#[test]
fn queued_priority_and_round_robin_survive_restart_and_skip_a_blocked_head() {
    let root = tempdir().unwrap();
    let dir = root.path();
    let mut d = Device::new(dir, "owner");
    d.serve_with(&["--slots", "cpu=0"]);
    let digest = grant(&d, &d, &script(dir));
    for (name, first, priority) in [
        ("wrong", 20, 99),
        ("a", 1, 0),
        ("b", 3, 0),
        ("urgent", 5, 1),
    ] {
        let mut request = spec(&digest, first, 2);
        request["priority"] = json!(priority);
        request["max_parallel"] = json!(1);
        if name == "wrong" {
            request["program"]["requires"]["arch"] = json!("other");
        }
        submit(&d, name, &request);
    }
    wait("unmatched head", || {
        inspect(&d, "wrong", &d)["waiting"] == "no_match"
    });
    refused(
        &d.home,
        &["mission", "create", "--id", "lab", "--member", &d.id],
        "CONFLICT",
    );
    d.serve_with(&["--slots", "cpu=1"]);
    fs::write(dir.join("go"), "").unwrap();
    for id in ["urgent", "a", "b"] {
        assert_eq!(done(&d, id, &d)["succeeded"], 2);
    }
    assert_eq!(inspect(&d, "wrong", &d)["attempts"], 0);
    verify(dir, 6, 1);
    let log = fs::read_to_string(dir.join("events")).unwrap();
    let order = log
        .lines()
        .filter_map(|l| l.strip_prefix('+'))
        .collect::<Vec<_>>();
    assert_eq!(order, ["5", "6", "1", "3", "2", "4"]);
}
