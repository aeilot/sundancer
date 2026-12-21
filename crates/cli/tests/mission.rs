// M4 acceptance: Mission assignments go through Raft. Real processes and
// real QUIC on loopback; partitions drop RPCs while every process keeps running.
mod common;
use common::*;
use serde_json::Value;
use std::{
    fs,
    path::Path,
    thread,
    time::{Duration, Instant},
};
use tempfile::tempdir;

fn wait_for(what: &str, mut check: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(20);
    while !check() {
        assert!(Instant::now() < until, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(100));
    }
}

fn status(dev: &Device, mission: &str) -> Value {
    json(&dev.home, &["mission", "status", mission])
}

// A successful create only means a quorum is present. A follower may
// still be waiting for its first membership entry and cannot yet vote.
fn joined(dev: &Device, created: &Value) -> bool {
    let out = sd(&dev.home, &["mission", "status", "m4"], None);
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("NOT_FOUND"), "{err}");
        return false;
    }
    let view: Value = serde_json::from_slice(&out.stdout).unwrap();
    view["voters"] == created["voters"]
        && view["leader"] == created["leader"]
        && view["applied"].is_u64()
}

fn jobs(dev: &Device) -> usize {
    json(&dev.home, &["job", "list", "--json"])
        .as_array()
        .unwrap()
        .len()
}

fn assign(
    dev: &Device,
    attempt: &str,
    device: &Device,
    grant: &str,
    wait: &str,
) -> std::process::Output {
    sd(
        &dev.home,
        &[
            "mission",
            "assign",
            "--mission",
            "m4",
            "--task",
            attempt,
            "--attempt",
            attempt,
            "--device",
            &device.id,
            "--grant",
            grant,
            "--wait",
            wait,
            "--",
            attempt,
        ],
        None,
    )
}

fn committed(dev: &Device, attempt: &str, device: &Device, grant: &str) -> Value {
    let out = assign(dev, attempt, device, grant, "10");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn no_quorum(dev: &Device, attempt: &str, device: &Device, grant: &str) {
    let out = assign(dev, attempt, device, grant, "2");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && err.contains("NO_QUORUM"), "{err}");
}

