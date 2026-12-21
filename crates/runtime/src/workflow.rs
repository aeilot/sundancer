//! Saved, rerunnable matrix workflows. Rerunning one needs no model call:
//! the saved spec already says what to run, where and what counts as valid.
use crate::matrix::{Runs, Spec};
use anyhow::{Context as _, Result, bail, ensure};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Serialize)]
pub struct Saved {
    pub name: String,
    pub version: i64,
    pub spec: Spec,
    pub created_ms: i64,
}

/// Changes for one rerun. Nothing here is stored unless saved explicitly.
#[derive(Debug, Default)]
pub struct Overrides {
    pub retest: Option<crate::refine::Rule>,
    pub repeats: Option<u32>,
    pub max_attempts: Option<u32>,
    /// Explicitly use a new, already approved grant on the same devices.
    pub grant: Option<String>,
    pub params: Vec<(String, Vec<String>)>,
}

fn valid_name(name: &str) -> bool {
    crate::valid_id(name)
}

/// Save `run`'s spec as the next version of `name`. Approvals, sessions,
/// processes and completion marks are not part of it.
pub fn save(home: &Path, name: &str, run: &str) -> Result<Saved> {
    ensure!(valid_name(name), "invalid workflow name");
    let runs = Runs::open(home)?;
    let mut spec = runs.spec(run).context("no such run")?;
    spec.run = String::new();
    store(&runs, name, &spec)
}

fn store(runs: &Runs, name: &str, spec: &Spec) -> Result<Saved> {
    let db = runs.db();
    let version: i64 = db.query_row(
        "SELECT COALESCE(MAX(version),0)+1 FROM workflows WHERE name=?1",
        [name],
        |r| r.get(0),
    )?;
    let created_ms = sundancer_beacon::now_ms();
    db.execute(
        "INSERT INTO workflows VALUES(?1,?2,?3,?4)",
        params![name, version, serde_json::to_string(spec)?, created_ms],
    )?;
    Ok(Saved {
        name: name.into(),
        version,
        spec: spec.clone(),
        created_ms,
    })
}

pub fn get(home: &Path, name: &str) -> Result<Saved> {
    let runs = Runs::open(home)?;
    let row: Option<(i64, String, i64)> = runs
        .db()
        .query_row(
            "SELECT version,spec,created_ms FROM workflows WHERE name=?1
             ORDER BY version DESC LIMIT 1",
            [name],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((version, spec, created_ms)) = row else {
        bail!("no workflow named {name:?}");
    };
    Ok(Saved {
        name: name.into(),
        version,
        spec: serde_json::from_str(&spec)?,
        created_ms,
    })
}

pub fn list(home: &Path) -> Result<Vec<Saved>> {
    let runs = Runs::open(home)?;
    let names: Vec<String> = {
        let mut stmt = runs
            .db()
            .prepare("SELECT DISTINCT name FROM workflows ORDER BY name")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    drop(runs);
    names.iter().map(|n| get(home, n)).collect()
}

/// The spec for a new run of `name`, with this run's overrides applied.
/// With `keep`, the result also becomes the workflow's next version.
pub fn instantiate(
    home: &Path,
    name: &str,
    run: &str,
    o: &Overrides,
    keep: bool,
) -> Result<(Spec, i64)> {
    let saved = get(home, name)?;
    let mut spec = saved.spec;
    if let Some(rule) = o.retest {
        spec.retest = Some(rule);
    }
    if let Some(r) = o.repeats {
        spec.repeats = r;
    }
    if let Some(m) = o.max_attempts {
        spec.max_attempts = m;
    }
    if let Some(grant) = &o.grant {
        for target in &mut spec.targets {
            target.grant.clone_from(grant);
        }
    }
    for (pname, values) in &o.params {
        let slot = spec
            .params
            .iter_mut()
            .find(|(n, _)| n == pname)
            .with_context(|| format!("workflow has no parameter {pname:?}"))?;
        slot.1 = values.clone();
    }
    spec.run = run.into();
    spec.validate()?;
    let mut version = saved.version;
    if keep {
        let mut template = spec.clone();
        template.run.clear();
        version = store(&Runs::open(home)?, name, &template)?.version;
    }
    Ok((spec, version))
}
