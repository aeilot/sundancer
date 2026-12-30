//! Manage only the default background worker launched by this workspace.
//! No signal is sent to a PID. Ignition owns cancellation and process cleanup.
use crate::controller;
use anyhow::{Result, bail, ensure};
use serde::Serialize;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use sundancer_beacon::{Device, now_ms};
use sundancer_ignition::{Job, Spec, Store};
use sundancer_runtime::{Ledger, control};

#[derive(Debug, Serialize, PartialEq)]
pub(crate) struct Status {
    pub endpoint: String,
    pub state: &'static str,
    pub version: Option<String>,
    pub cli_version: &'static str,
    pub nearby_pairing: bool,
    pub job: Option<String>,
}

impl Status {
    pub fn check_managed(&self) -> Result<()> {
        ensure!(
            self.state != "unresponsive",
            ui_text!(
                "worker not responding. Check sundancer node status and job logs. No process was stopped"
            )
        );
        ensure!(
            self.state == "stopped" || self.job.is_some(),
            ui_text!(
                "worker is in the foreground or managed elsewhere. Stop it in its own terminal after work finishes. No process was stopped"
            )
        );
        Ok(())
    }
}

async fn probe(dev: &Device) -> Option<Value> {
    let check = async {
        let v = match control::local(dev.home(), "worker.status", json!({})).await {
            Ok(v) => v,
            Err(_) => control::local(dev.home(), "node.capabilities", json!({}))
                .await
                .ok()?,
        };
        (v["endpoint"] == dev.id().to_string()).then_some(v)
    };
    tokio::time::timeout(Duration::from_secs(3), check)
        .await
        .ok()
        .flatten()
}

// Older versions don't report a PID on the private control channel.
// A default worker can start on loopback with mDNS unavailable. Its receipt
// must describe this device, but mDNS availability is not proof of ownership.
fn legacy_receipt_matches(bytes: &[u8], endpoint: &str) -> bool {
    let Ok(receipt) = serde_json::from_slice::<Value>(bytes) else {
        return false;
    };
    receipt["endpoint"] == endpoint
        && receipt["mdns"].is_boolean()
        && receipt["addresses"].is_array()
}

// The macOS npm launcher through 1.6 passed the spelling of a relative
// bin symlink to exec. The kernel reports the physical executable instead.
// Only reconstruct the two standard npm link targets for fingerprint
// comparison. These paths are never opened, launched or used as signal targets.
fn legacy_npm_paths(binary: &std::path::Path) -> Vec<std::path::PathBuf> {
    if !binary.ends_with("node_modules/sundancer/native/macos-arm64") {
        return Vec::new();
    }
    let modules = binary.ancestors().nth(3).unwrap();
    let mut paths = vec![modules.join(".bin/../sundancer/native/macos-arm64")];
    if let Some(lib) = modules.parent()
        && lib.ends_with("lib")
        && let Some(prefix) = lib.parent()
    {
        paths.push(prefix.join("bin/../lib/node_modules/sundancer/native/macos-arm64"));
    }
    paths
}

// Darwin reports the physical path via proc_pidpath. The stored command
// fingerprint can use the /var or /tmp spelling even for a standalone CLI.
// Reconstruct only these system aliases, never an arbitrary user symlink.
fn darwin_aliases(binary: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut paths = legacy_npm_paths(binary);
    if let Ok(relative) = binary.strip_prefix("/private")
        && (relative.starts_with("var") || relative.starts_with("tmp"))
    {
        let alias = std::path::Path::new("/").join(relative);
        paths.extend(legacy_npm_paths(&alias));
        paths.push(alias);
    }
    paths
}

#[cfg(any(target_os = "macos", test))]
fn linked_command(line: &[u8]) -> Option<std::path::PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let name = line.strip_suffix(b"\n")?;
    if name.iter().any(|b| b.is_ascii_control()) {
        return None;
    }
    let path = std::path::Path::new(std::ffi::OsStr::from_bytes(name));
    (path.is_absolute() && path.ends_with("bin/sundancer")).then(|| path.to_owned())
}

// Homebrew and uv can launch via a bin/sundancer link that proc_pidpath
// resolves. Ask only for the command name of the PID confirmed by the private
// worker channel. The link may have changed since launch. Never follow it or
// execute this string, only compare the original full Spec with the stored job.
#[cfg(target_os = "macos")]
fn darwin_linked_command(pid: u64) -> Option<std::path::PathBuf> {
    let output = std::process::Command::new("/bin/ps")
        .args(["-ww", "-p", &pid.to_string(), "-o", "comm="])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    linked_command(&output.stdout)
}

