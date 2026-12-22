//! A bounded activity feed. Do not keep an independent copy of a remote
//! worker's task list after its grant expires or the device leaves the fleet.
pub mod follow;

use crate::{
    harness::{Harness, PAGE_SIZE},
    matrix::Runs,
    pipeline::Pipelines,
    valid_id,
};
use anyhow::{Result, ensure};
use futures_util::{StreamExt, stream};
use serde_json::{Value, json};
use std::{collections::BTreeSet, time::Duration};
use sundancer_beacon::{Device, Dial};

pub(crate) fn matrices(dev: &Device, mission: Option<&str>, limit: usize) -> Result<Vec<Value>> {
    let runs = Runs::open(dev.home())?;
    let mut stmt = runs.db().prepare(
        "SELECT r.id, r.created_ms,
           coalesce((SELECT max(updated_ms) FROM run_attempts WHERE run=r.id), r.created_ms)
         FROM runs r WHERE ?1 IS NULL OR json_extract(r.spec,'$.mission')=?1
         ORDER BY 3 DESC, r.id LIMIT ?2",
    )?;
    let mut rows = stmt.query(rusqlite::params![mission, limit])?;
    let mut items = Vec::new();
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let status = runs.summary(&id)?;
        let phase = if status.complete() {
            "succeeded"
        } else if status.pending == 0 {
            "needs_review"
        } else if runs.paused(&id)? {
            "paused"
        } else {
            "pending"
        };
        let outputs = runs.db().query_row(
            "SELECT coalesce(sum(json_array_length(receipt,'$.artifacts')),0)
             FROM run_receipts WHERE run=?1",
            [&id],
            |row| row.get::<_, u64>(0),
        )?;
        items.push(
            json!({"kind":"matrix","id":id,"state":phase,"mission":status.mission,
            "completed":status.valid,"tasks":status.tasks,"artifact_count":outputs,
            "created_ms":row.get::<_,i64>(1)?,"updated_ms":row.get::<_,i64>(2)?}),
        );
    }
    Ok(items)
}

type ChildTasks<'a> = BTreeSet<(&'a str, &'a str, &'a str)>;

/// The worker pages its authorized attempts before the controller can
/// group them. Reuse one connection and stop after the requested number of
/// *visible* tasks. A single timeout bounds the entire scan on each device.
async fn direct(
    dev: &Device,
    device: &str,
    mission: Option<&str>,
    limit: usize,
    children: &ChildTasks<'_>,
) -> Result<Vec<Value>> {
    let h = Harness::connect(
        dev,
        device,
        Dial {
            no_mdns: true,
            ..Default::default()
        },
    )
    .await?;
    let result = async {
        let mut offset = 0;
        let mut items = Vec::new();
        let mut seen = BTreeSet::new();
        // Even a full page of parent summaries can hide at most 50 × 64
        // children. Allow one extra page for overlapping rows during writes.
        for _ in 0..(crate::pipeline::MAX_ATTEMPTS + 2) {
            let page = h.tasks(mission, offset).await?;
            let rows = page["tasks"].as_array().expect("checked by Harness::tasks");
            ensure!(rows.len() <= PAGE_SIZE, "oversized task page");
            for task in rows {
                let (Some(group), Some(key)) = (task["mission"].as_str(), task["task"].as_str())
                else {
                    continue;
                };
                if mission.is_some_and(|m| m != group)
                    || children.contains(&(group, device, key))
                    || !seen.insert((group.to_owned(), key.to_owned()))
                {
                    continue;
                }
                items.push(
                    json!({"kind":"task","id":key,"device":device,"mission":group,
                    "state":task["state"],"grant":task["grant"],"created_ms":task["created_ms"],
                    "updated_ms":task["created_ms"],"artifact_count":task["artifact_count"]}),
                );
                if items.len() == limit {
                    return Ok(items);
                }
            }
            if page["next_offset"].is_null() {
                return Ok(items);
            }
            let next = offset + rows.len() as u32;
            ensure!(
                next > offset && page["next_offset"].as_u64() == Some(u64::from(next)),
                "invalid task page offset"
            );
            offset = next;
        }
        anyhow::bail!("activity page limit exceeded")
    }
    .await;
    h.close().await;
    result
}

pub async fn recent(dev: &Device, mission: Option<&str>, limit: usize) -> Result<Value> {
    ensure!(mission.is_none_or(valid_id), "invalid mission");
    ensure!(
        (1..=PAGE_SIZE).contains(&limit),
        "choose 1–{PAGE_SIZE} records"
    );
    let mut items = matrices(dev, mission, limit)?;
    // Show a native stage under its parent, not as a second top-level
    // task. Match all three identity fields, never a generated ID prefix.
    let pipelines = Pipelines::open(dev.home())?.list(mission, limit)?;
    let mut children = BTreeSet::new();
    for pipeline in &pipelines {
        for task in pipeline["tasks"].as_array().into_iter().flatten() {
            if let (Some(mission), Some(device), Some(id)) = (
                pipeline["mission"].as_str(),
                task["device"].as_str(),
                task["id"].as_str(),
            ) {
                children.insert((mission, device, id));
            }
        }
    }
    let devices = dev.roster()?.members;
    let mut unavailable = Vec::new();
    {
        let children = &children;
        let checks = stream::iter(devices.into_keys().map(|id| async move {
            let query = direct(dev, &id, mission, limit, children);
            let result = tokio::time::timeout(Duration::from_secs(5), query).await;
            (id, result)
        }))
        .buffered(8);
        futures_util::pin_mut!(checks);
        while let Some((id, result)) = checks.next().await {
            match result {
                Ok(Ok(tasks)) => items.extend(tasks),
                _ => unavailable.push(id),
            }
        }
    }
    items.extend(pipelines);
    items.sort_by_key(|item| std::cmp::Reverse(item["updated_ms"].as_i64().unwrap_or_default()));
    items.truncate(limit);
    Ok(json!({"items":items,"unavailable":unavailable}))
}
