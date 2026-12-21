//! Sundancer MCP server on stdin/stdout, for an agent session the user
//! already has open. It reads state and starts runs; it never plans with a
//! model. Started runs are Ignition jobs, so they outlive the session.
use crate::jobs;
use anyhow::{Context as _, Result, bail, ensure};
use serde_json::{Value, json};
use std::{ffi::OsString, path::Path};
use sundancer_beacon::Device;
use sundancer_ignition::{Spec, Store};
use sundancer_runtime::{
    matrix::{self, Runs},
    pilot::{now_ms, quota::Quota},
    workflow,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const PROTOCOL: &str = "2025-06-18";

fn tools() -> Value {
    let s = |props: Value, required: &[&str]| json!({"type":"object","properties":props,"required":required,"additionalProperties":false});
    let param = json!({"type":"object","properties":{
        "name":{"type":"string"},"values":{"type":"array","items":{"type":"string"}}},
        "required":["name","values"],"additionalProperties":false});
    let target = json!({"type":"object","properties":{
        "device":{"type":"string"},"grant":{"type":"string"}},
        "required":["device","grant"],"additionalProperties":false});
    let routes = json!({"type":"object","additionalProperties":{"type":"string"},
        "description":"EndpointId to HOST:PORT, for devices LAN discovery cannot find"});
    json!([
        {"name":"status","description":"This device, its fleet, runs, saved workflows and quota pools.",
         "inputSchema": s(json!({}), &[])},
        {"name":"run_status","description":"Progress of one matrix run: counts and every task's attempts.",
         "inputSchema": s(json!({"run":{"type":"string"}}), &["run"])},
        {"name":"run_results","description":"Result files of a run's results directory; small text files inline.",
         "inputSchema": s(json!({"into":{"type":"string","description":"absolute results directory"}}), &["into"])},
        {"name":"start_matrix",
         "description":"Start (or resume) a parameter matrix on granted devices as a background job. \
                        Starting the same run again does not run anything twice.",
         "inputSchema": s(json!({
            "run":{"type":"string"},"mission":{"type":"string"},
            "params":{"type":"array","items":param},
            "repeats":{"type":"integer","minimum":1},
            "max_attempts":{"type":"integer","minimum":1},
            "expect":{"type":"array","items":{"type":"string"}},
            "targets":{"type":"array","items":target},
            "routes":routes,
            "concurrency":{"type":"integer","minimum":1},
            "into":{"type":"string","description":"absolute results directory"}}),
            &["run","mission","params","targets","into"])},
        {"name":"start_workflow",
         "description":"Rerun a saved workflow as a new run in the background. Needs no model call.",
         "inputSchema": s(json!({
            "name":{"type":"string"},"run":{"type":"string"},
            "into":{"type":"string"},"repeats":{"type":"integer","minimum":1},
            "routes":routes}), &["name","run","into"])}
    ])
}

fn ok(id: &Value, result: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":result})
}

fn err(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

pub async fn serve(dev: &Device) -> Result<()> {
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut stdout = tokio::io::stdout();
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(_) => {
                let reply = err(&Value::Null, -32700, "parse error");
                stdout.write_all(format!("{reply}\n").as_bytes()).await?;
                continue;
            }
        };
        let Some(id) = msg.get("id").cloned() else {
            continue; // notification, e.g. notifications/initialized
        };
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or(json!({}));
        let reply = match method {
            "initialize" => ok(
                &id,
                json!({"protocolVersion": params.get("protocolVersion").and_then(Value::as_str)
                        .unwrap_or(PROTOCOL),
                    "capabilities":{"tools":{}},
                    "serverInfo":{"name":"sundancer","version":env!("CARGO_PKG_VERSION")}}),
            ),
            "ping" => ok(&id, json!({})),
            "tools/list" => ok(&id, json!({"tools": tools()})),
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                match call(dev, name, &args) {
                    Ok(v) => ok(
                        &id,
                        json!({"content":[{"type":"text","text":v.to_string()}],
                            "structuredContent": v, "isError": false}),
                    ),
                    Err(e) => ok(
                        &id,
                        json!({"content":[{"type":"text","text":format!("{e:#}")}],"isError":true}),
                    ),
                }
            }
            _ => err(&id, -32601, "method not found"),
        };
        stdout.write_all(format!("{reply}\n").as_bytes()).await?;
        stdout.flush().await?;
    }
    Ok(())
}

fn text(args: &Value, key: &str) -> Result<String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .with_context(|| format!("missing {key}"))
}

fn absolute(args: &Value, key: &str) -> Result<String> {
    let p = text(args, key)?;
    ensure!(
        Path::new(&p).is_absolute(),
        "{key} must be an absolute path"
    );
    Ok(p)
}

fn routes(args: &Value, argv: &mut Vec<OsString>) -> Result<()> {
    if let Some(map) = args.get("routes").and_then(Value::as_object) {
        for (device, via) in map {
            let via = via.as_str().context("route must be HOST:PORT")?;
            argv.push("--route".into());
            argv.push(format!("{device}={via}").into());
        }
    }
    Ok(())
}

