use anyhow::Result;
use rusqlite::Connection;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    sync::Barrier,
    thread,
};
use sundancer_ignition::Store;
use tempfile::tempdir;

#[test]
fn concurrent_v1_upgrade_preserves_terminal_jobs_events_and_logs() -> Result<()> {
    let tmp = tempdir()?;
    let root = tmp.path().join("store");
    fs::create_dir(&root)?;
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700))?;
    let path = root.join("state.db");
    let db = Connection::open(&path)?;
    db.execute_batch(include_str!("fixtures/v1.sql"))?;
    db.execute_batch(
        "INSERT INTO jobs(id,fingerprint,state,supervisor_pid,created_ms,updated_ms)
         VALUES ('old','example','starting',42,10,10);
         UPDATE jobs SET state='running',pid=123,updated_ms=11,revision=2 WHERE id='old';
         UPDATE jobs SET state='succeeded',exit_code=0,updated_ms=12,revision=3 WHERE id='old';",
    )?;
    drop(db);
    fs::create_dir_all(root.join("jobs/old"))?;
    for subdir in ["jobs", "jobs/old"] {
        fs::set_permissions(root.join(subdir), fs::Permissions::from_mode(0o700))?;
    }
    fs::write(root.join("jobs/old/stdout.log"), b"legacy")?;
    let barrier = Barrier::new(6);
    thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                barrier.wait();
                let store = Store::open(&root).unwrap();
                let old = store.inspect("old").unwrap();
                assert_eq!(old.exit_code, Some(0));
                assert!(old.metrics.elapsed_ms.is_none());
                assert_eq!(store.events("old").unwrap().len(), 3);
            });
        }
    });
    let store = Store::open(&root)?;
    let mut data = Vec::new();
    store.logs("old", false, &mut data)?;
    assert_eq!(data, b"legacy");
    let db = Connection::open(&path)?;
    let version: i64 = db.query_row("SELECT version FROM ignition_schema", [], |r| r.get(0))?;
    assert_eq!(version, 2);
    assert!(
        db.execute(
            "UPDATE jobs SET state='running',revision=4 WHERE id='old'",
            []
        )
        .is_err()
    );
    assert_eq!(store.events("old")?.len(), 3);
    Ok(())
}

#[test]
fn reconciliation_is_idempotent_for_incomplete_registrations_and_stale_pids() -> Result<()> {
    let tmp = tempdir()?;
    let root = tmp.path().join("store");
    let store = Store::open(&root)?;
    let db = Connection::open(root.join("state.db"))?;
    db.execute_batch(
        "INSERT INTO jobs(id,fingerprint,state,supervisor_pid,created_ms,updated_ms) VALUES
         ('missing','f','starting',1,1,1), ('stale','f','starting',1,2,2);",
    )?;
    // A stored PID can now belong to an unrelated process (here, the test itself).
    db.execute(
        "UPDATE jobs SET state='running',pid=?1,revision=2 WHERE id='stale'",
        [std::process::id()],
    )?;
    assert!(
        db.execute(
            "UPDATE jobs SET state='running',revision=3 WHERE id='stale'",
            []
        )
        .is_err()
    );
    assert!(
        db.execute(
            "UPDATE jobs SET state='succeeded',revision=2 WHERE id='missing'",
            []
        )
        .is_err()
    );
    store.reconcile()?;
    store.reconcile()?;
    assert_eq!(store.events("missing")?.len(), 2);
    assert_eq!(store.events("stale")?.len(), 3);
    assert_eq!(store.wait("missing")?.state, "unknown");
    assert_eq!(store.cancel("stale")?.state, "unknown");
    assert!(!root.join("jobs/stale/cancel").exists());
    Ok(())
}

#[test]
fn unsupported_schema_is_left_untouched() -> Result<()> {
    let tmp = tempdir()?;
    let root = tmp.path().join("store");
    fs::create_dir(&root)?;
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700))?;
    let db = Connection::open(root.join("state.db"))?;
    db.execute_batch(
        "CREATE TABLE ignition_schema(version INTEGER PRIMARY KEY);
         INSERT INTO ignition_schema VALUES (99);",
    )?;
    assert!(Store::open(&root).is_err());
    let count: i64 = db.query_row(
        "SELECT count(*) FROM sqlite_schema WHERE name='jobs'",
        [],
        |r| r.get(0),
    )?;
    assert_eq!(count, 0);
    Ok(())
}

#[test]
fn shared_roots_and_linked_state_files_are_rejected() -> Result<()> {
    let tmp = tempdir()?;
    let root = tmp.path().join("store");
    fs::create_dir(&root)?;
    fs::set_permissions(&root, fs::Permissions::from_mode(0o755))?;
    assert!(Store::open(&root).is_err());
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700))?;
    let other = tmp.path().join("unrelated");
    fs::write(&other, "untouched")?;
    symlink(&other, root.join("state.db"))?;
    assert!(Store::open(&root).is_err());
    assert_eq!(fs::read_to_string(other)?, "untouched");
    Ok(())
}
