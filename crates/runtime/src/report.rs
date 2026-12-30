//! Evidence for valid samples, checked again on demand. A report never
//! scans an arbitrary results directory or treats missing samples as zero.
use crate::{
    Artifact, client,
    matrix::{Runs, Summary},
    plan::ProgramInfo,
};
use anyhow::{Context, Result, ensure};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

/// Local verification and a bounded page of receipt-backed files.
#[derive(Debug, Serialize)]
pub struct FilePage {
    pub summary: Summary,
    pub checked_ms: i64,
    pub verified: usize,
    pub missing: usize,
    pub issues: Vec<Value>,
    pub issues_truncated: bool,
    pub files: Vec<Value>,
    pub next_offset: Option<usize>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Receipt {
    pub device: String,
    pub program: ProgramInfo,
    pub artifacts: Vec<Artifact>,
    #[serde(skip_serializing_if = "Value::is_null", default)]
    pub inputs: Value,
    pub elapsed_ms: Option<u64>,
    pub collected_ms: i64,
}

#[derive(Debug, Serialize)]
pub struct Sample {
    pub stage: u8,
    pub task: String,
    pub args: Vec<String>,
    pub attempt: Option<String>,
    pub state: String,
    pub issue: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub receipt: Option<Receipt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub benchmark: Option<Measurement>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Measurement {
    pub schema: String,
    pub task: String,
    pub attempt: String,
    pub args: Vec<String>,
    pub hardware: String,
    pub backend: String,
    pub input: String,
    pub throughput: f64,
    pub unit: String,
    pub elapsed_seconds: f64,
}

impl Measurement {
    pub(crate) fn check(bytes: &[u8], task: &str, attempt: &str, args: &[String]) -> Result<Self> {
        let m: Self = serde_json::from_slice(bytes).context("malformed benchmark.json")?;
        ensure!(
            m.schema == "sundancer.benchmark.v1"
                && m.task == task
                && m.attempt == attempt
                && m.args == args,
            "benchmark sample does not match this attempt"
        );
        ensure!(
            m.elapsed_seconds.is_finite()
                && m.elapsed_seconds > 0.0
                && m.throughput.is_finite()
                && m.throughput >= 0.0,
            "invalid benchmark measurement"
        );
        for field in [&m.unit, &m.backend, &m.input, &m.hardware] {
            ensure!(
                (1..=256).contains(&field.len()) && !field.chars().any(char::is_control),
                "invalid benchmark label"
            );
        }
        Ok(m)
    }
}

#[derive(Debug, Clone, Ord, PartialOrd, Eq, PartialEq, Serialize)]
pub struct Series {
    pub stage: u8,
    pub device: String,
    pub script: String,
    pub args: Vec<String>,
    pub hardware: String,
    pub backend: String,
    pub unit: String,
    pub input: String,
}

#[derive(Debug, Serialize)]
pub struct Group {
    #[serde(flatten)]
    pub series: Series,
    pub mean: f64,
    pub min: f64,
    pub max: f64,
    pub samples: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Comparison {
    pub stage: u8,
    pub baseline: String,
    pub device: String,
    pub args: Vec<String>,
    pub ratio: f64,
    pub samples_per_device: usize,
}

/// Only a full pair can establish relative throughput. Missing values, a
/// changed script, a different unit or input, or a zero baseline suppress it.
fn compare(
    groups: &[Group],
    baseline: &str,
    repeats: usize,
    retest: Option<crate::refine::Rule>,
) -> Vec<Comparison> {
    let required = |stage: u8| {
        if stage == 1 {
            repeats
        } else {
            retest.map_or(0, |r| r.repeats as usize)
        }
    };
    let mut reference = BTreeMap::new();
    for g in groups {
        if g.series.device == baseline
            && g.samples.len() == required(g.series.stage)
            && g.mean > 0.0
        {
            reference.insert((g.series.stage, &g.series.args), g);
        }
    }
    let mut result = Vec::new();
    for g in groups {
        let b = &g.series;
        let repeats = required(b.stage);
        if b.device == baseline || g.samples.len() != repeats {
            continue;
        }
        if let Some(a) = reference.get(&(b.stage, &b.args))
            && a.series.unit == b.unit
            && a.series.input == b.input
            && a.series.script == b.script
        {
            let ratio = g.mean / a.mean;
            if ratio.is_finite() {
                result.push(Comparison {
                    stage: b.stage,
                    baseline: baseline.into(),
                    device: b.device.clone(),
                    args: b.args.clone(),
                    ratio,
                    samples_per_device: repeats,
                });
            }
        }
    }
    result
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub summary: Summary,
    pub checked_ms: i64,
    pub verified: usize,
    pub missing: usize,
    pub parameters: Vec<String>,
    pub groups: Vec<Group>,
    pub comparisons: Vec<Comparison>,
    pub samples: Vec<Sample>,
}

fn escaped(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('|', "&#124;")
        .replace('[', "&#91;")
        .replace(']', "&#93;")
        .replace('\u{60}', "&#96;")
}

impl Report {
    pub fn markdown(&self) -> String {
        use std::fmt::Write;
        let mut out = format!(
            "# {}\n\n{} of {} samples verified. {} missing or invalid. {} attempts.\n\n",
            self.summary.run,
            self.verified,
            self.summary.tasks,
            self.missing,
            self.summary.attempts
        );
        if let Some(retest) = &self.summary.retest {
            let _ = writeln!(
                out,
                "## Retest selection\n\nRanked by mean throughput on {}. Stage 1 covers the initial sweep. Stage 2 repeats the top {} combinations {} times on each target.\n",
                &retest.baseline[..8],
                retest.rule.top,
                retest.rule.repeats
            );
            if let Some(issue) = &retest.issue {
                let _ = writeln!(out, "{}\n", escaped(issue));
            }
            for (index, w) in retest.winners.iter().enumerate() {
                let _ = writeln!(
                    out,
                    "{}. {} — {:.5} {}",
                    index + 1,
                    escaped(&w.args.join(", ")),
                    w.mean,
                    escaped(&w.unit)
                );
            }
            out.push('\n');
        }
        if !self.comparisons.is_empty() {
            out.push_str("## Relative throughput\n\nRatio = device mean / baseline mean. Only complete groups with matching script, input, parameters and unit are compared. A ratio above 1 means higher measured throughput.\n\n");
            let _ = writeln!(
                out,
                "| Stage | {} | Device | Baseline | Ratio | Samples per device |\n|---|---|---|---|---:|---:|",
                self.parameters.join(", ")
            );
            for pair in &self.comparisons {
                let _ = writeln!(
                    out,
                    "| {} | {} | {} | {} | {:.4}× | {} |",
                    pair.stage,
                    escaped(&pair.args.join(", ")),
                    &pair.device[..8],
                    &pair.baseline[..8],
                    pair.ratio,
                    pair.samples_per_device
                );
            }
            out.push('\n');
        }
        if !self.groups.is_empty() {
            out.push_str("## Measured throughput\n\nArithmetic means use verified samples only. Compare matching inputs, parameters and units. Hardware and backend names come from the benchmark. Different devices and runtimes can affect these results.\n\n");
            let _ = writeln!(
                out,
                "| Stage | Device | Hardware | Backend | Script SHA-256 | Input | {} | Mean | Min | Max | Unit | Samples |\n|---|---|---|---|---|---|---|---:|---:|---:|---|---|",
                self.parameters.join(", ")
            );
            for g in &self.groups {
                let k = &g.series;
                let _ = writeln!(
                    out,
                    "| {} | {} | {} | {} | {} | {} | {} | {:.5} | {:.5} | {:.5} | {} | {} |",
                    k.stage,
                    &k.device[..8],
                    escaped(&k.hardware),
                    escaped(&k.backend),
                    escaped(k.script.get(..12).unwrap_or(&k.script)),
                    escaped(&k.input),
                    escaped(&k.args.join(", ")),
                    g.mean,
                    g.min,
                    g.max,
                    escaped(&k.unit),
                    g.samples.join(", ")
                );
            }
        }
        if self.missing > 0 {
            out.push_str("\n## Gaps\n\n");
            for s in &self.samples {
                if let Some(issue) = &s.issue {
                    let _ = writeln!(
                        out,
                        "- {} ({}) — {}",
                        s.task,
                        escaped(&s.args.join(", ")),
                        escaped(issue)
                    );
                }
            }
        }
        out.push_str("\nSee report.json for every task, attempt, device, script digest and result digest. Raw files are in the corresponding task directory.\n");
        out
    }
}

fn atomic(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let tmp = dir.join(format!(".{}.tmp", uuid::Uuid::new_v4().simple()));
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&tmp)?;
    let result = (|| {
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&tmp, dir.join(name))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

pub(crate) fn verified_bytes(file: &Path, a: &Artifact, cap: u64) -> Result<Vec<u8>> {
    ensure!(a.size <= cap, "file exceeds inline limit");
    let mut bytes = Vec::new();
    client::read_regular(file)?
        .take(cap + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 == a.size && format!("{:x}", Sha256::digest(&bytes)) == a.digest,
        "digest mismatch"
    );
    Ok(bytes)
}

fn task_dir(root: &Path, task: &str) -> Result<PathBuf> {
    ensure!(crate::valid_id(task), "invalid task");
    let dir = root.join(task);
    ensure!(
        fs::symlink_metadata(&dir)?.is_dir(),
        "invalid task directory"
    );
    Ok(dir)
}

fn verify(root: &Path, sample: &Sample, expect: &[String]) -> Result<Option<Measurement>> {
    let receipt = sample.receipt.as_ref().context("no collection receipt")?;
    ensure!(
        expect
            .iter()
            .all(|n| receipt.artifacts.iter().any(|a| &a.name == n)),
        "incomplete manifest"
    );
    let mut measurement = None;
    for a in &receipt.artifacts {
        ensure!(crate::valid_name(&a.name), "invalid result name");
        let file = task_dir(root, &sample.task)?.join(&a.name);
        if a.name == "benchmark.json" && expect.contains(&a.name) {
            let bytes = verified_bytes(&file, a, 65536)
                .with_context(|| format!("{} missing or changed", a.name))?;
            measurement = Some(Measurement::check(
                &bytes,
                &sample.task,
                sample.attempt.as_deref().unwrap_or(""),
                &sample.args,
            )?);
        } else {
            let (hash, size) = client::digest_file(&file)
                .with_context(|| format!("{} missing or unreadable", a.name))?;
            ensure!(a.digest == hash && a.size == size, "{} changed", a.name);
        }
    }
    Ok(measurement)
}

impl Runs {
    pub fn run_at(&self, path: &Path) -> Result<String> {
        let canonical = path.canonicalize()?;
        self.db()
            .query_row(
                "SELECT run FROM run_context WHERE destination=?1",
                [canonical.to_str().context("invalid directory")?],
                |r| r.get(0),
            )
            .optional()?
            .context("not a registered results directory")
    }

    pub fn report(&self, run: &str) -> Result<Report> {
        let root = self.settings(run)?.into;
        let spec = self.spec(run)?;
        let tx = self.db().unchecked_transaction()?;
        let summary = self.summary(run)?;
        let mut samples = {
            let mut stmt = tx.prepare(
                "SELECT t.task,t.args,t.state,t.reason,r.attempt,r.receipt,t.stage FROM run_tasks t
                LEFT JOIN run_receipts r USING(run,task) WHERE t.run=?1 ORDER BY position",
            )?;
            let mut rows = stmt.query([run])?;
            let mut samples = Vec::with_capacity(summary.tasks);
            while let Some(r) = rows.next()? {
                let state: String = r.get(2)?;
                let reason: Option<String> = r.get(3)?;
                let receipt: Option<String> = r.get(5)?;
                samples.push(Sample {
                    stage: r.get(6)?,
                    task: r.get(0)?,
                    args: serde_json::from_str(&r.get::<_, String>(1)?)?,
                    attempt: r.get(4)?,
                    issue: (state != "valid").then(|| reason.unwrap_or_else(|| state.clone())),
                    state,
                    receipt: receipt.map(|v| serde_json::from_str(&v)).transpose()?,
                    benchmark: None,
                });
            }
            samples
        };
        tx.commit()?;
        // Keep the requested order, including numeric grids such as 1..10.
        let mut index = BTreeMap::<Series, usize>::new();
        let mut groups = Vec::<Group>::new();
        let mut verified = 0;
        for sample in &mut samples {
            if sample.state != "valid" {
                continue;
            }
            match verify(&root, sample, &spec.expect) {
                Ok(value) => sample.benchmark = value,
                Err(e) => {
                    sample.issue = Some(e.to_string());
                    continue;
                }
            }
            verified += 1;
            if let (Some(m), Some(r)) = (&sample.benchmark, &sample.receipt) {
                let key = Series {
                    stage: sample.stage,
                    device: r.device.clone(),
                    script: r.program.digest.clone(),
                    args: sample.args.clone(),
                    backend: m.backend.clone(),
                    hardware: m.hardware.clone(),
                    input: m.input.clone(),
                    unit: m.unit.clone(),
                };
                let i = *index.entry(key.clone()).or_insert_with(|| {
                    groups.push(Group {
                        series: key,
                        mean: 0.,
                        min: m.throughput,
                        max: m.throughput,
                        samples: Vec::new(),
                    });
                    groups.len() - 1
                });
                let group = &mut groups[i];
                group.samples.push(sample.task.clone());
                group.mean += (m.throughput - group.mean) / group.samples.len() as f64;
                group.min = group.min.min(m.throughput);
                group.max = group.max.max(m.throughput);
            }
        }
        let comparisons = if spec.each_target && spec.targets.len() > 1 {
            compare(
                &groups,
                &spec.targets[0].device,
                spec.repeats as usize,
                spec.retest,
            )
        } else {
            Vec::new()
        };
        Ok(Report {
            checked_ms: sundancer_beacon::now_ms(),
            verified,
            missing: summary.tasks - verified,
            summary,
            parameters: spec.params.into_iter().map(|(name, _)| name).collect(),
            groups,
            comparisons,
            samples,
        })
    }

    /// Only inlined bytes checked against this run's own receipt may enter
    /// a model prompt or an MCP response. Untracked files are never visited.
    /// A bounded manifest from receipt rows, without opening every output.
    pub fn result_page(&self, run: &str, offset: u32) -> Result<Vec<(String, Artifact)>> {
        let mut stmt = self.db().prepare(
            "SELECT r.task,f.value FROM run_receipts r JOIN run_tasks t USING(run,task),
                 json_each(r.receipt,'$.artifacts') f
             WHERE r.run=?1 AND t.state='valid' ORDER BY t.position, f.key LIMIT 51 OFFSET ?2",
        )?;
        let mut rows = stmt.query(rusqlite::params![run, offset])?;
        let mut page = vec![];
        while let Some(row) = rows.next()? {
            let file: Artifact = serde_json::from_str(&row.get::<_, String>(1)?)?;
            ensure!(crate::valid_name(&file.name), "invalid result name");
            page.push((row.get(0)?, file));
        }
        Ok(page)
    }

    fn result(&self, run: &str, task: &str, name: &str) -> Result<(PathBuf, Artifact, String)> {
        let encoded: String = self.db().query_row(
            "SELECT receipt FROM run_receipts JOIN run_tasks USING(run,task)
             WHERE run=?1 AND task=?2 AND state='valid'",
            [run, task],
            |r| r.get(0),
        )?;
        let r: Receipt = serde_json::from_str(&encoded)?;
        let item = r
            .artifacts
            .into_iter()
            .find(|i| i.name == name && crate::valid_name(&i.name))
            .context("unknown output for this sample")?;
        let path = task_dir(&self.settings(run)?.into, task)?.join(name);
        Ok((path, item, r.device))
    }

    pub fn result_preview(&self, run: &str, task: &str, name: &str) -> Result<Value> {
        let (path, item, device) = self.result(run, task, name)?;
        let bytes = verified_bytes(&path, &item, crate::harness::INLINE_LIMIT)?;
        Ok(crate::harness::inline(&device, &item, &bytes))
    }

    pub fn save_result(
        &self,
        run: &str,
        task: &str,
        name: &str,
        digest: &str,
        into: &Path,
    ) -> Result<PathBuf> {
        let (source, item, _) = self.result(run, task, name)?;
        ensure!(
            item.digest == digest,
            "file no longer matches the selected receipt"
        );
        client::export_verified(&source, &item, into)
    }

    pub fn files(&self, run: &str, path: &Path, budget: u64) -> Result<Vec<Value>> {
        Ok(self.file_page(run, path, budget, 0)?.files)
    }

    /// Count samples independently of files. A valid sample can have
    /// several outputs. Only inline bytes checked against this run's receipt.
    pub fn file_page(
        &self,
        run: &str,
        path: &Path,
        mut budget: u64,
        offset: usize,
    ) -> Result<FilePage> {
        ensure!(
            self.run_at(path)? == run,
            "results belong to a different run"
        );
        let root = self.settings(run)?.into;
        let report = self.report(run)?;
        let mut files = Vec::new();
        let mut issues = Vec::new();
        let mut total = 0;
        for s in report.samples {
            if let Some(issue) = s.issue {
                if issues.len() < 50 {
                    issues.push(json!({"task":s.task,"attempt":s.attempt,"issue":issue}));
                }
                continue;
            }
            let Some(receipt) = s.receipt else { continue };
            for a in receipt.artifacts {
                total += 1;
                if total <= offset || files.len() >= 512 {
                    continue;
                }
                let mut v = json!({"task":s.task,"name":a.name,"bytes":a.size,"digest":a.digest});
                if a.size <= budget {
                    let bytes =
                        verified_bytes(&task_dir(&root, &s.task)?.join(&a.name), &a, budget)?;
                    if let Ok(text) = String::from_utf8(bytes) {
                        budget -= a.size;
                        v["content"] = json!(text);
                    }
                }
                files.push(v);
            }
        }
        let end = offset.saturating_add(files.len());
        Ok(FilePage {
            summary: report.summary,
            checked_ms: report.checked_ms,
            verified: report.verified,
            missing: report.missing,
            issues_truncated: report.missing > issues.len(),
            issues,
            files,
            next_offset: (end < total).then_some(end),
        })
    }

    pub fn publish(&self, run: &str) -> Result<Report> {
        let root = self.settings(run)?.into;
        ensure!(root.canonicalize()? == root, "results directory changed");
        let report = self.report(run)?;
        atomic(&root, "report.json", &serde_json::to_vec_pretty(&report)?)?;
        atomic(&root, "report.md", report.markdown().as_bytes())?;
        atomic(
            &root,
            "summary.json",
            &serde_json::to_vec_pretty(
                &json!({"summary":report.summary,"tasks":self.table(run)?}),
            )?,
        )?;
        Ok(report)
    }
}