fn call(dev: &Device, name: &str, args: &Value) -> Result<Value> {
    let home = dev.home();
    match name {
        "status" => {
            let runs = Runs::open(home)?;
            let mut list = Vec::new();
            for run in runs.list()? {
                list.push(json!(runs.summary(&run)?));
            }
            let q = Quota::open(home)?;
            let now = now_ms();
            let mut pools = Vec::new();
            for p in q.pools()? {
                pools.push(json!({"pool":p,"availability":q.availability(&p, now)?}));
            }
            let workflows: Vec<Value> = workflow::list(home)?
                .into_iter()
                .map(|w| json!({"name":w.name,"version":w.version}))
                .collect();
            Ok(json!({"device":dev.id().to_string(),"fleet":dev.roster()?,
                "runs":list,"workflows":workflows,"quota":pools}))
        }
        "run_status" => {
            let run = text(args, "run")?;
            let runs = Runs::open(home)?;
            Ok(json!({"summary":runs.summary(&run)?,"tasks":runs.table(&run)?}))
        }
        "run_results" => {
            let into = absolute(args, "into")?;
            let mut files = Vec::new();
            let mut budget: u64 = 128 * 1024;
            for task in std::fs::read_dir(&into)?.flatten() {
                let path = task.path();
                if path.is_file() {
                    continue;
                }
                for f in std::fs::read_dir(&path)?.flatten() {
                    let len = f.metadata()?.len();
                    let mut v = json!({"task":task.file_name().to_string_lossy(),
                        "name":f.file_name().to_string_lossy(),"bytes":len});
                    if len <= budget
                        && let Ok(t) = std::fs::read_to_string(f.path())
                    {
                        budget -= len;
                        v["content"] = json!(t);
                    }
                    files.push(v);
                }
            }
            let summary = std::fs::read_to_string(Path::new(&into).join("summary.json"))
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok());
            Ok(json!({"summary":summary,"files":files}))
        }
        "start_matrix" => {
            let run = text(args, "run")?;
            let spec = matrix::Spec {
                run: run.clone(),
                mission: text(args, "mission")?,
                params: args["params"]
                    .as_array()
                    .context("params")?
                    .iter()
                    .map(|p| {
                        let values: Vec<String> = p["values"]
                            .as_array()
                            .context("values")?
                            .iter()
                            .map(|v| v.as_str().map(str::to_owned).context("value"))
                            .collect::<Result<_>>()?;
                        Ok((text(p, "name")?, values))
                    })
                    .collect::<Result<_>>()?,
                repeats: args["repeats"].as_u64().unwrap_or(1) as u32,
                max_attempts: args["max_attempts"].as_u64().unwrap_or(3) as u32,
                expect: args["expect"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default(),
                targets: args["targets"]
                    .as_array()
                    .context("targets")?
                    .iter()
                    .map(|t| {
                        Ok(matrix::Target {
                            device: text(t, "device")?,
                            grant: text(t, "grant")?,
                        })
                    })
                    .collect::<Result<_>>()?,
            };
            spec.validate()?;
            for (_, values) in &spec.params {
                ensure!(
                    values.iter().all(|v| !v.contains(',') && !v.contains("..")),
                    "parameter values may not contain ',' or '..'"
                );
            }
            // Same run id, same spec: resume. Different spec: refused here,
            // before anything is started.
            Runs::open(home)?.prepare(&spec)?;
            let mut argv: Vec<OsString> = vec![
                std::env::current_exe()?.into(),
                "matrix".into(),
                "run".into(),
                "--id".into(),
                run.clone().into(),
                "--mission".into(),
                spec.mission.clone().into(),
                "--repeats".into(),
                spec.repeats.to_string().into(),
                "--max-attempts".into(),
                spec.max_attempts.to_string().into(),
                "--into".into(),
                absolute(args, "into")?.into(),
                "--concurrency".into(),
                args["concurrency"].as_u64().unwrap_or(4).to_string().into(),
            ];
            for (name, values) in &spec.params {
                argv.push("--param".into());
                argv.push(format!("{name}={}", values.join(",")).into());
            }
            for e in &spec.expect {
                argv.push("--expect".into());
                argv.push(e.into());
            }
            for t in &spec.targets {
                argv.push("--target".into());
                argv.push(format!("{}:{}", t.device, t.grant).into());
            }
            routes(args, &mut argv)?;
            launch(home, &format!("matrix-{run}"), argv, &run)
        }
        "start_workflow" => {
            let name = text(args, "name")?;
            let run = text(args, "run")?;
            workflow::get(home, &name)?;
            let mut argv: Vec<OsString> = vec![
                std::env::current_exe()?.into(),
                "workflow".into(),
                "run".into(),
                name.into(),
                "--id".into(),
                run.clone().into(),
                "--into".into(),
                absolute(args, "into")?.into(),
            ];
            if let Some(r) = args["repeats"].as_u64() {
                argv.push("--repeats".into());
                argv.push(r.to_string().into());
            }
            routes(args, &mut argv)?;
            launch(home, &format!("workflow-{run}"), argv, &run)
        }
        _ => bail!("unknown tool {name:?}"),
    }
}

/// One Ignition job per run id: asking twice returns the same job.
fn launch(home: &Path, job: &str, argv: Vec<OsString>, run: &str) -> Result<Value> {
    let spec = Spec::new(Some(job.to_owned()), argv, None)?.with_cwd(Some(home.canonicalize()?))?;
    let store = Store::open(home)?;
    let started = jobs::start_with_env(&store, &spec, &[])?;
    Ok(json!({"run": run, "job": started.id, "state": started.state}))
}
