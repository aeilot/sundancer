//! Transfer only the script and configuration. Each device explicitly
//! picks its own data. A copied snapshot never carries execution rights.
mod common;
use common::*;
use serde_json::json;
use std::fs;
use sundancer_beacon::{Device as Identity, Dial, wire};
use tempfile::tempdir;

#[test]
fn pull_reuses_objects_rebinds_data_and_rechecks_bytes_before_execution() {
    let root = tempdir().unwrap();
    let mut mac = Device::new(root.path(), "mac");
    let mut arch = Device::new(root.path(), "arch");
    let outsider = Device::new(root.path(), "outsider");
    mac.serve();
    arch.join(&mac);
    outsider.join(&mac);
    arch.serve();
    let script = root.path().join("script.sh");
    let config = root.path().join("weights");
    let first = root.path().join("mac-private-dataset");
    let second = root.path().join("arch-private-dataset");
    fs::write(&script,"set -eu\ncmp config duplicate\ntest -L data\ncat data > \"$SUNDANCER_OUTPUT_DIR/result.txt\"\n").unwrap();
    fs::write(&config, vec![1u8; 2 * 1024 * 1024]).unwrap();
    fs::write(&first, "sample-A\n").unwrap();
    fs::write(&second, "different\n").unwrap();
    let source = json(
        &mac.home,
        &[
            "snapshot",
            "create",
            "--name",
            "baseline",
            "--file",
            &format!("run.sh={}", script.display()),
            "--file",
            &format!("config={}", config.display()),
            "--file",
            &format!("duplicate={}", config.display()),
            "--external",
            &format!("data={}", first.display()),
            "--data-version",
            "data=revision1",
            "--verify-external",
        ],
    );
    let info = json(
        &mac.home,
        &["snapshot", "share", "baseline", "--peer", &arch.id],
    );
    assert_eq!(info["objects"], 2);
    let share = info["id"].as_str().unwrap();
    let data = source["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["path"] == "data")
        .unwrap();
    let hidden = data["digest"].as_str().unwrap();
    let host = Identity::open(&arch.home).unwrap();
    let dial = Dial {
        via: Some(mac.addr.clone()),
        no_mdns: true,
        ..Default::default()
    };
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let session = dial.node(&host, mac.id.parse().unwrap()).await.unwrap();
        let manifest = session
            .call("snapshot.manifest", json!({"share_id":share}))
            .await
            .unwrap();
        assert!(!manifest.to_string().contains("mac-private-dataset"));
        assert!(!manifest.to_string().contains("sample-A"));
        assert_eq!(manifest["id"], info["manifest"]);
        let not_a_file = session
            .request(
                wire::ARTIFACT,
                "snapshot.fetch",
                json!({
                    "share_id":share,"offset":0,"digest":hidden
                }),
            )
            .await
            .err()
            .unwrap();
        assert_eq!(not_a_file.to_string(), "NOT_FOUND");
        session.close().await;
    });
    let binding = format!("data={}", second.display());
    let pull = [
        "snapshot",
        "pull",
        "--from",
        &mac.id,
        "--via",
        &mac.addr,
        "--no-mdns",
        "--share",
        share,
        "--name",
        "copy",
        "--external",
        &binding,
    ];
    refused(&outsider.home, &pull, "DENIED");
    refused(&arch.home, &pull[..11], "set --external");
    refused(&arch.home, &pull, "unavailable");
    fs::copy(&first, &second).unwrap();
    let imported = json(&arch.home, &pull);
    assert_eq!(imported["downloaded_objects"], 2);
    assert_eq!(imported["manifest"], info["manifest"]);
    assert_ne!(imported["snapshot"], source["id"]);
    assert_eq!(
        fs::read_dir(arch.home.join("strata/objects"))
            .unwrap()
            .count(),
        2
    );
    let repeat = json(&arch.home, &pull);
    assert_eq!(repeat["downloaded_objects"], 0);
    assert_eq!(repeat["reused_objects"], 2);
    let check = json(&arch.home, &["snapshot", "verify", "copy", "--exact"]);
    assert_eq!(check["verified"], 4);
    assert_eq!(check["exact"], true);
    assert_eq!(check["manifest"], info["manifest"]);
    ok(&mac.home, &["snapshot", "revoke", share]);
    refused(&arch.home, &pull, "DENIED");
    assert_eq!(json(&mac.home, &["snapshot", "shares"])[0]["active"], false);

    let submit = |id: &str| {
        mac.remote(
            &arch,
            &[
                "submit",
                "--mission",
                "test",
                "--grant",
                "g",
                "--task",
                id,
                "--attempt",
                id,
            ],
        )
    };
    refused(&mac.home, &strs(&submit("first")), "DENIED");
    ok(
        &arch.home,
        &[
            "grant",
            "add",
            "--id",
            "g",
            "--peer",
            &mac.id,
            "--mission",
            "test",
            "--snapshot",
            "copy",
            "--run",
            "run.sh",
            "--interpreter",
            "/bin/sh",
            "--output",
            "result.txt",
        ],
    );
    ok(&mac.home, &strs(&submit("first")));
    let wait = |id: &str| {
        mac.remote(
            &arch,
            &[
                "wait",
                "--mission",
                "test",
                "--attempt",
                id,
                "--timeout",
                "8",
            ],
        )
    };
    let first = json(&mac.home, &strs(&wait("first")));
    assert_eq!(first["state"], "succeeded", "{first}");
    assert!(
        first["inputs"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["verified"] == true && i.get("location").is_none())
    );
    fs::write(&second, "sample-B\n").unwrap();
    refused(
        &arch.home,
        &["snapshot", "verify", "copy", "--exact"],
        "unavailable",
    );
    let blocked = json(&mac.home, &strs(&submit("second")));
    assert_eq!(blocked["state"], "blocked", "{blocked}");
    assert_eq!(
        json(&arch.home, &["job", "list", "--json"])
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn a_bad_partial_never_publishes_a_partial_snapshot_and_can_be_retried() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempdir().unwrap();
    let mut sender = Device::new(root.path(), "sender");
    let receiver = Device::new(root.path(), "receiver");
    sender.serve();
    receiver.join(&sender);
    let files = root.path().join("inputs");
    fs::create_dir(&files).unwrap();
    for i in 0..12u8 {
        fs::write(files.join(i.to_string()), vec![i; 8192]).unwrap();
    }
    fs::copy(files.join("0"), files.join("duplicate")).unwrap();
    let source = json(
        &sender.home,
        &[
            "snapshot",
            "create",
            "--name",
            "many",
            "--file",
            &format!("many={}", files.display()),
        ],
    );
    let share = json(
        &sender.home,
        &["snapshot", "share", "many", "--peer", &receiver.id],
    );
    assert_eq!(share["objects"], 12);
    let pull = [
        "snapshot",
        "pull",
        "--from",
        &sender.id,
        "--via",
        &sender.addr,
        "--no-mdns",
        "--name",
        "copy",
        "--share",
        share["id"].as_str().unwrap(),
    ];
    let objects = receiver.home.join("strata/objects");
    fs::create_dir_all(&objects).unwrap();
    let bad = source["entries"][0]["digest"].as_str().unwrap();
    let partial = objects.join(format!(".{bad}.part"));
    fs::write(&partial, b"invalid prefix").unwrap();
    refused(&receiver.home, &pull, "digest mismatch");
    assert!(!partial.exists() && !objects.join(bad).exists());
    let verify = ["snapshot", "verify", "copy", "--exact"];
    refused(&receiver.home, &verify, "unknown snapshot");
    let retry = json(&receiver.home, &pull);
    assert_eq!(
        retry["downloaded_objects"].as_u64().unwrap() + retry["reused_objects"].as_u64().unwrap(),
        12
    );
    assert_eq!(retry["manifest"], share["manifest"]);
    assert_eq!(json(&receiver.home, &verify)["verified"], 13);
    for entry in fs::read_dir(&objects).unwrap() {
        let object = entry.unwrap();
        assert!(!object.file_name().to_string_lossy().ends_with(".part"));
        assert_eq!(
            object.metadata().unwrap().permissions().mode() & 0o777,
            0o400
        );
    }
    assert_eq!(json(&receiver.home, &pull)["reused_objects"], 12);
}
