//! Resolve only named files on direct dependency edges. The plan fixes the
//! permitted names. A successful receipt fixes the exact bytes and attempt.
use super::*;
use crate::{
    client, harness,
    inputs::{self, Binding},
    plan::ProgramInfo,
};
use anyhow::Context;

pub(super) const NEEDS_INPUTS: &str = "the grant requires explicit pipeline inputs";

pub(super) fn validate(spec: &Spec) -> Result<()> {
    for stage in &spec.stages {
        if stage.inputs.is_empty() {
            continue;
        }
        ensure!(
            stage.analysis.is_none(),
            "analysis cannot receive script inputs"
        );
        ensure!(
            stage.inputs.len() <= inputs::MAX_FILES,
            "too many input files in {}",
            stage.id
        );
        let mut names = BTreeSet::new();
        for input in &stage.inputs {
            ensure!(
                stage.needs.contains(&input.from) && input.from != stage.id,
                "input on {} requires a direct dependency",
                stage.id
            );
            let source = spec
                .stages
                .iter()
                .find(|s| s.id == input.from)
                .context("unknown input source")?;
            ensure!(
                source.analysis.is_none() && source.expect.contains(&input.artifact),
                "input must name a declared output of a script stage"
            );
            ensure!(
                valid_name(&input.alias) && names.insert(input.alias.to_ascii_lowercase()),
                "invalid or duplicate input name in {}",
                stage.id
            );
        }
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct Links {
    imports: Vec<(Input, Target)>,
    exports: Vec<(String, String)>,
}

/// A placement must be safe for every advertised alternative. This avoids
/// binding a producer to a consumer that will need a different permission
/// if a worker disappears after the first stage completes.
pub(super) fn links(spec: &Spec) -> BTreeMap<String, Links> {
    let mut links = BTreeMap::<String, Links>::new();
    for s in &spec.stages {
        for input in &s.inputs {
            let Some(source) = spec.stages.iter().find(|prior| prior.id == input.from) else {
                continue;
            };
            let sender = links.entry(input.from.clone()).or_default();
            for t in &s.targets {
                sender
                    .exports
                    .push((input.artifact.clone(), t.device.clone()));
            }
            let dest = links.entry(s.id.clone()).or_default();
            for t in &source.targets {
                dest.imports.push((input.clone(), t.clone()));
            }
        }
    }
    links
}

pub(super) fn incompatible(
    dev: &Device,
    links: Option<&Links>,
    stage: &Stage,
    grant: &ProgramInfo,
) -> Option<&'static str> {
    let policy = &grant.file_policy;
    if policy
        .imports
        .iter()
        .any(|r| !stage.inputs.iter().any(|input| input.alias == r.alias))
    {
        return Some(NEEDS_INPUTS);
    }
    let links = links?;
    if links.exports.iter().any(|(name, device)| {
        !grant.outputs.contains(name) || !policy.exports_to(dev, name, device)
    }) {
        return Some("missing explicit export for an output or recipient");
    }
    if links.imports.iter().any(|(input, t)| {
        policy
            .limit(dev, &t.device, &t.grant, &input.artifact, &input.alias)
            .is_none()
    }) {
        return Some("missing input permission for source, grant, file or alias");
    }
    None
}

pub(super) fn resolve(p: &Pipeline, stage: &Stage) -> Result<Vec<Binding>> {
    let mut total = 0;
    let mut result = Vec::with_capacity(stage.inputs.len());
    for input in &stage.inputs {
        let progress = p.stages.get(&input.from).context("missing source stage")?;
        ensure!(
            progress.state == Phase::Succeeded,
            "input source has not succeeded"
        );
        let a = progress.attempts.last().context("missing source attempt")?;
        let r = a.receipt.as_ref().context("missing source receipt")?;
        let attempt = harness::attempt(&a.id)?;
        ensure!(
            r["verified"] == true
                && r["terminal"] == true
                && r["state"] == "succeeded"
                && r["exit_code"] == 0
                && r["mission"] == p.spec.mission
                && r["device"] == a.target.device
                && r["grant"] == a.target.grant
                && r["task"] == a.id
                && r["attempt_id"] == attempt,
            "incorrect input receipt"
        );
        let artifact = client::artifacts(r)?
            .into_iter()
            .find(|a| a.name == input.artifact)
            .context("missing verified input")?;
        let binding = Binding {
            from: input.from.clone(),
            device: a.target.device.clone(),
            grant: a.target.grant.clone(),
            task: a.id.clone(),
            attempt,
            alias: input.alias.clone(),
            artifact,
        };
        ensure!(binding.valid(), "invalid input binding");
        total += binding.artifact.size;
        ensure!(
            total <= inputs::MAX_BYTES,
            "pipeline input batch exceeds 64 MiB"
        );
        result.push(binding);
    }
    Ok(result)
}

pub(super) fn verify(db: &Pipelines, p: &Pipeline, stage: &Stage, pins: &[Binding]) -> Result<()> {
    ensure!(resolve(p, stage)? == pins, "upstream attempt changed");
    for pin in pins {
        let path = db.output_dir(&pin.task)?.join(&pin.artifact.name);
        inputs::verify(&path, &pin.artifact)?;
    }
    Ok(())
}
