use super::*;
use crate::{
    Context, Ledger, Submit, client,
    ledger::{self, private_dir},
    params,
};
use anyhow::bail;
use serde_json::{Value, json};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::Arc,
};
use sundancer_beacon::{Dial, wire::Failure};
use sundancer_ignition::Store;
use tokio::task::spawn_blocking;

/// The authenticated requester is the destination. The controller cannot
/// supply another recipient or an arbitrary network address.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Claim {
    controller: String,
    mission: String,
    binding: Binding,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fetch {
    pub claim: Claim,
    pub offset: u64,
}

pub(crate) fn authorize_export(dev: &Device, receiver: &str, claim: &Claim) -> Result<()> {
    let b = &claim.binding;
    ensure!(
        b.device == dev.id().to_string() && b.valid(),
        Refusal("INVALID_ARGUMENT")
    );
    let ledger = Ledger::open(dev.home())?;
    let grant = ledger.authorize(dev, &claim.controller, &claim.mission, &b.grant)?;
    ensure!(
        grant
            .file_policy
            .exports_to(dev, &b.artifact.name, receiver)
            && grant.outputs.contains(&b.artifact.name),
        Refusal("DENIED")
    );
    let (item, record, _) = ledger.artifact(&b.artifact.artifact_id)?;
    ensure!(
        record.peer == claim.controller
            && record.mission == claim.mission
            && record.task == b.task
            && record.attempt == b.attempt
            && record.grant_id == b.grant
            && item == b.artifact,
        Refusal("INTEGRITY")
    );
    let job = Store::open(dev.home())?.status(&record.job)?;
    ensure!(
        job.state == "succeeded" && job.exit_code == Some(0),
        Refusal("OUTCOME_UNKNOWN")
    );
    Ok(())
}

