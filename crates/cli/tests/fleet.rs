// Real processes and real QUIC on loopback. Each device has its own home.
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
};
use tempfile::tempdir;

fn sd(home: &Path, args: &[&str], stdin: Option<&str>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sundancer"))
        .env("SUNDANCER_HOME", home)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    if let Some(text) = stdin {
        pipe.write_all(text.as_bytes()).unwrap();
    }
    drop(pipe);
    child.wait_with_output().unwrap()
}

fn ok(home: &Path, args: &[&str]) -> String {
    let out = sd(home, args, None);
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn json(home: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&ok(home, args)).unwrap()
}

/// Run and expect a refusal carrying `code`.
fn refused(home: &Path, args: &[&str], code: &str) {
    let out = sd(home, args, None);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && err.contains(code),
        "{args:?}: {err}"
    );
}

struct Device {
    home: PathBuf,
    id: String,
    serve: Option<Child>,
    addr: String,
}

impl Device {
    fn new(root: &Path, name: &str) -> Self {
        let home = root.join(name);
        let id = ok(&home, &["node", "id"]);
        Self {
            home,
            id,
            serve: None,
            addr: String::new(),
        }
    }

    fn serve(&mut self) {
        self.stop();
        let mut child = Command::new(env!("CARGO_BIN_EXE_sundancer"))
            .env("SUNDANCER_HOME", &self.home)
            .args(["node", "serve", "--bind", "127.0.0.1:0", "--no-mdns"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let info: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(info["endpoint"], self.id.as_str());
        self.addr = info["addresses"][0].as_str().unwrap().to_owned();
        self.serve = Some(child);
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.serve.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// `remote --to <peer>` from this device, routed to the peer's listener.
    fn remote(&self, peer: &Device, args: &[&str]) -> Vec<String> {
        let mut v: Vec<String> = ["remote", "--to", &peer.id, "--via", &peer.addr, "--no-mdns"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        v.extend(args.iter().map(|s| s.to_string()));
        v
    }

    fn join(&self, owner: &Device) {
        let invite = ok(&owner.home, &["fleet", "invite", "--for", &self.id]);
        let out = sd(
            &self.home,
            &["fleet", "join", "--via", &owner.addr, "--no-mdns"],
            Some(&invite),
        );
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        // A consumed invitation cannot be replayed.
        let again = sd(
            &self.home,
            &["fleet", "join", "--via", &owner.addr, "--no-mdns"],
            Some(&invite),
        );
        assert!(!again.status.success());
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        self.stop();
    }
}

fn strs(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

fn script() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/squares.sh")
        .canonicalize()
        .unwrap()
        .display()
        .to_string()
}

#[test]
fn paired_devices_run_only_granted_work_once_and_return_verified_results() {
    let temp = tempdir().unwrap();
    let mut ctl = Device::new(temp.path(), "ctl");
    let mut arch = Device::new(temp.path(), "arch");
    let server = Device::new(temp.path(), "server");
    ctl.serve();
    arch.join(&ctl);
    server.join(&ctl);
    let members = json(&ctl.home, &["fleet", "members"]);
    assert_eq!(members["members"].as_object().unwrap().len(), 3);
    arch.serve();

    // Membership alone runs nothing.
    let submit = |attempt: &str, task: &str, grant: &str, arg: &str| {
        let a = [
            "submit",
            "--mission",
            "m1",
            "--task",
            task,
            "--attempt",
            attempt,
            "--grant",
            grant,
            "--",
            arg,
        ];
        a.iter().map(|s| s.to_string()).collect::<Vec<_>>()
    };
    let s = submit("a1", "t-odd", "g1", "odd");
    refused(&ctl.home, &strs(&ctl.remote(&arch, &strs(&s))), "DENIED");
    assert_eq!(ok(&arch.home, &["job", "list"]), "");

    let grant = json(
        &arch.home,
        &[
            "grant",
            "add",
            "--peer",
            &ctl.id,
            "--mission",
            "m1",
            "--script",
            &script(),
            "--interpreter",
            "/bin/sh",
            "--arg",
            "odd,even",
            "--timeout",
            "60",
            "--id",
            "g1",
        ],
    );
    assert_eq!(grant["args"][0]["choice"][1], "even");

    let first: Value =
        serde_json::from_str(&ok(&ctl.home, &strs(&ctl.remote(&arch, &strs(&s))))).unwrap();
    assert!(
        matches!(first["state"].as_str(), Some("starting" | "running")),
        "{first}"
    );
    // A lost reply is recovered by sending the identical request again.
    let replay: Value =
        serde_json::from_str(&ok(&ctl.home, &strs(&ctl.remote(&arch, &strs(&s))))).unwrap();
    assert_eq!(replay["created_ms"], first["created_ms"]);

    // Same attempt with different arguments, values outside the range,
    // another mission and another device are all refused.
    let changed = submit("a1", "t-odd", "g1", "even");
    refused(
        &ctl.home,
        &strs(&ctl.remote(&arch, &strs(&changed))),
        "CONFLICT",
    );
    let outside = submit("a2", "t-x", "g1", "all");
    refused(
        &ctl.home,
        &strs(&ctl.remote(&arch, &strs(&outside))),
        "DENIED",
    );
    let mut other_mission = submit("a3", "t-odd", "g1", "odd");
    other_mission[2] = "m2".into();
    refused(
        &ctl.home,
        &strs(&ctl.remote(&arch, &strs(&other_mission))),
        "DENIED",
    );
    let stolen = submit("a4", "t-odd", "g1", "odd");
    refused(
        &server.home,
        &strs(&server.remote(&arch, &strs(&stolen))),
        "DENIED",
    );
    let peek = ["status", "--mission", "m1", "--attempt", "a1"];
    refused(
        &server.home,
        &strs(&server.remote(&arch, &peek)),
        "NOT_FOUND",
    );

    // The node restarts on a new port while the job runs. The controller
    // reconnects to the new route; the job is neither lost nor repeated.
    arch.stop();
    arch.serve();
    let wait = [
        "wait",
        "--mission",
        "m1",
        "--attempt",
        "a1",
        "--timeout",
        "30",
    ];
    let done = json(&ctl.home, &strs(&ctl.remote(&arch, &wait)));
    assert_eq!(done["state"], "succeeded", "{done}");
    assert_eq!(done["exit_code"], 0);
    assert_eq!(done["progress"]["completed"], 5);
    let jobs = json(&arch.home, &["job", "list", "--json"]);
    assert_eq!(jobs.as_array().unwrap().len(), 1);
    let artifacts = done["artifacts"].as_array().unwrap();
    assert_eq!(artifacts.len(), 1);
    assert_eq!(artifacts[0]["name"], "squares-odd.csv");
    let replay_after = json(&ctl.home, &strs(&ctl.remote(&arch, &strs(&s))));
    assert_eq!(replay_after["state"], "succeeded");

    // Resume from a correct partial file, then reject a corrupted one.
    let expected = "sample,square\n1,1\n3,9\n5,25\n7,49\n9,81\n";
    let into = temp.path().join("results");
    fs::create_dir(&into).unwrap();
    fs::write(into.join(".squares-odd.csv.part"), &expected[..10]).unwrap();
    let fetch_args = ["fetch", "--mission", "m1", "--attempt", "a1", "--into"];
    let mut fetch: Vec<&str> = fetch_args.to_vec();
    let into_arg = into.to_str().unwrap();
    fetch.push(into_arg);
    json(&ctl.home, &strs(&ctl.remote(&arch, &fetch)));
    assert_eq!(
        fs::read_to_string(into.join("squares-odd.csv")).unwrap(),
        expected
    );
    json(&ctl.home, &strs(&ctl.remote(&arch, &fetch)));

    let other = temp.path().join("other");
    fs::create_dir(&other).unwrap();
    fs::write(other.join(".squares-odd.csv.part"), "sample,squarX").unwrap();
    let mut bad: Vec<&str> = fetch_args.to_vec();
    let other_arg = other.to_str().unwrap();
    bad.push(other_arg);
    refused(
        &ctl.home,
        &strs(&ctl.remote(&arch, &bad)),
        "digest mismatch",
    );
    assert!(!other.join(".squares-odd.csv.part").exists());
    json(&ctl.home, &strs(&ctl.remote(&arch, &bad)));
    assert_eq!(
        fs::read_to_string(other.join("squares-odd.csv")).unwrap(),
        expected
    );

    // Revocation stops every operation that depends on the grant.
    ok(&arch.home, &["grant", "revoke", "g1"]);
    refused(&ctl.home, &strs(&ctl.remote(&arch, &peek)), "DENIED");
    refused(&ctl.home, &strs(&ctl.remote(&arch, &strs(&s))), "DENIED");
}

#[test]
fn a_changed_script_needs_a_new_grant_and_removal_revokes_access() {
    let temp = tempdir().unwrap();
    let mut ctl = Device::new(temp.path(), "ctl");
    let mut arch = Device::new(temp.path(), "arch");
    ctl.serve();
    arch.join(&ctl);
    arch.serve();
    let path = temp.path().join("echo.sh");
    fs::write(
        &path,
        "printf approved > \"$SUNDANCER_OUTPUT_DIR/out.txt\"\n",
    )
    .unwrap();
    let script = path.to_str().unwrap();
    ok(
        &arch.home,
        &[
            "grant",
            "add",
            "--peer",
            &ctl.id,
            "--mission",
            "m1",
            "--script",
            script,
            "--interpreter",
            "/bin/sh",
            "--arg",
            "1..3",
            "--id",
            "g1",
        ],
    );
    // Editing the original file after approval does not change what runs.
    fs::write(
        &path,
        "printf replaced > \"$SUNDANCER_OUTPUT_DIR/out.txt\"\n",
    )
    .unwrap();
    let submit = [
        "submit",
        "--mission",
        "m1",
        "--task",
        "t",
        "--attempt",
        "a1",
        "--grant",
        "g1",
        "--",
        "2",
    ];
    ok(&ctl.home, &strs(&ctl.remote(&arch, &submit)));
    let wait = [
        "wait",
        "--mission",
        "m1",
        "--attempt",
        "a1",
        "--timeout",
        "20",
    ];
    let done = json(&ctl.home, &strs(&ctl.remote(&arch, &wait)));
    assert_eq!(done["state"], "succeeded", "{done}");
    let into = temp.path().join("r");
    let into_arg = into.to_str().unwrap();
    let fetch = [
        "fetch",
        "--mission",
        "m1",
        "--attempt",
        "a1",
        "--into",
        into_arg,
    ];
    ok(&ctl.home, &strs(&ctl.remote(&arch, &fetch)));
    assert_eq!(
        fs::read_to_string(into.join("out.txt")).unwrap(),
        "approved"
    );

    // Leading zeros cannot alias an allowed integer.
    let zero = [
        "submit",
        "--mission",
        "m1",
        "--task",
        "t",
        "--attempt",
        "a2",
        "--grant",
        "g1",
        "--",
        "02",
    ];
    refused(&ctl.home, &strs(&ctl.remote(&arch, &zero)), "DENIED");

    // The owner removes a member. Once arch has seen the new signed roster,
    // that member is refused even though its grant is still live.
    let lab = Device::new(temp.path(), "lab");
    lab.join(&ctl);
    ok(&ctl.home, &strs(&ctl.remote(&arch, &["ping"])));
    ok(
        &arch.home,
        &[
            "grant",
            "add",
            "--peer",
            &lab.id,
            "--mission",
            "m1",
            "--script",
            script,
            "--interpreter",
            "/bin/sh",
            "--arg",
            "1..3",
            "--id",
            "g-lab",
        ],
    );
    let lab_submit = [
        "submit",
        "--mission",
        "m1",
        "--task",
        "t",
        "--attempt",
        "b1",
        "--grant",
        "g-lab",
        "--",
        "1",
    ];
    ok(&lab.home, &strs(&lab.remote(&arch, &lab_submit)));
    ok(&ctl.home, &["fleet", "remove", &lab.id]);
    ok(&ctl.home, &strs(&ctl.remote(&arch, &["ping"])));
    let members = json(&arch.home, &["fleet", "members"]);
    assert!(members["members"].get(&lab.id).is_none(), "{members}");
    let status = ["status", "--mission", "m1", "--attempt", "b1"];
    refused(&lab.home, &strs(&lab.remote(&arch, &status)), "DENIED");

    // Rejoining yields a new membership revision; grants issued before the
    // removal stay void until arch's user approves again.
    lab.join(&ctl);
    ok(&ctl.home, &strs(&ctl.remote(&arch, &["ping"])));
    ok(&lab.home, &strs(&lab.remote(&arch, &["ping"])));
    refused(&lab.home, &strs(&lab.remote(&arch, &status)), "DENIED");
}
