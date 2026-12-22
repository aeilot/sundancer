//! Workspace-local cache retention. Both the attempt and its supervisor
//! must have an irreversible terminal record. Pruning never updates either
//! database or removes a published object, receipt, or result.
mod tree;

use crate::{Ledger, diagnostics, read_only, recorded_outcome, valid_id};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use sundancer_beacon::now_ms;

const DAY: i64 = 86_400_000;
const POLICY: &str = "storage-retention.json";
const MAX_ATTEMPTS: usize = 100_000;
const QUERY_TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Usage {
    pub bytes: u64,
    pub files: usize,
}

impl Usage {
    fn file(&mut self, bytes: u64) {
        self.files += 1;
        self.bytes = self.bytes.saturating_add(bytes);
    }

    fn add(&mut self, other: Self) {
        self.files += other.files;
        self.bytes = self.bytes.saturating_add(other.bytes);
    }
}

#[derive(Default, Serialize)]
pub struct Project {
    pub mission: String,
    pub attempts: usize,
    pub protected_attempts: usize,
    pub indexed_output_bytes: u64,
    pub cache: Usage,
    pub eligible: Usage,
    pub removed: Usage,
    pub skipped: usize,
}

#[derive(Default, Serialize)]
pub struct Report {
    pub dry_run: bool,
    pub mission: Option<String>,
    pub older_than_days: u32,
    pub rotated_logs: bool,
    pub before: diagnostics::Storage,
    pub projects: Vec<Project>,
    pub eligible: Usage,
    pub removed: Usage,
    pub skipped: usize,
    pub retention: Policy,
}

/// Disabled unless explicitly configured in the private home. A policy never
/// opts into log removal. Timestamps describe completed maintenance passes.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub days: Option<u32>,
    pub last_run_ms: Option<i64>,
    pub last_removed: Usage,
    pub last_skipped: usize,
}

#[derive(Debug)]
struct Record {
    job: String,
    mission: String,
    finished: bool,
    output_bytes: u64,
}