/// The stream contains the approved bytes with the receiver's flat name.
/// The original name and all other attributes were checked before opening.
pub(crate) fn open(
    dev: &Device,
    receiver: &str,
    req: &Fetch,
) -> Result<(Artifact, File, u64, String)> {
    authorize_export(dev, receiver, &req.claim)?;
    let b = &req.claim.binding;
    let (mut item, _, path) = Ledger::open(dev.home())?.artifact(&b.artifact.artifact_id)?;
    ensure!(
        item == b.artifact && req.offset <= item.size,
        Refusal("INTEGRITY")
    );
    let mut file = Ledger::open_artifact(&path).map_err(|_| Refusal("INTEGRITY"))?;
    ensure!(file.metadata()?.len() == item.size, Refusal("INTEGRITY"));
    file.seek(SeekFrom::Start(req.offset))?;
    item.name.clone_from(&b.alias);
    Ok((item, file, b.artifact.size - req.offset, b.grant.clone()))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Delivery {
    pub task: Submit,
    pub inputs: Vec<Binding>,
}

struct Pending {
    dir: PathBuf,
    _lock: File,
}

fn incoming(ledger: &Ledger, job: &str) -> Result<PathBuf> {
    let work = ledger.workdir(job)?;
    let dir = work.with_file_name("incoming");
    private_dir(&dir)?;
    Ok(dir)
}

fn check(ctx: &Context, peer: &str, request: &Delivery) -> Result<Option<PathBuf>> {
    let task = &request.task;
    ensure!(
        !request.inputs.is_empty()
            && task.queue.is_none()
            && harness::attempt(&task.task_id).is_ok_and(|a| a == task.attempt_id)
            && ctx.groups.get(&task.mission_id).is_none(),
        Refusal("INVALID_ARGUMENT")
    );
    let ledger = Ledger::open(ctx.dev.home())?;
    let grant = ctx.check_submission(&ledger, peer, task, &request.inputs)?;
    match ledger.attempt(peer, &task.mission_id, &task.attempt_id) {
        Ok(_) => return Ok(None), // accept() compares the entire durable request again.
        Err(e) if client::failure_code(&e) == Some("NOT_FOUND") => {}
        Err(e) => return Err(e),
    }
    ensure!(
        crate::plan::ProgramInfo::read(&ledger, &grant)?.remaining_runs != Some(0),
        Refusal("BUDGET_EXCEEDED")
    );
    let job = Ledger::job_id(peer, &task.mission_id, &task.attempt_id);
    Ok(Some(incoming(&ledger, &job)?))
}

fn active(dir: &Path) -> Result<()> {
    ensure!(!dir.join(".cancelled").try_exists()?, Refusal("DENIED"));
    Ok(())
}

/// Cancellation can arrive before the first acknowledgement. Serialize the
/// final admission with this decision, never with a long-running download.
/// A recorded attempt instead follows the ordinary task.cancel path.
pub(crate) fn cancel(ctx: &Context, peer: &str, request: Delivery) -> Result<Value> {
    let _guard = ctx.admission.lock().unwrap_or_else(|e| e.into_inner());
    let Some(dir) = check(ctx, peer, &request)? else {
        return Ok(json!({"cancelled":false}));
    };
    seal(&dir, &request)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(dir.join(".cancelled"))?;
    ensure!(file.metadata()?.is_file(), Refusal("INTEGRITY"));
    file.sync_all()?;
    File::open(dir)?.sync_all()?;
    Ok(json!({"cancelled":true}))
}

/// Never spend a use on a transfer failure. Seal the exact pending request
/// separately, so a restarted transfer cannot mix different source attempts.
fn prepare(ctx: &Context, peer: &str, request: &Delivery) -> Result<Option<Pending>> {
    let _guard = ctx.admission.lock().unwrap_or_else(|e| e.into_inner());
    let Some(dir) = check(ctx, peer, request)? else {
        return Ok(None);
    };
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(dir.join(".transfer.lock"))?;
    ensure!(lock.metadata()?.is_file(), Refusal("INTEGRITY"));
    lock.try_lock().map_err(|_| Refusal("BUSY"))?;
    seal(&dir, request)?;
    active(&dir)?;
    Ok(Some(Pending { dir, _lock: lock }))
}

fn seal(dir: &Path, request: &Delivery) -> Result<()> {
    let path = dir.join(".binding.json");
    let bytes = serde_json::to_vec(request)?;
    match Ledger::open_artifact(&path) {
        Ok(file) => {
            let mut stored = Vec::new();
            file.take(bytes.len() as u64 + 1).read_to_end(&mut stored)?;
            ensure!(stored == bytes, Refusal("CONFLICT"));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let mut temp = tempfile::NamedTempFile::new_in(dir)?;
            temp.write_all(&bytes)?;
            temp.as_file().sync_all()?;
            temp.persist_noclobber(&path)?;
            File::open(dir)?.sync_all()?;
        }
        Err(_) => bail!(Refusal("INTEGRITY")),
    }
    Ok(())
}

pub(crate) fn verify(path: &Path, item: &Artifact) -> Result<()> {
    let file = Ledger::open_artifact(path)?;
    ensure!(file.metadata()?.len() == item.size, Refusal("INTEGRITY"));
    let (digest, size) = ledger::digest_reader(file, item.size)?;
    ensure!(
        digest == item.digest && size == item.size,
        Refusal("INTEGRITY")
    );
    Ok(())
}

fn named(b: &Binding) -> Artifact {
    Artifact {
        name: b.alias.clone(),
        ..b.artifact.clone()
    }
}

fn copy_once(source: &Path, item: &Artifact, dir: &Path) -> Result<()> {
    let path = dir.join(&item.name);
    match fs::symlink_metadata(&path) {
        Ok(_) => verify(&path, item),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            client::export_verified(source, item, dir)?;
            Ok(())
        }
        Err(e) => Err(e.into()),
    }
}

