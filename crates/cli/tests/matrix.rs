// M3 acceptance: one snapshot, many directions, data stays where it is,
// one failure retried, and exactly one valid result per sample.
mod common;
use common::*;
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tempfile::tempdir;

fn dir_bytes(path: &Path) -> u64 {
    let mut total = 0;
    for entry in fs::read_dir(path).unwrap() {
        let entry = entry.unwrap();
        let meta = entry.metadata().unwrap();
        total += if meta.is_dir() {
            dir_bytes(&entry.path())
        } else {
            meta.len()
        };
    }
    total
}

fn job_count(dev: &Device) -> usize {
    json(&dev.home, &["job", "list", "--json"])
        .as_array()
        .unwrap()
        .len()
}

#[test]
fn hundred_samples_from_one_snapshot_survive_a_failure_and_a_controller_crash() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let mut ctl = Device::new(root, "ctl");
    let mut arch = Device::new(root, "arch");
    let mut mac = Device::new(root, "mac");
    ctl.serve();
    arch.join(&ctl);
    mac.join(&ctl);
    arch.serve();
    mac.serve();

    let markers = root.join("markers");
    fs::create_dir(&markers).unwrap();
    let src = root.join("src");
    fs::create_dir_all(src.join("conf")).unwrap();
    // c007-r3 fails exactly once, whichever device runs it.
    fs::write(
        src.join("bench.sh"),
        format!(
            r#"set -eu
if [ "$SUNDANCER_TASK_ID" = c007-r3 ] && mkdir {markers}/failed-once 2>/dev/null; then
    echo injected >&2; exit 3
fi
test "$(cat data/VERSION)" = v3
scale=$(head -n 1 conf/scale.txt)
echo changed-by-$SUNDANCER_TASK_ID >> conf/scale.txt
printf 'task,batch,ctx,value\n%s,%s,%s,%s\n' "$SUNDANCER_TASK_ID" "$1" "$2" $(($1 * $2 * scale)) \
    > "$SUNDANCER_OUTPUT_DIR/result.csv"
"#,
            markers = markers.display()
        ),
    )
    .unwrap();
    fs::write(src.join("conf/scale.txt"), "3\n").unwrap();

    // Each worker has its own copy of a dataset that must not move.
    let mut snapshots = Vec::new();
    for dev in [&arch, &mac] {
        let data = dev.home.with_extension("data");
        fs::create_dir(&data).unwrap();
        fs::write(data.join("VERSION"), "v3").unwrap();
        fs::write(data.join("blob"), vec![1u8; 2 << 20]).unwrap();
        let bench = format!("bench.sh={}", src.join("bench.sh").display());
        let conf = format!("conf={}", src.join("conf").display());
        let external = format!("data={}", data.display());
        let snap = json(
            &dev.home,
            &[
                "snapshot",
                "create",
                "--name",
                "baseline",
                "--file",
                &bench,
                "--file",
                &conf,
                "--external",
                &external,
                "--data-version",
                "data=v3",
            ],
        );
        snapshots.push(snap);
        ok(
            &dev.home,
            &[
                "grant",
                "add",
                "--id",
                "g3",
                "--peer",
                &ctl.id,
                "--mission",
                "m3",
                "--snapshot",
                "baseline",
                "--run",
                "bench.sh",
                "--interpreter",
                "/bin/sh",
                "--arg",
                "1,2,4,8,16",
                "--arg",
                "128,256,512,1024",
                "--timeout",
                "30",
            ],
        );
    }
    // Editing the sources after the snapshot changes nothing that runs.
    fs::write(src.join("conf/scale.txt"), "1000\n").unwrap();

    let results = root.join("results");
    let arch_target = format!("{}:g3", arch.id);
    let mac_target = format!("{}:g3", mac.id);
    let arch_route = format!("{}={}", arch.id, arch.addr);
    let mac_route = format!("{}={}", mac.id, mac.addr);
    let into = results.to_str().unwrap().to_owned();
    let args: Vec<&str> = vec![
        "matrix",
        "run",
        "--id",
        "bench",
        "--mission",
        "m3",
        "--param",
        "batch=1,2,4,8,16",
        "--param",
        "ctx=128,256,512,1024",
        "--repeats",
        "5",
        "--expect",
        "result.csv",
        "--target",
        &arch_target,
        "--target",
        &mac_target,
        "--route",
        &arch_route,
        "--route",
        &mac_route,
        "--concurrency",
        "8",
        "--into",
        &into,
        "--no-mdns",
    ];

    // Kill the controller mid-run, then resume with the same command.
    let mut first = Command::new(env!("CARGO_BIN_EXE_sundancer"))
        .env("SUNDANCER_HOME", &ctl.home)
        .args(&args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let until = Instant::now() + Duration::from_secs(30);
    while results.read_dir().map_or(0, |d| d.count()) < 15 {
        assert!(Instant::now() < until, "matrix made no progress");
        thread::sleep(Duration::from_millis(50));
    }
    first.kill().unwrap();
    first.wait().unwrap();
    let partial = json(&ctl.home, &["matrix", "status", "bench"]);
    assert!(partial["valid"].as_u64().unwrap() < 100, "{partial}");

    let summary = json(&ctl.home, &args);
    assert_eq!(summary["tasks"], 100, "{summary}");
    assert_eq!(summary["valid"], 100, "{summary}");
    assert_eq!(summary["attempts"], 101, "{summary}");
    assert_eq!(summary["retried"], 1, "{summary}");
    // 101 executions in total on the workers: nothing ran twice after the crash.
    assert_eq!(job_count(&arch) + job_count(&mac), 101);
    assert!(job_count(&arch) > 0 && job_count(&mac) > 0);

    // One verified result per sample, computed from the snapshot's scale (3).
    let mut rows = 0;
    for entry in fs::read_dir(&results).unwrap() {
        let entry = entry.unwrap();
        if !entry.file_type().unwrap().is_dir() {
            continue;
        }
        let task = entry.file_name().into_string().unwrap();
        let csv = fs::read_to_string(entry.path().join("result.csv")).unwrap();
        let line = csv.lines().nth(1).unwrap();
        let f: Vec<&str> = line.split(',').collect();
        assert_eq!(f[0], task);
        let (b, c, v): (u64, u64, u64) = (
            f[1].parse().unwrap(),
            f[2].parse().unwrap(),
            f[3].parse().unwrap(),
        );
        assert_eq!(v, b * c * 3, "{task}");
        rows += 1;
    }
    assert_eq!(rows, 100);
    let table: Value =
        serde_json::from_str(&fs::read_to_string(results.join("summary.json")).unwrap()).unwrap();
    let retried: Vec<&Value> = table["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["attempts"].as_array().unwrap().len() > 1)
        .collect();
    assert_eq!(retried.len(), 1);
    assert_eq!(retried[0]["task"], "c007-r3");
    assert_eq!(retried[0]["attempts"][0]["state"], "failed");
    assert_eq!(retried[0]["attempts"][1]["state"], "valid");

    // The dataset was never copied into a snapshot, a task view or a result.
    for dev in [&arch, &mac] {
        assert!(dir_bytes(&dev.home.join("strata")) < 64 * 1024);
        assert!(dir_bytes(&dev.home.join("runtime")) < 2 << 20);
    }
    assert!(dir_bytes(&results) < 1 << 20);
    // Each task wrote into its own view; the snapshot itself is unchanged.
    let again = json(&arch.home, &["snapshot", "show", "baseline"]);
    assert_eq!(again, snapshots[0]);

    // Resuming a finished run does nothing more.
    let rerun = json(&ctl.home, &args);
    assert_eq!(rerun["attempts"], 101);
    assert_eq!(job_count(&arch) + job_count(&mac), 101);
}

#[test]
fn waiting_work_starts_by_priority_without_stopping_running_jobs() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let mut ctl = Device::new(root, "ctl");
    let mut arch = Device::new(root, "arch");
    ctl.serve();
    arch.join(&ctl);
    arch.serve_with(&["--slots", "gpu=1"]);
    let gate = root.join("gate");
    let log = root.join("started.log");
    fs::create_dir(&gate).unwrap();
    let script = root.join("gate.sh");
    fs::write(
        &script,
        format!(
            "echo $1 >> {log}\nwhile [ ! -e {gate}/$1 ]; do sleep 0.05; done\n",
            log = log.display(),
            gate = gate.display()
        ),
    )
    .unwrap();
    let path = script.to_str().unwrap();
    for (id, pool) in [("g-gpu", "gpu"), ("g-gpu2", "gpu"), ("g-cpu", "cpu")] {
        ok(
            &arch.home,
            &[
                "grant",
                "add",
                "--id",
                id,
                "--peer",
                &ctl.id,
                "--mission",
                "m1",
                "--script",
                path,
                "--interpreter",
                "/bin/sh",
                "--arg",
                "a,b,c,d,e,f",
                "--pool",
                pool,
            ],
        );
    }
    let submit = |attempt: &str, grant: &str, priority: &str| -> Value {
        let a = [
            "submit",
            "--mission",
            "m1",
            "--task",
            attempt,
            "--attempt",
            attempt,
            "--grant",
            grant,
            "--priority",
            priority,
            "--",
            attempt,
        ];
        json(&ctl.home, &strs(&ctl.remote(&arch, &a)))
    };
    let status = |attempt: &str| -> Value {
        let a = ["status", "--mission", "m1", "--attempt", attempt];
        json(&ctl.home, &strs(&ctl.remote(&arch, &a)))
    };
    let started = || -> Vec<String> {
        fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    };
    let wait_for = |what: &dyn Fn() -> bool| {
        let until = Instant::now() + Duration::from_secs(10);
        while !what() {
            assert!(Instant::now() < until);
            thread::sleep(Duration::from_millis(50));
        }
    };

    assert!(matches!(
        submit("a", "g-gpu", "0")["state"].as_str(),
        Some("starting" | "running")
    ));
    assert_eq!(submit("b", "g-gpu", "0")["state"], "queued");
    assert_eq!(submit("c", "g-gpu", "5")["state"], "queued");
    assert_eq!(submit("e", "g-gpu", "1")["state"], "queued");
    assert_eq!(submit("f", "g-gpu2", "0")["state"], "queued");
    // Another pool is not blocked by the full one.
    assert!(matches!(
        submit("d", "g-cpu", "0")["state"].as_str(),
        Some("starting" | "running")
    ));
    // Replaying with a higher priority reorders waiting work only.
    assert_eq!(submit("b", "g-gpu", "9")["priority"], 9);
    let cancel = ["cancel", "--mission", "m1", "--attempt", "e"];
    assert_eq!(
        json(&ctl.home, &strs(&ctl.remote(&arch, &cancel)))["state"],
        "cancelled"
    );
    ok(&arch.home, &["grant", "revoke", "g-gpu2"]);
    wait_for(&|| started().len() == 2);
    thread::sleep(Duration::from_millis(600));
    assert_eq!(started().len(), 2, "a queued job started early");

    for (release, next) in [("a", "b"), ("b", "c")] {
        fs::write(gate.join(release), "").unwrap();
        wait_for(&|| started().last().map(String::as_str) == Some(next));
        assert_eq!(status(release)["state"], "succeeded");
    }
    fs::write(gate.join("c"), "").unwrap();
    fs::write(gate.join("d"), "").unwrap();
    // f's grant was revoked while it waited: checked again at launch, never run.
    wait_for(&|| status("c")["state"] == "succeeded");
    thread::sleep(Duration::from_millis(600));
    let order: Vec<String> = started().into_iter().filter(|s| s != "d").collect();
    assert_eq!(order, ["a", "b", "c"]);
    // Every job ran to completion; none was signalled to make room.
    for id in ["a", "b", "c"] {
        let s = status(id);
        assert_eq!(s["exit_code"], 0, "{s}");
        assert_eq!(s["signal"], Value::Null);
    }
    let jobs = json(&arch.home, &["job", "list", "--json"]);
    assert_eq!(jobs.as_array().unwrap().len(), 4);
}
