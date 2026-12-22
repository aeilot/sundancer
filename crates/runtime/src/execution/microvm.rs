//! Experimental local BoxLite runner. Accept a single-platform OCI layout
//! from the operator. Never resolve a registry tag or connect a remote server.
use super::client;
use crate::ledger::{digest_reader, open_nofollow, private_dir};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
};

const MAX_METADATA: u64 = 4 * 1024 * 1024;
const MAX_LAYERS: u64 = 1024 * 1024 * 1024;
const CPUS: u32 = 1;
const MEMORY_MIB: u32 = 256;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub name: String,
    pub id: String,
    client: PathBuf,
}

fn host() -> Result<()> {
    ensure!(
        cfg!(any(
            all(target_os = "macos", target_arch = "aarch64"),
            all(
                target_os = "linux",
                any(target_arch = "x86_64", target_arch = "aarch64")
            )
        )),
        "BoxLite requires Apple silicon or a Linux KVM host"
    );
    #[cfg(target_os = "linux")]
    File::options()
        .read(true)
        .write(true)
        .open("/dev/kvm")
        .context("BoxLite requires access to /dev/kvm")?;
    Ok(())
}

pub fn status() -> Value {
    let cli = client("boxlite");
    json!({
        "backend":"boxlite", "experimental":true,
        "installed":cli.is_ok(), "host_check":host().err().map(|e|e.to_string()),
        "cpus":CPUS, "memory_mib":MEMORY_MIB, "network":false,
        "image":"single-platform Linux OCI layout",
    })
}

fn metadata(path: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    open_nofollow(path)?
        .take(MAX_METADATA + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX_METADATA, "OCI metadata too large");
    Ok(bytes)
}

fn sha(desc: &Value) -> Result<&str> {
    desc["digest"]
        .as_str()
        .and_then(|s| s.strip_prefix("sha256:"))
        .filter(|hash| {
            hash.len() == 64
                && hash
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        })
        .context("expected OCI sha256 digest")
}

fn document(blobs: &Path, desc: &Value) -> Result<(Value, Vec<u8>)> {
    let id = sha(desc)?;
    let bytes = metadata(&blobs.join(id))?;
    ensure!(
        desc["size"].as_u64() == Some(bytes.len() as u64)
            && format!("{:x}", Sha256::digest(&bytes)) == id,
        "OCI manifest or config changed"
    );
    Ok((serde_json::from_slice(&bytes)?, bytes))
}

fn layer(file: File, path: Option<&Path>, size: u64, digest: &str) -> Result<()> {
    let mut reader = file.take(size + 1);
    let actual = if let Some(dest) = path {
        // Validate the exact copy passed to the VMM, even if the source
        // changes during import. No archive ever gets extracted by Sundancer.
        let mut out = File::create_new(dest)?;
        let copied = std::io::copy(&mut reader, &mut out)?;
        ensure!(copied == size, "incorrect OCI layer size");
        out.flush()?;
        digest_reader(open_nofollow(dest)?, size)?
    } else {
        digest_reader(reader, size)?
    };
    ensure!(
        actual.0 == digest && actual.1 == size,
        "OCI layer digest mismatch"
    );
    Ok(())
}

/// Verify all referenced content. Optional materialization writes only the
/// immutable manifest, config and layers into a private image directory.
fn inspect(root: &Path, dest: Option<&Path>) -> Result<String> {
    let marker: Value = serde_json::from_slice(
        &metadata(&root.join("oci-layout"))
            .context("provide a local OCI image directory containing oci-layout and index.json")?,
    )?;
    ensure!(
        marker["imageLayoutVersion"] == "1.0.0",
        "unsupported OCI layout"
    );
    let index: Value = serde_json::from_slice(&metadata(&root.join("index.json"))?)?;
    let Some([desc]) = index["manifests"].as_array().map(Vec::as_slice) else {
        bail!("use a single-platform OCI image")
    };
    let blobs = root.join("blobs/sha256");
    ensure!(
        root.join("blobs").symlink_metadata()?.is_dir() && blobs.symlink_metadata()?.is_dir(),
        "expected local OCI blob directories"
    );
    let (manifest, manifest_bytes) = document(&blobs, desc)?;
    let layers = manifest["layers"]
        .as_array()
        .context("expected one image manifest, not an index")?;
    ensure!(
        manifest["schemaVersion"] == 2 && (1..=128).contains(&layers.len()),
        "invalid OCI manifest"
    );
    let (config, config_bytes) = document(&blobs, &manifest["config"])?;
    let architecture = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "amd64"
    };
    ensure!(
        config["os"] == "linux" && config["architecture"] == architecture,
        "provide a linux/{architecture} OCI image for this host"
    );
    let manifest_id = sha(desc)?;
    let target = dest.map(|p| p.join("blobs/sha256"));
    if let Some(path) = &target {
        private_dir(path)?;
        fs::write(path.join(manifest_id), manifest_bytes)?;
        fs::write(path.join(sha(&manifest["config"])?), config_bytes)?;
    }
    let mut remaining = MAX_LAYERS;
    let mut seen = std::collections::BTreeSet::new();
    for d in layers {
        let digest = sha(d)?;
        let size = d["size"].as_u64().context("missing OCI layer size")?;
        remaining = remaining
            .checked_sub(size)
            .context("OCI layers exceed 1 GiB")?;
        ensure!(
            d.get("urls").is_none(),
            "external OCI layers are not supported"
        );
        if seen.insert(digest) {
            let file = open_nofollow(&blobs.join(digest))?;
            layer(
                file,
                target.as_ref().map(|p| p.join(digest)).as_deref(),
                size,
                digest,
            )?;
        }
    }
    if let Some(dir) = dest {
        let pinned = json!({"schemaVersion":2,"manifests":[{
            "mediaType":"application/vnd.oci.image.manifest.v1+json","size":desc["size"],
            "digest":desc["digest"],"platform":{"architecture":architecture,"os":"linux"}
        }]});
        fs::write(dir.join("index.json"), serde_json::to_vec(&pinned)?)?;
        fs::write(dir.join("oci-layout"), br#"{"imageLayoutVersion":"1.0.0"}"#)?;
    }
    Ok(format!("sha256:{manifest_id}"))
}

