//! A receipt here identifies an already launched controller. It is never a
//! plan, approval, or command. Only an interrupted controller can be replaced.
//! Worker attempt IDs, checkpoints, budgets and eligibility remain authoritative.
use crate::{controller, local_state, pipeline};
use anyhow::{Context, Result, ensure};
use clap::Subcommand;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs::File, os::unix::fs::MetadataExt, path::Path};
use sundancer_beacon::{Device, now_ms};
use sundancer_ignition::{Job, Store};
use sundancer_runtime::{
    matrix::{self, Runs},
    pipeline::{Pipeline, Pipelines},
    project::digest,
    valid_id,
};

const FILE: &str = "controller-tracking.json";
const LIMIT: usize = 128;
const WINDOW: i64 = 7 * 86_400_000;
const MAX_RESTARTS: u8 = 3;

#[derive(Subcommand)]
pub enum Command {
    /// Inspect saved detached runs without launching a controller.
    Status,
    /// Perform one recovery pass under the same rules as the TUI and login service.
    Run,
    /// Track future launches for automatic controller recovery (default).
    Enable,
    /// Stop automatic recovery and forget tracked controllers. Running work continues.
    Disable,
    /// Leave a specific controller under manual control.
    Forget {
        #[arg(value_enum)]
        kind: Kind,
        id: String,
    },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Matrix,
    Pipeline,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Receipt {
    kind: Kind,
    id: String,
    mission: String,
    job: String,
    identity: String,
    registered_ms: i64,
    restarts: u8,
    last_restart_ms: Option<i64>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Tracking {
    disabled: bool,
    controllers: Vec<Receipt>,
}

fn edit<T>(home: &Path, op: impl FnOnce(&mut Tracking) -> Result<T>) -> Result<T> {
    local_state::change(home, FILE, "controller-tracking.lock", op)
}

fn identity<'a>(
    dev: &Device,
    spec: &impl Serialize,
    targets: impl Iterator<Item = &'a String>,
) -> Result<String> {
    let roster = dev.roster()?;
    let me = dev.id().to_string();
    let mut revisions = BTreeMap::new();
    revisions.insert(&me, roster.members.get(&me).context("controller removed")?);
    for member in targets {
        revisions.insert(
            member,
            roster.members.get(member).context("member removed")?,
        );
    }
    Ok(digest(&serde_json::to_vec(&json!([
        me,
        roster.owner,
        revisions,
        spec
    ]))?))
}

fn matrix_stamp(dev: &Device, spec: &matrix::Spec, settings: &matrix::Settings) -> Result<String> {
    let path = &settings.into;
    ensure!(
        path.is_absolute() && path.canonicalize()? == *path,
        "results path changed"
    );
    let meta = path.symlink_metadata()?;
    ensure!(meta.is_dir(), "results directory changed");
    // Hash maps may be deserialized with a different iteration order.
    let mut pinned = serde_json::to_value(settings)?;
    pinned["routes"] = json!(settings.routes.iter().collect::<BTreeMap<_, _>>());
    identity(
        dev,
        &(spec, pinned, meta.dev(), meta.ino()),
        spec.targets.iter().map(|t| &t.device),
    )
}

fn pipeline_stamp(dev: &Device, p: &Pipeline) -> Result<String> {
    identity(
        dev,
        &(&p.spec, p.created_ms),
        p.spec
            .stages
            .iter()
            .flat_map(|s| s.targets.iter().map(|t| &t.device)),
    )
}

fn track(
    dev: &Device,
    kind: Kind,
    id: &str,
    mission: &str,
    job: &str,
    stamp: Result<String>,
) -> Result<()> {
    let identity = stamp?;
    edit(dev.home(), |t| {
        if !t.disabled {
            t.controllers
                .retain(|item| item.kind != kind || item.id != id);
            t.controllers.insert(
                0,
                Receipt {
                    kind,
                    id: id.into(),
                    mission: mission.into(),
                    job: job.into(),
                    identity,
                    registered_ms: now_ms(),
                    restarts: 0,
                    last_restart_ms: None,
                },
            );
            t.controllers.truncate(LIMIT);
        }
        Ok(())
    })
}

// Tracking is auxiliary. A failed preference write must never make a
// successfully started job look like a failed submission.
pub(crate) fn track_matrix(
    dev: &Device,
    spec: &matrix::Spec,
    settings: &matrix::Settings,
    job: &str,
) {
    let _ = track(
        dev,
        Kind::Matrix,
        &spec.run,
        &spec.mission,
        job,
        matrix_stamp(dev, spec, settings),
    );
}

pub(crate) fn track_pipeline(dev: &Device, p: &Pipeline, job: &str) {
    let _ = track(
        dev,
        Kind::Pipeline,
        &p.spec.id,
        &p.spec.mission,
        job,
        pipeline_stamp(dev, p),
    );
}

fn interrupted(job: &Job) -> bool {
    job.state == "unknown" || (job.state == "failed" && job.signal.is_some())
}

impl Receipt {
    fn delay(&self, now: i64) -> Option<&'static str> {
        if !(0..WINDOW).contains(&now.saturating_sub(self.registered_ms)) {
            return Some("expired");
        }
        if self.restarts >= MAX_RESTARTS {
            return Some("retry_limit");
        }
        if self
            .last_restart_ms
            .is_some_and(|last| now.saturating_sub(last) < 15_000 * (1i64 << self.restarts))
        {
            return Some("backoff");
        }
        None
    }

