mod common;
use common::*;
use std::{
    fs,
    os::unix::fs::{MetadataExt, symlink},
};

#[test]
fn support_report_is_local_redacted_and_never_overwrites() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("private-home");
    let empty = json(&home, &["diagnostics"]);
    assert_eq!(empty["schema"], "sundancer.diagnostics.v1");
    assert_eq!(empty["storage"]["files"], 0);
    assert!(!home.exists());
    let id = ok(&home, &["node", "id"]);
    let path = home.join("results/secret-run");
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("token"), b"DO_NOT_SHARE").unwrap();
    fs::hard_link(path.join("token"), path.join("duplicate")).unwrap();
    fs::write(dir.path().join("external"), b"external").unwrap();
    symlink(dir.path(), path.join("link")).unwrap();
    fs::create_dir_all(home.join("runtime")).unwrap();
    fs::write(home.join("runtime/runs.db"), b"corrupt-DO_NOT_SHARE").unwrap();
    let dest = dir.path().join("report.json");
    let args = ["diagnostics", "--save", dest.to_str().unwrap()];
    let report = json(&home, &args);
    assert_eq!(report["storage"]["results_bytes"], 12);
    assert_eq!(report["storage"]["skipped"], 1);
    assert!(report["matrix"].is_null());
    assert_eq!(report["unavailable"][0], "matrix");
    let text = fs::read_to_string(&dest).unwrap();
    for secret in [
        id.as_str(),
        "DO_NOT_SHARE",
        "secret-run",
        "token",
        "private-home",
        "external",
    ] {
        assert!(!text.contains(secret));
    }
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&text).unwrap(),
        report
    );
    assert_eq!(dest.metadata().unwrap().mode() & 0o777, 0o600);
    fs::write(&dest, "preserve").unwrap();
    assert!(!sd(&home, &args, None).status.success());
    assert_eq!(fs::read_to_string(&dest).unwrap(), "preserve");
    let bad = dir.path().join("bad");
    symlink(&home, &bad).unwrap();
    let report = json(&bad, &["diagnostics"]);
    assert_eq!(report["storage"]["files"], 0);
    assert_eq!(report["storage"]["partial"], true);
    // A system-level alias above the home (e.g. macOS /var) is valid.
    let alias = dir.path().join("alias");
    symlink(dir.path(), &alias).unwrap();
    let original = json(&home, &["diagnostics"]);
    let report = json(&alias.join("private-home"), &["diagnostics"]);
    assert_eq!(report, original);
    assert!(report["jobs"].is_object());
}
