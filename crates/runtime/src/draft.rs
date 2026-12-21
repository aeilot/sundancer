//! A single local model decision can draft text. The only way from this
//! private directory to a runnable program is a separate, human-issued grant.
use crate::{
    analysis::{self, Decision, Request},
    ledger::private_dir,
    valid_id, valid_name,
};
use anyhow::{Context, Result, ensure};
use nix::libc;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::Duration,
};
use sundancer_beacon::Device;

#[derive(Serialize)]
pub struct Draft {
    pub id: String,
    pub path: PathBuf,
    pub agent: String,
    pub handoffs: usize,
    pub summary: String,
    pub parameters: Vec<String>,
    pub outputs: Vec<String>,
    #[serde(skip)]
    pub source: String,
}

#[derive(Serialize)]
pub struct SavedDraft {
    pub id: String,
    pub path: PathBuf,
    pub agent: String,
    pub created_ms: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Script {
    summary: String,
    parameters: Vec<String>,
    outputs: Vec<String>,
    source: String,
}

pub(crate) fn schema() -> Value {
    json!({"type":"object","additionalProperties":false,
        "properties":{
            "summary":{"type":"string"},
            "parameters":{"type":"array","items":{"type":"string"}},
            "outputs":{"type":"array","items":{"type":"string"}},
            "source":{"type":"string"}
        },"required":["summary","parameters","outputs","source"]})
}

pub(crate) fn prompt(goal: &str, language: &str) -> String {
    format!(
        "Draft one self-contained {language} foreground experiment. Return source as plain text, without Markdown fences. Do not execute it or use tools. Take one or more positional arguments. List parameter names in order. Write results only to top-level files in SUNDANCER_OUTPUT_DIR and list their names. Use no credentials, network access, installers, background daemons or destructive operations. For long work atomically replace SUNDANCER_PROGRESS_FILE with a JSON object containing a progress fraction from 0 to 1. The summary must name any dependencies and describe the inputs and outputs. Do not return commands to grant permissions.\nGoal: {goal}"
    )
}

pub(crate) fn valid(value: &Value) -> bool {
    let Ok(s) = serde_json::from_value::<Script>(value.clone()) else {
        return false;
    };
    let mut params = HashSet::new();
    let mut outputs = HashSet::new();
    (1..=32).contains(&s.parameters.len())
        && (1..=64).contains(&s.outputs.len())
        && s.parameters.iter().all(|p| valid_id(p) && params.insert(p))
        && s.outputs
            .iter()
            .all(|f| valid_name(f) && outputs.insert(f.to_ascii_lowercase()))
        && (1..=1024).contains(&s.summary.len())
        && !s.source.trim().is_empty()
        && !s.source.trim_start().starts_with("\x60\x60\x60")
        && s.source.chars().chain(s.summary.chars()).all(|c| {
            (!c.is_control() || matches!(c, '\t' | '\r' | '\n'))
                && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
}

fn extension(language: &str) -> Result<&'static str> {
    match language {
        "python" => Ok("py"),
        "sh" => Ok("sh"),
        _ => anyhow::bail!("use python or sh"),
    }
}

/// Only resolve local draft IDs. Raw model output never supplies path names.
pub fn resolve(home: &Path, id: &str) -> Result<PathBuf> {
    ensure!(
        id.strip_prefix("d-").is_some_and(
            |suffix| suffix.len() == 16 && suffix.bytes().all(|b| b.is_ascii_hexdigit())
        ),
        "invalid draft ID"
    );
    let base = home.join("drafts");
    let dir = base.join(id);
    for d in [&base, &dir] {
        ensure!(fs::symlink_metadata(d)?.is_dir(), "invalid draft directory");
    }
    let mut files = ["experiment.py", "experiment.sh"]
        .into_iter()
        .map(|f| dir.join(f))
        .filter(|p| fs::symlink_metadata(p).is_ok_and(|meta| meta.is_file()));
    let path = files.next().context("draft source missing")?;
    ensure!(files.next().is_none(), "ambiguous draft, specify --script");
    Ok(path)
}

/// Show only completed drafts whose local source still exists. There is no
/// API that regenerates a missing file or launches an agent from this list.
pub fn list(home: &Path) -> Result<Vec<SavedDraft>> {
    let runs = crate::matrix::Runs::open(home)?;
    let mut stmt = runs.db().prepare(
        "SELECT run,agent,created_ms FROM analyses
         WHERE id GLOB 'draft-*' AND status='completed'
         ORDER BY created_ms DESC,run LIMIT 32",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?)))?;
    let mut result = Vec::new();
    for row in rows {
        let (id, agent, created_ms) = row?;
        if let Ok(path) = resolve(home, &id) {
            result.push(SavedDraft {
                id,
                path,
                agent,
                created_ms,
            });
        }
    }
    Ok(result)
}

pub fn review(home: &Path, id: &str) -> Result<Draft> {
    let path = resolve(home, id)?;
    let runs = crate::matrix::Runs::open(home)?;
    let (agent, handoffs, output): (String, usize, String) = runs
        .db()
        .query_row(
            "SELECT agent,step,output FROM analyses WHERE id GLOB 'draft-*' AND run=?1
         AND status='completed'",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .context("draft receipt missing")?;
    let script: Script = serde_json::from_str(&output)?;
    let mut bytes = Vec::new();
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)?;
    ensure!(file.metadata()?.is_file(), "invalid draft file");
    file.take(65537).read_to_end(&mut bytes)?;
    ensure!(
        bytes == script.source.as_bytes(),
        "source changed since generation. Review the file on disk at {}",
        path.display()
    );
    Ok(Draft {
        id: id.into(),
        path,
        agent,
        handoffs,
        summary: script.summary,
        parameters: script.parameters,
        outputs: script.outputs,
        source: script.source,
    })
}

pub async fn create(
    dev: &Device,
    language: &str,
    goal: String,
    agents: Vec<String>,
) -> Result<Draft> {
    let suffix = extension(language)?;
    ensure!(
        agents
            .iter()
            .all(|n| matches!(n.as_str(), "claude" | "codex")),
        "drafting uses local CLIs only"
    );
    let id = format!("d-{}", &uuid::Uuid::new_v4().simple().to_string()[..16]);
    let req = Request {
        run: id.clone(),
        question: goal,
        agents,
        results: None,
        timeout: Duration::from_secs(300),
    };
    let decision = analysis::decide(
        dev.home(),
        &dev.id().to_string(),
        &req,
        &json!({}),
        Decision::Draft(language),
    )
    .await?;
    let script: Script = serde_json::from_value(decision["output"].clone())?;
    let base = dev.home().join("drafts");
    private_dir(&base)?;
    let dir = base.join(&id);
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(&dir)?;
    let path = dir.join(format!("experiment.{suffix}"));
    let mut out = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&path)?;
    out.write_all(script.source.as_bytes())?;
    out.sync_all()?;
    review(dev.home(), &id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_response_is_only_text_and_flat_metadata() {
        let ok = json!({"summary":"example","source":"echo ok\n","parameters":["n"],"outputs":["sum.txt"]});
        assert!(valid(&ok));
        for (field, bad) in [
            ("source", json!("hidden\u{202e}")),
            ("source", json!("\x60\x60\x60sh")),
            ("outputs", json!(["../secret"])),
            ("outputs", json!(["x", "X"])),
            ("parameters", json!([])),
            ("executable", json!(true)),
            ("grant", json!("yes")),
            ("command", json!("run")),
        ] {
            let mut v = ok.clone();
            v[field] = bad;
            assert!(!valid(&v), "{field}");
        }
    }
}
