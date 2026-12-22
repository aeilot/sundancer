//! Controller side of the task and artifact methods.
use crate::{Artifact, Submit, valid_name};
use crate::{Ledger, matrix::Settings};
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
use sundancer_beacon::{Device, Dial, Session, wire};

/// The same controller identity may also be one of the workers. Its requests
/// use the private local node socket and the same grant checks as a peer.
pub(crate) enum Worker {
    Local(Device),
    Remote(Session),
}

pub(crate) fn failure_code(err: &anyhow::Error) -> Option<&str> {
    err.downcast_ref::<wire::Failure>()
        .map(|f| f.code.as_str())
        .or_else(|| err.downcast_ref::<crate::Refusal>().map(|f| f.0))
}

impl Drop for Worker {
    fn drop(&mut self) {
        // A cancelled stream or evicted idle transport may not reach close().
        // Tell the peer as soon as the last user releases this connection.
        if let Self::Remote(session) = self
            && session.conn.close_reason().is_none()
        {
            session.conn.close(0u32.into(), b"done");
        }
    }
}

impl Worker {
    pub(crate) async fn connect(dev: &Device, device: &str, settings: &Settings) -> Result<Self> {
        let dial = Dial {
            via: settings.routes.get(device).cloned(),
            no_mdns: settings.no_mdns,
            ..Default::default()
        };
        Self::dial(dev, device, dial).await
    }

    pub(crate) async fn dial(dev: &Device, device: &str, dial: Dial) -> Result<Self> {
        dev.member(device)?;
        if device == dev.id().to_string() {
            return Ok(Self::Local(dev.clone()));
        }
        Ok(Self::Remote(dial.node(dev, device.parse()?).await?))
    }

    pub(crate) async fn call(&self, method: &str, params: Value) -> Result<Value> {
        match self {
            Self::Remote(session) => session.call(method, params).await,
            Self::Local(dev) => {
                timeout(
                    Duration::from_secs(15),
                    crate::control::local(dev.home(), method, params),
                )
                .await?
            }
        }
    }

    /// An enqueue reply acknowledges a durable attempt, not a running job.
    /// Only a definite protocol refusal permits trying the old method. A
    /// timeout or lost reply must be reconciled against the original ID.
    pub(crate) async fn submit_direct(&self, req: &Submit, defer_launch: bool) -> Result<Value> {
        let request = serde_json::to_value(req)?;
        if defer_launch {
            let reply = self.call("task.enqueue", request.clone()).await;
            if !matches!(&reply, Err(e) if failure_code(e) == Some("UNSUPPORTED")) {
                return reply;
            }
        }
        self.call("task.submit", request).await
    }

    pub(crate) async fn status(&self, mission: &str, attempt: &str) -> Result<Value> {
        self.call(
            "task.status",
            json!({"mission_id":mission,"attempt_id":attempt}),
        )
        .await
    }

    pub(crate) async fn fetch(
        &self,
        mission: &str,
        artifact: &Artifact,
        into: &Path,
    ) -> Result<PathBuf> {
        match self {
            Self::Remote(session) => fetch(session, mission, artifact, into).await,
            Self::Local(dev) => {
                let input = local_result(dev, mission, artifact)?;
                let (target, part) = paths(into, artifact)?;
                if verified_existing(&target, artifact)? {
                    return Ok(target);
                }
                let mut out = open_part(&part)?;
                out.set_len(0)?;
                std::io::copy(&mut input.take(artifact.size), &mut out)?;
                publish(&part, &target, artifact, out)?;
                Ok(target)
            }
        }
    }