    fn guard(&self, home: &Path) -> Result<File> {
        ensure!(
            valid_id(&self.id) && valid_id(&self.mission),
            "invalid recovery record"
        );
        match self.kind {
            Kind::Matrix => matrix::launch_guard(home, &self.id),
            Kind::Pipeline => Pipelines::open(home)?.launch_guard(&self.id),
        }
    }

    /// Caller holds this run's launch guard and re-read the receipt under
    /// the preferences lock. Check the precise job ID before any replacement.
    fn reconcile(&mut self, dev: &Device, store: &Store, apply: bool) -> Result<&'static str> {
        let id = &self.id;
        let current = store.status(&self.job)?;
        if current.active() {
            return Ok("active");
        }
        if !interrupted(&current) {
            return Ok("stopped");
        }
        if let Some(reason) = self.delay(now_ms()) {
            return Ok(reason);
        }
        let replacement = match self.kind {
            Kind::Pipeline => {
                let db = Pipelines::open(dev.home())?;
                let p = db.get(id)?;
                if db.job(id)?.as_ref() != Some(&self.job)
                    || db.cancelling(id)?
                    || p.state.terminal()
                {
                    return Ok("stopped");
                }
                if db.running(id)? {
                    return Ok("active");
                }
                if p.spec.has_agents() {
                    return Ok("agent_review");
                }
                if pipeline_stamp(dev, &p)? != self.identity {
                    return Ok("changed");
                }
                if !apply {
                    return Ok("interrupted");
                }
                pipeline::launch(dev, &db, &p, false)?["job"]
                    .as_str()
                    .context("no replacement job")?
                    .to_owned()
            }
            Kind::Matrix => {
                let runs = Runs::open(dev.home())?;
                if runs.supervisor(id)?.as_ref() != Some(&self.job) {
                    return Ok("stopped");
                }
                if matrix::controller_active(dev.home(), id)? {
                    return Ok("active");
                }
                if runs.paused(id)? {
                    return Ok("paused");
                }
                let summary = runs.summary(id)?;
                if summary.pending == 0 {
                    return Ok("stopped");
                }
                if summary.blocked > 0 {
                    return Ok("needs_review");
                }
                let spec = runs.spec(id)?;
                let settings = runs.settings(id)?;
                if matrix_stamp(dev, &spec, &settings)? != self.identity {
                    return Ok("changed");
                }
                if !apply {
                    return Ok("interrupted");
                }
                let job = controller::spawn(
                    dev.home(),
                    store,
                    format!("matrix-{id}-{}", now_ms()),
                    vec!["matrix".into(), "drive".into(), id.into()],
                )?;
                runs.set_supervisor(id, &job.id)?;
                job.id
            }
        };
        self.job = replacement;
        self.restarts += 1;
        self.last_restart_ms = Some(now_ms());
        Ok("restarted")
    }

    fn row(&self, state: &str) -> Value {
        json!({"kind":self.kind,"id":self.id,"mission":self.mission,"job":self.job,
            "state":state,"restarts":self.restarts,"last_restart_ms":self.last_restart_ms})
    }
}

fn check(dev: &Device, store: &Store, mut saved: Receipt, apply: bool) -> Result<Value> {
    let current = store.status(&saved.job)?;
    if current.active() {
        return Ok(saved.row("active"));
    }
    // Lock order is always launch, then preferences. A concurrent launch,
    // disable or forget cannot be undone by an older background pass.
    let _guard = saved.guard(dev.home())?;
    if !apply {
        let state = saved.reconcile(dev, store, false)?;
        return Ok(saved.row(state));
    }
    edit(dev.home(), |t| {
        let Some(index) = t
            .controllers
            .iter()
            .position(|c| c.kind == saved.kind && c.id == saved.id && c.job == saved.job)
        else {
            return Ok(saved.row("forgotten"));
        };
        if t.disabled {
            return Ok(saved.row("disabled"));
        }
        let item = &mut t.controllers[index];
        let state = item.reconcile(dev, store, true)?;
        let row = item.row(state);
        if state == "stopped" {
            t.controllers.remove(index);
        }
        Ok(row)
    })
}

pub(crate) fn sweep(dev: &Device, apply: bool) -> Result<Value> {
    let t: Tracking = local_state::load(dev.home(), FILE)?;
    let mut rows = Vec::new();
    ensure!(t.controllers.len() <= LIMIT, "invalid recovery index");
    if !t.disabled && !t.controllers.is_empty() {
        let store = Store::open(dev.home())?;
        for item in t.controllers {
            let v =
                check(dev, &store, item.clone(), apply).unwrap_or_else(|_| item.row("unavailable"));
            rows.push(v);
        }
    }
    Ok(json!({"enabled":!t.disabled,"controllers":rows}))
}

impl Command {
    pub fn execute(self, dev: &Device) -> Result<Value> {
        match self {
            Self::Status => return sweep(dev, false),
            Self::Run => return sweep(dev, true),
            Self::Enable | Self::Disable => edit(dev.home(), |t| {
                t.disabled = matches!(self, Self::Disable);
                if t.disabled {
                    t.controllers.clear();
                }
                Ok(())
            })?,
            Self::Forget { kind, id } => edit(dev.home(), |t| {
                t.controllers.retain(|r| r.kind != kind || r.id != id);
                Ok(())
            })?,
        }
        sweep(dev, false)
    }
}
