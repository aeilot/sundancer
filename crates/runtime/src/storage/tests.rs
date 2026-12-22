use super::*;
use rusqlite::Connection;
use std::{fs, os::unix::fs::symlink, time::SystemTime};
use tempfile::tempdir;

fn completed(home: &Path) -> Result<PathBuf> {
    let job = Ledger::job_id("owner", "demo", "first");
    let path = home.join("runtime/attempts").join(&job);
    fs::create_dir_all(path.join("work/sub"))?;
    fs::write(path.join("work/sub/a"), b"cache")?;
    let db = Connection::open(home.join("runtime/runtime.db"))?;
    db.execute_batch(
        "CREATE TABLE attempts(peer,mission,attempt,job,phase,collected);
        CREATE TABLE artifacts(job,size);",
    )?;
    db.execute(
        "INSERT INTO attempts VALUES('owner','demo','first',?1,'finished',1)",
        [&job],
    )?;
    let jobs = Connection::open(home.join("state.db"))?;
    jobs.execute_batch("CREATE TABLE jobs(id,state,updated_ms);")?;
    jobs.execute(
        "INSERT INTO jobs VALUES(?1,'succeeded',?2)",
        rusqlite::params![job, now_ms() - 10 * DAY],
    )?;
    age(&path)?;
    Ok(path)
}

fn age(path: &Path) -> Result<()> {
    for name in ["work/sub/a", "work/sub", "work"] {
        File::open(path.join(name))?
            .set_modified(SystemTime::now() - Duration::from_secs(86400 * 8))?;
    }
    Ok(())
}

#[test]
fn retention_is_opt_in_daily_and_respects_every_file_age() -> Result<()> {
    let root = tempdir()?;
    let home = root.path();
    let path = completed(home)?;
    maintain(home)?;
    assert!(!home.join(POLICY).exists());
    assert!(set_retention(home, Some(0)).is_err());
    assert_eq!(inspect(home, 30, false, None)?.eligible.bytes, 0);
    assert_eq!(inspect(home, 7, false, None)?.eligible.bytes, 5);
    let cache = path.join("work/sub/a");
    fs::write(&cache, b"built")?;
    assert_eq!(prune(home, 7, false, None)?.removed.bytes, 0);
    age(&path)?;
    set_retention(home, Some(7))?;
    let lock = tree::root(home)?;
    lock.try_lock()?;
    assert!(maintain(home).is_err());
    assert!(set_retention(home, None).is_err());
    drop(lock);
    maintain(home)?;
    assert!(!cache.exists());
    let p = policy(home)?;
    assert_eq!(p.last_removed.bytes, 5);
    assert!(p.last_run_ms.is_some());
    fs::create_dir_all(path.join("work/sub"))?;
    fs::write(&cache, b"again")?;
    age(&path)?;
    maintain(home)?;
    assert!(cache.exists());
    set_retention(home, None)?;
    maintain(home)?;
    assert!(cache.exists());
    Ok(())
}

#[test]
fn links_unknown_paths_and_busy_transfers_are_skipped() -> Result<()> {
    let root = tempdir()?;
    let home = root.path();
    let path = completed(home)?;
    let outside = home.join("data");
    fs::create_dir(&outside)?;
    let original = outside.join("original");
    fs::write(&original, b"keep")?;
    let nested = path.join("work/sub/link");
    let incoming = path.join("incoming");
    fs::create_dir(&incoming)?;
    let guard = File::create(incoming.join(".transfer.lock"))?;
    guard.try_lock()?;
    fs::write(incoming.join("data"), b"blob")?;
    let unknown = path.with_file_name("unknown").join("work");
    fs::create_dir_all(&unknown)?;
    fs::write(unknown.join("a"), b"stay")?;
    for hard in [false, true] {
        if hard {
            fs::hard_link(&original, &nested)?
        } else {
            symlink(&outside, &nested)?
        }
        let report = prune(home, 0, false, None)?;
        assert_eq!(report.removed.files, 0);
        assert!(report.skipped >= 1);
        assert_eq!(fs::read(&original)?, b"keep");
        assert!(path.join("work/sub/a").is_file());
        fs::remove_file(&nested)?;
    }
    assert!(incoming.join("data").is_file());
    drop(guard);
    let parent = path.parent().unwrap();
    fs::rename(parent, home.join("saved"))?;
    symlink(home.join("saved"), parent)?;
    assert!(prune(home, 0, false, None).is_err());
    assert!(unknown.join("a").is_file());
    assert!(incoming.join("data").is_file());
    Ok(())
}

#[test]
fn disagreement_or_corruption_of_durable_state_protects_work() -> Result<()> {
    let root = tempdir()?;
    let home = root.path();
    let path = completed(home)?;
    let ledger = Connection::open(home.join("runtime/runtime.db"))?;
    let jobs = Connection::open(home.join("state.db"))?;
    for state in ["running", "starting", "lost", "unknown"] {
        jobs.execute("UPDATE jobs SET state=?1", [state])?;
        assert_eq!(
            prune(home, 0, false, None)?.projects[0].protected_attempts,
            1
        );
    }
    jobs.execute("UPDATE jobs SET state='cancelled'", [])?;
    for update in ["phase='accepted'", "phase='finished',collected=0"] {
        ledger.execute(&format!("UPDATE attempts SET {update}"), [])?;
        assert_eq!(prune(home, 0, false, None)?.eligible.files, 0);
    }
    ledger.execute("UPDATE attempts SET collected=1,attempt='other'", [])?;
    assert!(prune(home, 0, false, None).is_err());
    assert!(path.join("work/sub/a").is_file());
    Ok(())
}

#[test]
fn first_use_does_not_create_a_home_even_for_explicit_pruning() -> Result<()> {
    let tmp = tempdir()?;
    let home = tmp.path().join("not-yet-created/workspace");
    assert!(policy(&home)?.days.is_none());
    let report = inspect(&home, 0, false, None)?;
    assert!(report.dry_run && report.projects.is_empty());
    let result = prune(&home, 30, true, Some("daily"))?;
    assert!(!result.dry_run && result.rotated_logs);
    assert_eq!(result.removed.bytes, 0);
    assert_eq!(result.mission.as_deref(), Some("daily"));
    assert!(prune(&home, 0, false, Some("../escape")).is_err());
    assert!(!home.parent().unwrap().exists());
    symlink(tmp.path(), tmp.path().join("other"))?;
    assert!(prune(&tmp.path().join("other"), 0, false, None).is_err());
    Ok(())
}
