//! Resolve a committed receipt locally, then ask the source for each chunk.
//! Each read rechecks both the live producer grant and the reader permission.
use super::{
    Key,
    worker::{Location, ReadChunk, ResultKey},
};
use crate::{control, harness, valid_name};
use anyhow::{Context as _, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{io::Write, path::Path};

/// Inline small results for agents or install a verified file without overwriting.
pub async fn collect(
    links: &harness::Connections<'_>,
    mission: &str,
    id: &str,
    by: Option<&str>,
    index: usize,
    name: &str,
    into: Option<&Path>,
) -> Result<Value> {
    let dev = links.device();
    let key = Key {
        mission: mission.into(),
        id: id.into(),
        by: by
            .map(str::to_owned)
            .unwrap_or_else(|| dev.id().to_string()),
    };
    key.validate()?;
    ensure!(valid_name(name), "invalid output name");
    let req = ResultKey {
        key,
        index,
        name: name.to_owned(),
    };
    let location: Location =
        serde_json::from_value(control::local(dev.home(), "cluster.result", json!(req)).await?)?;
    let item = &location.artifact;
    ensure!(
        item.name == name && (into.is_some() || item.size <= harness::INLINE_LIMIT),
        "use cluster fetch for large files"
    );
    let mut output = into.map(tempfile::NamedTempFile::new_in).transpose()?;
    let mut memory = vec![];
    let mut offset = 0;
    let mut hash = Sha256::new();
    let source = links
        .open(&location.device, None)
        .await
        .context("collection pending, source unavailable. Retry the same attempt")?;
    loop {
        let reply = source
            .worker
            .call(
                "cluster.bytes",
                json!(ReadChunk {
                    location: location.clone(),
                    offset
                }),
            )
            .await
            .map_err(|e| {
                if crate::client::failure_code(&e).is_some() {
                    e
                } else {
                    e.context("collection pending, source disconnected. Retry the same attempt")
                }
            })?;
        let data = STANDARD.decode(reply["data"].as_str().context("missing result bytes")?)?;
        ensure!(
            reply["offset"] == offset && data.len() as u64 == (item.size - offset).min(64 * 1024),
            "invalid chunk"
        );
        if let Some(file) = output.as_mut() {
            file.write_all(&data)?;
        } else {
            memory.extend_from_slice(&data);
        }
        hash.update(&data);
        offset += data.len() as u64;
        if offset == item.size {
            break;
        }
    }
    ensure!(
        format!("{:x}", hash.finalize()) == item.digest,
        "cluster result digest mismatch"
    );
    source.release();
    let mut result = if let (Some(file), Some(dir)) = (output, into) {
        file.as_file().sync_all()?;
        let path = dir.join(name);
        file.persist_noclobber(&path)?;
        // Saving a verified file succeeded even if the local node restarted
        // between the download and this bookkeeping call.
        let recorded = control::local(dev.home(), "cluster.collected", json!(location))
            .await
            .is_ok();
        json!({"device":location.device,"path":path,"size":item.size,"digest":item.digest,
            "collection":"saved","receipt_recorded":recorded})
    } else {
        let mut value = harness::inline(&location.device, item, &memory);
        value["collection"] = json!("inline");
        value
    };
    result["verified"] = json!(true);
    result["attempt"] = json!(location.attempt);
    result["name"] = json!(name);
    Ok(result)
}
