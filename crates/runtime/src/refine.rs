//! A bounded two-stage workflow. The first target ranks complete groups.
//! Stage two repeats those exact argument vectors on all original targets.
//! No provider, new permission or mutable workflow lookup is involved.
use crate::{
    matrix::{Runs, Spec},
    report::{Group, Measurement, Report},
};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub top: usize,
    pub repeats: u32,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Winner {
    pub args: Vec<String>,
    pub mean: f64,
    pub unit: String,
}

#[derive(Debug, Serialize)]
pub struct Progress {
    pub rule: Rule,
    pub baseline: String,
    pub initial: usize,
    pub winners: Vec<Winner>,
    pub issue: Option<String>,
}

impl Rule {
    pub(crate) fn samples(self, spec: &Spec) -> usize {
        self.top * self.repeats as usize * spec.fanout()
    }
    pub(crate) fn validate(self, spec: &Spec, first: usize) -> Result<()> {
        ensure!(
            spec.targets.len() == 1 || spec.each_target,
            "ranking requires a single device or a full comparison on each device"
        );
        self.validate_sweep(first / spec.fanout() / spec.repeats as usize, &spec.expect)
    }

    pub(crate) fn validate_sweep(self, combinations: usize, outputs: &[String]) -> Result<()> {
        ensure!(
            outputs.iter().any(|s| s == "benchmark.json"),
            "ranking requires benchmark.json as an expected output"
        );
        ensure!(
            (1..=combinations).contains(&self.top),
            "top must be 1 to {combinations}"
        );
        ensure!(
            (1..=1000).contains(&self.repeats),
            "retest must be 1 to 1000"
        );
        Ok(())
    }

    pub(crate) fn reserve(self, db: &Connection, spec: &Spec) -> Result<()> {
        let start = spec.sample_count()? - self.samples(spec);
        for i in 0..self.samples(spec) {
            let rank = i / spec.fanout() / self.repeats as usize + 1;
            let repeat = (i / spec.fanout()) % self.repeats as usize + 1;
            let device = i % spec.fanout() + 1;
            let task = format!("top{rank}-r{repeat}-d{device}");
            db.execute(
                "INSERT INTO run_tasks(run,task,position,args,state,stage)
                VALUES (?1,?2,?3,'[]','pending',2)",
                params![spec.run, task, start + i],
            )?;
        }
        Ok(())
    }

