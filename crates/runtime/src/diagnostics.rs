//! Bounded, local observations for a support report. No Device, worker,
//! writable store or agent is opened. Only counts and fixed labels cross
//! this interface. Never include query errors, paths, row text or log bytes.
use rusqlite::{Connection, OpenFlags};
use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags, open, openat, statat};
use serde::Serialize;
use std::{
    collections::HashSet,
    ffi::CStr,
    fs::{self, File},
    io::ErrorKind,
    path::Path,
    time::{Duration, Instant},
};

const MAX_ENTRIES: usize = 50_000;
const MAX_DEPTH: usize = 20;
const WINDOW: usize = 2_000;

#[derive(Serialize)]
pub struct Report {
    schema: &'static str,
    version: &'static str,
    os: &'static str,
    arch: &'static str,
    pub storage: Storage,
    pub recent_limit: usize,
    pub jobs: Option<Jobs>,
    pub matrix: Option<Matrix>,
    pub pipelines: Option<Pipelines>,
    pub approvals: Option<Approvals>,
    pub tracking: Option<Tracking>,
    pub unavailable: Vec<&'static str>,
}

#[derive(Default, Serialize)]
pub struct Storage {
    pub files: usize,
    pub bytes: u64,
    pub allocated_bytes: u64,
    pub results_bytes: u64,
    pub attempts_bytes: u64,
    pub snapshots_bytes: u64,
    pub skipped: usize,
    pub partial: bool,
}

#[derive(Default, Serialize)]
pub struct Jobs {
    pub active: usize,
    pub unknown: usize,
    pub failed: usize,
}

#[derive(Default, Serialize)]
pub struct Matrix {
    pub collect_existing: usize,
    pub blocked: usize,
    pub failed: usize,
}

#[derive(Default, Serialize)]
pub struct Pipelines {
    pub active: usize,
    pub needs_review: usize,
}

#[derive(Default, Serialize)]
pub struct Approvals {
    pub pending: usize,
}

#[derive(Default, Serialize)]
pub struct Tracking {
    pub tasks: usize,
    pub approvals: usize,
}

#[derive(Clone, Copy)]
enum Area {
    Home,
    Runtime,
    Attempts,
    Results,
    Snapshots,
    Other,
}

struct Scan {
    total: Storage,
    seen: HashSet<(u64, u64)>,
    remaining: usize,
    until: Instant,
}

fn flags() -> OFlags {
    OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::DIRECTORY | OFlags::NONBLOCK
}

impl Scan {
    fn walk(&mut self, parent: &File, area: Area, depth: usize) -> rustix::io::Result<()> {
        if depth > MAX_DEPTH {
            self.total.partial = true;
            return Ok(());
        }
        for item in Dir::read_from(parent)? {
            if self.remaining == 0 || Instant::now() >= self.until {
                self.total.partial = true;
                break;
            }
            self.remaining -= 1;
            let item = item?;
            let name = item.file_name();
            let area = match (area, name.to_bytes()) {
                (_, b"." | b"..") => continue,
                (Area::Home, b"runtime") => Area::Runtime,
                (Area::Home, b"jobs" | b"pilot" | b"state.db" | b"beacon.db") => Area::Other,
                (Area::Home, b"results") => Area::Results,
                (Area::Home, b"strata") => Area::Snapshots,
                (Area::Home, _) => continue,
                (Area::Runtime, b"attempts") => Area::Attempts,
                (Area::Runtime, _) => Area::Other,
                (a, _) => a,
            };
            if self.visit(parent, name, area, depth).is_err() {
                self.total.skipped += 1;
                self.total.partial = true;
            }
        }
        Ok(())
    }

    fn visit(
        &mut self,
        parent: &File,
        name: &CStr,
        area: Area,
        depth: usize,
    ) -> rustix::io::Result<()> {
        let meta = statat(parent, name, AtFlags::SYMLINK_NOFOLLOW)?;
        match FileType::from_raw_mode(meta.st_mode) {
            FileType::Directory => {
                let dir = File::from(openat(parent, name, flags(), Mode::empty())?);
                self.walk(&dir, area, depth + 1)?;
            }
            FileType::RegularFile => {
                // One inode can appear in both a work tree and a snapshot.
                #[allow(clippy::unnecessary_cast)]
                let key = (meta.st_dev as u64, meta.st_ino as u64);
                if !self.seen.insert(key) {
                    return Ok(());
                }
                let size = meta.st_size.max(0) as u64;
                let allocated = (meta.st_blocks.max(0) as u64).saturating_mul(512);
                let total = &mut self.total;
                total.files += 1;
                total.bytes = total.bytes.saturating_add(size);
                total.allocated_bytes = total.allocated_bytes.saturating_add(allocated);
                match area {
                    Area::Attempts => {
                        total.attempts_bytes = total.attempts_bytes.saturating_add(size)
                    }
                    Area::Results => total.results_bytes = total.results_bytes.saturating_add(size),
                    Area::Snapshots => {
                        total.snapshots_bytes = total.snapshots_bytes.saturating_add(size)
                    }
                    _ => {}
                }
            }
            _ => self.total.skipped += 1,
        }
        Ok(())
    }
}

