//! Project CI reuses ordinary snapshots, program grants and pipelines.
//! Peers can offer a bounded review or ask for its status. Only a local
//! action can import a snapshot, approve a program or start a run.
mod capture;
mod inbox;

pub use capture::{CaptureStats, capture, capture_incremental, read_file, state_dir};
pub(crate) use inbox::handle;
pub use inbox::{Decision, Offer, Review, State, approve, decline, offer, pending, review, status};

use crate::{
    ArgRule, GrantPreview, Ledger, NewGrant, Program, Refusal,
    plan::ProgramInfo,
    review::printable,
    strata::{self, Entry, Manifest, Snapshot, Strata},
    valid_id, valid_name,
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use sundancer_beacon::Device;

pub const RUNNER: &str = include_str!("../../assets/ci.sh");
pub const MAX_FILES: usize = 1024;
pub const MAX_BYTES: u64 = 64 * 1024 * 1024;

pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// A custom command is an argv vector. No parsing into shell syntax or
/// comma-separated alternatives takes place, even for a single argument.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum Suite {
    Cargo,
    Python,
    Shell,
    Command(Vec<String>),
}

impl Suite {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Cargo => "cargo",
            Self::Python => "python",
            Self::Shell => "shell",
            Self::Command(_) => "command",
        }
    }

    pub fn args(&self) -> Vec<String> {
        let mut args = vec![self.name().to_string()];
        if let Self::Command(argv) = self {
            args.extend(argv.iter().cloned());
        }
        args
    }

    pub fn validate(&self) -> Result<()> {
        if let Self::Command(argv) = self {
            ensure!(
                (1..=31).contains(&argv.len())
                    && argv
                        .iter()
                        .all(|a| (1..=256).contains(&a.len()) && a.chars().all(printable))
                    && !argv[0].starts_with('-')
                    && !argv[0].contains('='),
                "test.command requires a program and at most 30 arguments of 1–256 printable bytes"
            );
        }
        Ok(())
    }
}

/// All authority requested from one worker. The fixed runner lives in the
/// snapshot alongside (and outside) the project tree.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub mission: String,
    pub snapshot: String,
    pub test: Suite,
    pub outputs: Vec<String>,
    pub timeout_secs: u64,
    pub ttl_secs: u64,
    pub max_runs: u32,
}

impl Policy {
    pub fn validate(&self) -> Result<()> {
        ensure!(strata::valid_id(&self.snapshot), "invalid CI snapshot");
        self.validate_settings()
    }

    pub fn validate_settings(&self) -> Result<()> {
        ensure!(valid_id(&self.mission), "invalid CI mission");
        self.test.validate()?;
        let mut names = BTreeSet::new();
        ensure!(
            self.outputs.len() <= 16
                && self.outputs.iter().any(|n| n == "ci.json")
                && self
                    .outputs
                    .iter()
                    .all(|n| valid_name(n) && names.insert(n.to_ascii_lowercase())),
            "outputs must include ci.json and at most 15 other unique, flat file names"
        );
        ensure!(
            (1..=1000).contains(&self.max_runs),
            "choose 1 to 1000 runs per worker"
        );
        ensure!(
            (1..=86400).contains(&self.ttl_secs)
                && (1..=self.ttl_secs).contains(&self.timeout_secs),
            "choose a positive CI timeout within a grant lifetime of at most 86400 seconds"
        );
        Ok(())
    }

    fn rules(&self) -> Vec<ArgRule> {
        self.test
            .args()
            .into_iter()
            .map(|a| ArgRule::Choice(vec![a]))
            .collect()
    }

    pub fn check_manifest(&self, manifest: &Manifest) -> Result<()> {
        self.validate()?;
        manifest.check()?;
        ensure!(manifest.id == self.snapshot, "CI snapshot changed");
        check_files(manifest, &self.test)
    }

    pub fn verify(&self, dev: &Device) -> Result<Snapshot> {
        let store = Strata::open(dev.home())?;
        let snap = store.get(&self.snapshot)?;
        self.check_manifest(&snap.manifest()?)?;
        ensure!(store.verify(&snap)?.is_empty(), "CI requires copied files");
        Ok(snap)
    }

    fn preview(&self, dev: &Device, controller: &str, id: &str) -> Result<GrantPreview> {
        self.verify(dev)?;
        let grant = NewGrant {
            id: Some(id.to_owned()),
            peer: controller.parse()?,
            mission: self.mission.clone(),
            program: Program::Snapshot {
                snapshot: self.snapshot.clone(),
                run: "ci.sh".into(),
            },
            interpreter: Some("/bin/sh".into()),
            pool: None,
            args: self.rules(),
            outputs: self.outputs.clone(),
            timeout_secs: Some(self.timeout_secs),
            ttl_secs: self.ttl_secs,
            max_runs: Some(self.max_runs),
        };
        Ledger::open(dev.home())?.preview_grant(dev, grant)
    }

    pub fn check_grant(&self, id: &str, program: &ProgramInfo) -> Result<()> {
        ensure!(
            program.grant == id
                && program.mission == self.mission
                && program.digest == digest(RUNNER.as_bytes())
                && program.snapshot.as_ref() == Some(&self.snapshot)
                && program.args == self.rules()
                && program.outputs == self.outputs
                && program.timeout_secs == Some(self.timeout_secs)
                && program.max_runs == Some(self.max_runs)
                && program.file_policy.is_empty()
                && program.backend == "native"
                && program.pool == "default",
            "CI grant does not match the approved plan"
        );
        Ok(())
    }
}

fn check_files(manifest: &Manifest, suite: &Suite) -> Result<()> {
    ensure!(
        (2..=MAX_FILES).contains(&manifest.entries.len())
            && serde_json::to_vec(manifest)?.len() <= 192 * 1024,
        "CI needs a nonempty project and a manifest of at most 192 KiB and {MAX_FILES} files"
    );
    let mut total = 0;
    let mut runner = false;
    let mut paths = BTreeSet::new();
    for entry in &manifest.entries {
        let Entry::File {
            path,
            digest: hash,
            size,
            ..
        } = entry
        else {
            anyhow::bail!("CI requires copied files");
        };
        total += size;
        ensure!(total <= MAX_BYTES, "CI snapshots are limited to 64 MiB");
        if path == "ci.sh" {
            ensure!(
                *hash == digest(RUNNER.as_bytes()) && *size == RUNNER.len() as u64,
                "CI runner does not match this build, use the same version on both devices"
            );
            runner = true;
        } else {
            ensure!(path.starts_with("project/"), "unexpected CI source path");
            paths.insert(path.as_str());
        }
    }
    ensure!(runner, "missing CI runner");
    match suite {
        Suite::Cargo => ensure!(
            paths.contains("project/Cargo.toml") && paths.contains("project/Cargo.lock"),
            "include Cargo.toml and Cargo.lock for offline Cargo tests"
        ),
        Suite::Python => ensure!(
            paths
                .iter()
                .any(|p| p.starts_with("project/tests/") && p.ends_with(".py")),
            "include Python tests under tests/"
        ),
        Suite::Shell => ensure!(
            paths.contains("project/tests/check.sh"),
            "include tests/check.sh for the shell suite"
        ),
        Suite::Command(_) => {}
    }
    Ok(())
}