fn managed(dev: &Device, store: &Store, job: &Job, info: &Value) -> Result<bool> {
    if !job.active()
        || job.pid.is_none()
        || !job
            .id
            .strip_prefix("node-")
            .is_some_and(|t| t.parse::<u64>().is_ok())
    {
        return Ok(false);
    }
    let reported_pid = info["pid"].as_u64();
    if let Some(pid) = reported_pid {
        if job.pid.map(u64::from) != Some(pid) {
            return Ok(false);
        }
    } else {
        let mut out = vec![];
        store.log_tail(&job.id, false, Some(16384), &mut out)?;
        if !legacy_receipt_matches(&out, &dev.id().to_string()) {
            return Ok(false);
        }
    }
    let physical = job.executable();
    let aliases = physical
        .as_deref()
        .filter(|_| cfg!(target_os = "macos"))
        .map(darwin_aliases)
        .unwrap_or_default();
    let binaries = std::iter::once(std::env::current_exe()?)
        .chain(physical)
        .chain(aliases);
    // Keep the lookup lazy. Older workers without a PID use only the paths above.
    #[cfg(target_os = "macos")]
    let binaries = binaries.chain(reported_pid.into_iter().filter_map(darwin_linked_command));
    for binary in binaries {
        let spec = Spec::new(
            Some(job.id.clone()),
            vec![binary.into_os_string(), "node".into(), "serve".into()],
            None,
        )?
        .with_cwd(Some(dev.home().canonicalize()?))?;
        if spec.matches_job(job)? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) async fn status(dev: &Device) -> Result<Status> {
    let mut s = Status {
        endpoint: dev.id().to_string(),
        state: "stopped",
        version: None,
        cli_version: env!("CARGO_PKG_VERSION"),
        nearby_pairing: false,
        job: None,
    };
    let Some(info) = probe(dev).await else {
        if dev.listener_active()? {
            s.state = "unresponsive";
        }
        return Ok(s);
    };
    s.state = "running";
    s.version = info["version"].as_str().map(String::from);
    s.nearby_pairing = info["nearby_pairing"] == true;
    let store = Store::open(dev.home())?;
    for job in store.list()? {
        if managed(dev, &store, &job, &info)? {
            ensure!(
                s.job.is_none(),
                ui_text!("more than one worker matched. Check job list")
            );
            s.job = Some(job.id);
        }
    }
    Ok(s)
}

pub(crate) struct Serving {
    pub message: String,
    pub nearby: bool,
}

fn stop(dev: &Device, id: &str) -> Result<()> {
    let store = Store::open(dev.home())?;
    Ledger::stop_for_restart(dev.home(), &store, || {
        ensure!(
            store.cancel(id)?.active(),
            ui_text!("the worker already exited")
        );
        let deadline = Instant::now() + Duration::from_secs(6);
        while store.status(id)?.active() || dev.listener_active()? {
            ensure!(
                Instant::now() < deadline,
                ui_text!("shutdown is still pending. Check sundancer node status")
            );
            std::thread::sleep(Duration::from_millis(60));
        }
        Ok(())
    })
}

async fn launch(dev: &Device) -> Result<Serving> {
    let store = Store::open(dev.home())?;
    let job = controller::spawn(
        dev.home(),
        &store,
        format!("node-{}", now_ms()),
        vec!["node".into(), "serve".into()],
    )?;
    for _ in 0..75 {
        if let Some(info) = probe(dev).await
            && info["pid"].as_u64() == store.status(&job.id)?.pid.map(u64::from)
            && info["pid"].is_number()
        {
            return Ok(Serving {
                message: ui_format!(
                    "Serving as {}  ·  job {}",
                    &dev.id().to_string()[..8],
                    job.id
                ),
                nearby: info["nearby_pairing"] == true,
            });
        }
        if !store.status(&job.id)?.active() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(80)).await;
    }
    bail!("Check sundancer job logs {} --stderr", job.id)
}

pub(crate) async fn ensure_running(dev: &Device) -> Result<Serving> {
    let _guard = dev.lifecycle_lease()?;
    if let Some(v) = probe(dev).await {
        let nearby = v["nearby_pairing"] == true;
        let message = if nearby {
            ui_text!("This device is already serving.")
        } else {
            ui_text!(
                "This device is already serving. Use /restart to upgrade its worker for nearby pairing."
            )
        };
        return Ok(Serving {
            message: message.into(),
            nearby,
        });
    }
    ensure!(
        !dev.listener_active()?,
        ui_text!("a worker holds this workspace. Check sundancer node status")
    );
    launch(dev).await
}

pub(crate) async fn restart(dev: &Device, reviewed: Option<&Status>) -> Result<Status> {
    let _guard = dev.lifecycle_lease()?;
    let old = status(dev).await?;
    ensure!(
        reviewed.is_none_or(|expected| expected == &old),
        ui_text!("worker changed. Review /restart again")
    );
    old.check_managed()?;
    if let Some(job) = old.job {
        stop(dev, &job)?;
    }
    launch(dev).await?;
    let running = status(dev).await?;
    ensure!(
        running.job.is_some() && running.version.as_deref() == Some(env!("CARGO_PKG_VERSION")),
        ui_text!("could not confirm the new worker. Check sundancer node status")
    );
    Ok(running)
}

