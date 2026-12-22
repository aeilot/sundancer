//! Explicit file permissions for a pipeline edge. A producer exports a
//! listed result to an exact member. A consumer permits a bounded file from
//! a particular device and grant, under a fixed name in its working copy.
mod transfer;
pub(crate) use transfer::{
    Claim, Delivery, Fetch, authorize_export, cancel, install, open, receive, verify,
};

use crate::{Artifact, Grant, Refusal, harness, valid_id, valid_name};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use sundancer_beacon::Device;

pub const MAX_FILES: usize = 16;
pub const MAX_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    pub exports: Vec<Export>,
    pub imports: Vec<Import>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Export {
    pub artifact: String,
    pub device: String,
    pub member_rev: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Import {
    pub device: String,
    pub member_rev: u64,
    pub grant: String,
    pub artifact: String,
    #[serde(rename = "as")]
    pub alias: String,
    pub max_bytes: u64,
}

/// Durable data identity on both controller and receiver. The result ID,
/// name, size and SHA-256 all refer to the same *successful* attempt.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub from: String,
    pub device: String,
    pub grant: String,
    pub task: String,
    pub attempt: String,
    pub artifact: Artifact,
    #[serde(rename = "as")]
    pub alias: String,
}

impl Binding {
    pub(crate) fn valid(&self) -> bool {
        let a = &self.artifact;
        valid_id(&self.from)
            && valid_id(&self.grant)
            && valid_id(&a.artifact_id)
            && valid_name(&a.name)
            && valid_name(&self.alias)
            && harness::attempt(&self.task).is_ok_and(|id| id == self.attempt)
            && a.size <= MAX_BYTES
            && a.digest.len() == 64
            && a.digest.bytes().all(|c| c.is_ascii_hexdigit())
    }
}

impl Policy {
    pub fn is_empty(&self) -> bool {
        self.exports.is_empty() && self.imports.is_empty()
    }

    pub(crate) fn validate(&self, dev: &Device, grant: &Grant) -> Result<()> {
        if self.is_empty() {
            return Ok(());
        }
        ensure!(
            self.exports.len() <= 64 && self.imports.len() <= 64,
            "at most 64 rules per direction"
        );
        let mut sent = BTreeSet::new();
        for e in &self.exports {
            ensure!(
                grant.outputs.contains(&e.artifact) && valid_name(&e.artifact),
                "an export must name a file explicitly listed with --output"
            );
            ensure!(
                dev.member(&e.device)? == e.member_rev,
                "export recipient changed"
            );
            ensure!(sent.insert((&e.device, &e.artifact)), "duplicate export");
        }
        if self.imports.is_empty() {
            return Ok(());
        }
        ensure!(
            grant.execution.is_none(),
            "pipeline inputs currently require native execution"
        );
        let mut names = std::collections::BTreeMap::new();
        let mut sources = BTreeSet::new();
        for r in &self.imports {
            ensure!(
                valid_name(&r.alias) && valid_name(&r.artifact) && valid_id(&r.grant),
                "invalid input name or source grant"
            );
            ensure!(
                (1..=MAX_BYTES).contains(&r.max_bytes),
                "input limit must be 1 to {MAX_BYTES} bytes"
            );
            ensure!(
                dev.member(&r.device)? == r.member_rev,
                "input source changed"
            );
            let earlier = names.insert(r.alias.to_ascii_lowercase(), &r.alias);
            ensure!(
                earlier.is_none_or(|n| n == &r.alias),
                "input names collide ignoring case"
            );
            ensure!(
                sources.insert((&r.device, &r.grant, &r.artifact, &r.alias)),
                "duplicate input rule"
            );
        }
        ensure!(names.len() <= MAX_FILES, "at most {MAX_FILES} input files");
        if let Some(key) = &grant.snapshot {
            let snapshot = crate::strata::Strata::open(dev.home())?.get(key)?;
            for entry in &snapshot.entries {
                let root = entry
                    .path()
                    .split('/')
                    .next()
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                ensure!(
                    !names.contains_key(&root),
                    "input name collides with snapshot"
                );
            }
        }
        Ok(())
    }

    pub(crate) fn exports_to(&self, dev: &Device, name: &str, device: &str) -> bool {
        self.exports.iter().any(|e| {
            e.artifact == name
                && e.device == device
                && dev.member(&e.device).ok() == Some(e.member_rev)
        })
    }

    pub(crate) fn limit(
        &self,
        dev: &Device,
        device: &str,
        grant: &str,
        artifact: &str,
        alias: &str,
    ) -> Option<u64> {
        self.imports
            .iter()
            .find(|r| {
                r.device == device
                    && r.grant == grant
                    && r.artifact == artifact
                    && r.alias == alias
                    && dev.member(&r.device).ok() == Some(r.member_rev)
            })
            .map(|r| r.max_bytes)
    }

    pub(crate) fn admits(&self, dev: &Device, inputs: &[Binding]) -> Result<()> {
        let mut aliases = BTreeSet::new();
        let mut total = 0u64;
        ensure!(inputs.len() <= MAX_FILES, Refusal("INVALID_ARGUMENT"));
        for item in inputs {
            ensure!(
                item.valid() && aliases.insert(item.alias.to_ascii_lowercase()),
                Refusal("INVALID_ARGUMENT")
            );
            let limit = self
                .limit(
                    dev,
                    &item.device,
                    &item.grant,
                    &item.artifact.name,
                    &item.alias,
                )
                .ok_or(Refusal("DENIED"))?;
            total += item.artifact.size;
            ensure!(
                item.artifact.size <= limit && total <= MAX_BYTES,
                Refusal("DENIED")
            );
        }
        ensure!(
            self.imports
                .iter()
                .all(|r| inputs.iter().any(|b| b.alias == r.alias)),
            Refusal("DENIED")
        );
        Ok(())
    }
}
