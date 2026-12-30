//! Closing the stdio client, stopping the durable matrix controller, and
//! losing the original node are different faults. Cluster tests cover the last.
mod common;
use common::*;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, thread,
    time::{Duration, Instant},
};

fn wait(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(45);
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(100));
    }
}

fn session(owner: &Device, read_only: bool, queries: &[(&str, Value)]) -> Vec<Value> {
    let mut input = String::new();
    for (i, (name, args)) in queries.iter().enumerate() {
        let call = json!({"jsonrpc":"2.0","id":i+1,"method":"tools/call",
            "params":{"name":name,"arguments":args}});
        input.push_str(&format!("{call}\n"));
    }
    let cmd: &[&str] = if read_only {
        &["mcp", "--read-only"]
    } else {
        &["mcp"]
    };
    let out = sd(&owner.home, cmd, Some(&input));
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let pages = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|line| {
            let reply: Value = serde_json::from_str(line).unwrap();
            assert_eq!(reply["result"]["isError"], false, "{reply}");
            reply["result"]["structuredContent"].clone()
        })
        .collect::<Vec<_>>();
    assert_eq!(queries.len(), pages.len());
    pages
}

fn handoff(stop_controller: bool, large: bool) {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let mut owner = Device::new(dir, "owner");
    let (count, values) = if large { (8, 125) } else { (2, 3) };
    let mut workers: Vec<_> = (0..count)
        .map(|i| Device::new(dir, &format!("worker-{i}")))
        .collect();
    owner.serve();
    let script = dir.join("bench.sh");
    let events = dir.join("starts");
    let into = dir.join("out");
    fs::write(
        &script,
        format!(
            r#"set -eu
echo "$SUNDANCER_TASK_ID" >> '{0}/starts'
while [ ! -e '{0}/continue' ]; do [ -d '{0}' ] || exit 125; sleep 0.05; done
echo "$1" > "$SUNDANCER_OUTPUT_DIR/value.txt"
"#,
            dir.display()
        ),
    )
    .unwrap();
    let mut targets = Vec::new();
    let mut routes = BTreeMap::new();
    for worker in &mut workers {
        worker.join(&owner);
        worker.serve_with(&["--slots", "cpu=1"]);
        ok(
            &worker.home,
            &[
                "grant",
                "add",
                "--id",
                "bench",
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
                &format!("1..{values}"),
                "--output",
                "value.txt",
                "--timeout",
                "60",
            ],
        );
        targets.push(json!({"device":worker.id,"grant":"bench"}));
        routes.insert(worker.id.clone(), worker.addr.clone());
    }
    let started = Instant::now();
    let request = json!({"run":"overnight","mission":"lab",
        "params":[{"name":"sample","values":(1..=values).map(|i|i.to_string()).collect::<Vec<_>>()}],
        "targets":targets,"routes":routes,
        "per_device":1,"concurrency":count,"max_attempts":1,"each_target":true,
        "expect":["value.txt"],"into":into});
    // The first MCP process is gone before the fixture can finish its first sample.
    let first = session(&owner, false, &[("start_matrix", request)]).remove(0);
    assert_eq!(first["ref"], json!({"kind":"matrix","id":"overnight"}));
    let starts = || fs::read_to_string(&events).unwrap_or_default();
    wait("first wave of blocked samples", || {
        starts().lines().count() == count
    });
    if stop_controller {
        ok(
            &owner.home,
            &["job", "cancel", first["job"].as_str().unwrap()],
        );
        // A released controller lease can precede the supervisor's final
        // journal entry. Wait for both before requesting a new controller.
        let stopped = json(
            &owner.home,
            &["job", "wait", first["job"].as_str().unwrap(), "--json"],
        );
        assert_eq!(stopped["state"], "cancelled");
        wait("controller lease released", || {
            !sundancer_runtime::matrix::controller_active(&owner.home, "overnight").unwrap()
        });
    }
    fs::write(dir.join("continue"), "").unwrap();
    if stop_controller {
        let read = session(
            &owner,
            true,
            &[
                ("list_activity", json!({"mission":"lab"})),
                ("run_status", json!({"run":"overnight"})),
                ("run_status", json!({"run":"overnight"})),
            ],
        );
        assert_eq!(read[1]["controller_active"], false);
        assert_eq!(read[1]["controller_job_state"], "cancelled");
        assert_eq!(read[2]["controller_active"], false);
        let details = json(&owner.home, &["matrix", "status", "overnight", "--details"]);
        assert_eq!(details, read[2]);
        assert!(details["last_update_ms"].as_i64().unwrap() > 0);
        assert_eq!(details["paused"], false);
        let brief = json(&owner.home, &["matrix", "status", "overnight"]);
        assert_eq!(brief["tasks"], details["summary"]["tasks"]);
        assert_eq!(brief["controller"], details["controller_job"]);
        assert_eq!(
            read[1]["summary"]["attempts"],
            read[2]["summary"]["attempts"]
        );
        assert_eq!(starts().lines().count(), count);
        let resumed = json(&owner.home, &["matrix", "resume", "overnight"]);
        assert_ne!(first["job"], resumed["job"]);
    }
    if large {
        let mut previous = 0;
        while !into.join("summary.json").is_file() {
            let n = starts().lines().count();
            if n >= previous + 100 {
                eprintln!(
                    "{n}/1000 started at {:.2}s",
                    started.elapsed().as_secs_f64()
                );
                previous = n;
            }
            assert!(
                started.elapsed() < Duration::from_secs(1200),
                "stuck after {n} launches"
            );
            thread::sleep(Duration::from_millis(400));
        }
    } else {
        wait("all six results", || {
            into.join("summary.json").is_file() && starts().lines().count() >= 6
        });
    }
    let before = starts();
    let last_page = if large {
        json!({"run":"overnight","offset":512})
    } else {
        json!({"into":into})
    };
    let pages = session(
        &owner,
        true,
        &[
            ("list_activity", json!({"mission":"lab"})),
            (
                "list_activity",
                json!({"history":true,"mission":"lab","limit":1}),
            ),
            ("run_status", json!({"run":"overnight"})),
            ("run_results", json!({"run":"overnight"})),
            ("run_results", last_page),
        ],
    );
    assert_eq!(pages[0]["items"][0]["ref"], first["ref"]);
    assert_eq!(pages[1]["items"][0]["ref"], first["ref"]);
    assert_eq!(pages[2]["ref"], first["ref"]);
    if large {
        assert_eq!(pages[2]["summary"]["valid"], 1000);
        assert_eq!(pages[2]["summary"]["attempts"], 1000);
        assert_eq!(pages[3]["next_offset"], 512);
        assert!(pages[4]["next_offset"].is_null());
        let mut tasks = BTreeSet::new();
        let mut frequencies = BTreeMap::new();
        for page in &pages[3..] {
            assert_eq!(page["verified"], 1000);
            assert_eq!(page["missing"], 0);
            for file in page["files"].as_array().unwrap() {
                assert!(tasks.insert(file["task"].as_str().unwrap()));
                let value: usize = file["content"].as_str().unwrap().trim().parse().unwrap();
                *frequencies.entry(value).or_insert(0usize) += 1;
            }
        }
        for n in 1..=values {
            assert_eq!(frequencies[&n], count);
        }
        assert_eq!(before.lines().count(), 1000);
        assert_eq!(tasks.len(), 1000);
        assert_eq!(before.lines().collect::<BTreeSet<_>>(), tasks);
        assert_eq!(starts(), before);
        eprintln!(
            "matrix handoff verified 1000 samples from {count} workers, 0 duplicate starts in {:.2}s",
            started.elapsed().as_secs_f64()
        );
        return;
    }
    assert_eq!(pages[2]["summary"]["valid"], 6);
    assert_eq!(pages[2]["summary"]["attempts"], 6);
    assert_eq!(pages[3]["verified"], 6);
    assert_eq!(pages[3]["missing"], 0);
    assert_eq!(pages[3]["files"], pages[4]["files"]);
    assert_eq!(pages[3]["files"].as_array().unwrap().len(), 6);
    assert_eq!(before.lines().count(), 6);
    assert_eq!(before.lines().collect::<BTreeSet<_>>().len(), 6);
    let task = pages[3]["files"][0]["task"].as_str().unwrap();
    fs::write(into.join(task).join("value.txt"), "changed").unwrap();
    let checked = session(&owner, true, &[("run_results", json!({"run":"overnight"}))]).remove(0);
    assert_eq!(checked["summary"]["valid"], 6);
    assert_eq!(checked["verified"], 5);
    assert_eq!(checked["missing"], 1);
    assert_eq!(checked["issues"][0]["task"], task);
    // A pipeline with the same name gets a distinct stable reference.
    // Keep this graph pending so paging history has no execution side effect.
    let local = sundancer_beacon::Device::open(&owner.home).unwrap();
    let mut graphs = sundancer_runtime::pipeline::Pipelines::open(&owner.home).unwrap();
    let spec = serde_json::from_value(json!({"id":"overnight","mission":"lab",
        "stages":[{"id":"one","targets":[{"device":workers[0].id,"grant":"bench"}],"args":["1"]}]}))
    .unwrap();
    graphs.create(&local, spec).unwrap();
    let first_page = json(
        &owner.home,
        &["activity", "--history", "--mission", "lab", "--limit", "1"],
    );
    assert_eq!(
        first_page["items"][0]["ref"],
        json!({"kind":"pipeline","id":"overnight"})
    );
    let second_page = session(
        &owner,
        true,
        &[(
            "list_activity",
            json!({"history":true,"mission":"lab","limit":1,"cursor":first_page["next_cursor"]}),
        )],
    )
    .remove(0);
    assert_eq!(second_page["items"][0]["ref"], first["ref"]);
    assert!(second_page["next_cursor"].is_null());
    let until = first_page["items"][0]["created_ms"].as_i64().unwrap();
    let earlier = json(
        &owner.home,
        &[
            "activity",
            "--history",
            "--mission",
            "lab",
            "--until-ms",
            &until.to_string(),
        ],
    );
    assert_eq!(earlier["items"].as_array().unwrap().len(), 1);
    assert_eq!(earlier["items"][0]["ref"], first["ref"]);
    assert_eq!(starts(), before);
}

#[test]
fn detached_matrix_can_be_found_by_a_new_read_only_session() {
    handoff(false, false);
}

#[test]
fn read_only_queries_do_not_take_over_a_stopped_matrix() {
    handoff(true, false);
}

#[test]
#[ignore = "eight isolated workers, 1000 detached matrix samples"]
fn a_new_session_verifies_a_thousand_matrix_samples_across_two_pages() {
    handoff(false, true);
}