    /// Inline reads never reuse a cached object or leave a partial file.
    pub(crate) async fn read(
        &self,
        source: Source<'_>,
        item: &Artifact,
        limit: u64,
    ) -> Result<Vec<u8>> {
        ensure!(
            item.size <= limit,
            "file exceeds the {limit} byte inline limit"
        );
        let mut bytes = Vec::new();
        match self {
            Self::Remote(session) => receive(session, source, item, 0, &mut bytes).await?,
            Self::Local(dev) => {
                let input = match source {
                    Source::Input(_) => bail!("pipeline transfers cannot be read inline"),
                    Source::Result(mission) => local_result(dev, mission, item)?,
                    Source::Snapshot(share) => {
                        let request = crate::sharing::Fetch {
                            share_id: share.to_owned(),
                            digest: item.digest.clone(),
                            offset: 0,
                        };
                        let (meta, file, _, _) =
                            crate::sharing::open(dev, &dev.id().to_string(), &request)?;
                        ensure!(&meta == item, "snapshot metadata changed");
                        file
                    }
                };
                input.take(item.size + 1).read_to_end(&mut bytes)?;
            }
        }
        ensure!(
            bytes.len() as u64 == item.size
                && format!("{:x}", Sha256::digest(&bytes)) == item.digest,
            "file length or digest mismatch"
        );
        Ok(bytes)
    }

    pub(crate) async fn close(&self) {
        if let Self::Remote(session) = self {
            session.close().await;
        }
    }
}

fn local_result(dev: &Device, mission: &str, artifact: &Artifact) -> Result<fs::File> {
    let ledger = Ledger::open(dev.home())?;
    let (item, record, source) = ledger.artifact(&artifact.artifact_id)?;
    ensure!(
        record.peer == dev.id().to_string() && record.mission == mission && &item == artifact,
        crate::Refusal("DENIED")
    );
    ledger.authorize(dev, &record.peer, mission, &record.grant_id)?;
    Ledger::open_result(dev.home(), &record.job, &source)
}
use tokio::{io::AsyncReadExt, time::timeout};

/// Distinguish temporary transport interruption from a local output error.
#[derive(Debug)]
pub(crate) struct Interrupted;
impl std::fmt::Display for Interrupted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("transfer interrupted")
    }
}
impl std::error::Error for Interrupted {}

const CHUNK_IDLE: Duration = Duration::from_secs(30);

// Preserve an older worker's status for review, without advertising
// intermediate files as retrievable results.
fn task_reply(mut reply: Value) -> Value {
    if let Some(fields) = reply.as_object_mut()
        && !fields
            .get("state")
            .and_then(Value::as_str)
            .is_some_and(crate::recorded_outcome)
    {
        fields.remove("artifacts");
    }
    reply
}

pub async fn submit(session: &Session, req: &Submit) -> Result<Value> {
    session
        .call("task.submit", serde_json::to_value(req)?)
        .await
        .map(task_reply)
}

pub async fn status(session: &Session, mission: &str, attempt: &str) -> Result<Value> {
    session
        .call(
            "task.status",
            json!({"mission_id":mission,"attempt_id":attempt}),
        )
        .await
        .map(task_reply)
}

pub async fn cancel(session: &Session, mission: &str, attempt: &str) -> Result<Value> {
    session
        .call(
            "task.cancel",
            json!({"mission_id":mission,"attempt_id":attempt}),
        )
        .await
        .map(task_reply)
}