fn local_outcome(dev: &Device, attempt: &str) -> Value {
    status(dev, "m4")["assignments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["attempt"] == attempt)
        .map(|a| a["local"].clone())
        .unwrap_or(Value::Null)
}

/// A script that logs its start and blocks until `gate/<arg>` exists.
fn gate_script(root: &Path) -> (String, std::path::PathBuf, std::path::PathBuf) {
    let gate = root.join("gate");
    let log = root.join("started.log");
    fs::create_dir_all(&gate).unwrap();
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
    (script.to_str().unwrap().to_owned(), gate, log)
}

fn started(log: &Path) -> Vec<String> {
    fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn grant(worker: &Device, id: &str, peer: &Device, script: &str) {
    ok(
        &worker.home,
        &[
            "grant",
            "add",
            "--id",
            id,
            "--peer",
            &peer.id,
            "--mission",
            "m4",
            "--script",
            script,
            "--interpreter",
            "/bin/sh",
            "--arg",
            "a,b,c,d,x,y",
        ],
    );
}

#[test]
fn two_voters_keep_running_committed_work_but_commit_nothing_new_alone() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let (script, gate, log) = gate_script(root);
    let mut ctl = Device::new(root, "ctl");
    let mut arch = Device::new(root, "arch");
    ctl.serve();
    arch.join(&ctl);
    arch.serve();
    grant(&arch, "g", &ctl, &script);

    let route = format!("{}={}", arch.id, arch.addr);
    let created = json(
        &ctl.home,
        &[
            "mission", "create", "--id", "m4", "--member", &arch.id, "--route", &route,
        ],
    );
    assert_eq!(created["voters"].as_array().unwrap().len(), 2, "{created}");
    assert_eq!(created["leader"], ctl.id.as_str());

    // Committed on both voters before Arch runs anything.
    let a = committed(&ctl, "a", &arch, "g");
    assert_eq!(a["fresh"], true);
    wait_for("a to start", || started(&log) == ["a"]);
    assert_eq!(local_outcome(&arch, "a"), "accepted");

    // Hand leadership to Arch, then take the controller away.
    let handed = json(&ctl.home, &["mission", "handoff", "m4", "--to", &arch.id]);
    assert_eq!(handed["leader"], arch.id.as_str());
    ctl.stop();

    // Work already committed continues and finishes without the controller.
    fs::write(gate.join("a"), "").unwrap();
    wait_for("a to finish", || {
        json(&arch.home, &["job", "list", "--json"])[0]["state"] == "succeeded"
    });
    // One vote of two is not a majority: Arch cannot commit anything new.
    // `b` names a grant Arch never received, so it also shows that a new
    // leader gains no authority from leading.
    no_quorum(&arch, "b", &arch, "g");
    thread::sleep(Duration::from_millis(800));
    assert_eq!(started(&log), ["a"]);
    assert_eq!(
        status(&arch, "m4")["assignments"].as_array().unwrap().len(),
        1
    );

    // When the controller returns, the waiting entry commits; Arch's own
    // policy refuses it because grant g belongs to the controller.
    ctl.serve();
    wait_for("b to commit and be refused", || {
        local_outcome(&arch, "b") == "refused:DENIED"
    });
    assert_eq!(jobs(&arch), 1);

    // The controller's own assignments still run, exactly once.
    committed(&ctl, "c", &arch, "g");
    wait_for("c to start", || started(&log) == ["a", "c"]);
    let again = committed(&ctl, "a", &arch, "g");
    assert_eq!(again["fresh"], false);

    // The worker crashes while c runs and its node restarts: replaying the
    // log and the local ledger yields the same single job.
    arch.stop();
    arch.serve();
    fs::write(gate.join("c"), "").unwrap();
    let ask = ctl.remote(&arch, &["status", "--mission", "m4", "--attempt", "c"]);
    wait_for("c to finish", || {
        json(&ctl.home, &strs(&ask))["state"] == "succeeded"
    });
    thread::sleep(Duration::from_millis(600));
    assert_eq!(jobs(&arch), 2);
    assert_eq!(started(&log), ["a", "c"]);
}

#[test]
fn only_the_majority_side_of_a_partition_commits_and_nothing_runs_twice() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let (script, gate, log) = gate_script(root);
    fs::write(gate.join("x"), "").unwrap();
    fs::write(gate.join("y"), "").unwrap();
    let mut ctl = Device::new(root, "ctl");
    let mut arch = Device::new(root, "arch");
    let mut mac = Device::new(root, "mac");
    let mut server = Device::new(root, "server");
    ctl.serve();
    for d in [&arch, &mac, &server] {
        d.join(&ctl);
    }
    arch.serve();
    mac.serve();
    server.serve();
    grant(&mac, "g-ctl", &ctl, &script);
    grant(&mac, "g-arch", &arch, &script);
    // Arch runs nothing here; it only agrees to vote.
    ok(
        &arch.home,
        &["mission", "allow", "--mission", "m4", "--peer", &ctl.id],
    );

    let ra = format!("{}={}", arch.id, arch.addr);
    let rm = format!("{}={}", mac.id, mac.addr);
    let created = json(
        &ctl.home,
        &[
            "mission", "create", "--id", "m4", "--member", &arch.id, "--member", &mac.id,
            "--route", &ra, "--route", &rm,
        ],
    );
    assert_eq!(created["voters"].as_array().unwrap().len(), 3);
    wait_for("both followers to join before the partition", || {
        joined(&arch, &created) && joined(&mac, &created)
    });
    let term = created["term"].as_u64().unwrap();

    // A fleet member outside the Mission sees nothing of it.
    let peek = server.remote(&arch, &["mission", "m4"]);
    refused(&server.home, &strs(&peek), "DENIED");
    let peek = ctl.remote(&arch, &["mission", "m4"]);
    assert_eq!(json(&ctl.home, &strs(&peek))["mission"], "m4");

    // Cut the controller off from both workers. Every process keeps running.
    ctl.cut_off(&[&arch, &mac]);
    arch.cut_off(&[&ctl]);
    mac.cut_off(&[&ctl]);
    let mut leader = String::new();
    wait_for("the majority to elect a leader", || {
        let s = status(&arch, "m4");
        leader = s["leader"].as_str().unwrap_or("").to_owned();
        s["term"].as_u64().unwrap() > term && (leader == arch.id || leader == mac.id)
    });

    // The minority cannot commit; the majority can.
    no_quorum(&ctl, "x", &mac, "g-ctl");
    committed(&arch, "y", &mac, "g-arch");
    wait_for("y to run on mac", || started(&log) == ["y"]);
    assert_eq!(jobs(&mac), 1);

    // Heal. The controller follows the new leader and drops its stale entry.
    for d in [&ctl, &arch, &mac] {
        d.cut_off(&[]);
    }
    wait_for("the controller to catch up", || {
        let s = status(&ctl, "m4");
        s["leader"] == leader.as_str()
            && s["assignments"]
                .as_array()
                .unwrap()
                .iter()
                .any(|a| a["attempt"] == "y")
    });
    thread::sleep(Duration::from_millis(600));
    assert_eq!(started(&log), ["y"], "a stale request started work");

    // Retrying the old request commits it once; repeating it changes nothing.
    assert_eq!(committed(&ctl, "x", &mac, "g-ctl")["fresh"], true);
    assert_eq!(committed(&ctl, "x", &mac, "g-ctl")["fresh"], false);
    wait_for("x to run on mac", || started(&log) == ["y", "x"]);
    thread::sleep(Duration::from_millis(600));
    assert_eq!(jobs(&mac), 2);

    // Every voter holds the same committed assignments.
    let view = |d: &Device| status(d, "m4")["assignments"].clone();
    wait_for("replicas to agree", || {
        view(&ctl) == view(&arch) && view(&arch).as_array().unwrap().len() == 2
    });
    let on_mac: Vec<Value> = view(&mac)
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            let mut a = a.clone();
            a.as_object_mut().unwrap().remove("local");
            a
        })
        .collect();
    assert_eq!(Value::Array(on_mac), view(&arch));
}

