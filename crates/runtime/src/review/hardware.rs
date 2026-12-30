//! Coarse, passive observations only. Don't run a subprocess for a network
//! request. Don't return device serial numbers, paths, hostnames or accounts.
use crate::Ledger;
use serde_json::{Value, json};
use std::{collections::BTreeMap, env, fs, path::Path};
use sundancer_beacon::Device;

#[cfg(target_os = "macos")]
fn sysctl(key: &std::ffi::CStr) -> Option<Vec<u8>> {
    let mut buf = [0u8; 256];
    let mut len = buf.len();
    // SAFETY: key is NUL terminated, buf is writable for len bytes. NULL
    // newp makes this a read-only call. The kernel supplies the byte count.
    let status = unsafe {
        libc::sysctlbyname(
            key.as_ptr(),
            buf.as_mut_ptr().cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    if status != 0 {
        return None;
    }
    Some(buf.get(..len)?.to_vec())
}

fn cpu_model() -> Option<String> {
    #[cfg(target_os = "macos")]
    let model = String::from_utf8(sysctl(c"machdep.cpu.brand_string")?).ok()?;
    #[cfg(not(target_os = "macos"))]
    let model = fs::read_to_string("/proc/cpuinfo")
        .ok()?
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            matches!(key.trim(), "model name" | "Hardware").then(|| value.to_owned())
        })?;
    let model: String = model
        .trim_end_matches('\0')
        .trim()
        .chars()
        .filter(|c| super::printable(*c))
        .take(96)
        .collect();
    (!model.is_empty()).then_some(model)
}

fn memory_mib() -> Option<u64> {
    #[cfg(target_os = "macos")]
    let bytes = u64::from_ne_bytes(sysctl(c"hw.memsize")?.try_into().ok()?);
    #[cfg(not(target_os = "macos"))]
    let bytes = {
        let kib = fs::read_to_string("/proc/meminfo")
            .ok()?
            .lines()
            .find_map(|line| {
                line.strip_prefix("MemTotal:")?
                    .split_whitespace()
                    .next()?
                    .parse::<u64>()
                    .ok()
            })?;
        let total = kib.checked_mul(1024)?;
        fs::read_to_string("/sys/fs/cgroup/memory.max")
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(total)
            .min(total)
    };
    Some(bytes / (1024 * 1024))
}

fn gpu() -> Option<&'static str> {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return Some("apple");
    }
    if Path::new("/dev/nvidiactl").exists() {
        return Some("nvidia");
    }
    let mut vendors = Vec::new();
    for entry in fs::read_dir("/sys/class/drm").ok()?.flatten() {
        let name = entry.file_name();
        if !name
            .to_string_lossy()
            .strip_prefix("renderD")
            .is_some_and(|n| n.parse::<u32>().is_ok())
        {
            continue;
        }
        if let Ok(code) = fs::read_to_string(entry.path().join("device/vendor")) {
            vendors.push(code.trim().to_owned());
        }
    }
    [("0x10de", "nvidia"), ("0x1002", "amd"), ("0x8086", "intel")]
        .into_iter()
        .find_map(|(code, name)| vendors.iter().any(|v| v == code).then_some(name))
}

fn load() -> Option<f64> {
    let mut value = 0.0;
    // SAFETY: one writable double for a request for one sample.
    let read = unsafe { libc::getloadavg(&mut value, 1) };
    (read == 1 && value.is_finite() && value >= 0.).then_some(value)
}

// Only the OS release. Never send a hostname, distro configuration or the
// contents of /etc/os-release. A missing field is normal in minimal images.
fn os_version() -> Option<String> {
    #[cfg(target_os = "macos")]
    let release = String::from_utf8(sysctl(c"kern.osproductversion")?).ok()?;
    #[cfg(not(target_os = "macos"))]
    let release = fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                line.strip_prefix("PRETTY_NAME=")
                    .map(|s| s.trim_matches('"').to_owned())
            })
        })
        .or_else(|| fs::read_to_string("/proc/sys/kernel/osrelease").ok())?;
    let text = release.trim_end_matches('\0').trim();
    (!text.is_empty() && text.len() <= 120 && text.chars().all(super::printable))
        .then(|| text.to_owned())
}

// Aggregate admission counts in a single read snapshot. Only explicitly
// advertised limits may appear by name, even if other grants are active.
fn occupancy(
    db: &rusqlite::Connection,
    limits: &BTreeMap<String, usize>,
) -> rusqlite::Result<(u64, u64, Value)> {
    let mut usage = serde_json::Map::new();
    for pool in limits.keys() {
        usage.insert(pool.clone(), json!({"launched":0, "queued":0}));
    }
    let mut stmt = db.prepare(
        "SELECT g.pool, count(*) FILTER (WHERE a.phase='launched'),
                count(*) FILTER (WHERE a.phase='queued')
         FROM attempts a JOIN grants g ON a.grant_id=g.id
         WHERE a.phase IN ('launched','queued') GROUP BY g.pool",
    )?;
    let mut rows = stmt.query([])?;
    let (mut running, mut waiting) = (0, 0);
    while let Some(row) = rows.next()? {
        let (pool, launched, queued): (String, u64, u64) = (row.get(0)?, row.get(1)?, row.get(2)?);
        running += launched;
        waiting += queued;
        if let Some(slot) = usage.get_mut(&pool) {
            *slot = json!({"launched":launched,"queued":queued});
        }
    }
    Ok((running, waiting, Value::Object(usage)))
}

pub(super) fn sample(dev: &Device, limits: &BTreeMap<String, usize>) -> Value {
    let jobs = Ledger::open(dev.home())
        .ok()
        .and_then(|ledger| occupancy(&ledger.db, limits).ok());
    let path = env::var_os("PATH").unwrap_or_default();
    let mut runtimes: Vec<_> = super::SCRIPTS
        .into_iter()
        .filter(|script| script.interpreter().is_some())
        .map(|script| script.runtime)
        .collect();
    for name in ["cargo", "rustc"] {
        if env::split_paths(&path).any(|p| super::executable(&p.join(name))) {
            runtimes.push(name);
        }
    }
    json!({
        "cpu_model":cpu_model(), "memory_mib":memory_mib(), "gpu_vendor":gpu(),
        "load_1m":load(), "running":jobs.as_ref().map(|v|v.0), "queued":jobs.as_ref().map(|v|v.1),
        "slot_usage":jobs.map(|v|v.2),
        "runtimes":runtimes, "os_version":os_version()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn occupancy_combines_missions_and_never_lists_private_pool_names() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE grants(id TEXT, pool TEXT, mission TEXT);
            CREATE TABLE attempts(grant_id TEXT, phase TEXT);
            INSERT INTO grants VALUES ('one','gpu','a'),('two','gpu','b'),('x','private','c');
            INSERT INTO attempts VALUES ('one','launched'),('two','queued'),('two','finished'),('x','launched');").unwrap();
        let limits = BTreeMap::from([("gpu".into(), 1), ("cpu".into(), 3)]);
        let (running, queued, slots) = occupancy(&db, &limits).unwrap();
        assert_eq!((running, queued), (2, 1));
        assert_eq!(
            slots,
            json!({"gpu":{"launched":1,"queued":1},"cpu":{"launched":0,"queued":0}})
        );
    }
}
