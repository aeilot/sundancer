//! A local, detached supervisor for one owner's personal commands. The graph
//! contains no model calls or new access decisions. Only successful, pinned receipts can
//! release dependants. No step is retried against another device or task ID.
use super::{catalog, planner, trusted};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::Write,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    time::Duration,
};
use sundancer_beacon::{Device, Dial, now_ms};
use sundancer_ignition::Store;
use sundancer_runtime::{
    harness::Harness,
    personal::{self, MISSION},
    project,
    review::printable,
    valid_name,
};

#[derive(clap::Subcommand)]
pub enum Command {
    /// Submit the reviewed steps on stdin. Reusing an ID with other steps fails.
    Start { id: String },
    /// Inspect progress without submitting or restarting work.
    Status { id: String },
    /// Continue a stopped supervisor, checking existing receipts first.
    Resume { id: String },
    /// Stop dispatch and request cancellation of every active step.
    Cancel { id: String },
    #[command(hide = true)]
    Drive { id: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Input {
    pub from: usize,
    pub artifact: String,
    pub alias: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ProgramPin {
    pub mission: String,
    pub grant: String,
    pub digest: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Step {
    pub device: String,
    pub epoch: String,
    pub title: String,
    pub script: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub program: Option<ProgramPin>,
    pub outputs: Vec<String>,
    pub needs: Vec<usize>,
    pub inputs: Vec<Input>,
}

impl Step {
    fn mission(&self) -> &str {
        self.program
            .as_ref()
            .map_or(MISSION, |p| p.mission.as_str())
    }
}

enum Dispatch {
    Command(personal::Command),
    Program(ProgramPin),
}

pub(super) fn validate_steps(steps: &[Step]) -> Result<()> {
    ensure!((2..=8).contains(&steps.len()), "expected 2 to 8 steps");
    let mut epochs = HashMap::new();
    for (index, step) in steps.iter().enumerate() {
        ensure!(
            step.device.len() == 64
                && step.device.bytes().all(|c| c.is_ascii_hexdigit())
                && !step.epoch.is_empty()
                && step.epoch.len() <= 64
                && epochs
                    .insert(&step.device, &step.epoch)
                    .is_none_or(|e| e == &step.epoch),
            "invalid device or trust"
        );
        ensure!(
            !step.title.trim().is_empty()
                && step.title.len() <= 256
                && step.title.chars().all(printable),
            "invalid step title"
        );
        if let Some(pin) = &step.program {
            ensure!(
                step.inputs.is_empty()
                    && step.outputs.is_empty()
                    && step.script.is_empty()
                    && sundancer_runtime::valid_id(&pin.mission)
                    && sundancer_runtime::valid_id(&pin.grant)
                    && pin.digest.len() == 64
                    && pin.digest.bytes().all(|c| c.is_ascii_hexdigit()),
                "invalid program step"
            );
        } else {
            planner::validate(
                json!({"kind":"command","summary":step.title,"program":"",
                "script":step.script,"outputs":step.outputs}),
                true,
                &[],
            )?;
        }
        ensure!(
            step.needs.len() <= index
                && step.needs.iter().all(|n| (1..=index).contains(n))
                && step.needs.windows(2).all(|p| p[0] < p[1]),
            "dependencies must be earlier steps"
        );
        ensure!(step.inputs.len() <= 16, "too many inputs");
        let mut names = HashSet::new();
        for input in &step.inputs {
            ensure!(step.needs.contains(&input.from), "missing dependency");
            let source = &steps[input.from - 1];
            ensure!(
                source.program.is_none()
                    && valid_name(&input.alias)
                    && names.insert(input.alias.to_ascii_lowercase())
                    && (input.artifact == "stdout.txt" || source.outputs.contains(&input.artifact)),
                "invalid input binding"
            );
        }
    }
    Ok(())
}

#[derive(Default, Clone, Serialize, Deserialize)]
struct Stage {
    task: String,
    state: String,
    grant: Option<String>,
    digest: Option<String>,
    receipt: Option<Value>,
    error: Option<String>,
    failures: u8,
}

impl Stage {
    fn finished(&self) -> bool {
        matches!(
            self.state.as_str(),
            "cancelled" | "blocked" | "failed" | "denied"
        ) || self.receipt.as_ref().is_some_and(|v| v["terminal"] == true)
    }

    fn verify(&self, step: &Step, receipt: &Value) -> Result<()> {
        ensure!(
            receipt["device"] == step.device
                && receipt["mission"] == step.mission()
                && receipt["task"] == self.task
                && receipt["attempt_id"] == format!("direct-{}-1", self.task)
                && self.grant.is_some()
                && receipt["grant"].as_str() == self.grant.as_deref()
                && self.digest.is_some()
                && receipt["program_digest"].as_str() == self.digest.as_deref(),
            "unexpected step receipt"
        );
        Ok(())
    }

    fn accept(&mut self, step: &Step, receipt: Value) -> Result<()> {
        self.verify(step, &receipt)?;
        self.state = receipt["state"].as_str().context("missing state")?.into();
        self.receipt = Some(receipt);
        self.error = None;
        self.failures = 0;
        Ok(())
    }

    fn fail(&mut self, error: anyhow::Error) {
        self.error = Some(
            error
                .to_string()
                .chars()
                .filter(|c| printable(*c))
                .take(280)
                .collect(),
        );
        self.failures = self.failures.saturating_add(1);
        self.state = if self.grant.is_none() {
            "failed"
        } else if self.failures >= 4 {
            "needs_review"
        } else {
            "reconnecting"
        }
        .into();
    }
}

#[derive(Serialize, Deserialize)]
struct Run {
    id: String,
    controller: String,
    steps: Vec<Step>,
    results: Vec<Stage>,
    state: String,
    updated_ms: i64,
}

impl Run {
    fn new(dev: &Device, id: &str, steps: Vec<Step>) -> Result<Self> {
        validate_steps(&steps)?;
        let results = (1..=steps.len())
            .map(|n| Stage {
                task: format!("{id}-{n}"),
                state: "pending".into(),
                ..Stage::default()
            })
            .collect();
        Ok(Self {
            id: id.into(),
            controller: dev.id().to_string(),
            steps,
            results,
            state: "pending".into(),
            updated_ms: now_ms(),
        })
    }

    fn load(dev: &Device, dir: &Path, id: &str) -> Result<Self> {
        let run: Self =
            serde_json::from_slice(&fs::read(dir.join("run.json")).context("missing flow")?)?;
        ensure!(
            run.id == id
                && run.controller == dev.id().to_string()
                && run.results.len() == run.steps.len(),
            "flow identity mismatch"
        );
        validate_steps(&run.steps)?;
        for (index, stage) in run.results.iter().enumerate() {
            ensure!(
                stage.task == format!("{id}-{}", index + 1),
                "flow task mismatch"
            );
            if let Some(receipt) = &stage.receipt {
                stage.verify(&run.steps[index], receipt)?;
            }
        }
        Ok(run)
    }

    fn save(&mut self, dir: &Path) -> Result<()> {
        self.updated_ms = now_ms();
        atomic(dir, "run.json", &serde_json::to_vec(self)?)
    }

    fn terminal(&self) -> bool {
        matches!(self.state.as_str(), "succeeded" | "failed" | "cancelled")
    }

    fn summary(&self, dir: &Path, active: bool) -> Value {
        let interrupted = !active && !self.terminal();
        json!({"id":self.id,"state":if interrupted {"needs_review"} else {&self.state},
            "terminal":self.terminal(),"cancelling":dir.join("cancel").exists() && !self.terminal(),
            "updated_ms":self.updated_ms,"results":self.results})
    }

    fn finalize(&mut self, stopping: bool) {
        self.state = if self.results.iter().all(Stage::finished) {
            if self.results.iter().all(|s| s.state == "succeeded") {
                "succeeded"
            } else if stopping {
                "cancelled"
            } else {
                "failed"
            }
        } else if self.results.iter().any(|s| s.state == "needs_review") {
            "needs_review"
        } else {
            "running"
        }
        .into();
    }
}

fn atomic(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(dir.join(name))?;
    File::open(dir)?.sync_all()?;
    Ok(())
}

fn directory(dev: &Device, id: &str) -> Result<PathBuf> {
    ensure!(
        id.strip_prefix("flow-")
            .is_some_and(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())),
        "invalid flow ID"
    );
    Ok(dev
        .home()
        .canonicalize()?
        .join("runtime/personal-flows")
        .join(id))
}

impl Command {
    pub async fn execute(self, dev: &Device) -> Result<Value> {
        let id = match &self {
            Self::Start { id }
            | Self::Status { id }
            | Self::Resume { id }
            | Self::Cancel { id }
            | Self::Drive { id } => id,
        };
        let dir = directory(dev, id)?;
        if matches!(self, Self::Drive { .. }) {
            let guard = File::create(dir.join("driver.lock"))?;
            guard.try_lock().context("flow already active")?;
            let mut run = Run::load(dev, &dir, id)?;
            if !run.terminal() {
                run.drive(dev, &dir).await?;
            }
            return Ok(run.summary(&dir, false));
        }
        let start = if matches!(self, Self::Start { .. }) {
            let steps = serde_json::from_str(&super::input(512 * 1024)?)?;
            let run = Run::new(dev, id, steps)?;
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&dir)?;
            Some(run)
        } else {
            None
        };
        let _lock = File::create(dir.join("launch.lock"))?;
        _lock.lock()?;
        let fresh = start.is_some() && !dir.join("run.json").try_exists()?;
        let run = if let Some(mut new) = start {
            if fresh {
                new.save(&dir)?;
                new
            } else {
                let current = Run::load(dev, &dir, id)?;
                ensure!(
                    current.steps == new.steps,
                    "flow ID already used by a different plan"
                );
                current
            }
        } else {
            Run::load(dev, &dir, id)?
        };
        if run.terminal() {
            return Ok(run.summary(&dir, false));
        }
        if matches!(self, Self::Cancel { .. }) {
            atomic(&dir, "cancel", b"stop")?;
        }
        let store = Store::open(dev.home())?;
        let supervisor = dir.join("supervisor");
        let mut active = supervisor.try_exists()?
            && store
                .status(&fs::read_to_string(&supervisor)?)
                .is_ok_and(|job| job.active());
        if !active && (fresh || matches!(self, Self::Resume { .. } | Self::Cancel { .. })) {
            let job = crate::controller::spawn(
                dev.home(),
                &store,
                format!("flow-{}", uuid::Uuid::new_v4().simple()),
                vec!["personal".into(), "flow".into(), "drive".into(), id.into()],
            )?;
            atomic(&dir, "supervisor", job.id.as_bytes())?;
            active = true;
        }
        let mut status = run.summary(&dir, active);
        if active && status["state"] == "needs_review" {
            status["state"] = json!("running");
        }
        Ok(status)
    }
}

async fn check(dev: &Device, step: &Step) -> Result<bool> {
    let local = step.device == dev.id().to_string();
    if !local {
        dev.member(&step.device)?;
    }
    let view = catalog(dev, &step.device).await?;
    ensure!(
        trusted(&view, &step.device, local, &step.epoch),
        "device trust changed"
    );
    if let Some(pin) = &step.program {
        ensure!(
            planner::available(&view)?
                .iter()
                .any(|p| p.grant == pin.grant
                    && p.mission == pin.mission
                    && p.digest == pin.digest),
            "program changed or expired"
        );
    }
    Ok(view["capabilities"]["os"] == "macos")
}

impl Run {
    async fn drive(&mut self, dev: &Device, dir: &Path) -> Result<()> {
        // Fail the group before any work if a selected device changed trust
        // between planning and confirmation. Every dispatch checks it again.
        if !dir.join("cancel").exists() && self.results.iter().all(|s| s.grant.is_none()) {
            let mut checked = HashSet::new();
            for (i, step) in self.steps.iter().enumerate() {
                if !checked.insert(&step.device) && step.program.is_none() {
                    continue;
                }
                if let Err(error) = check(dev, step).await {
                    for stage in &mut self.results {
                        stage.state = "blocked".into();
                    }
                    self.results[i].fail(error);
                    self.state = "failed".into();
                    return self.save(dir);
                }
            }
        }
        for stage in &mut self.results {
            if stage.state == "needs_review" && stage.grant.is_some() {
                stage.state = "reconnecting".into();
                stage.failures = 0;
            }
        }
        self.state = "running".into();
        self.save(dir)?;
        let mut delay = 300;
        loop {
            let mut active = tokio::task::JoinSet::new();
            let mut changed = false;
            for i in 0..self.steps.len() {
                if self.results[i].finished() || self.results[i].state == "needs_review" {
                    continue;
                }
                let mut send = None;
                if self.results[i].grant.is_none() {
                    if dir.join("cancel").exists() {
                        self.results[i].state = "cancelled".into();
                        changed = true;
                        continue;
                    }
                    let mut parents = self.steps[i].needs.iter().map(|n| &self.results[n - 1]);
                    if parents
                        .clone()
                        .any(|s| s.finished() && s.state != "succeeded")
                    {
                        self.results[i].state = "blocked".into();
                        changed = true;
                        continue;
                    }
                    if !parents.all(|s| s.finished() && s.state == "succeeded") {
                        continue;
                    }
                    self.results[i].state = if self.steps[i].inputs.is_empty() {
                        "checking"
                    } else {
                        "transferring"
                    }
                    .into();
                    self.save(dir)?;
                    changed = true;
                    let (command, grant, digest) = match self.command(dev, dir, i).await {
                        Ok(value) => value,
                        Err(error) => {
                            if dir.join("cancel").exists() {
                                self.results[i].state = "cancelled".into();
                            } else {
                                self.results[i].fail(error);
                            }
                            continue;
                        }
                    };
                    if dir.join("cancel").exists() {
                        self.results[i].state = "cancelled".into();
                        continue;
                    }
                    let stage = &mut self.results[i];
                    stage.grant = Some(grant);
                    stage.digest = Some(digest);
                    stage.state = "sending".into();
                    self.save(dir)?;
                    send = Some(command);
                }
                let owner = dev.clone();
                let step = self.steps[i].clone();
                let stage = self.results[i].clone();
                let cancel = dir.join("cancel");
                active.spawn(async move {
                    let result = drive_one(&owner, &step, &stage, send, &cancel).await;
                    (i, result)
                });
            }
            while let Some(result) = active.join_next().await {
                let (i, receipt) = result?;
                let stage = &mut self.results[i];
                let before = stage.state.clone();
                match receipt {
                    Ok(None) => stage.state = "cancelled".into(),
                    Ok(Some(r)) if stage.receipt.as_ref() == Some(&r) && stage.error.is_none() => {
                        continue;
                    }
                    Ok(Some(r)) => {
                        if let Err(error) = stage.accept(&self.steps[i], r) {
                            stage.fail(error)
                        }
                    }
                    Err(error) => stage.fail(error),
                }
                if stage.state != before {
                    changed = true;
                }
                self.save(dir)?;
            }
            self.finalize(dir.join("cancel").exists());
            if self.terminal() || self.state == "needs_review" {
                self.save(dir)?;
                if self.terminal() {
                    for i in 0..self.steps.len() {
                        let inputs = dir.join(format!("inputs-{i}"));
                        if inputs.exists() {
                            let _ = fs::remove_dir_all(inputs);
                        }
                    }
                }
                return Ok(());
            }
            if changed {
                self.save(dir)?;
                delay = 300;
            } else {
                tokio::time::sleep(Duration::from_millis(delay)).await;
                delay = (delay * 2).min(2500);
            }
        }
    }

    async fn command(
        &self,
        dev: &Device,
        dir: &Path,
        index: usize,
    ) -> Result<(Dispatch, String, String)> {
        let step = &self.steps[index];
        let darwin = check(dev, step).await?;
        if let Some(program) = &step.program {
            return Ok((
                Dispatch::Program(program.clone()),
                program.grant.clone(),
                program.digest.clone(),
            ));
        }
        let local = step.device == self.controller;
        let mut cmd = personal::Command {
            task: self.results[index].task.clone(),
            epoch: step.epoch.clone(),
            directory: None,
            script: step.script.clone(),
            outputs: step.outputs.clone(),
            timeout_secs: 86_400,
        };
        if !step.inputs.is_empty() {
            let staging = tempfile::Builder::new()
                .prefix("transfer-")
                .tempdir_in(dir)?;
            let mut remaining = if local { 64 * 1024 * 1024 } else { 16 * 1024 };
            let mut files = vec![];
            for input in &step.inputs {
                ensure!(!dir.join("cancel").exists(), "cancelled");
                let source = &self.steps[input.from - 1];
                let parent = &self.results[input.from - 1];
                let receipt = parent.receipt.as_ref().context("missing receipt")?;
                parent.verify(source, receipt)?;
                ensure!(
                    receipt["terminal"] == true && receipt["state"] == "succeeded",
                    "step did not succeed"
                );
                let artifact = receipt["artifacts"]
                    .as_array()
                    .and_then(|list| list.iter().find(|a| a["name"] == input.artifact))
                    .context("the requested file was not produced")?;
                let size = artifact["size"].as_u64().context("missing size")?;
                let digest = artifact["digest"].as_str().context("missing digest")?;
                ensure!(size <= remaining, "input exceeds the transfer limit");
                remaining -= size;
                let download = tempfile::tempdir_in(dir)?;
                let worker = Harness::connect(dev, &source.device, Dial::default()).await?;
                let result = worker
                    .save_result(
                        MISSION,
                        &parent.task,
                        &input.artifact,
                        digest,
                        size,
                        download.path(),
                    )
                    .await;
                worker.close().await;
                let path = result?;
                // save_result rechecks size and digest against the producer's
                // current receipt and verifies bytes before publishing the file.
                if local {
                    fs::rename(path, staging.path().join(&input.alias))?;
                } else {
                    let bytes = fs::read(path)?;
                    ensure!(
                        bytes.len() as u64 == size && project::digest(&bytes) == digest,
                        "input changed"
                    );
                    files.push((input.alias.clone(), bytes));
                }
            }
            if local {
                let dest = dir.join(format!("inputs-{index}"));
                if dest.exists() {
                    fs::remove_dir_all(&dest)?;
                }
                fs::rename(staging.path(), &dest)?;
                let path = dest.to_str().context("non-UTF-8 workspace path")?;
                cmd.script = format!(
                    "export SUNDANCER_INPUT_DIR={}\n{}",
                    shlex::try_quote(path)?,
                    cmd.script
                );
            } else {
                cmd.attach_small_files(&files, darwin)?;
            }
        }
        let (grant, digest) = cmd.receipt_identity(dev)?;
        Ok((Dispatch::Command(cmd), grant, digest))
    }
}

async fn drive_one(
    dev: &Device,
    step: &Step,
    stage: &Stage,
    send: Option<Dispatch>,
    cancel: &Path,
) -> Result<Option<Value>> {
    let worker = Harness::connect(dev, &step.device, Dial::default()).await?;
    let result = async {
        let receipt = if let Some(action) = send {
            if cancel.exists() {
                // We know for certain that this task never left this process.
                return Ok(None);
            }
            match action {
                Dispatch::Command(command) => worker.run_personal(command).await?,
                Dispatch::Program(pin) => {
                    worker
                        .start(&pin.mission, &stage.task, &pin.grant, vec![])
                        .await?
                }
            }
        } else {
            let current = worker.status(step.mission(), &stage.task).await?;
            stage.verify(step, &current)?;
            if cancel.exists() && current["terminal"] == false {
                worker.cancel(step.mission(), &stage.task).await?
            } else {
                current
            }
        };
        Ok(Some(receipt))
    }
    .await;
    worker.close().await;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_handoffs_cannot_expand_a_registered_programs_policy() {
        let producer = json!({"device":"a".repeat(64),"epoch":"trusted","title":"Run",
            "program":{"mission":"ci","grant":"test","digest":"a".repeat(64)},
            "script":"","outputs":[],"needs":[],"inputs":[]});
        let consumer = json!({"device":"b".repeat(64),"epoch":"local","title":"Read",
            "script":"true","outputs":[],"needs":[1],"inputs":[]});
        let mut steps: Vec<Step> = serde_json::from_value(json!([producer, consumer])).unwrap();
        validate_steps(&steps).unwrap();
        let input = Input {
            from: 1,
            artifact: "stdout.txt".into(),
            alias: "data".into(),
        };
        steps[1].inputs.push(input.clone());
        assert!(validate_steps(&steps).is_err());
        steps.swap(0, 1);
        steps[0].inputs.clear();
        steps[0].needs.clear();
        steps[1].inputs.push(input);
        steps[1].needs.push(1);
        assert!(validate_steps(&steps).is_err());
    }

    #[test]
    fn a_lost_acknowledgement_cannot_admit_another_command() {
        let step: Step = serde_json::from_value(
            json!({"device":"a".repeat(64),"epoch":"local","title":"Run",
            "script":"uname","outputs":[],"needs":[],"inputs":[]}),
        )
        .unwrap();
        let stage = Stage {
            task: "probe".into(),
            grant: Some("pinned".into()),
            digest: Some("expected".into()),
            ..Default::default()
        };
        let receipt = json!({"device":step.device,"mission":"personal","task":"probe","attempt_id":"direct-probe-1",
            "grant":"pinned","program_digest":"expected","terminal":true,"state":"succeeded"});
        stage.verify(&step, &receipt).unwrap();
        for field in [
            "device",
            "mission",
            "task",
            "attempt_id",
            "grant",
            "program_digest",
        ] {
            let mut forged = receipt.clone();
            forged[field] = json!("different");
            assert!(stage.verify(&step, &forged).is_err(), "{field}");
        }
    }
}