/// Called only by an explicitly started login service. Keep custom and
/// newer workers intact. The normal restart guard defers a busy upgrade.
pub(crate) async fn maintain(dev: &Device) -> Result<Option<String>> {
    let _lease = dev.lifecycle_lease()?;
    if let Some(info) = probe(dev).await {
        let Some(worker) = info["version"]
            .as_str()
            .and_then(|s| semver::Version::parse(s).ok())
        else {
            return Ok(None);
        };
        if worker >= semver::Version::parse(env!("CARGO_PKG_VERSION"))? {
            return Ok(None);
        }
        let old = status(dev).await?;
        let Some(job) = old.job else { return Ok(None) };
        stop(dev, &job)?;
    } else {
        ensure!(!dev.listener_active()?, "worker is starting or unavailable");
    }
    launch(dev).await?;
    Ok(status(dev).await?.job)
}

/// Stopping the login service never takes ownership of a pre-existing
/// worker. A busy worker is deliberately left serving its accepted work.
pub(crate) async fn release(dev: &Device, owned: &str) -> Result<()> {
    let _lease = dev.lifecycle_lease()?;
    if status(dev).await?.job.as_deref() == Some(owned) {
        stop(dev, owned)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linked_command_accepts_only_one_absolute_package_launcher() {
        let path = "/Volumes/My Tools/bin/sundancer";
        assert_eq!(
            linked_command(format!("{path}\n").as_bytes()).as_deref(),
            Some(std::path::Path::new(path))
        );
        for line in [
            "",
            "bin/sundancer\n",
            "/tmp/bin/sundancer node serve\n",
            "/tmp/bin/sundancer\n/opt/bin/sundancer\n",
            "/tmp/otherbin/sundancer\n",
            "/tmp/bin/sundancer",
            "/tmp/\0/bin/sundancer\n",
        ] {
            assert_eq!(linked_command(line.as_bytes()), None);
        }
    }

    #[test]
    fn darwin_aliases_cover_native_and_npm_workers_only_under_system_prefixes() {
        use std::path::Path;
        for alias in ["/var/folders/a b/bin/sundancer", "/tmp/bin/sundancer"] {
            let physical = format!("/private{alias}");
            assert_eq!(darwin_aliases(Path::new(&physical)), [Path::new(alias)]);
        }
        for path in [
            "/private/variant/bin/sundancer",
            "/private/tmp2/sundancer",
            "/users/private/var/sundancer",
            "/opt/bin/sundancer",
        ] {
            assert!(darwin_aliases(Path::new(path)).is_empty());
        }
        let npm = Path::new("/private/tmp/lib/node_modules/sundancer/native/macos-arm64");
        let aliases = darwin_aliases(npm);
        assert!(
            aliases.contains(&"/tmp/bin/../lib/node_modules/sundancer/native/macos-arm64".into())
        );
        assert!(aliases.contains(
            &"/private/tmp/lib/node_modules/.bin/../sundancer/native/macos-arm64".into()
        ));
    }

    #[test]
    fn npm_compatibility_only_reconstructs_known_launcher_spellings() {
        use std::path::Path;
        let global = Path::new("/a b/lib/node_modules/sundancer/native/macos-arm64");
        let aliases = legacy_npm_paths(global);
        assert_eq!(aliases.len(), 2);
        assert_eq!(
            aliases[1],
            Path::new("/a b/bin/../lib/node_modules/sundancer/native/macos-arm64")
        );
        let local = Path::new("/local/node_modules/sundancer/native/macos-arm64");
        assert_eq!(
            legacy_npm_paths(local),
            [Path::new(
                "/local/node_modules/.bin/../sundancer/native/macos-arm64"
            )]
        );
        assert!(legacy_npm_paths(Path::new("/tmp/native/macos-arm64")).is_empty());
        assert!(
            legacy_npm_paths(Path::new("/lib/node_modules/other/native/macos-arm64")).is_empty()
        );
    }

    #[test]
    fn legacy_worker_identity_is_independent_of_discovery() {
        for mdns in [false, true] {
            let receipt = json!({
                "endpoint": "owner",
                "addresses": ["127.0.0.1:39123"],
                "mdns": mdns,
            });
            let bytes = serde_json::to_vec(&receipt).unwrap();
            assert!(legacy_receipt_matches(&bytes, "owner"));
            assert!(!legacy_receipt_matches(&bytes, "other"));
        }
        for value in [
            json!({ "endpoint": "owner" }),
            json!({ "endpoint": "owner", "addresses": [], "mdns": "true" }),
            json!({ "endpoint": "owner", "addresses": "invalid", "mdns": true }),
        ] {
            assert!(!legacy_receipt_matches(
                &serde_json::to_vec(&value).unwrap(),
                "owner"
            ));
        }
        assert!(!legacy_receipt_matches(b"partial", "owner"));
    }
}
