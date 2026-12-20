//! Controller side of the task and artifact methods.
use crate::{Artifact, Submit, valid_name};
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::Duration,
};
use sundancer_beacon::{Session, wire};
use tokio::{io::AsyncReadExt, time::timeout};

const CHUNK_IDLE: Duration = Duration::from_secs(30);

pub async fn submit(session: &Session, req: &Submit) -> Result<Value> {
    session
        .call("task.submit", serde_json::to_value(req)?)
        .await
}

pub async fn status(session: &Session, mission: &str, attempt: &str) -> Result<Value> {
    session
        .call(
            "task.status",
            json!({"mission_id":mission,"attempt_id":attempt}),
        )
        .await
}

pub async fn cancel(session: &Session, mission: &str, attempt: &str) -> Result<Value> {
    session
        .call(
            "task.cancel",
            json!({"mission_id":mission,"attempt_id":attempt}),
        )
        .await
}

pub fn artifacts(status: &Value) -> Result<Vec<Artifact>> {
    let list = status
        .get("artifacts")
        .context("results are listed once the attempt has ended")?;
    let artifacts: Vec<Artifact> = serde_json::from_value(list.clone())?;
    for a in &artifacts {
        ensure!(
            valid_name(&a.name) && a.digest.len() == 64,
            "remote listed an invalid artifact name"
        );
    }
    Ok(artifacts)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Meta {
    artifact_id: String,
    name: String,
    size: u64,
    offset: u64,
    length: u64,
    digest: String,
}

fn digest_file(path: &Path) -> Result<(String, u64)> {
    let mut file = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        hash.update(&buf[..n]);
    }
    let hex = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok((hex, total))
}

/// Download one artifact into `into`. An interrupted transfer resumes from
/// the partial file; nothing is published until length and digest match.
pub async fn fetch(
    session: &Session,
    mission: &str,
    artifact: &Artifact,
    into: &Path,
) -> Result<PathBuf> {
    ensure!(valid_name(&artifact.name), "invalid artifact name");
    fs::create_dir_all(into)?;
    let target = into.join(&artifact.name);
    if target.try_exists()? {
        let (digest, size) = digest_file(&target)?;
        ensure!(
            digest == artifact.digest && size == artifact.size,
            "{} already exists with different content",
            target.display()
        );
        return Ok(target);
    }
    let part = into.join(format!(".{}.part", artifact.name));
    let mut offset = match fs::symlink_metadata(&part) {
        Ok(meta) if meta.is_file() => meta.len(),
        Ok(_) => bail!("{} is not a regular file", part.display()),
        Err(_) => 0,
    };
    if offset > artifact.size {
        fs::remove_file(&part)?;
        offset = 0;
    }
    let (value, mut rx) = session
        .request(
            wire::ARTIFACT,
            "artifact.fetch",
            json!({"mission_id":mission,"artifact_id":artifact.artifact_id,"offset":offset}),
        )
        .await?;
    let meta: Meta = serde_json::from_value(value)?;
    ensure!(
        meta.artifact_id == artifact.artifact_id
            && meta.name == artifact.name
            && meta.size == artifact.size
            && meta.digest == artifact.digest
            && meta.offset == offset
            && meta.length == artifact.size - offset,
        "artifact metadata changed"
    );
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(&part)?;
    let mut remaining = meta.length;
    let mut buf = vec![0u8; 64 * 1024];
    while remaining > 0 {
        let want = remaining.min(buf.len() as u64) as usize;
        let n = timeout(CHUNK_IDLE, AsyncReadExt::read(&mut rx, &mut buf[..want])).await??;
        ensure!(n > 0, "transfer interrupted, run fetch again to resume");
        file.write_all(&buf[..n])?;
        remaining -= n as u64;
    }
    file.sync_all()?;
    drop(file);
    timeout(CHUNK_IDLE, wire::expect_fin(&mut rx)).await??;
    let (digest, size) = digest_file(&part)?;
    if digest != artifact.digest || size != artifact.size {
        fs::remove_file(&part)?;
        bail!("artifact digest mismatch, discarded the partial file");
    }
    fs::rename(&part, &target)?;
    Ok(target)
}
