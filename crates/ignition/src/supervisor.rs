use super::{
    DEFAULT_LOG_BYTES, Job, Metrics, Store, directory, logs::Capture, metrics::PROGRESS_FILE,
    now_ms, open_job_file, try_claim, wake::Wake,
};
use anyhow::{Context, Result, bail, ensure};
use nix::{
    errno::Errno,
    poll::{PollFd, PollFlags, poll},
    sys::signal::{Signal, killpg},
    unistd::{Pid, setsid},
};
use rusqlite::{ErrorCode, ToSql, params};
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    io::{self, Read, Write},
    os::{
        fd::AsFd,
        unix::process::{CommandExt, ExitStatusExt},
    },
    path::PathBuf,
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

const IDLE_CHECK: Duration = Duration::from_secs(30);
const FALLBACK_CHECK: Duration = Duration::from_millis(250);
const TERMINATION_GRACE: Duration = Duration::from_millis(500);
pub const MAX_LOG_BYTES: u64 = 1024 * 1024 * 1024;
pub const MIN_LOG_BYTES: u64 = 4096;

#[derive(Debug, PartialEq)]
enum Control {
    Wait(Duration),
    Stop(&'static str),
}

fn control(
    elapsed: Duration,
    timeout: Option<Duration>,
    cancelled: bool,
    interval: Duration,
) -> Control {
    if cancelled {
        return Control::Stop("cancelled");
    }
    match timeout {
        Some(limit) if elapsed >= limit => Control::Stop("timed_out"),
        Some(limit) => Control::Wait((limit - elapsed).min(interval)),
        None => Control::Wait(interval),
    }
}

pub struct Spec {
    pub id: String,
    pub argv: Vec<OsString>,
    pub timeout_secs: Option<u64>,
    pub log_bytes: u64,
    /// Absolute working directory. `None` inherits the submitter's directory.
    pub cwd: Option<PathBuf>,
}

impl Spec {
    pub fn new(id: Option<String>, argv: Vec<OsString>, timeout_secs: Option<u64>) -> Result<Self> {
        let spec = Self {
            id: id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
            argv,
            timeout_secs,
            log_bytes: DEFAULT_LOG_BYTES,
            cwd: None,
        };
        spec.validate()?;
        Ok(spec)
    }

    pub fn with_log_bytes(mut self, limit: u64) -> Result<Self> {
        self.log_bytes = limit;
        self.validate()?;
        Ok(self)
    }

    /// Pin the working directory so the idempotency key does not depend on
    /// where the submitting process happens to run.
    pub fn with_cwd(mut self, cwd: Option<PathBuf>) -> Result<Self> {
        if let Some(dir) = &cwd {
            ensure!(dir.is_absolute(), "working directory must be absolute");
        }
        self.cwd = cwd;
        self.validate()?;
        Ok(self)
    }

    fn validate(&self) -> Result<()> {
        ensure!(
            self.argv.first().is_some_and(|arg| !arg.is_empty()),
            "expected a program"
        );
        ensure!(
            !self
                .argv
                .iter()
                .any(|arg| arg.as_encoded_bytes().contains(&0)),
            "NUL in argument"
        );
        ensure!(self.timeout_secs != Some(0), "timeout must be positive");
        ensure!(
            (MIN_LOG_BYTES..=MAX_LOG_BYTES).contains(&self.log_bytes),
            "log bytes must be between {MIN_LOG_BYTES} and {MAX_LOG_BYTES}"
        );
        Ok(())
    }

    /// Check the stored launch identity without exposing any command arguments.
    pub fn matches_job(&self, job: &Job) -> Result<bool> {
        Ok(self.id == job.id && self.fingerprint()? == job.fingerprint)
    }