#[test]
fn proposals_are_bound_to_the_sending_voter_and_cannot_bypass_commit() {
    let temp = tempdir().unwrap();
    let (script, gate, log) = gate_script(temp.path());
    let mut ctl = Device::new(temp.path(), "ctl");
    let mut arch = Device::new(temp.path(), "arch");
    ctl.serve();
    arch.join(&ctl);
    arch.serve();
    grant(&arch, "g", &ctl, &script);
    let route = format!("{}={}", arch.id, arch.addr);
    let created = json(
        &ctl.home,
        &[
            "mission", "create", "--id", "m4", "--member", &arch.id, "--route", &route,
        ],
    );
    assert_eq!(created["leader"], ctl.id);
    wait_for("voters", || joined(&arch, &created));
    let raw = ctl.remote(
        &arch,
        &[
            "submit",
            "--mission",
            "m4",
            "--task",
            "x",
            "--attempt",
            "x",
            "--grant",
            "g",
            "--",
            "x",
        ],
    );
    refused(&ctl.home, &strs(&raw), "DENIED");
    refused(
        &ctl.home,
        &[
            "task",
            "--device",
            &arch.id,
            "--via",
            &arch.addr,
            "start",
            "--mission",
            "m4",
            "--grant",
            "g",
            "--id",
            "x",
            "--",
            "x",
        ],
        "replicated mission requires a committed assignment",
    );
    let host = sundancer_beacon::Device::open(&arch.home).unwrap();
    let dial = sundancer_beacon::Dial {
        via: Some(ctl.addr.clone()),
        no_mdns: true,
        ..Default::default()
    };
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let session = dial.node(&host, ctl.id.parse().unwrap()).await.unwrap();
        let fake = serde_json::json!({"mission":"m4","command":{"assign":{
            "task":"x","attempt":"x","grant":"g","device":arch.id,"args":["x"],"by":ctl.id
        }}});
        let err = session.call("mission.propose", fake).await.unwrap_err();
        assert_eq!(err.to_string(), "DENIED");
        session.close().await;
    });
    assert_eq!(jobs(&arch), 0);
    assert!(
        status(&ctl, "m4")["assignments"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    fs::write(gate.join("x"), "").unwrap();
    assert_eq!(committed(&ctl, "x", &arch, "g")["fresh"], true);
    wait_for("authorized work", || started(&log) == ["x"]);
    let changed = assign(&ctl, "x", &arch, "other", "5");
    assert!(
        !changed.status.success() && String::from_utf8_lossy(&changed.stderr).contains("CONFLICT"),
        "{changed:?}"
    );
    assert_eq!(jobs(&arch), 1);
    assert_eq!(
        status(&ctl, "m4")["assignments"].as_array().unwrap().len(),
        1
    );
}
