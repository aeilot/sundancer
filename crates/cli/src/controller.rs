//! The TUI, CLI and MCP start exactly the same durable matrix controller.
//! The child reloads the pinned spec, never a workflow name that can change.
use crate::jobs;
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::{ffi::OsString, path::Path};
use sundancer_beacon::Device;
use sundancer_ignition::{Spec as JobSpec, Store};
use sundancer_runtime::{
    matrix::{self, Runs, Settings, Spec},
    plan::Plan,
};

pub fn start(
    dev: &Device,
    spec: &Spec,
    settings: Settings,
    approved: Option<&Plan>,
    prefix: &str,
) -> Result<Value> {
    let mut runs = Runs::open(dev.home())?;
    let run = &spec.run;
    spec.validate()?;
    let _launch = matrix::launch_guard(dev.home(), run)?;
    let store = Store::open(dev.home())?;
    let previous = runs.supervisor(run)?;
    let active = matrix::controller_active(dev.home(), run)?;
    if previous.is_some() || active {
        ensure!(
            runs.spec(run)? == *spec,
            "run id already in use by another plan"
        );
        let existing = runs.settings(run)?;
        ensure!(
            existing.roi_attempt_ms == settings.roi_attempt_ms,
            "cannot change the ROI objective on resume"
        );
        ensure!(
            existing.into == settings.into.canonicalize()?,
            "results directory changed"
        );
        if let Some(job) = &previous {
            let current = store.inspect(job)?;
            if current.active() || runs.summary(run)?.pending == 0 {
                return Ok(
                    json!({"ref":{"kind":"matrix","id":run},"run":run,"job":job,"state":current.state}),
                );
            }
        }
        if active {
            // A CLI process may be driving this matrix in the foreground.
            // Unpausing must not spawn a redundant, immediately failing job.
            return Ok(
                json!({"ref":{"kind":"matrix","id":run},"run":run,"job":null,"state":"running","foreground":true}),
            );
        }
    }
    let settings = runs.configure(dev, spec, settings, approved)?;
    let job = if previous.is_none() {
        format!("{prefix}-{run}")
    } else {
        format!("{prefix}-{run}-{}", sundancer_beacon::now_ms())
    };
    let started = spawn(
        dev.home(),
        &store,
        job,
        vec!["matrix".into(), "drive".into(), run.into()],
    )?;
    runs.set_supervisor(run, &started.id)?;
    crate::recovery::track_matrix(dev, spec, &settings, &started.id);
    Ok(json!({"ref":{"kind":"matrix","id":run},"run":run,"job":started.id,"state":started.state}))
}

/// Shared read-only handoff for CLI and MCP. Query the job journal without
/// reconciling, launching, resuming or taking ownership of the controller.
pub fn details(dev: &Device, run: &str) -> Result<Value> {
    let home = dev.home();
    let details = Runs::open(home)?.details(run)?;
    let state = details
        .controller_job
        .as_ref()
        .and_then(|id| Store::open(home).ok()?.status(id).ok().map(|job| job.state));
    let mut result = serde_json::to_value(details)?;
    result["ref"] = json!({"kind":"matrix","id":run});
    result["controller_job_state"] = json!(state);
    result["controller_active"] = json!(matrix::controller_active(home, run)?);
    Ok(result)
}

pub fn resume(dev: &Device, run: &str) -> Result<Value> {
    let mut runs = Runs::open(dev.home())?;
    let retrying = {
        let _launch = matrix::launch_guard(dev.home(), run)?;
        runs.retry_collections(run)?
    };
    let summary = runs.summary(run)?;
    if summary.pending == 0 {
        let state = if summary.complete() {
            "complete"
        } else {
            "needs_review"
        };
        return Ok(
            json!({"ref":{"kind":"matrix","id":run},"run":run,"job":runs.supervisor(run)?,"state":state}),
        );
    }
    runs.pause(run, false)?;
    let mut result = start(dev, &runs.spec(run)?, runs.settings(run)?, None, "matrix")?;
    if retrying > 0 {
        result["resuming_collections"] = json!(retrying);
    }
    Ok(result)
}

pub fn spawn(
    home: &Path,
    store: &Store,
    id: String,
    args: Vec<OsString>,
) -> Result<sundancer_ignition::Job> {
    let home = home.canonicalize()?;
    let mut argv = vec![std::env::current_exe()?.into_os_string()];
    argv.extend(args);
    let spec = JobSpec::new(Some(id), argv, None)?.with_cwd(Some(home.clone()))?;
    jobs::start_with_env(
        store,
        &spec,
        &[("SUNDANCER_HOME".to_owned(), home.into_os_string())],
    )
}
