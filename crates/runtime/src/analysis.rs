//! One analysis decision about a matrix run, handed to another agent when
//! the first runs out of quota. Analysis only reads; it never submits,
//! cancels or restarts an attempt.
use crate::matrix::Runs;
use anyhow::{Context as _, Result, bail};
use rusqlite::params;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
use sundancer_pilot::{Adapter, Outcome, Status, Turn, quota::Quota};

/// Inline result files up to this many bytes in total; beyond it, only
/// names, sizes and paths are sent.
const INLINE: u64 = 128 * 1024;

pub struct Request {
    pub run: String,
    pub question: String,
    /// Preferred order. The Quota Manager drops exhausted ones.
    pub agents: Vec<String>,
    pub results: Option<PathBuf>,
    pub timeout: Duration,
}

fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "summary": {"type": "string"},
            "findings": {"type": "array", "items": {"type": "string"}},
            "next_steps": {"type": "array", "items": {"type": "string"}}
        },
        "required": ["summary", "findings", "next_steps"],
        "additionalProperties": false
    })
}

fn files(dir: &Path) -> Result<Vec<Value>> {
    let mut out = Vec::new();
    let mut budget = INLINE;
    let mut entries: Vec<_> = fs::read_dir(dir)?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for task in entries {
        if !task.file_type()?.is_dir() {
            continue;
        }
        let mut inner: Vec<_> = fs::read_dir(task.path())?.flatten().collect();
        inner.sort_by_key(|e| e.file_name());
        for f in inner {
            let meta = f.metadata()?;
            if !meta.is_file() {
                continue;
            }
            let mut v = json!({
                "task": task.file_name().to_string_lossy(),
                "name": f.file_name().to_string_lossy(),
                "bytes": meta.len(),
            });
            if meta.len() <= budget
                && let Ok(text) = fs::read_to_string(f.path())
            {
                budget -= meta.len();
                v["content"] = json!(text);
            }
            out.push(v);
        }
    }
    Ok(out)
}

fn prompt(question: &str, context: &Value, handoff: Option<&Value>) -> String {
    let mut p = format!(
        "You are analysing a finished or running experiment for Sundancer. \
         Answer only from the data below; do not ask to run anything.\n\n\
         Question: {question}\n\nExperiment record (JSON):\n{context}\n"
    );
    if let Some(h) = handoff {
        p.push_str(&format!(
            "\nAnother agent started this analysis and could not finish. \
             Its handoff note (JSON):\n{h}\n"
        ));
    }
    p
}

/// Run the analysis. Returns the decision record; fails only when no agent
/// could produce an answer.
pub async fn analyze(home: &Path, device: &str, req: Request) -> Result<Value> {
    let (context, attempts_before) = {
        let runs = Runs::open(home)?;
        let spec = runs.spec(&req.run).context("no such run")?;
        let summary = runs.summary(&req.run)?;
        let attempts = summary.attempts;
        let mut context = json!({
            "run": req.run,
            "mission": spec.mission,
            "params": spec.params,
            "repeats": spec.repeats,
            "expect": spec.expect,
            "summary": summary,
            "tasks": runs.table(&req.run)?,
        });
        if let Some(dir) = &req.results {
            context["results"] = json!(files(dir)?);
        }
        (context, attempts)
    };
    let id = format!("an-{}", uuid::Uuid::new_v4().simple());
    let work = home.join("pilot").join("work");
    fs::create_dir_all(&work)?;
    let mut quota = Quota::open(home)?;
    let adapters: Vec<Adapter> = req
        .agents
        .iter()
        .map(|a| Adapter::named(a))
        .collect::<Result<_>>()?;
    let candidates: Vec<(String, String)> = adapters
        .iter()
        .map(|a| (a.name.clone(), a.pool.clone()))
        .collect();
    let small = context.to_string().len() < 32 * 1024;
    let mut steps: Vec<Value> = Vec::new();
    let mut handoff: Option<Value> = None;
    let mut tried: Vec<String> = Vec::new();
    loop {
        // Re-rank after every step: a refusal is a fresh observation.
        let ranked = quota.rank(&candidates, small, sundancer_pilot::now_ms())?;
        let Some((name, availability)) = ranked.into_iter().find(|(n, _)| !tried.contains(n))
        else {
            break;
        };
        tried.push(name.clone());
        let adapter = adapters.iter().find(|a| a.name == name).expect("adapter");
        let turn = Turn {
            prompt: prompt(&req.question, &context, handoff.as_ref()),
            schema: schema(),
            resume: None,
            cwd: work.clone(),
            timeout: req.timeout,
        };
        let outcome = match adapter.run(&turn).await {
            Ok(o) => o,
            Err(e) => Outcome {
                agent: name.clone(),
                session: None,
                status: Status::Failed,
                output: None,
                message: Some(format!("{e:#}")),
                usage: None,
                record: None,
                limits: Vec::new(),
            },
        };
        for o in &outcome.limits {
            quota.observe(device, o)?;
        }
        if let (Some(usage), Some(session)) = (outcome.usage, outcome.session.as_deref()) {
            let record = outcome
                .record
                .clone()
                .unwrap_or_else(|| format!("{id}#{}", steps.len()));
            quota.record_usage(&name, session, &record, &id, usage, false)?;
        }
        {
            let runs = Runs::open(home)?;
            runs.db().execute(
                "INSERT INTO analyses VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                params![
                    id,
                    steps.len() as i64,
                    req.run,
                    req.question,
                    name,
                    outcome.session,
                    serde_json::to_value(outcome.status)?.as_str(),
                    outcome.message,
                    outcome.output.as_ref().map(Value::to_string),
                    sundancer_beacon::now_ms()
                ],
            )?;
        }
        steps.push(json!({
            "agent": name,
            "availability": availability,
            "status": outcome.status,
            "session": outcome.session,
            "message": outcome.message,
            "usage": outcome.usage,
        }));
        if outcome.status == Status::Completed {
            let attempts_after = Runs::open(home)?.summary(&req.run)?.attempts;
            return Ok(json!({
                "analysis": id,
                "run": req.run,
                "agent": name,
                "status": "completed",
                "output": outcome.output,
                "steps": steps,
                "handoffs": steps.len() - 1,
                "model_turns": quota.turns(Some(&id))?,
                "submitted": 0,
                "attempts_before": attempts_before,
                "attempts_after": attempts_after,
            }));
        }
        // Hand over what is known. The experiment itself is left alone:
        // its attempts keep running under their workers.
        handoff = Some(json!({
            "from": name,
            "reason": outcome.status,
            "message": outcome.message,
            "goal": req.question,
            "done": ["collected the experiment record"],
            "experiment": "untouched; attempts keep running on their workers",
        }));
    }
    bail!(
        "no agent could answer (tried {}); see `analyze` steps in runs.db analysis {id}",
        if tried.is_empty() {
            "none: all exhausted".to_owned()
        } else {
            tried.join(", ")
        }
    )
}