/// One BoxLite CLI holds an exclusive runtime lock until it exits. Lease
/// the first idle private directory so parallel calls never share a runtime.
/// Each call still boots a fresh guest and --rm discards it on exit.
fn reserve(base: &Path) -> Result<(PathBuf, File)> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut index = 0usize;
    loop {
        let slot = base.join(format!("slot-{index}"));
        private_dir(&slot)?;
        let lease = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(slot.join("sundancer.lock"))?;
        match lease.try_lock() {
            Ok(()) => return Ok((slot, lease)),
            Err(fs::TryLockError::WouldBlock) => index += 1,
            Err(error) => return Err(error.into()),
        }
    }
}

impl Target {
    pub fn resolve(path: &Path) -> Result<Self> {
        host()?;
        let bin = client("boxlite")?;
        let path = path.canonicalize().context("missing OCI image directory")?;
        let name = path
            .to_str()
            .filter(|s| s.chars().all(crate::review::printable))
            .context("use a printable UTF-8 path")?;
        let id = inspect(&path, None)?;
        Ok(Self {
            name: name.into(),
            id,
            client: bin,
        })
    }

    pub fn verify(&self) -> Result<()> {
        host()?;
        ensure!(
            self.client.is_absolute() && self.client.is_file(),
            "BoxLite CLI unavailable"
        );
        ensure!(
            inspect(Path::new(&self.name), None)? == self.id,
            "approved microVM image changed"
        );
        Ok(())
    }

    pub(super) fn command(&self, home: &Path) -> Result<(Command, File)> {
        self.verify()?;
        let base = home.join("runtime/boxlite");
        private_dir(&base)?;
        let (runtime, lease) = reserve(&base)?;
        ensure!(
            !runtime.join("credentials.toml").try_exists()?,
            "BoxLite execution requires a local runtime without remote credentials"
        );
        let images = base.join("oci");
        private_dir(&images)?;
        let image = images.join(self.id.trim_start_matches("sha256:"));
        if !image.try_exists()? {
            let temp = tempfile::tempdir_in(&images)?;
            ensure!(
                inspect(Path::new(&self.name), Some(temp.path()))? == self.id,
                "approved microVM image changed"
            );
            // Concurrent attempts may finish the same immutable import.
            if let Err(error) = fs::rename(temp.path(), &image)
                && !image.try_exists()?
            {
                return Err(error.into());
            }
        }
        ensure!(
            image.symlink_metadata()?.is_dir() && inspect(&image, None)? == self.id,
            "BoxLite image cache failed verification"
        );
        let mut cmd = Command::new(&self.client);
        cmd.env_clear()
            .env("HOME", &runtime)
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
            .arg("--home")
            .arg(&runtime)
            .args([
                "run",
                "-i",
                "--rm",
                "--security=enable",
                "--network=disabled",
                "--cap-drop=ALL",
                "--user=65534:65534",
                "--workdir=/tmp",
                "--cpus",
            ])
            .arg(CPUS.to_string())
            .arg("--memory")
            .arg(MEMORY_MIB.to_string())
            .arg("--rootfs")
            .arg(image)
            .arg("/usr/bin/env");
        Ok((cmd, lease))
    }
}
