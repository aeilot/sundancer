//! The controller collects results. A consumer must independently receive
//! the exact authorized bytes from the producer, even on the same machine.
use super::*;

fn add(worker: &Device, controller: &Device, name: &str, body: &str, options: &[&str]) -> Value {
    let path = worker.home.join(format!("{name}.sh"));
    fs::write(&path, body).unwrap();
    let mut args = vec![
        "grant",
        "add",
        "--peer",
        &controller.id,
        "--mission",
        "lab",
        "--id",
        name,
        "--script",
        path.to_str().unwrap(),
        "--interpreter",
        "/bin/sh",
        "--timeout",
        "30",
    ];
    args.extend_from_slice(options);
    json(&worker.home, &args)
}

fn remaining(controller: &Device, worker: &Device, grant: &str) -> u64 {
    let list = json(
        &controller.home,
        &["task", "--device", &worker.id, "programs"],
    );
    list["programs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["grant"] == grant)
        .unwrap()["remaining_runs"]
        .as_u64()
        .unwrap()
}

fn plan(source: &Device, dest: &Device, id: &str) -> Value {
    json!({"mission":"lab","id":id,"stages":[
        {"id":"prepare","targets":[{"device":source.id,"grant":"make"}],"expect":["x.txt"]},
        {"id":"compute","targets":[{"device":dest.id,"grant":"square"}],"needs":["prepare"],
            "inputs":[{"from":"prepare","artifact":"x.txt","as":"input.txt"}],"expect":["y.txt"]}
    ]})
}

const MAKE: &str = "echo 12 > \"$SUNDANCER_OUTPUT_DIR/x.txt\"";
const SQUARE: &str = r#"set -eu
file="$SUNDANCER_INPUT_DIR/input.txt"
test -f "$file" && test ! -L "$file"
x=$(cat "$file")
echo "$((x*x))" > "$SUNDANCER_OUTPUT_DIR/y.txt"
echo changed > "$file"
"#;

fn source(mac: &Device, arch: &Device, body: &str, runs: &str) {
    add(
        mac,
        mac,
        "make",
        body,
        &[
            "--output",
            "x.txt",
            "--export",
            &format!("x.txt={}", arch.id),
            "--max-runs",
            runs,
        ],
    );
}
fn consumer(mac: &Device, arch: &Device, limit: u64) {
    add(
        arch,
        mac,
        "square",
        SQUARE,
        &[
            "--input",
            &format!("input.txt={}/make/x.txt/{limit}", mac.id),
            "--output",
            "y.txt",
            "--export",
            &format!("y.txt={}", mac.id),
            "--max-runs",
            "1",
        ],
    );
}

fn pair(root: &Path) -> (Device, Device) {
    let mut mac = Device::new(root, "mac");
    let mut arch = Device::new(root, "arch");
    mac.serve();
    arch.join(&mac);
    arch.serve();
    ok(&mac.home, &strs(&mac.remote(&arch, &["ping"])));
    (mac, arch)
}

#[test]
fn round_trip_binds_only_the_successful_attempt_and_replays_without_spending() {
    let tmp = tempdir().unwrap();
    let (mac, arch) = pair(tmp.path());
    let marker = mac.home.join("first");
    source(
        &mac,
        &arch,
        &format!(
            "if mkdir '{}' 2>/dev/null; then echo 99 > \"$SUNDANCER_OUTPUT_DIR/x.txt\"; exit 7; fi\n{MAKE}",
            marker.display()
        ),
        "2",
    );
    consumer(&mac, &arch, 3);
    add(
        &mac,
        &mac,
        "report",
        r#"set -eu
printf 'square=%s\n' "$(cat "$SUNDANCER_INPUT_DIR/value.txt")" > "$SUNDANCER_OUTPUT_DIR/report.txt"
"#,
        &[
            "--input",
            &format!("value.txt={}/square/y.txt/4", arch.id),
            "--output",
            "report.txt",
            "--max-runs",
            "1",
        ],
    );
    let mut graph = plan(&mac, &arch, "roundtrip");
    graph["stages"][0]["max_attempts"] = json!(2);
    graph["stages"].as_array_mut().unwrap().push(json!({
        "id":"analyze","needs":["compute"],"targets":[{"device":"@local","grant":"report"}],
        "inputs":[{"from":"compute","artifact":"y.txt","as":"value.txt"}],"expect":["report.txt"]
    }));
    let preview = input(&mac, &["pipeline", "preview", "-"], &graph);
    assert_eq!(preview["budget"]["status"], "sufficient", "{preview}");
    assert_eq!(preview["max_agent_calls"], 0);
    assert_eq!(remaining(&mac, &arch, "square"), 1);
    let start = input(&mac, &["pipeline", "start", "-"], &graph);
    let result = finish(&mac, "roundtrip");
    assert_eq!(result["state"], "succeeded", "{result}");
    let attempts = &result["stages"]["prepare"]["attempts"];
    assert_eq!(attempts.as_array().unwrap().len(), 2);
    assert_eq!(attempts[0]["state"], "failed");
    let compute = &result["stages"]["compute"]["attempts"][0];
    let pin = &compute["bound_inputs"][0];
    assert_eq!(pin["task"], attempts[1]["id"]);
    assert_eq!(pin["attempt"], attempts[1]["receipt"]["attempt_id"]);
    assert_eq!(pin["artifact"], attempts[1]["receipt"]["artifacts"][0]);
    assert_eq!(pin, &compute["receipt"]["bound_inputs"][0]);
    assert_eq!(pin["as"], "input.txt");
    let report = json(
        &mac.home,
        &["pipeline", "read", "roundtrip", "analyze", "report.txt"],
    );
    assert_eq!(report["content"], "square=144\n");
    assert_eq!(
        json(
            &mac.home,
            &["pipeline", "read", "roundtrip", "prepare", "x.txt"]
        )["content"],
        "12\n"
    );
    let again = input(&mac, &["pipeline", "start", "-"], &graph);
    assert_eq!(again["job"], start["job"]);
    for (device, grant) in [(&mac, "make"), (&arch, "square"), (&mac, "report")] {
        assert_eq!(remaining(&mac, device, grant), 0);
    }
}

#[test]
fn missing_or_wrong_file_permissions_are_refused_before_any_start() {
    let tmp = tempdir().unwrap();
    let (mac, arch) = pair(tmp.path());
    // A normal result grant only permits the controller to fetch.
    add(
        &mac,
        &mac,
        "make",
        MAKE,
        &["--output", "x.txt", "--max-runs", "1"],
    );
    consumer(&mac, &arch, 3);
    let graph = plan(&mac, &arch, "blocked");
    let preview = input(&mac, &["pipeline", "preview", "-"], &graph);
    assert_eq!(
        preview["budget"]["incompatible"],
        json!(["prepare"]),
        "{preview}"
    );
    assert!(
        !sd(
            &mac.home,
            &["pipeline", "start", "-"],
            Some(&graph.to_string())
        )
        .status
        .success()
    );
    assert_eq!(json(&mac.home, &["pipeline", "list"]), json!([]));
    let mut changed = graph.clone();
    changed["stages"][1]["inputs"][0]["as"] = json!("wrong.txt");
    let preview = input(&mac, &["pipeline", "preview", "-"], &changed);
    assert!(
        preview["budget"]["incompatible"]
            .as_array()
            .unwrap()
            .contains(&json!("compute"))
    );
    for invalid in [
        json!([{"from":"prepare","artifact":"x.txt","as":"../bad"}]),
        json!([{"from":"prepare","artifact":"x.txt","as":"X"},{"from":"prepare","artifact":"x.txt","as":"x"}]),
        json!([{"from":"prepare","artifact":"other.txt","as":"x"}]),
        json!([{"from":"compute","artifact":"y.txt","as":"x"}]),
    ] {
        changed["stages"][1]["inputs"] = invalid;
        assert!(
            !sd(
                &mac.home,
                &["pipeline", "preview", "-"],
                Some(&changed.to_string())
            )
            .status
            .success()
        );
    }
    changed = graph;
    changed["stages"][1]["needs"] = json!([]);
    assert!(
        !sd(
            &mac.home,
            &["pipeline", "preview", "-"],
            Some(&changed.to_string())
        )
        .status
        .success()
    );
    assert!(
        !sd(
            &mac.home,
            &[
                "task",
                "--device",
                &arch.id,
                "start",
                "--mission",
                "lab",
                "--grant",
                "square",
                "--id",
                "bypass"
            ],
            None
        )
        .status
        .success()
    );
    assert_eq!(remaining(&mac, &mac, "make"), 1);
    assert_eq!(remaining(&mac, &arch, "square"), 1);
}

#[test]
fn limit_failure_does_not_consume_a_consumer_attempt() {
    let tmp = tempdir().unwrap();
    let (mac, arch) = pair(tmp.path());
    source(&mac, &arch, MAKE, "1");
    consumer(&mac, &arch, 2);
    let graph = plan(&mac, &arch, "oversize");
    input(&mac, &["pipeline", "start", "-"], &graph);
    let result = finish(&mac, "oversize");
    assert_eq!(result["state"], "needs_review", "{result}");
    assert_eq!(result["stages"]["prepare"]["state"], "succeeded");
    assert!(
        result["stages"]["compute"]["reason"]
            .as_str()
            .unwrap()
            .contains("byte limit")
    );
    assert_eq!(remaining(&mac, &mac, "make"), 0);
    assert_eq!(remaining(&mac, &arch, "square"), 1);
    assert!(ok(&arch.home, &["job", "list"]).is_empty());
}

#[test]
fn local_edges_use_the_same_grants_and_private_copies() {
    let tmp = tempdir().unwrap();
    let mut mac = Device::new(tmp.path(), "local");
    mac.serve();
    source(&mac, &mac, MAKE, "1");
    consumer(&mac, &mac, 3);
    input(
        &mac,
        &["pipeline", "start", "-"],
        &plan(&mac, &mac, "local"),
    );
    let result = finish(&mac, "local");
    assert_eq!(result["state"], "succeeded", "{result}");
    assert_eq!(
        json(
            &mac.home,
            &["pipeline", "read", "local", "compute", "y.txt"]
        )["content"],
        "144\n"
    );
    assert_eq!(
        json(
            &mac.home,
            &["pipeline", "read", "local", "prepare", "x.txt"]
        )["content"],
        "12\n"
    );
}

struct Paused {
    _tmp: tempfile::TempDir,
    mac: Device,
    arch: Device,
    transfer: PathBuf,
    controller_copy: PathBuf,
    source_file: PathBuf,
    assigned: Value,
}

impl Paused {
    // The first outbound route works. The consumer cannot yet reach the
    // producer directly. No timing dependency on how fast loopback copies.
    fn begin() -> Self {
        let tmp = tempdir().unwrap();
        let mut mac = Device::new(tmp.path(), "controller");
        let mut arch = Device::new(tmp.path(), "worker");
        arch.serve();
        mac.join(&arch);
        mac.serve();
        source(&mac, &arch, MAKE, "1");
        consumer(&mac, &arch, 3);
        let graph = plan(&mac, &arch, "paused");
        let start = input(&mac, &["pipeline", "start", "-"], &graph);
        let record = wait(&mac, "paused", |p| {
            p["stages"]["compute"]["reason"]
                .as_str()
                .is_some_and(|s| s.contains("original worker"))
        });
        let job = start["job"].as_str().unwrap();
        ok(&mac.home, &["job", "cancel", job]);
        ok(&mac.home, &["job", "wait", job]);
        let assigned = record["stages"]["compute"]["attempts"][0].clone();
        assert_eq!(assigned["state"], "dispatching");
        assert_eq!(remaining(&mac, &arch, "square"), 1);
        let from = &record["stages"]["prepare"]["attempts"][0];
        let source_job = sundancer_runtime::Ledger::job_id(
            &mac.id,
            "lab",
            from["receipt"]["attempt_id"].as_str().unwrap(),
        );
        let dest_job = sundancer_runtime::Ledger::job_id(
            &mac.id,
            "lab",
            &format!("direct-{}-1", assigned["id"].as_str().unwrap()),
        );
        let transfer = arch
            .home
            .join("runtime/attempts")
            .join(dest_job)
            .join("incoming");
        let source_file = mac
            .home
            .join("runtime/attempts")
            .join(source_job)
            .join("out/x.txt");
        let controller_copy = mac
            .home
            .join("runtime/pipelines")
            .join(from["id"].as_str().unwrap())
            .join("x.txt");
        assert!(transfer.join(".binding.json").is_file());
        assert_eq!(fs::read_to_string(&source_file).unwrap(), "12\n");
        assert_eq!(fs::read_to_string(&controller_copy).unwrap(), "12\n");
        arch.stop();
        Self {
            _tmp: tmp,
            mac,
            arch,
            transfer,
            controller_copy,
            source_file,
            assigned,
        }
    }

    fn resume(&mut self, expected: &str) -> Value {
        self.arch.serve();
        ok(
            &self.arch.home,
            &strs(&self.arch.remote(&self.mac, &["ping"])),
        );
        json(&self.mac.home, &["pipeline", "resume", "paused"]);
        let result = finish(&self.mac, "paused");
        assert_eq!(result["state"], expected, "{result}");
        assert_eq!(
            result["stages"]["prepare"]["attempts"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        let attempts = result["stages"]["compute"]["attempts"].as_array().unwrap();
        assert_eq!(attempts.len(), 1);
        assert_eq!(attempts[0]["id"], self.assigned["id"]);
        assert_eq!(attempts[0]["bound_inputs"], self.assigned["bound_inputs"]);
        assert_eq!(
            remaining(&self.mac, &self.arch, "square"),
            u64::from(expected != "succeeded")
        );
        if expected != "succeeded" {
            assert!(ok(&self.arch.home, &["job", "list"]).is_empty());
        }
        result
    }
}

#[test]
fn a_partial_download_resumes_on_the_same_consumer_after_both_restart() {
    let mut run = Paused::begin();
    // Model a one-byte prefix left by a previous interrupted stream.
    fs::write(run.transfer.join(".input.txt.part"), "1").unwrap();
    run.resume("succeeded");
    assert_eq!(
        fs::read_to_string(run.transfer.join("input.txt")).unwrap(),
        "12\n"
    );
    assert!(!run.transfer.join(".input.txt.part").exists());
    assert_eq!(remaining(&run.mac, &run.mac, "make"), 0);
}

#[test]
fn revocation_blocks_a_complete_cache_hit_without_spending() {
    let mut run = Paused::begin();
    fs::copy(&run.controller_copy, run.transfer.join("input.txt")).unwrap();
    ok(&run.mac.home, &["grant", "revoke", "make"]);
    let result = run.resume("needs_review");
    assert!(
        result["stages"]["compute"]["reason"]
            .as_str()
            .unwrap()
            .contains("input refused")
    );
}

#[test]
fn neither_controller_nor_origin_may_substitute_same_length_bytes() {
    for producer in [false, true] {
        let mut run = Paused::begin();
        let path = if producer {
            &run.source_file
        } else {
            &run.controller_copy
        }
        .clone();
        fs::write(&path, "42\n").unwrap();
        let result = run.resume("needs_review");
        assert!(
            result["stages"]["compute"]["reason"]
                .as_str()
                .unwrap()
                .contains("changed")
        );
        assert!(!run.transfer.join("input.txt").exists());
        assert_eq!(remaining(&run.mac, &run.mac, "make"), 0);
        ok(
            &run.mac.home,
            &["job", "wait", result["job"].as_str().unwrap()],
        );
        fs::write(&path, "12\n").unwrap();
        let repaired = run.resume("succeeded");
        assert_eq!(
            repaired["stages"]["compute"]["attempts"][0]["receipt"]["verified"],
            true
        );
        assert_eq!(remaining(&run.mac, &run.mac, "make"), 0);
    }
}

#[test]
fn links_in_the_receiver_cache_cannot_replace_approved_bytes() {
    for hard in [false, true] {
        let mut run = Paused::begin();
        let path = run.transfer.join("input.txt");
        if hard {
            fs::hard_link(&run.source_file, &path).unwrap();
        } else {
            std::os::unix::fs::symlink(&run.source_file, &path).unwrap();
        }
        run.resume("needs_review");
        assert_eq!(fs::read_to_string(&run.source_file).unwrap(), "12\n");
    }
}

#[test]
fn a_verified_complete_file_is_reused_but_the_consumer_edits_its_own_copy() {
    let mut run = Paused::begin();
    let path = run.transfer.join("input.txt");
    fs::copy(&run.source_file, &path).unwrap();
    use std::os::unix::fs::MetadataExt;
    let before = fs::metadata(&path).unwrap().ino();
    run.resume("succeeded");
    assert_eq!(fs::metadata(&path).unwrap().ino(), before);
    assert_eq!(fs::read_to_string(path).unwrap(), "12\n");
}

#[test]
fn a_snapshot_can_supply_the_script_but_cannot_shadow_a_bound_input() {
    let tmp = tempdir().unwrap();
    let mut d = Device::new(tmp.path(), "local");
    d.serve();
    source(&d, &d, MAKE, "1");
    let body = d.home.join("consumer.sh");
    fs::write(&body, SQUARE).unwrap();
    let id = json(
        &d.home,
        &[
            "snapshot",
            "create",
            "--file",
            &format!("run.sh={}", body.display()),
        ],
    );
    let args = |alias: &str, grant: &str| {
        sd(
            &d.home,
            &[
                "grant",
                "add",
                "--peer",
                &d.id,
                "--mission",
                "lab",
                "--id",
                grant,
                "--snapshot",
                id["id"].as_str().unwrap(),
                "--run",
                "run.sh",
                "--interpreter",
                "/bin/sh",
                "--input",
                &format!("{alias}=@local/make/x.txt/3"),
                "--output",
                "y.txt",
                "--max-runs",
                "1",
            ],
            None,
        )
    };
    for alias in ["run.sh", "RUN.SH", "../x", ".hidden"] {
        let rejected = args(alias, "bad");
        assert!(!rejected.status.success(), "{alias}");
    }
    let allowed = args("input.txt", "square");
    assert!(
        allowed.status.success(),
        "{}",
        String::from_utf8_lossy(&allowed.stderr)
    );
    let mut graph = plan(&d, &d, "snapshot");
    graph["stages"][1]["requires"] = json!({"snapshot":id["id"]});
    input(&d, &["pipeline", "start", "-"], &graph);
    let record = finish(&d, "snapshot");
    assert_eq!(record["state"], "succeeded", "{record}");
    assert_eq!(
        json(
            &d.home,
            &["pipeline", "read", "snapshot", "compute", "y.txt"]
        )["content"],
        "144\n"
    );
}

#[test]
fn an_expired_export_blocks_a_resumed_transfer_without_spending() {
    let mut run = Paused::begin();
    fs::write(run.transfer.join(".input.txt.part"), "1").unwrap();
    // Move only this fixture's expiration into the past, without making
    // the outcome depend on how quickly a CI machine can start a node.
    let db = rusqlite::Connection::open(run.mac.home.join("runtime/runtime.db")).unwrap();
    assert_eq!(
        db.execute(
            "UPDATE grants SET expires_ms=created_ms WHERE id='make'",
            []
        )
        .unwrap(),
        1
    );
    drop(db);
    let result = run.resume("needs_review");
    assert!(
        result["stages"]["compute"]["reason"]
            .as_str()
            .unwrap()
            .contains("expired")
    );
    assert!(!run.transfer.join("input.txt").exists());
}

#[test]
fn the_packaged_round_trip_calculates_a_checked_total() {
    let temp = tempdir().unwrap();
    let (mac, arch) = pair(temp.path());
    fs::write(
        mac.home.join("runtime/names.json"),
        json!({(arch.id.clone()):"arch"}).to_string(),
    )
    .unwrap();
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let path = assets.join("file-flow.sh").canonicalize().unwrap();
    let grant = |worker: &Device, id: &str, arg: &str, scope: &[&str]| {
        let mut args = vec![
            "grant",
            "add",
            "--mission",
            "files",
            "--peer",
            &mac.id,
            "--id",
            id,
            "--script",
            path.to_str().unwrap(),
            "--interpreter",
            "/bin/sh",
            "--arg",
            arg,
            "--max-runs",
            "1",
            "--timeout",
            "30",
        ];
        args.extend(scope);
        ok(&worker.home, &args);
    };
    grant(
        &mac,
        "prepare",
        "prepare",
        &[
            "--output",
            "numbers.txt",
            "--export",
            &format!("numbers.txt={}", arch.id),
        ],
    );
    grant(
        &mac,
        "report",
        "report",
        &[
            "--input",
            &format!("values.txt={}/square/squares.txt/1024", arch.id),
            "--output",
            "report.txt",
        ],
    );
    grant(
        &arch,
        "square",
        "square",
        &[
            "--input",
            &format!("source.txt={}/prepare/numbers.txt/1024", mac.id),
            "--output",
            "squares.txt",
            "--export",
            &format!("squares.txt={}", mac.id),
        ],
    );
    let spec = assets.join("file-flow.json");
    let path = spec.to_str().unwrap();
    let preview = json(&mac.home, &["pipeline", "preview", path]);
    assert_eq!(preview["budget"]["status"], "sufficient", "{preview}");
    ok(&mac.home, &["pipeline", "start", path]);
    let result = finish(&mac, "first-flow");
    assert_eq!(result["state"], "succeeded", "{result}");
    let file = json(
        &mac.home,
        &["pipeline", "read", "first-flow", "report", "report.txt"],
    );
    assert_eq!(file["content"], "squares = 50\n");
}

#[test]
fn cancelling_before_admission_survives_restart_and_late_delivery() {
    let mut run = Paused::begin();
    let body: Value =
        serde_json::from_slice(&fs::read(run.transfer.join(".binding.json")).unwrap()).unwrap();
    run.arch.serve();
    let ctl = &run.mac;
    ok(&ctl.home, &["pipeline", "cancel", "paused"]);
    let result = finish(ctl, "paused");
    assert_eq!(result["state"], "cancelled", "{result}");
    assert!(run.transfer.join(".cancelled").is_file());
    assert_eq!(remaining(ctl, &run.arch, "square"), 1);
    run.arch.stop();
    run.arch.serve();
    ok(&run.arch.home, &strs(&run.arch.remote(ctl, &["ping"])));
    let sender = sundancer_beacon::Device::open(&ctl.home).unwrap();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let dial = sundancer_beacon::Dial {
            no_mdns: true,
            ..Default::default()
        };
        let session = dial
            .node(&sender, run.arch.id.parse().unwrap())
            .await
            .unwrap();
        let error = session.call("task.with-inputs", body).await.unwrap_err();
        assert_eq!(
            error
                .downcast_ref::<sundancer_beacon::wire::Failure>()
                .unwrap()
                .code,
            "DENIED"
        );
        session.close().await;
    });
    assert_eq!(remaining(ctl, &run.arch, "square"), 1);
    assert!(ok(&run.arch.home, &["job", "list"]).is_empty());
}