    fn fingerprint(&self) -> Result<String> {
        self.validate()?;
        let mut hash = Sha256::new();
        hash.update(self.timeout_secs.unwrap_or_default().to_be_bytes());
        let cwd = match &self.cwd {
            Some(dir) => dir.clone().into_os_string(),
            None => std::env::current_dir()?.into_os_string(),
        };
        for part in std::iter::once(&cwd).chain(&self.argv) {
            let bytes = part.as_encoded_bytes();
            hash.update((bytes.len() as u64).to_be_bytes());
            hash.update(bytes);
        }
        // Keep v1 idempotency keys valid for requests using the default policy.
        if self.log_bytes != DEFAULT_LOG_BYTES {
            hash.update(u64::MAX.to_be_bytes());
            hash.update(self.log_bytes.to_be_bytes());
        }
        Ok(format!("{:x}", hash.finalize()))
    }
}

/// The host supplies its internal supervisor subcommand. Disconnecting after
/// submission never cancels a payload, including when the reply is lost.
pub fn launch(store: &Store, spec: &Spec, mut supervisor: Command) -> Result<Job> {
    let path = store.path(&spec.id)?;
    let fingerprint = spec.fingerprint()?;
    directory(&path)?;
    if let Some(job) = store.lookup(&spec.id)? {
        ensure!(
            job.fingerprint == fingerprint,
            "conflicting specification for {}",
            spec.id
        );
        return store.status(&spec.id);
    }
    let diagnostics = path.join("supervisor.log");
    let mut child = supervisor
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(open_job_file(diagnostics.clone())?)
        .spawn()
        .context("launch supervisor")?;
    let mut pipe = child.stdout.take().context("missing supervisor pipe")?;
    // Long-lived Workers must reap completed supervisors, including on error.
    let on_exit = store.on_exit.clone().map(|hook| (hook, spec.id.clone()));
    thread::Builder::new()
        .name("ignition-reaper".into())
        .spawn(move || {
            let _ = child.wait();
            if let Some((hook, id)) = on_exit {
                hook(id);
            }
        })?;
    let mut ready = [0];
    let n = poll(
        &mut [PollFd::new(pipe.as_fd(), PollFlags::POLLIN)],
        15_000u16,
    )?;
    if n == 0 || pipe.read_exact(&mut ready).is_err() || ready[0] != 1 {
        if let Some(job) = store.lookup(&spec.id)? {
            ensure!(
                job.fingerprint == fingerprint,
                "conflicting specification for {}",
                spec.id
            );
        }
        bail!(
            "job {} was not acknowledged, check status and {}",
            spec.id,
            diagnostics.display()
        );
    }
    store.status(&spec.id)
}

fn acknowledge() {
    // A disconnected Worker must not terminate the supervisor.
    let mut pipe = io::stdout().lock();
    let _ = pipe.write_all(&[1]).and_then(|_| pipe.flush());
}

// At this point there is no process left to restart or wait for. Keep the
// lifetime lock and the original evidence while another SQLite writer commits.
// A permanent error still releases the lock for conservative reconciliation.
fn persist_outcome(store: &Store, sql: &str, values: &[&dyn ToSql]) -> Result<()> {
    loop {
        match store.db.execute(sql, values) {
            Ok(1) => return Ok(()),
            Ok(_) => bail!("missing job during finalization"),
            Err(err) if err.sqlite_error_code() == Some(ErrorCode::DatabaseBusy) => {
                thread::sleep(Duration::from_millis(100));
            }
            Err(err) => return Err(err.into()),
        }
    }
}

pub fn supervise(store: &Store, spec: &Spec) -> Result<()> {
    setsid().context("detach supervisor")?;
    let id = &spec.id;
    let path = store.path(id)?;
    let fingerprint = spec.fingerprint()?;
    let guard = try_claim(&path)?;
    // A concurrent submit may still be between taking the lock and inserting.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(existing) = store.lookup(id)? {
            ensure!(
                existing.fingerprint == fingerprint,
                "conflicting specification for {id}"
            );
            acknowledge();
            return Ok(());
        }
        if guard.is_some() {
            break;
        }
        ensure!(Instant::now() < deadline, "job registration still pending");
        thread::sleep(Duration::from_millis(25));
    }

    let mut capture = Capture::open(&path, spec.log_bytes)?;
    // Filesystems without FIFO support use periodic local checks instead.
    let wake = Wake::new(&path).ok();
    let interval = if wake.is_some() {
        IDLE_CHECK
    } else {
        FALLBACK_CHECK
    };
    store.db.execute(
        "INSERT INTO jobs(id,fingerprint,state,supervisor_pid,created_ms,updated_ms)
         VALUES (?1,?2,'starting',?3,?4,?4)",
        params![id, fingerprint, std::process::id(), now_ms()],
    )?;

    let mut command = Command::new(&spec.argv[0]);
    if let Some(dir) = &spec.cwd {
        command.current_dir(dir);
    }
    let result = command
        .args(&spec.argv[1..])
        .env("SUNDANCER_JOB_ID", id)
        .env("SUNDANCER_PROGRESS_FILE", path.join(PROGRESS_FILE))
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match result {
        Ok(child) => child,
        Err(e) => {
            persist_outcome(
                store,
                "UPDATE jobs SET state='failed',detail=?2,updated_ms=?3,revision=revision+1 WHERE id=?1",
                params![id, e.to_string(), now_ms()],
            )?;
            acknowledge();
            return Ok(());
        }
    };
    let start = Instant::now();
    let running = capture.attach(&mut child).and_then(|()| {
        store.db.execute(
            "UPDATE jobs SET state='running',pid=?2,updated_ms=?3,revision=revision+1 WHERE id=?1",
            params![id, child.id(), now_ms()],
        )?;
        Ok(())
    });
    if let Err(e) = running {
        // Losing storage must not leave an unsupervised workload behind.
        terminate(&mut child, &mut capture)?;
        return Err(e);
    }
    acknowledge();

    let timeout = spec.timeout_secs.map(Duration::from_secs);
    let cancel = path.join("cancel");
    let mut check_at = start;
    let (state, status, detail) = loop {
        if let Some(status) = child.try_wait()? {
            break (
                if status.success() {
                    "succeeded"
                } else {
                    "failed"
                },
                status,
                None,
            );
        }
        let now = Instant::now();
        if now >= check_at {
            match control(
                now.duration_since(start),
                timeout,
                cancel.exists(),
                interval,
            ) {
                Control::Stop(reason) => {
                    let (status, detail) = terminate(&mut child, &mut capture)?;
                    break (reason, status, detail);
                }
                Control::Wait(delay) => check_at = now + delay,
            }
        }
        let wait = check_at.saturating_duration_since(Instant::now());
        match capture.pump(wait, wake.as_ref().map(|w| &w.file)) {
            Ok(true) => check_at = Instant::now(),
            Ok(false) => {}
            Err(e) => {
                terminate(&mut child, &mut capture)?;
                return Err(e);
            }
        }
    };
    let elapsed = start.elapsed();
    let log_issue = capture.finish();
    let [stdout_dropped, stderr_dropped] = capture.dropped_bytes();
    drop(capture);
    let detail = match (detail, log_issue) {
        (Some(a), Some(b)) => Some(format!("{a}, {b}")),
        (a, b) => a.or(b).map(str::to_owned),
    };
    let metrics = Metrics::finished(elapsed, &path);
    let progress = metrics.progress.map(|value| value.to_string());
    persist_outcome(
        store,
        "UPDATE jobs SET state=?2,exit_code=?3,signal=?4,updated_ms=?5,detail=?6,
         elapsed_ms=?7,cpu_ms=?8,peak_rss_bytes=?9,progress_json=?10,
         stdout_dropped_bytes=?11,stderr_dropped_bytes=?12,revision=revision+1
         WHERE id=?1",
        params![
            id,
            state,
            status.code(),
            status.signal(),
            now_ms(),
            detail,
            metrics.elapsed_ms,
            metrics.cpu_ms,
            metrics.peak_rss_bytes,
            progress,
            stdout_dropped,
            stderr_dropped
        ],
    )?;
    Ok(())
}

