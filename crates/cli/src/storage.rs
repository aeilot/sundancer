use crate::{diagnostics::size, output};
use anyhow::Result;
use clap::{Args, Subcommand};
use std::{io::IsTerminal, path::Path};
use sundancer_runtime::storage::{self, Report};

#[derive(Args)]
pub struct Command {
    /// Always print JSON. Output piped to another program is already JSON.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Show usage per project mission and estimate eligible cache bytes.
    Inspect(Filter),
    /// Delete finished work copies and incoming caches. Never delete published results.
    Prune {
        /// Preview only. Defaults to 30 days if no age is specified.
        #[arg(long)]
        dry_run: bool,
        #[command(flatten)]
        filter: Filter,
    },
    /// Set or inspect the worker's daily cleanup policy. Initially disabled.
    Retention {
        /// Enable automatic cleanup of finished task caches, e.g. 30d.
        #[arg(long, value_name="DAYS", value_parser=days, conflicts_with="off")]
        older_than: Option<u32>,
        /// Stop future automatic passes.
        #[arg(long)]
        off: bool,
    },
}

#[derive(Args)]
struct Filter {
    /// Minimum age of both task and files, e.g. 30d. Use 0d for all finished caches.
    #[arg(long, value_name="DAYS", value_parser=days)]
    older_than: Option<u32>,
    /// Restrict candidates to one project mission.
    #[arg(long)]
    mission: Option<String>,
    /// Also include rotated log segments of finalized attempts. Keep the latest logs.
    #[arg(long)]
    include_logs: bool,
}

pub fn days(value: &str) -> Result<u32, String> {
    value
        .strip_suffix('d')
        .filter(|n| n.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|n| n.parse().ok())
        .filter(|n| *n <= 36500)
        .ok_or_else(|| "specify a whole number of days (0d to 36500d)".into())
}

impl Command {
    pub fn execute(self, home: &Path) -> Result<()> {
        let (preview, filter) = match self.action {
            Action::Retention { older_than, off } => {
                let policy = if off || older_than.is_some() {
                    storage::set_retention(home, older_than)?
                } else {
                    storage::policy(home)?
                };
                return Ok(output::json(&serde_json::to_value(policy)?)?);
            }
            Action::Inspect(f) => (true, f),
            Action::Prune { dry_run, filter } => (dry_run, filter),
        };
        let inspect = if preview {
            storage::inspect
        } else {
            anyhow::ensure!(
                filter.older_than.is_some(),
                "preview with sundancer storage prune --dry-run or supply --older-than 30d to delete"
            );
            storage::prune
        };
        let report = inspect(
            home,
            filter.older_than.unwrap_or(30),
            filter.include_logs,
            filter.mission.as_deref(),
        )?;
        if self.json || !std::io::stdout().is_terminal() {
            output::json(&serde_json::to_value(report)?)?;
        } else {
            for (n, line) in rows(&report).iter().enumerate() {
                let label = output::stdout(if n == 0 { output::LABEL } else { output::OK });
                if n == 0 || line.starts_with("Removed") {
                    println!("{label}{line}{label:#}");
                } else {
                    println!("{line}");
                }
            }
        }
        Ok(())
    }
}

pub fn rows(r: &Report) -> Vec<String> {
    let usage = &r.before;
    let mut lines = vec![
        ui_format!(
            "Workspace   {} allocated   ·   {} files",
            size(usage.allocated_bytes),
            usage.files
        ),
        ui_format!(
            "Snapshots {}   ·   Attempts {}   ·   Results {}",
            size(usage.snapshots_bytes),
            size(usage.attempts_bytes),
            size(usage.results_bytes)
        ),
        ui_format!(
            "Eligible after {}d   {}   ·   {} files",
            r.older_than_days,
            size(r.eligible.bytes),
            r.eligible.files
        ),
        match r.retention.days {
            Some(days) => ui_format!("Automatic retention   {}d", days),
            None => ui_text!("Automatic retention off").to_string(),
        },
    ];
    if !r.projects.is_empty() {
        lines.push(String::new());
        lines.push(
            ui_text!("Mission   ·   Work copies   ·   Indexed outputs   ·   Eligible").into(),
        );
    }
    for row in &r.projects {
        lines.push(format!(
            "{}   ·   {}   ·   {}   ·   {}",
            row.mission,
            size(row.cache.bytes),
            size(row.indexed_output_bytes),
            size(row.eligible.bytes)
        ));
    }
    lines.push(String::new());
    if r.skipped > 0 || usage.partial {
        lines.push(ui_format!(
            "Partial scan   ·   {} entries skipped   ·   links excluded",
            r.skipped + usage.skipped
        ));
    }
    if !r.dry_run {
        lines.push(ui_format!(
            "Removed {} from {} files",
            size(r.removed.bytes),
            r.removed.files
        ));
    } else {
        lines.push(
            ui_text!("Preview only. Outputs, snapshots, receipts and grant records stay in place.")
                .into(),
        );
        let mut command = format!(
            "sundancer storage prune --dry-run --older-than {}d",
            r.older_than_days
        );
        if let Some(mission) = &r.mission {
            command.push_str(&format!(" --mission {mission}"));
        }
        if r.rotated_logs {
            command.push_str(" --include-logs");
        }
        lines.push(command);
        lines.push("sundancer storage retention --help".into());
    }
    lines
}