fn transfer_error(err: anyhow::Error) -> anyhow::Error {
    if let Some(f) = err.downcast_ref::<Failure>() {
        return Refusal(match f.code.as_str() {
            "BUSY" | "NOT_READY" | "NO_QUORUM" => "NOT_READY",
            "EXPIRED" => "EXPIRED",
            "DENIED" => "DENIED",
            "UNSUPPORTED" => "UNSUPPORTED",
            _ => "INTEGRITY",
        })
        .into();
    }
    if err.is::<client::Interrupted>() || err.is::<tokio::time::error::Elapsed>() {
        return Refusal("NOT_READY").into();
    }
    Refusal("INTEGRITY").into()
}

async fn transfer(ctx: &Context, claim: &Claim, dir: &Path) -> Result<()> {
    let dev = &ctx.dev;
    let b = &claim.binding;
    let item = named(b);
    if b.device == dev.id().to_string() {
        authorize_export(dev, &b.device, claim)?;
        let (_, _, path) = Ledger::open(dev.home())?.artifact(&item.artifact_id)?;
        verify(&path, &item).map_err(|_| Refusal("INTEGRITY"))?;
        copy_once(&path, &item, dir).map_err(|_| Refusal("INTEGRITY"))?;
    } else {
        let dial = Dial {
            no_mdns: ctx.options.no_mdns,
            ..Default::default()
        };
        let endpoint = b.device.parse().map_err(|_| Refusal("INVALID_ARGUMENT"))?;
        let session = dial
            .node(dev, endpoint)
            .await
            .map_err(|_| Refusal("NOT_READY"))?;
        // Even a complete local cache hit needs current export permission.
        let response = session
            .call("input.authorize", json!(claim))
            .await
            .map_err(|e| {
                if e.is::<Failure>() {
                    transfer_error(e)
                } else {
                    Refusal("NOT_READY").into()
                }
            })?;
        ensure!(response == json!({"authorized":true}), Refusal("DENIED"));
        let result = client::download(&session, client::Source::Input(claim), &item, dir).await;
        session.close().await;
        result.map_err(transfer_error)?;
    }
    verify(&dir.join(&item.name), &item).map_err(|_| Refusal("INTEGRITY").into())
}

pub(crate) async fn receive(ctx: Arc<Context>, peer: String, value: Value) -> Result<Value> {
    let req: Delivery = params(value)?;
    let (ctx, peer, req, pending) = spawn_blocking(move || -> Result<_> {
        let pending = prepare(&ctx, &peer, &req)?;
        Ok((ctx, peer, req, pending))
    })
    .await??;
    if let Some(pending) = &pending {
        for binding in &req.inputs {
            active(&pending.dir)?;
            Ledger::open(ctx.dev.home())?.authorize(
                &ctx.dev,
                &peer,
                &req.task.mission_id,
                &req.task.grant_id,
            )?;
            let claim = Claim {
                controller: peer.clone(),
                mission: req.task.mission_id.clone(),
                binding: binding.clone(),
            };
            transfer(&ctx, &claim, &pending.dir).await?;
        }
    }
    // Recheck membership, policy, expiry, arguments and remaining attempts
    // after the last transfer. The ledger records every binding atomically.
    spawn_blocking(move || {
        let _guard = ctx.admission.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(pending) = &pending {
            active(&pending.dir)?;
        }
        // A queued submission signals the admission loop after the lock is released.
        ctx.submit(&peer, req.task, true, &req.inputs)
    })
    .await?
}

/// Re-verify at launch, including after a worker restart or a queued wait.
/// Working copies are never hard links to the incoming cache.
pub(crate) fn install(
    dev: &Device,
    ledger: &Ledger,
    grant: &Grant,
    record: &ledger::Attempt,
    work: &Path,
) -> Result<()> {
    grant.file_policy.admits(dev, &record.bound_inputs)?;
    let dir = incoming(ledger, &record.job)?;
    private_dir(work)?;
    for b in &record.bound_inputs {
        let item = named(b);
        let source = dir.join(&b.alias);
        verify(&source, &item)?;
        copy_once(&source, &item, work)?;
    }
    Ok(())
}
