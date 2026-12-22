//! Immutable, peer-scoped snapshot reads. Neither an external location
//! nor the contents at that location can be served by these methods.
use crate::{
    Artifact, Ledger, Refusal, client, ids, params,
    strata::{Manifest, Strata},
};
use anyhow::{Result, ensure};
use futures_util::{StreamExt, TryStreamExt, stream};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Seek, SeekFrom},
    os::unix::fs::PermissionsExt,
    path::PathBuf,
};
use sundancer_beacon::{Device, Session, now_ms};

pub fn share(dev: &Device, key: &str, peer: &str, ttl: u64) -> Result<Value> {
    let rev = dev.member(peer)?;
    // The local controller also needs an explicit, expiring share for MCP reads.
    ensure!(
        (1..=86400).contains(&ttl),
        "choose a lifetime of 1 to 86400 seconds"
    );
    let snapshot = Strata::open(dev.home())?.get(key)?;
    let manifest = snapshot.manifest()?;
    ensure!(
        serde_json::to_vec(&manifest)?.len() <= 192 * 1024,
        "manifest over 192 KiB, share fewer files at once"
    );
    let id = format!("sh-{}", uuid::Uuid::new_v4().simple());
    let expires = now_ms() + ttl as i64 * 1000;
    Ledger::open(dev.home())?.db.execute(
        "INSERT INTO snapshot_shares VALUES (?1,?2,?3,?4,?5,NULL)",
        params![id, snapshot.id, peer, rev, expires],
    )?;
    Ok(
        json!({"id":id,"peer":peer,"snapshot":snapshot.id,"manifest":manifest.id,
        "objects":manifest.objects()?.len(),"expires_ms":expires}),
    )
}

pub fn list(dev: &Device) -> Result<Value> {
    let ledger = Ledger::open(dev.home())?;
    let mut query=ledger.db.prepare("SELECT id,peer,snapshot,expires_ms,revoked_ms,member_rev FROM snapshot_shares ORDER BY rowid DESC")?;
    let shares = query
        .query_map([], |row| {
            let peer: String = row.get(1)?;
            let expires: i64 = row.get(3)?;
            let revoked: Option<i64> = row.get(4)?;
            let rev: u64 = row.get(5)?;
            Ok(
                json!({"id":row.get::<_,String>(0)?,"peer":peer,"snapshot":row.get::<_,String>(2)?,
            "expires_ms":expires,"revoked_ms":revoked,
            "active":revoked.is_none() && expires>now_ms() && dev.member(&peer).ok()==Some(rev)}),
            )
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!(shares))
}

pub fn revoke(dev: &Device, id: &str) -> Result<Value> {
    ensure!(
        Ledger::open(dev.home())?.db.execute(
            "UPDATE snapshot_shares SET revoked_ms=coalesce(revoked_ms,?1) WHERE id=?2",
            params![now_ms(), id]
        )? == 1,
        "unknown share"
    );
    Ok(json!({"revoked":id}))
}

pub(crate) fn authorize(dev: &Device, peer: &str, id: &str) -> Result<String> {
    ids(&[id])?;
    let rev = dev.member(peer).map_err(|_| Refusal("DENIED"))?;
    let key=Ledger::open(dev.home())?.db.query_row(
        "SELECT snapshot FROM snapshot_shares WHERE id=?1 AND peer=?2 AND member_rev=?3 AND expires_ms>?4 AND revoked_ms IS NULL",
        params![id,peer,rev,now_ms()],|r|r.get(0)).optional()?.ok_or(Refusal("DENIED"))?;
    Ok(key)
}

fn manifest(dev: &Device, peer: &str, id: &str) -> Result<Manifest> {
    let key = authorize(dev, peer, id)?;
    Strata::open(dev.home())?
        .get(&key)
        .and_then(|snapshot| snapshot.manifest())
        .map_err(|_| Refusal("INTEGRITY").into())
}

pub(crate) fn describe(dev: &Device, peer: &str, value: Value) -> Result<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Request {
        share_id: String,
    }
    let p: Request = params(value)?;
    Ok(json!(manifest(dev, peer, &p.share_id)?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fetch {
    pub share_id: String,
    pub digest: String,
    pub offset: u64,
}

pub(crate) fn open(dev: &Device, peer: &str, req: &Fetch) -> Result<(Artifact, File, u64, String)> {
    let files = manifest(dev, peer, &req.share_id)?.objects()?;
    let size = *files.get(&req.digest).ok_or(Refusal("NOT_FOUND"))?;
    ensure!(req.offset <= size, Refusal("INVALID_ARGUMENT"));
    let mut file = Strata::open(dev.home())?
        .open_object(&req.digest)
        .map_err(|_| Refusal("INTEGRITY"))?;
    ensure!(file.metadata()?.len() == size, Refusal("INTEGRITY"));
    file.seek(SeekFrom::Start(req.offset))?;
    let item = Artifact {
        artifact_id: req.digest.clone(),
        digest: req.digest.clone(),
        name: req.digest.clone(),
        size,
    };
    Ok((item, file, size - req.offset, req.share_id.clone()))
}

pub async fn pull(
    dev: &Device,
    session: &Session,
    id: &str,
    label: Option<&str>,
    bindings: BTreeMap<String, PathBuf>,
) -> Result<Value> {
    let value = session
        .call("snapshot.manifest", json!({"share_id":id}))
        .await?;
    let manifest: Manifest = serde_json::from_value(value)?;
    pull_manifest(dev, session, id, label, bindings, manifest).await
}

/// Pull the exact manifest inspected by the caller. Never resolve a share
/// a second time between a size/identity check and the actual downloads.
pub(crate) async fn pull_manifest(
    dev: &Device,
    session: &Session,
    id: &str,
    label: Option<&str>,
    bindings: BTreeMap<String, PathBuf>,
    manifest: Manifest,
) -> Result<Value> {
    let entries = manifest.bind(bindings)?;
    let strata = Strata::open(dev.home())?;
    let into = &strata.objects_dir();
    // Distinct content digests have distinct partial files. Limit in-flight
    // streams and disk flushes per pull, then import only a complete manifest.
    let objects = manifest.objects()?;
    let count = objects.len();
    let bytes = objects.values().sum::<u64>();
    let (transferred, downloaded_bytes) = stream::iter(objects)
        .map(|(digest, size)| async move {
            let item = Artifact {
                artifact_id: digest.clone(),
                name: digest.clone(),
                digest,
                size,
            };
            let (path, received) =
                client::download_measured(session, client::Source::Snapshot(id), &item, into)
                    .await?;
            if let Some(n) = received {
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o400))?;
                Ok::<_, anyhow::Error>((1usize, n))
            } else {
                Ok((0, 0))
            }
        })
        .buffer_unordered(4)
        .try_fold((0usize, 0u64), |(n, bytes), (m, added)| async move {
            Ok((n + m, bytes + added))
        })
        .await?;
    let reused = count - transferred;
    let snapshot = strata.import(entries, label)?;
    ensure!(
        snapshot.manifest()?.id == manifest.id,
        "local manifest does not match the source"
    );
    Ok(
        json!({"snapshot":snapshot.id,"manifest":manifest.id,"downloaded_objects":transferred,"reused_objects":reused,
        "downloaded_bytes":downloaded_bytes,"reused_bytes":bytes-downloaded_bytes}),
    )
}