/// There is deliberately no path input in the cleanup API. Recompute the job
/// identity from the attempt even though it was previously admitted.
fn records(home: &Path) -> Result<Vec<Record>> {
    let attempts = read_only::read(home, "runtime/runtime.db", QUERY_TIMEOUT, |db| {
        let mut query = db.prepare(
            "SELECT a.peer,a.mission,a.attempt,a.job,a.phase='finished' AND a.collected=1,
                COALESCE((SELECT sum(size) FROM artifacts WHERE job=a.job),0)
             FROM attempts a LIMIT ?1",
        )?;
        let rows = query.query_map([MAX_ATTEMPTS + 1], |row| {
            let peer: String = row.get(0)?;
            let mission: String = row.get(1)?;
            let attempt: String = row.get(2)?;
            let job: String = row.get(3)?;
            if !valid_id(&mission) || job != Ledger::job_id(&peer, &mission, &attempt) {
                return Err(rusqlite::Error::InvalidQuery);
            }
            Ok(Record {
                job,
                mission,
                finished: row.get(4)?,
                output_bytes: row.get(5)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
    .context("could not verify the attempt ledger, no cache files touched")?;
    ensure!(
        attempts.len() <= MAX_ATTEMPTS,
        "attempt scan limit exceeded"
    );
    Ok(attempts)
}

fn outcomes(home: &Path, records: &[Record]) -> Result<HashMap<String, i64>> {
    read_only::read(home, "state.db", QUERY_TIMEOUT, |db| {
        use rusqlite::OptionalExtension;
        let mut jobs = HashMap::new();
        let mut query = db.prepare("SELECT state,updated_ms FROM jobs WHERE id=?1")?;
        for record in records.iter().filter(|r| r.finished) {
            let row = query
                .query_row([&record.job], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
                })
                .optional()?;
            if let Some((state, end)) = row
                && recorded_outcome(&state)
                && end > 0
            {
                jobs.insert(record.job.clone(), end);
            }
        }
        Ok(jobs)
    })
    .context("could not verify job outcomes, no cache files touched")
}

fn directory(home: &Path) -> Result<PathBuf> {
    let parent = home.parent().context("invalid home")?;
    let base = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    let home = base
        .canonicalize()?
        .join(home.file_name().context("invalid home")?);
    if let Ok(m) = home.symlink_metadata() {
        ensure!(m.is_dir(), "expected a real Sundancer directory");
    }
    Ok(home)
}

pub fn policy(home: &Path) -> Result<Policy> {
    if missing(home)? {
        return Ok(Policy::default());
    }
    let home = directory(home)?;
    let source = match Ledger::open_artifact(&home.join(POLICY)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Policy::default()),
        value => value?,
    };
    ensure!(
        source.metadata()?.len() <= 4096,
        "invalid retention settings"
    );
    let policy: Policy = serde_json::from_reader(source.take(4097))?;
    ensure!(
        policy.days.is_none_or(|d| (1..=36500).contains(&d)),
        "invalid retention period"
    );
    Ok(policy)
}

fn save(home: &Path, value: &Policy) -> Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(home)?;
    serde_json::to_writer(&file, value)?;
    writeln!(file)?;
    file.as_file().sync_all()?;
    file.persist(home.join(POLICY))?;
    File::open(home)?.sync_all()?;
    Ok(())
}

pub fn set_retention(home: &Path, days: Option<u32>) -> Result<Policy> {
    ensure!(
        days.is_none_or(|d| (1..=36500).contains(&d)),
        "automatic retention requires 1 to 36500 days"
    );
    crate::ledger::private_dir(home)?;
    let dir = tree::root(home)?;
    dir.try_lock().context("maintenance in progress")?;
    let policy = Policy {
        days,
        ..Policy::default()
    };
    save(home, &policy)?;
    Ok(policy)
}

fn missing(home: &Path) -> Result<bool> {
    ensure!(home.file_name().is_some(), "invalid home");
    match home.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(true),
        Ok(meta) if meta.is_dir() => Ok(false),
        Ok(_) => anyhow::bail!("expected a real Sundancer directory"),
        Err(e) => Err(e.into()),
    }
}

pub fn inspect(home: &Path, days: u32, logs: bool, mission: Option<&str>) -> Result<Report> {
    manual(home, days, logs, mission, false)
}

pub fn prune(home: &Path, days: u32, logs: bool, mission: Option<&str>) -> Result<Report> {
    manual(home, days, logs, mission, true)
}

fn manual(
    home: &Path,
    days: u32,
    logs: bool,
    mission: Option<&str>,
    apply: bool,
) -> Result<Report> {
    ensure!(
        days <= 36500 && mission.is_none_or(valid_id),
        "invalid retention period or mission"
    );
    if missing(home)? {
        return Ok(Report {
            dry_run: !apply,
            mission: mission.map(str::to_owned),
            older_than_days: days,
            rotated_logs: logs,
            ..Default::default()
        });
    }
    let _lock = if apply {
        let dir = tree::root(home)?;
        dir.try_lock().context("maintenance in progress")?;
        Some(dir)
    } else {
        None
    };
    scan(home, days, logs, mission, apply)
}

fn scan(home: &Path, days: u32, logs: bool, mission: Option<&str>, apply: bool) -> Result<Report> {
    let home = directory(home)?;
    let mut scan = tree::Scan {
        cutoff_ms: now_ms() - i64::from(days) * DAY,
        remaining: 250_000,
        apply,
    };
    let retention = policy(&home)?;
    let before = diagnostics::storage(&home);
    let mut records = records(&home)?;
    records.retain(|r| mission.is_none_or(|m| r.mission == m));
    let outcomes = outcomes(&home, &records)?;
    let mut report = Report {
        dry_run: !apply,
        mission: mission.map(str::to_owned),
        older_than_days: days,
        rotated_logs: logs,
        before,
        retention,
        projects: Vec::new(),
        eligible: Usage::default(),
        removed: Usage::default(),
        skipped: 0,
    };
    if records.is_empty() {
        return Ok(report);
    }
    let dir = tree::root(&home)?;
    let attempts = tree::descend(&dir, "runtime")?
        .map(|d| tree::descend(&d, "attempts"))
        .transpose()?
        .flatten();
    let jobs = if logs {
        tree::descend(&dir, "jobs")?
    } else {
        None
    };
    let mut groups = BTreeMap::new();
    for rec in records {
        let row = groups
            .entry(rec.mission.clone())
            .or_insert_with(|| Project {
                mission: rec.mission,
                ..Project::default()
            });
        row.attempts += 1;
        row.indexed_output_bytes = row.indexed_output_bytes.saturating_add(rec.output_bytes);
        let Some(&ended) = outcomes.get(&rec.job) else {
            row.protected_attempts += 1;
            continue;
        };
        if let Some(parent) = &attempts {
            match tree::descend(parent, &rec.job) {
                Ok(Some(d)) => {
                    for name in [c"work", c"incoming"] {
                        if scan.candidate(&d, name, ended, row).is_err() {
                            row.skipped += 1;
                        }
                    }
                }
                Ok(None) => {}
                Err(_) => row.skipped += 1,
            }
        }
        if let Some(parent) = &jobs {
            let result = (|| -> Result<()> {
                let Some(job) = tree::descend(parent, &rec.job)? else {
                    return Ok(());
                };
                let segments = [c"stdout.log.1", c"stderr.log.1"];
                if segments.iter().all(|&name| {
                    matches!(
                        rustix::fs::statat(&job, name, rustix::fs::AtFlags::SYMLINK_NOFOLLOW),
                        Err(rustix::io::Errno::NOENT)
                    )
                }) {
                    return Ok(());
                }
                let _lock = tree::lock(&job, c"logs.lock")?;
                for name in segments {
                    scan.candidate(&job, name, ended, row)?;
                }
                Ok(())
            })();
            if result.is_err() {
                row.skipped += 1;
            }
        }
    }
    for row in groups.into_values() {
        report.eligible.add(row.eligible);
        report.removed.add(row.removed);
        report.skipped += row.skipped;
        report.projects.push(row);
    }
    Ok(report)
}

/// Worker maintenance never postpones a user request. A restart or clock
/// correction cannot trigger another pass within the same 24-hour period.
pub(crate) fn maintain(home: &Path) -> Result<()> {
    if !home.join(POLICY).try_exists()? {
        return Ok(());
    }
    let dir = tree::root(home)?;
    dir.try_lock().context("maintenance in progress")?;
    let retention = policy(home)?;
    if let Some(days) = retention.days
        && retention
            .last_run_ms
            .is_none_or(|last| now_ms().saturating_sub(last) >= DAY)
    {
        let result = scan(home, days, false, None, true)?;
        save(
            home,
            &Policy {
                days: Some(days),
                last_run_ms: Some(now_ms()),
                last_removed: result.removed,
                last_skipped: result.skipped,
            },
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
