//! Resource inventory and script placement previews use the same live snapshot.
use crate::{fleet::Fleet, output};
use anyhow::Result;
use clap::{Args, Subcommand};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{self, IsTerminal},
    path::PathBuf,
};
use sundancer_beacon::Device;
use sundancer_runtime::{
    harness::Connections,
    pool::{self, Check},
};

#[derive(Args)]
pub struct Pool {
    /// Print JSON even in an interactive terminal.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Check a pinned script against all paired workers without submitting it.
    Check {
        /// JSON containing mission, grant, digest and optional args, expect and requires. Use - for stdin.
        #[arg(long)]
        file: PathBuf,
    },
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(crate) struct Request {
    check: Option<Check>,
    #[serde(default)]
    offset: usize,
    limit: Option<usize>,
}

pub(crate) async fn query(
    dev: &Device,
    connections: &Connections<'_>,
    req: Request,
) -> Result<Value> {
    let fleet = Fleet::read(dev)?;
    let snapshot = pool::inspect(dev, connections, req.check.as_ref()).await?;
    let end = req.offset.saturating_add(req.limit.unwrap_or(usize::MAX));
    let next = (end < snapshot.devices.len()).then_some(end);
    let mut value = serde_json::to_value(snapshot)?;
    let mut rows = Vec::new();
    for row in value["devices"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .skip(req.offset)
        .take(end - req.offset)
    {
        if let Some(alias) = row["device"].as_str().and_then(|id| fleet.members.get(id)) {
            row["alias"] = json!(format!("@{alias}"));
        }
        rows.push(row.take());
    }
    value["devices"] = Value::Array(rows);
    value["next_offset"] = json!(next);
    value["truncated"] = json!(next.is_some());
    Ok(value)
}

pub(crate) async fn mcp(
    dev: &Device,
    connections: &Connections<'_>,
    args: &Value,
) -> Result<Value> {
    let mut request: Request = serde_json::from_value(args.clone())?;
    request.limit.get_or_insert(50);
    query(dev, connections, request).await
}

impl Pool {
    pub async fn execute(self, dev: &Device) -> Result<()> {
        let check = match self.command {
            Some(Command::Check { file }) => Some(crate::pipeline::read_json(&file, "pool check")?),
            None => None,
        };
        let connections = Connections::new(dev, 4);
        let result = query(
            dev,
            &connections,
            Request {
                check,
                ..Default::default()
            },
        )
        .await?;
        connections.close().await;
        if self.json || !io::stdout().is_terminal() {
            output::json(&result)?;
        } else {
            print!("{}", table(&result));
        }
        Ok(())
    }
}

fn table(v: &Value) -> String {
    use std::fmt::Write;
    let count = |v: &Value| v.as_u64().map_or("—".into(), |n| n.to_string());
    let summary = &v["summary"];
    let mut out = format!(
        "{} / {} online   ·   {} running   ·   {} queued\n\n",
        summary["online"],
        summary["registered"],
        count(&summary["running"]["total"]),
        count(&summary["queued"]["total"])
    );
    if summary["online"] != summary["registered"] {
        let _ = writeln!(
            out,
            "{} timed out   ·   {} unavailable   ·   {} not probed   ·   {} identity mismatches",
            summary["timeout"],
            summary["unavailable"],
            summary["not_probed"],
            summary["identity_mismatch"]
        );
    }
    out.push_str("  DEVICE             CPU   GiB    GPU       LOAD    RUN/WAIT   STATUS\n");
    let devices = v["devices"].as_array().unwrap();
    let mut counts = std::collections::BTreeMap::new();
    for alias in devices.iter().filter_map(|row| row["alias"].as_str()) {
        *counts.entry(alias).or_insert(0_usize) += 1;
    }
    for row in devices {
        let r = &row["resources"];
        let c = &row["candidate"];
        let id = row["device"].as_str().unwrap();
        let pin = if v["preferred"] == id { "*" } else { " " };
        let alias = match row["alias"].as_str() {
            Some(name) if counts[name] > 1 => format!("{} {}", output::field(name), &id[..8]),
            Some(name) => output::field(name).into_owned(),
            None => id[..8].to_owned(),
        };
        let gib = r["memory_mib"]
            .as_u64()
            .map_or("—".into(), |n| format!("{:.1}", n as f64 / 1024.));
        let load = r["load_1m"]
            .as_f64()
            .map_or("—".into(), |n| format!("{n:.2}"));
        let jobs = format!("{}/{}", count(&r["running"]), count(&r["queued"]));
        let state = c["reason"]
            .as_str()
            .or(row["status"].as_str())
            .unwrap_or("—");
        let _ = writeln!(
            out,
            "{pin} {alias:<18} {:>3}   {gib:<6} {:<8}  {load:<6}  {jobs:<9}  {state}",
            count(&r["parallelism"]),
            r["gpu_vendor"].as_str().unwrap_or("—")
        );
        for (name, usage) in r["slots"].as_object().into_iter().flatten() {
            let _ = writeln!(
                out,
                "    {name}   {} / {} slots free   {} waiting",
                count(&usage["free"]),
                usage["limit"],
                count(&usage["queued"])
            );
        }
    }
    out
}
