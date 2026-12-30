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

fn matrix_item(runs: &Runs, id: &str, created: i64, updated: i64) -> Result<Value> {
    let status = runs.summary(id)?;
    let phase = if status.complete() {
        "succeeded"
    } else if status.pending == 0 {
        "needs_review"
    } else if runs.paused(id)? {
        "paused"
    } else {
        "pending"
    };
    let outputs=runs.db().query_row(
        "SELECT coalesce(sum(json_array_length(receipt,'$.artifacts')),0) FROM run_receipts WHERE run=?1",
        [id],|row|row.get::<_,u64>(0)
    )?;
    Ok(
        json!({"kind":"matrix","id":id,"state":phase,"mission":status.mission,
        "completed":status.valid,"tasks":status.tasks,"artifact_count":outputs,
        "attempts":status.attempts,"created_ms":created,"updated_ms":updated}),
    )
}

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
        items.push(matrix_item(
            &runs,
            &row.get::<_, String>(0)?,
            row.get(1)?,
            row.get(2)?,
        )?);
    }
    Ok(items)
}

/// Stable keyset pagination over the local run indexes. A new update cannot
/// shift an old page. No remote task, live grant, or model is queried here.
pub fn history(
    dev: &Device,
    mission: Option<&str>,
    limit: usize,
    since_ms: Option<u64>,
    until_ms: Option<u64>,
    cursor: Option<&str>,
) -> Result<Value> {
    ensure!(
        mission.is_none_or(valid_id) && (1..=PAGE_SIZE).contains(&limit),
        "invalid history filter"
    );
    let start = i64::try_from(since_ms.unwrap_or(0))?;
    let end = i64::try_from(until_ms.unwrap_or(i64::MAX as u64))?;
    ensure!(start < end, "history end must follow start");
    let (time, kind, key) = match cursor {
        None => (end, "", ""),
        Some(token) => {
            let mut parts = token.split('.');
            let (Some(ts), Some(kind @ ("matrix" | "pipeline")), Some(id), None) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                anyhow::bail!("invalid history cursor")
            };
            let ts = ts.parse::<i64>()?;
            ensure!(
                valid_id(id) && (start..end).contains(&ts),
                "invalid history cursor"
            );
            (ts, kind, id)
        }
    };
    let runs = Runs::open(dev.home())?;
    let pipelines = Pipelines::open(dev.home())?;
    let mut items = Vec::new();
    let filter = rusqlite::params![mission, start, end, time, kind, key, limit + 1];
    let mut matrices=runs.db().prepare(
        "SELECT r.id,r.created_ms,coalesce((SELECT max(updated_ms) FROM run_attempts WHERE run=r.id), r.created_ms)
        FROM runs r WHERE (?1 IS NULL OR json_extract(r.spec,'$.mission')=?1)
        AND r.created_ms>=?2 AND r.created_ms<?3
        AND (r.created_ms<?4 OR (r.created_ms=?4 AND ('matrix',r.id)>(?5,?6)))
        ORDER BY r.created_ms DESC,r.id LIMIT ?7"
    )?;
    let mut rows = matrices.query(filter)?;
    while let Some(row) = rows.next()? {
        items.push(matrix_item(
            &runs,
            &row.get::<_, String>(0)?,
            row.get(1)?,
            row.get(2)?,
        )?);
    }
    let mut stages = pipelines.db().prepare(
        "SELECT summary FROM pipelines WHERE (?1 IS NULL OR mission=?1)
        AND created_ms>=?2 AND created_ms<?3
        AND (created_ms<?4 OR (created_ms=?4 AND ('pipeline',id)>(?5,?6)))
        ORDER BY created_ms DESC,id LIMIT ?7",
    )?;
    let mut rows = stages.query(filter)?;
    while let Some(row) = rows.next()? {
        items.push(serde_json::from_str(&row.get::<_, String>(0)?)?);
    }
    items.sort_by(|a, b| {
        let field = |v: &Value| v["created_ms"].as_i64().unwrap_or_default();
        field(b)
            .cmp(&field(a))
            .then_with(|| a["kind"].as_str().cmp(&b["kind"].as_str()))
            .then_with(|| a["id"].as_str().cmp(&b["id"].as_str()))
    });
    let more = items.len() > limit;
    items.truncate(limit);
    for item in &mut items {
        attach_ref(item);
    }
    let next = items.last().filter(|_| more).map(|v| {
        format!(
            "{}.{}.{}",
            v["created_ms"],
            v["kind"].as_str().unwrap_or_default(),
            v["id"].as_str().unwrap_or_default()
        )
    });
    Ok(json!({"scope":"local_history","items":items,"next_cursor":next,"limit":limit}))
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
    let cluster = tokio::time::timeout(
        Duration::from_secs(2),
        crate::control::local(
            dev.home(),
            "cluster.activity",
            json!({"mission":mission,"limit":limit}),
        ),
    )
    .await;
    let cluster_available = if let Ok(Ok(Value::Array(jobs))) = cluster {
        items.extend(jobs);
        true
    } else {
        false
    };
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
    for item in &mut items {
        attach_ref(item);
    }
    Ok(
        json!({"items":items,"unavailable":unavailable,"cluster_available":cluster_available,
        "scope":"recent","limit":limit}),
    )
}

fn attach_ref(item: &mut Value) {
    item["ref"] = match item["kind"].as_str() {
        Some("task") => {
            json!({"kind":"task","device":item["device"],"mission":item["mission"],"task":item["id"]})
        }
        Some("matrix" | "pipeline") => json!({"kind":item["kind"],"id":item["id"]}),
        _ => return,
    };
}