    pub(crate) fn progress(self, runs: &Runs, spec: &Spec, tasks: usize) -> Result<Progress> {
        let stored: Option<(String, Option<String>)> = runs
            .db()
            .query_row(
                "SELECT winners,issue FROM selections WHERE run=?1",
                [&spec.run],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let (winners, issue) = match stored {
            Some((encoded, issue)) => (serde_json::from_str(&encoded)?, issue),
            None => (Vec::new(), None),
        };
        Ok(Progress {
            rule: self,
            baseline: spec.targets[0].device.clone(),
            initial: tasks - self.samples(spec),
            winners,
            issue,
        })
    }

    /// Check comparability within each device and between devices for each
    /// input. Ranks are never computed by combining different machines.
    fn rank(self, report: &Report, spec: &Spec) -> Result<Vec<Winner>> {
        let first = spec.sample_count()? - self.samples(spec);
        ensure!(
            report.verified == first,
            "the initial sweep has missing, failed or changed samples"
        );
        let n = first / spec.fanout() / spec.repeats as usize;
        let mut reference = BTreeMap::new();
        let mut ranked = Vec::new();
        let mut platforms = BTreeMap::new();
        let mut seen = BTreeSet::new();
        for g in &report.groups {
            let s = &g.series;
            ensure!(
                s.stage == 1 && g.samples.len() == spec.repeats as usize && g.mean.is_finite(),
                "measurements did not form complete groups"
            );
            ensure!(
                seen.insert((&s.device, &s.args)),
                "multiple groups for the same input"
            );
            let properties = (&s.hardware, &s.backend, &s.unit, &s.script);
            ensure!(
                *platforms.entry(&s.device).or_insert(properties) == properties,
                "hardware, backend, script or unit changed during the sweep"
            );
            let identity = (&s.input, &s.script, &s.unit);
            ensure!(
                *reference.entry(&s.args).or_insert(identity) == identity,
                "matched inputs use different data, scripts or units"
            );
            if s.device == spec.targets[0].device {
                ranked.push(g);
            }
        }
        ensure!(
            ranked.len() == n
                && reference.len() == n
                && seen.len() == n * spec.fanout()
                && spec
                    .targets
                    .iter()
                    .all(|t| platforms.contains_key(&t.device)),
            "incomplete sweep"
        );
        // Stable sort keeps matrix order when two means are equal.
        ranked.sort_by(|a, b| b.mean.total_cmp(&a.mean));
        Ok(ranked
            .into_iter()
            .take(self.top)
            .map(|g: &Group| Winner {
                args: g.series.args.clone(),
                mean: g.mean,
                unit: g.series.unit.clone(),
            })
            .collect())
    }

    /// Fill all reserved slots and persist the ranking in one transaction,
    /// or block all retests with an explanation. A restart cannot rerank.
    pub(crate) fn advance(self, runs: &Runs, spec: &Spec) -> Result<bool> {
        let run = &spec.run;
        let ready:bool=runs.db().query_row(
            "SELECT NOT EXISTS(SELECT 1 FROM selections WHERE run=?1)
            AND NOT EXISTS(SELECT 1 FROM run_tasks WHERE run=?1 AND stage=1 AND state IN ('pending','active'))",
            [run],|r|r.get(0))?;
        if !ready {
            return Ok(false);
        }
        let report = runs.report(run)?;
        let selection = self.rank(&report, spec);
        let tx = runs.db().unchecked_transaction()?;
        let (winners, issue) = match selection {
            Ok(winners) => {
                let start = report.summary.tasks - self.samples(spec);
                let width = self.repeats as usize * spec.fanout();
                for (index, winner) in winners.iter().enumerate() {
                    let changed = tx.execute(
                        "UPDATE run_tasks SET args=?4
                        WHERE run=?1 AND stage=2 AND position>=?2 AND position<?3
                        AND args='[]' AND state='pending'",
                        params![
                            run,
                            start + index * width,
                            start + (index + 1) * width,
                            serde_json::to_string(&winner.args)?
                        ],
                    )?;
                    ensure!(changed == width, "retest slots changed");
                }
                (winners, None)
            }
            Err(e) => {
                let reason = format!("Retest blocked. {e}");
                tx.execute(
                    "UPDATE run_tasks SET state='blocked',reason=?2
                    WHERE run=?1 AND stage=2 AND state='pending'",
                    params![run, reason],
                )?;
                (vec![], Some(reason))
            }
        };
        tx.execute(
            "INSERT INTO selections VALUES(?1,?2,?3,?4)",
            params![
                run,
                serde_json::to_string(&winners)?,
                issue,
                sundancer_beacon::now_ms()
            ],
        )?;
        let chosen: BTreeSet<_> = winners.iter().map(|winner| &winner.args).collect();
        for group in &report.groups {
            let s = &group.series;
            if chosen.contains(&s.args) {
                tx.execute(
                    "INSERT INTO retest_references VALUES (?1,?2,?3,?4,?5,?6,?7)",
                    params![
                        run,
                        s.device,
                        serde_json::to_string(&s.args)?,
                        s.hardware,
                        s.backend,
                        s.unit,
                        s.input
                    ],
                )?;
            }
        }
        tx.commit()?;
        Ok(true)
    }
}

impl Runs {
    /// Individual output receipts pin the script and bytes. Stage two
    /// additionally checks that those bytes describe the original workload.
    pub(crate) fn check_measurement(
        &self,
        run: &str,
        task: &str,
        device: &str,
        m: &Measurement,
    ) -> Result<()> {
        let same: bool = self.db().query_row(
            "SELECT t.stage=1 OR EXISTS(
                SELECT 1 FROM retest_references r
                WHERE r.run=t.run AND r.device=?3 AND r.args=t.args
                  AND r.hardware=?4 AND r.backend=?5 AND r.unit=?6 AND r.input=?7
             ) FROM run_tasks t WHERE t.run=?1 AND t.task=?2",
            params![run, task, device, m.hardware, m.backend, m.unit, m.input],
            |row| row.get(0),
        )?;
        ensure!(
            same,
            "retest hardware, backend, unit or input differs from the initial sweep"
        );
        Ok(())
    }
}