fn storage(home: &Path) -> Storage {
    let mut scan = Scan {
        total: Storage::default(),
        seen: HashSet::new(),
        remaining: MAX_ENTRIES,
        until: Instant::now() + Duration::from_secs(2),
    };
    match open(home, flags(), Mode::empty()) {
        Ok(dir) => {
            if scan.walk(&dir.into(), Area::Home, 0).is_err() {
                scan.total.partial = true;
            }
        }
        Err(rustix::io::Errno::NOENT) => {}
        Err(_) => scan.total.partial = true,
    }
    scan.total
}

// Do not run migrations or mistake a locked store for zero outstanding work.
// All SQL expressions and paths below are constants. Missing stores are normal
// before first use. A link or a damaged store is reported as unavailable.
fn read<T: Default>(
    home: &Path,
    relative: &'static str,
    query: impl FnOnce(&Connection) -> rusqlite::Result<T>,
) -> Option<T> {
    let file = home.join(relative);
    for path in file
        .ancestors()
        .take_while(|p| p.starts_with(home))
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Some(T::default()),
            Ok(meta) if path == file && meta.is_file() => {}
            Ok(meta) if path != file && meta.is_dir() => {}
            _ => return None,
        }
    }
    let db = Connection::open_with_flags(
        file,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .ok()?;
    db.busy_timeout(Duration::from_millis(100)).ok()?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;")
        .ok()?;
    query(&db).ok()
}

pub fn inspect(home: &Path) -> Report {
    // macOS may expose a private temporary directory through /var. SQLite
    // NOFOLLOW checks every component. Resolve only the parent and retain
    // link checks for the home itself, its subdirectories and each store.
    let resolved = home
        .parent()
        .and_then(|p| p.canonicalize().ok())
        .zip(home.file_name())
        .map(|(parent, name)| parent.join(name));
    let home = resolved.as_deref().unwrap_or(home);
    let jobs = read(home, "state.db", |db| {
        db.query_row(
            "SELECT count(*) FILTER(WHERE state IN ('starting','running')),
                    count(*) FILTER(WHERE state='unknown'),
                    count(*) FILTER(WHERE state IN ('failed','timed_out'))
             FROM (SELECT state FROM jobs ORDER BY rowid DESC LIMIT ?1)",
            [WINDOW],
            |r| {
                Ok(Jobs {
                    active: r.get(0)?,
                    unknown: r.get(1)?,
                    failed: r.get(2)?,
                })
            },
        )
    });
    let matrix = read(home, "runtime/runs.db", |db| {
        db.query_row(
            "SELECT count(*) FILTER(WHERE t.state='blocked' AND
                 (SELECT state FROM run_attempts a WHERE a.run=t.run AND a.task=t.task
                  ORDER BY ordinal DESC LIMIT 1)='collection_failed'),
                 count(*) FILTER(WHERE t.state='blocked'),
                 count(*) FILTER(WHERE t.state='failed')
             FROM (SELECT run,task,state FROM run_tasks ORDER BY rowid DESC LIMIT ?1) t",
            [WINDOW],
            |r| {
                Ok(Matrix {
                    collect_existing: r.get(0)?,
                    blocked: r.get(1)?,
                    failed: r.get(2)?,
                })
            },
        )
    });
    let pipelines = read(home, "runtime/pipelines/index.db", |db| {
        db.query_row(
            "SELECT count(*) FILTER(WHERE state IN ('running','waiting','pending')),
                    count(*) FILTER(WHERE state='needs_review')
             FROM (SELECT json_extract(summary,'$.state') AS state FROM pipelines ORDER BY rowid DESC LIMIT ?1)",
            [WINDOW],
            |r| Ok(Pipelines { active:r.get(0)?, needs_review:r.get(1)? }),
        )
    });
    let approvals = read(home, "runtime/runtime.db", |db| {
        db.query_row(
            "SELECT count(*) FROM (SELECT state,expires_ms FROM review_inbox
             ORDER BY rowid DESC LIMIT ?1) WHERE state='pending' AND expires_ms>?2",
            rusqlite::params![WINDOW, sundancer_beacon::now_ms()],
            |r| Ok(Approvals { pending: r.get(0)? }),
        )
    });
    let tracking = read(home, "runtime/following.db", |db| {
        db.query_row(
            "SELECT count(*) FILTER(WHERE device<>''),count(*) FILTER(WHERE device='')
             FROM (SELECT device FROM following ORDER BY rowid DESC LIMIT ?1)",
            [WINDOW],
            |r| {
                Ok(Tracking {
                    tasks: r.get(0)?,
                    approvals: r.get(1)?,
                })
            },
        )
    });
    let unavailable = [
        ("jobs", jobs.is_none()),
        ("matrix", matrix.is_none()),
        ("pipelines", pipelines.is_none()),
        ("approvals", approvals.is_none()),
        ("tracking", tracking.is_none()),
    ]
    .into_iter()
    .filter_map(|(name, failed)| failed.then_some(name))
    .collect();
    Report {
        schema: "sundancer.diagnostics.v1",
        version: env!("CARGO_PKG_VERSION"),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        recent_limit: WINDOW,
        storage: storage(home),
        jobs,
        matrix,
        pipelines,
        approvals,
        tracking,
        unavailable,
    }
}
