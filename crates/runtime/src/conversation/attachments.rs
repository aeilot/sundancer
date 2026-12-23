//! Operator-selected evidence for one master turn. Never accept these
//! selectors from a model. No arbitrary local or remote filesystem paths.
use super::workspace::permitted;
use crate::{Artifact, harness::Harness, matrix::Runs, valid_id};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use sundancer_beacon::{Device, Dial};

const MAX_FILES: usize = 8;
const MAX_BYTES: u64 = 96 * 1024;

#[derive(Clone, Debug, PartialEq)]
enum File {
    Result {
        run: String,
        task: String,
        name: String,
        digest: String,
        size: u64,
        device: String,
    },
    Shared {
        device: String,
        revision: u64,
        share: String,
        path: String,
    },
}

impl File {
    fn label(&self) -> String {
        match self {
            Self::Result {
                run,
                task,
                name,
                device,
                ..
            } => format!("run://{run}/{task}/{name} @{device}"),
            Self::Shared {
                device,
                share,
                path,
                ..
            } => format!("share://{device}/{share}/{path}"),
        }
    }

    async fn read(&self, dev: &Device) -> Result<Value> {
        let data = match self {
            Self::Result {
                run,
                task,
                name,
                digest,
                size,
                device,
            } => {
                let mut value = Runs::open(dev.home())?.result_preview(run, task, name)?;
                ensure!(
                    value["device"] == *device
                        && value["digest"] == *digest
                        && value["size"] == *size,
                    "selected result changed, review again"
                );
                value["run"] = json!(run);
                value["task"] = json!(task);
                value["name"] = json!(name);
                value
            }
            Self::Shared {
                device,
                revision,
                share,
                path,
            } => {
                ensure!(dev.member(device)? == *revision, "membership changed");
                let h = Harness::connect(dev, device, Dial::default()).await?;
                let result = h.read_file(share, path).await;
                h.close().await;
                ensure!(dev.member(device)? == *revision, "membership changed");
                result?
            }
        };
        ensure!(
            data["encoding"] == "utf-8"
                && data["content"].as_str().is_some_and(|s| !s.contains("sd1.")
                    && s.chars()
                        .all(|c| crate::review::printable(c) || matches!(c, '\r' | '\n' | '\t'))),
            "attachment must be plain text without invitations or hidden controls"
        );
        Ok(data)
    }
}

#[derive(Default, Clone, Debug)]
pub struct Attachments(Vec<File>);

impl Attachments {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn labels(&self) -> Vec<String> {
        self.0.iter().map(File::label).collect()
    }

    fn add(&mut self, files: Vec<File>) -> Result<()> {
        ensure!(!files.is_empty(), "no matching verified output");
        ensure!(
            self.0.len() + files.len() <= MAX_FILES,
            "select at most 8 files, specify a task for a large run"
        );
        let mut budget = MAX_BYTES;
        for file in self.0.iter().chain(files.iter()) {
            if let File::Result { size, .. } = file {
                budget = budget
                    .checked_sub(*size)
                    .context("attachments exceed 96 KiB")?;
            }
        }
        ensure!(
            !files.iter().any(|f| self.0.contains(f)),
            "file already selected"
        );
        self.0.extend(files);
        Ok(())
    }

    /// Select receipt metadata only. Re-read and verify the bytes after consent.
    pub fn run(&mut self, dev: &Device, run: &str, name: &str, task: Option<&str>) -> Result<()> {
        ensure!(
            valid_id(run) && permitted(name) && crate::valid_name(name),
            "invalid result selection"
        );
        self.results(dev, run, Some(name), task)
    }

    fn results(
        &mut self,
        dev: &Device,
        run: &str,
        name: Option<&str>,
        task: Option<&str>,
    ) -> Result<()> {
        let runs = Runs::open(dev.home())?;
        let mut stmt=runs.db().prepare(
            "SELECT r.task,json_extract(r.receipt,'$.device'),f.value
             FROM run_receipts r JOIN run_tasks t USING(run,task),json_each(r.receipt,'$.artifacts') f
             WHERE r.run=?1 AND t.state='valid' AND (?2 IS NULL OR json_extract(f.value,'$.name')=?2)
               AND (?3 IS NULL OR r.task=?3) ORDER BY t.position,f.key LIMIT ?4")?;
        let mut rows = stmt.query(rusqlite::params![run, name, task, MAX_FILES + 1])?;
        let mut files = vec![];
        while let Some(row) = rows.next()? {
            let a: Artifact = serde_json::from_str(&row.get::<_, String>(2)?)?;
            ensure!(
                permitted(&a.name)
                    && crate::valid_name(&a.name)
                    && (name.is_some() || (a.name.ends_with(".json") || a.name == "stdout.txt")),
                "select a supported result by name"
            );
            files.push(File::Result {
                run: run.into(),
                task: row.get(0)?,
                device: row.get(1)?,
                name: a.name,
                digest: a.digest,
                size: a.size,
            });
        }
        self.add(files)
    }

    /// Offer a shortcut only for a small, complete set of JSON outputs
    /// from the most recent run in this mission. Never open files here.
    pub fn suggest(dev: &Device, mission: &str) -> Option<(String, Self)> {
        let rows = crate::activity::matrices(dev, Some(mission), 1).ok()?;
        let latest = rows.first()?;
        if latest["state"] != "succeeded"
            || !(1..=MAX_FILES as u64).contains(&latest["artifact_count"].as_u64()?)
        {
            return None;
        }
        let run = latest["id"].as_str()?;
        let mut files = Self::default();
        files.results(dev, run, None, None).ok()?;
        Some((run.into(), files))
    }

    pub fn share(&mut self, dev: &Device, device: &str, share: &str, path: &str) -> Result<()> {
        ensure!(
            valid_id(share) && crate::strata::valid_path(path) && path.split('/').all(permitted),
            "invalid or excluded shared path"
        );
        self.add(vec![File::Shared {
            device: device.into(),
            revision: dev.member(device)?,
            share: share.into(),
            path: path.into(),
        }])
    }

    pub(super) async fn read(
        &self,
        dev: &Device,
        labels: &BTreeMap<String, String>,
    ) -> Result<Vec<Value>> {
        let mut result = vec![];
        let mut budget = MAX_BYTES as usize;
        for file in &self.0 {
            let mut value = file
                .read(dev)
                .await
                .with_context(|| format!("cannot attach {}", file.label()))?;
            if let Some(alias) = value["device"].as_str().and_then(|id| labels.get(id)) {
                value["alias"] = json!(alias);
            }
            budget = budget
                .checked_sub(serde_json::to_vec(&value)?.len())
                .context("attachments exceed 96 KiB")?;
            result.push(value);
        }
        Ok(result)
    }
}
