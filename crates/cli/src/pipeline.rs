//! CLI and MCP use the same immutable plans and detached controller.
use crate::{controller, fleet::Fleet};
use anyhow::{Context, Result, ensure};
use clap::Subcommand;
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};
use sundancer_beacon::{Device, now_ms, wire};
use sundancer_ignition::Store;
use sundancer_runtime::pipeline::{self, Pipelines, Spec};

#[derive(Subcommand)]
pub enum Command {
    /// Validate a JSON plan, check live grants and rank candidates. Use - for stdin.
    Preview { file: PathBuf },
    /// Start one pinned graph in the background. Use - for stdin.
    Start {
        file: PathBuf,
        /// Allow the explicitly granted analysis steps to use paid model calls.
        #[arg(long)]
        allow_agents: bool,
    },
    /// Inspect dependency state, placement decisions, attempts and verified outputs.
    Status { id: String },
    /// Resume a stopped controller or recheck repaired input files with the same IDs.
    Resume {
        id: String,
        #[arg(long)]
        allow_agents: bool,
    },
    /// Stop new dispatches and request cancellation of active native tasks.
    Cancel { id: String },
    /// List recent local pipelines with their collected artifact names.
    List {
        #[arg(long)]
        mission: Option<String>,
    },
    /// Verify and export a collected result without overwriting files.
    Fetch {
        id: String,
        stage: String,
        name: String,
        #[arg(long)]
        into: PathBuf,
    },
    /// Recheck a collected artifact and read up to 128 KiB inline.
    Read {
        id: String,
        stage: String,
        name: String,
    },
    #[command(hide = true)]
    Drive { id: String },
}

pub(crate) fn read(path: &Path) -> Result<Spec> {
    read_json(path, "pipeline")
}

pub(crate) fn read_json<T: serde::de::DeserializeOwned>(path: &Path, kind: &str) -> Result<T> {
    let source: Box<dyn Read> = if path == Path::new("-") {
        Box::new(io::stdin())
    } else {
        Box::new(File::open(path)?)
    };
    let mut data = Vec::new();
    source
        .take(wire::MAX_FRAME as u64 + 1)
        .read_to_end(&mut data)?;
    ensure!(data.len() <= wire::MAX_FRAME, "{kind} file exceeds 256 KiB");
    wire::decode(&data).with_context(|| format!("invalid {kind} file"))
}

pub(crate) fn resolve(dev: &Device, mut spec: Spec) -> Result<Spec> {
    let fleet = Fleet::read(dev)?;
    for stage in &mut spec.stages {
        for t in &mut stage.targets {
            t.device = fleet.resolve(&t.device)?;
        }
    }
    spec.validate(dev)?;
    Ok(spec)
}

impl Command {
    pub async fn execute(self, dev: &Device) -> Result<Value> {
        Ok(match self {
            Self::Preview { file } => pipeline::preview(dev, &resolve(dev, read(&file)?)?).await?,
            Self::Start { file, allow_agents } => {
                start(dev, resolve(dev, read(&file)?)?, allow_agents).await?
            }
            Self::Status { id } => status(dev, &id)?,
            Self::Resume { id, allow_agents } => resume(dev, &id, allow_agents, false)?,
            Self::Cancel { id } => resume(dev, &id, false, true)?,
            Self::List { mission } => {
                json!(Pipelines::open(dev.home())?.list(mission.as_deref(), 50)?)
            }
            Self::Fetch {
                id,
                stage,
                name,
                into,
            } => Pipelines::open(dev.home())?.export(&id, &stage, &name, &into)?,
            Self::Read { id, stage, name } => {
                Pipelines::open(dev.home())?.artifact(&id, &stage, &name)?
            }
            Self::Drive { id } => {
                let result = pipeline::drive(dev, &id).await?;
                json!({"id":id,"state":result.state})
            }
        })
    }
}

/// Preflight the exact proposal before recording a chat approval. Never
/// charge retries or reject an idempotent start because its own work ran.
pub(crate) struct Prepared(Spec);

pub(crate) async fn prepare(dev: &Device, spec: Spec, allow_agents: bool) -> Result<Prepared> {
    ensure!(
        allow_agents || !spec.has_agents(),
        "analysis stages require explicit --allow-agents and matching analysis grants"
    );
    let existing = Pipelines::open(dev.home())?.lookup(&spec.id)?;
    if let Some(p) = existing {
        ensure!(
            p.spec == spec,
            "pipeline ID already belongs to a different plan"
        );
    } else {
        pipeline::preflight(dev, &spec).await?;
    }
    Ok(Prepared(spec))
}

impl Prepared {
    pub(crate) fn launch(self, dev: &Device) -> Result<Value> {
        let mut db = Pipelines::open(dev.home())?;
        let _guard = db.launch_guard(&self.0.id)?;
        let p = db.create(dev, self.0)?;
        launch(dev, &db, &p, true)
    }
}

pub(crate) async fn start(dev: &Device, spec: Spec, allow_agents: bool) -> Result<Value> {
    prepare(dev, spec, allow_agents).await?.launch(dev)
}

pub(crate) fn resume(dev: &Device, id: &str, allow_agents: bool, cancel: bool) -> Result<Value> {
    let db = Pipelines::open(dev.home())?;
    let _guard = db.launch_guard(id)?;
    let mut p = db.get(id)?;
    if cancel {
        if !p.state.terminal() {
            db.cancel(id)?;
        }
    } else {
        ensure!(
            allow_agents || !p.spec.has_agents(),
            "resuming an analysis pipeline requires --allow-agents"
        );
        if p.state == pipeline::Phase::NeedsReview && !db.running(id)? {
            p = db.resume_inputs(id)?;
        }
    }
    launch(dev, &db, &p, true)
}

pub(crate) fn launch(
    dev: &Device,
    db: &Pipelines,
    p: &pipeline::Pipeline,
    track: bool,
) -> Result<Value> {
    let id = &p.spec.id;
    let store = Store::open(dev.home())?;
    let mut job = db.job(id)?;
    let active = match &job {
        Some(job) => store.inspect(job)?.active(),
        None => false,
    };
    if !p.state.terminal() && !active && !db.running(id)? {
        let launched = controller::spawn(
            dev.home(),
            &store,
            format!("pipeline-{}-{}", std::process::id(), now_ms()),
            vec!["pipeline".into(), "drive".into(), id.into()],
        )?;
        db.set_job(id, &launched.id)?;
        if track && !db.cancelling(id)? {
            crate::recovery::track_pipeline(dev, p, &launched.id);
        }
        job = Some(launched.id);
    }
    Ok(
        json!({"ref":{"kind":"pipeline","id":id},"id":id,"state":p.state,"job":job,"cancel_requested":db.cancelling(id)?}),
    )
}

pub(crate) fn status(dev: &Device, id: &str) -> Result<Value> {
    let db = Pipelines::open(dev.home())?;
    let mut record = json!(db.get(id)?);
    record["ref"] = json!({"kind":"pipeline","id":id});
    record["job"] = json!(db.job(id)?);
    record["controller_active"] = json!(db.running(id)?);
    record["cancel_requested"] = json!(db.cancelling(id)?);
    Ok(record)
}
