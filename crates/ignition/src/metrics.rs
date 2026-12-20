use super::{now_ms, read_job_file};
use nix::sys::{
    resource::{UsageWho, getrusage},
    time::TimeValLike,
};
use serde::Serialize;
use serde_json::Value;
use std::{io::Read, path::Path, time::Duration};

const MAX_PROGRESS_BYTES: u64 = 16 * 1024;
pub(crate) const PROGRESS_FILE: &str = "progress.json";

/// Live values are sampled on demand. Missing counters are never reported as zero.
#[derive(Debug, Default, Serialize)]
pub struct Metrics {
    pub elapsed_ms: Option<u64>,
    pub cpu_ms: Option<u64>,
    pub rss_bytes: Option<u64>,
    pub peak_rss_bytes: Option<u64>,
    pub progress: Option<Value>,
}

impl Metrics {
    pub(crate) fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        let progress: Option<String> = row.get("progress_json")?;
        Ok(Self {
            elapsed_ms: row.get("elapsed_ms")?,
            cpu_ms: row.get("cpu_ms")?,
            rss_bytes: None,
            peak_rss_bytes: row.get("peak_rss_bytes")?,
            progress: progress.and_then(|s| serde_json::from_str(&s).ok()),
        })
    }

    pub(crate) fn live(pid: u32, started_ms: i64, path: &Path) -> Self {
        let (cpu_ms, rss_bytes) = process_usage(pid).unzip();
        Self {
            elapsed_ms: u64::try_from(now_ms().saturating_sub(started_ms)).ok(),
            cpu_ms,
            rss_bytes,
            peak_rss_bytes: None,
            progress: read_progress(path),
        }
    }

    /// Each supervisor owns exactly one child, so RUSAGE_CHILDREN belongs to this job.
    pub(crate) fn finished(elapsed: Duration, path: &Path) -> Self {
        let mut metrics = Self {
            elapsed_ms: u64::try_from(elapsed.as_millis()).ok(),
            progress: read_progress(path),
            ..Self::default()
        };
        if let Ok(usage) = getrusage(UsageWho::RUSAGE_CHILDREN) {
            let cpu = usage.user_time() + usage.system_time();
            metrics.cpu_ms = cpu.num_milliseconds().try_into().ok();
            let rss = u64::try_from(usage.max_rss()).ok().filter(|&n| n > 0);
            #[cfg(target_os = "linux")]
            let rss = rss.and_then(|n| n.checked_mul(1024));
            metrics.peak_rss_bytes = rss;
        }
        metrics
    }
}

// Progress is optional application data. Never block finalization on a FIFO,
// follow a symlink, parse unlimited input or infer success from a percentage.
fn read_progress(path: &Path) -> Option<Value> {
    let mut file = read_job_file(&path.join(PROGRESS_FILE))
        .ok()?
        .take(MAX_PROGRESS_BYTES + 1);
    let mut buf = Vec::new();
    if file.read_to_end(&mut buf).ok()? as u64 > MAX_PROGRESS_BYTES {
        return None;
    }
    let value: Value = serde_json::from_slice(&buf).ok()?;
    let fraction = value.get("progress")?.as_f64()?;
    (0.0..=1.0).contains(&fraction).then_some(value)
}

#[cfg(target_os = "linux")]
fn process_usage(pid: u32) -> Option<(u64, u64)> {
    use nix::unistd::{SysconfVar, sysconf};
    // comm may contain whitespace, closing parentheses and non-UTF-8 bytes.
    let stat = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    let suffix = stat.rsplit(|&b| b == b')').next()?;
    let mut fields = std::str::from_utf8(suffix).ok()?.split_ascii_whitespace();
    // The first remaining field is #3 (state). Read #14, #15 and #24.
    let user: u64 = fields.nth(11)?.parse().ok()?;
    let system: u64 = fields.next()?.parse().ok()?;
    let pages: u64 = fields.nth(8)?.parse().ok()?;
    let ticks = u64::try_from(sysconf(SysconfVar::CLK_TCK).ok()??).ok()?;
    let page_size = u64::try_from(sysconf(SysconfVar::PAGE_SIZE).ok()??).ok()?;
    let cpu_ms = user
        .checked_add(system)?
        .checked_mul(1000)?
        .checked_div(ticks)?;
    Some((cpu_ms, pages.checked_mul(page_size)?))
}

#[cfg(target_os = "macos")]
#[allow(deprecated)] // Darwin's Mach timebase is needed to convert native task ticks.
fn process_usage(pid: u32) -> Option<(u64, u64)> {
    use nix::libc;
    use std::mem::MaybeUninit;
    let mut info = MaybeUninit::<libc::proc_taskinfo>::uninit();
    let size = size_of::<libc::proc_taskinfo>() as i32;
    let mut scale = libc::mach_timebase_info { numer: 0, denom: 0 };
    // SAFETY: both pointers refer to writable buffers of the indicated C types.
    // Only consume a fully populated task record and a successful timebase query.
    let task = unsafe {
        if libc::proc_pidinfo(
            pid as i32,
            libc::PROC_PIDTASKINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        ) != size
            || libc::mach_timebase_info(&mut scale) != libc::KERN_SUCCESS
        {
            return None;
        }
        info.assume_init()
    };
    let ticks = u128::from(task.pti_total_user) + u128::from(task.pti_total_system);
    let ns = (ticks * u128::from(scale.numer)).checked_div(u128::from(scale.denom))?;
    Some((u64::try_from(ns / 1_000_000).ok()?, task.pti_resident_size))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn process_usage(_pid: u32) -> Option<(u64, u64)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn progress_is_bounded_optional_and_never_follows_links() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(PROGRESS_FILE);
        for invalid in [
            "{",
            "[]",
            "{}",
            r#"{"progress":-0.1}"#,
            r#"{"progress":1.01}"#,
            r#"{"progress":"1"}"#,
        ] {
            fs::write(&file, invalid).unwrap();
            assert!(read_progress(dir.path()).is_none());
        }
        let valid = r#"{"progress":0.42,"epoch":42,"loss":0.031}"#;
        fs::write(&file, valid).unwrap();
        assert_eq!(read_progress(dir.path()).unwrap()["epoch"], 42);
        fs::write(
            &file,
            format!("{valid}{}", " ".repeat(MAX_PROGRESS_BYTES as usize)),
        )
        .unwrap();
        assert!(read_progress(dir.path()).is_none());
        let other = dir.path().join("other");
        fs::write(&other, valid).unwrap();
        fs::remove_file(&file).unwrap();
        symlink(other, &file).unwrap();
        assert!(read_progress(dir.path()).is_none());
    }
}