fn terminate(
    child: &mut Child,
    capture: &mut Capture,
) -> Result<(ExitStatus, Option<&'static str>)> {
    // Hold the unreaped child until the final group signal to avoid PGID reuse.
    let group = Pid::from_raw(child.id() as i32);
    for signal in [Signal::SIGTERM, Signal::SIGKILL] {
        match killpg(group, signal) {
            Ok(()) => {}
            Err(Errno::ESRCH) => break,
            Err(e) => {
                eprintln!("group {signal:?}: {e}");
                let mut note = "process group not verified, check descendants";
                if child.try_wait()?.is_none()
                    && let Err(err) = child.kill()
                {
                    eprintln!("cannot terminate child: {err}");
                    note = "termination failed, waited for program exit";
                    while child.try_wait()?.is_none() {
                        capture.pump(FALLBACK_CHECK, None)?;
                    }
                }
                return Ok((child.wait()?, Some(note)));
            }
        }
        if signal == Signal::SIGTERM {
            let deadline = Instant::now() + TERMINATION_GRACE;
            while Instant::now() < deadline {
                if capture
                    .pump(deadline.saturating_duration_since(Instant::now()), None)
                    .is_err()
                {
                    break;
                }
            }
        }
    }
    Ok((child.wait()?, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_evidence_survives_a_writer_outlasting_sqlite_busy_timeout() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().join("store");
        let store = Store::open(&root)?;
        store.db.busy_timeout(Duration::from_millis(5))?;
        store.db.execute_batch(
            "INSERT INTO jobs(id,fingerprint,state,supervisor_pid,created_ms,updated_ms)
             VALUES ('held','f','starting',1,1,1);
             UPDATE jobs SET state='running',pid=42,revision=2 WHERE id='held';",
        )?;
        let writer = rusqlite::Connection::open(root.join("state.db"))?;
        writer.execute_batch("BEGIN IMMEDIATE")?;
        let release = thread::spawn(move || {
            thread::sleep(Duration::from_millis(70));
            writer.execute_batch("COMMIT")
        });
        persist_outcome(
            &store,
            "UPDATE jobs SET state='failed',exit_code=?1,revision=3 WHERE id='held'",
            params![19],
        )?;
        release.join().unwrap()?;
        assert_eq!(store.status("held")?.exit_code, Some(19));
        assert_eq!(store.events("held")?.len(), 3);
        Ok(())
    }

    #[test]
    fn twenty_hours_of_virtual_idle_time_and_deadline_boundaries() {
        let limit = Duration::from_secs(20 * 60 * 60);
        let mut elapsed = Duration::ZERO;
        let mut checks = 0;
        while let Control::Wait(delay) = control(elapsed, Some(limit), false, IDLE_CHECK) {
            assert!(!delay.is_zero());
            elapsed += delay;
            checks += 1;
        }
        assert_eq!(checks, 2400);
        assert_eq!(elapsed, limit);
        assert_eq!(
            control(limit, Some(limit), false, IDLE_CHECK),
            Control::Stop("timed_out")
        );
        assert_eq!(
            control(limit, Some(limit), true, IDLE_CHECK),
            Control::Stop("cancelled")
        );
        let last = Duration::from_millis(1);
        assert_eq!(
            control(limit - last, Some(limit), false, IDLE_CHECK),
            Control::Wait(last)
        );
        assert_eq!(
            control(limit, None, false, IDLE_CHECK),
            Control::Wait(IDLE_CHECK)
        );
    }
}