pub fn artifacts(status: &Value) -> Result<Vec<Artifact>> {
    ensure!(
        status["state"] != "unknown",
        "task outcome unknown, check the original worker before fetching results"
    );
    let list = status
        .get("artifacts")
        .context("results are listed once the attempt has ended")?;
    let artifacts: Vec<Artifact> = serde_json::from_value(list.clone())?;
    let mut names = std::collections::HashSet::new();
    for a in &artifacts {
        ensure!(
            valid_name(&a.name)
                && names.insert(a.name.to_ascii_lowercase())
                && a.digest.len() == 64
                && a.digest.bytes().all(|c| c.is_ascii_hexdigit()),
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

pub(crate) fn read_regular(path: &Path) -> Result<fs::File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(path)?;
    let meta = file.metadata()?;
    ensure!(meta.is_file(), "expected regular file");
    Ok(file)
}

pub(crate) fn digest_file(path: &Path) -> Result<(String, u64)> {
    digest_reader(read_regular(path)?)
}

pub(crate) fn digest_reader(mut file: impl Read) -> Result<(String, u64)> {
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

/// Copy an already collected artifact without replacing existing paths.
/// Read the source through the same regular-file check used for previews.
pub(crate) fn export_verified(source: &Path, item: &Artifact, into: &Path) -> Result<PathBuf> {
    ensure!(valid_name(&item.name), "invalid artifact name");
    fs::create_dir_all(into)?;
    ensure!(into.symlink_metadata()?.is_dir(), "use a regular directory");
    let target = into.join(&item.name);
    let temp = into.join(format!(".sundancer-{}.part", uuid::Uuid::new_v4().simple()));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&temp)?;
    let result = (|| -> Result<PathBuf> {
        let input = read_regular(source)?;
        std::io::copy(&mut input.take(item.size.saturating_add(1)), &mut file)?;
        file.sync_all()?;
        let (hash, size) = digest_file(&temp)?;
        ensure!(
            size == item.size && hash == item.digest,
            "artifact digest mismatch"
        );
        fs::hard_link(&temp, &target)
            .context("could not publish result, choose an unused name or directory")?;
        Ok(target)
    })();
    fs::remove_file(&temp)?;
    result
}

fn paths(into: &Path, artifact: &Artifact) -> Result<(PathBuf, PathBuf)> {
    ensure!(valid_name(&artifact.name), "invalid artifact name");
    fs::create_dir_all(into)?;
    ensure!(
        fs::symlink_metadata(into)?.is_dir(),
        "invalid task directory"
    );
    Ok((
        into.join(&artifact.name),
        into.join(format!(".{}.part", artifact.name)),
    ))
}

fn verified_existing(target: &Path, artifact: &Artifact) -> Result<bool> {
    match fs::symlink_metadata(target) {
        Ok(meta) => ensure!(meta.is_file(), "target is not a regular file"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    }
    let (digest, size) = digest_file(target)?;
    ensure!(
        digest == artifact.digest && size == artifact.size,
        "{} already exists with different content",
        target.display()
    );
    Ok(true)
}

fn open_part(part: &Path) -> Result<fs::File> {
    use std::os::unix::fs::MetadataExt;
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(part)?;
    let meta = file.metadata()?;
    ensure!(meta.is_file() && meta.nlink() == 1, "invalid partial file");
    file.try_lock().context("another download is active")?;
    Ok(file)
}

fn publish(part: &Path, target: &Path, artifact: &Artifact, file: fs::File) -> Result<()> {
    file.sync_all()?;
    install(part, target, artifact, file)
}

fn install(part: &Path, target: &Path, artifact: &Artifact, _lock: fs::File) -> Result<()> {
    let (digest, size) = digest_file(part)?;
    if digest != artifact.digest || size != artifact.size {
        fs::remove_file(part)?;
        bail!("artifact digest mismatch, discarded the partial file");
    }
    // Atomic publication without overwriting an existing result or a symlink.
    fs::hard_link(part, target)?;
    fs::remove_file(part)?;
    Ok(())
}

/// Download one artifact into `into`. An interrupted transfer resumes from
/// the partial file; nothing is published until length and digest match.
pub async fn fetch(
    session: &Session,
    mission: &str,
    artifact: &Artifact,
    into: &Path,
) -> Result<PathBuf> {
    download(session, Source::Result(mission), artifact, into).await
}

pub(crate) enum Source<'a> {
    Result(&'a str),
    Snapshot(&'a str),
    Input(&'a crate::inputs::Claim),
}

pub(crate) async fn download(
    session: &Session,
    source: Source<'_>,
    artifact: &Artifact,
    into: &Path,
) -> Result<PathBuf> {
    Ok(download_measured(session, source, artifact, into).await?.0)
}

/// None means an already verified object. Some(0) includes a new empty file
/// or a complete partial file that still needed its final acknowledgement.
pub(crate) async fn download_measured(
    session: &Session,
    source: Source<'_>,
    artifact: &Artifact,
    into: &Path,
) -> Result<(PathBuf, Option<u64>)> {
    let (target, part) = paths(into, artifact)?;
    if verified_existing(&target, artifact)? {
        return Ok((target, None));
    }
    let mut file = open_part(&part)?;
    let mut offset = file.metadata()?.len();
    if offset > artifact.size {
        file.set_len(0)?;
        offset = 0;
    }
    let snapshot = matches!(source, Source::Snapshot(_));
    receive(session, source, artifact, offset, &mut file).await?;
    if snapshot {
        // Keep the lock through publication. Cancelling the transfer can
        // leave a synced partial file, but can never publish the object.
        let file = tokio::task::spawn_blocking(move || file.sync_all().map(|()| file)).await??;
        install(&part, &target, artifact, file)?;
    } else {
        publish(&part, &target, artifact, file)?;
    }
    Ok((target, Some(artifact.size - offset)))
}

async fn receive(
    session: &Session,
    source: Source<'_>,
    artifact: &Artifact,
    offset: u64,
    out: &mut impl Write,
) -> Result<()> {
    let (method, request) = match source {
        Source::Input(claim) => ("input.fetch", json!({"claim":claim,"offset":offset})),
        Source::Result(mission) => (
            "artifact.fetch",
            json!({"mission_id":mission,"artifact_id":artifact.artifact_id,"offset":offset}),
        ),
        Source::Snapshot(id) => (
            "snapshot.fetch",
            json!({"share_id":id,"digest":artifact.digest,"offset":offset}),
        ),
    };
    let (value, mut rx) = session
        .request(wire::ARTIFACT, method, request)
        .await
        .context(Interrupted)?;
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
    let mut remaining = meta.length;
    let mut buf = vec![0u8; 64 * 1024];
    while remaining > 0 {
        let want = remaining.min(buf.len() as u64) as usize;
        let n = timeout(CHUNK_IDLE, AsyncReadExt::read(&mut rx, &mut buf[..want]))
            .await
            .context(Interrupted)?
            .context(Interrupted)?;
        ensure!(n > 0, Interrupted);
        out.write_all(&buf[..n])?;
        remaining -= n as u64;
    }
    timeout(CHUNK_IDLE, wire::expect_fin(&mut rx))
        .await
        .context(Interrupted)?
        .context(Interrupted)?;
    Ok(())
}

#[cfg(test)]
mod export_tests {
    use super::*;

    #[test]
    fn local_copy_checks_bytes_and_never_replaces_an_output() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let source = temp.path().join("receipt.csv");
        let into = temp.path().join("downloads");
        fs::write(&source, b"col\n42\n")?;
        let (digest, size) = digest_file(&source)?;
        let mut artifact = Artifact {
            name: "out.csv".into(),
            artifact_id: "file".into(),
            digest,
            size,
        };
        let target = into.join(&artifact.name);
        fs::write(&source, b"col\n43\n")?;
        assert!(export_verified(&source, &artifact, &into).is_err());
        assert!(!target.exists() && fs::read_dir(&into)?.next().is_none());
        fs::write(&source, b"col\n42\n")?;
        artifact.size -= 1;
        assert!(export_verified(&source, &artifact, &into).is_err());
        artifact.size += 1;
        let alias = temp.path().join("link");
        std::os::unix::fs::symlink(&source, &alias)?;
        assert!(export_verified(&alias, &artifact, &into).is_err());
        assert_eq!(export_verified(&source, &artifact, &into)?, target);
        assert_eq!(fs::read(&target)?, b"col\n42\n");
        fs::write(&target, b"user copy")?;
        assert!(export_verified(&source, &artifact, &into).is_err());
        assert_eq!(fs::read(&target)?, b"user copy");
        assert_eq!(fs::read_dir(&into)?.count(), 1);
        Ok(())
    }
}
