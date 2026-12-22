//! Explicit local export, with no remote probes or uploads.
use anyhow::Result;
use std::{io::Write, path::Path};
use sundancer_runtime::diagnostics::{Report, inspect};

pub fn run(home: &Path, save: Option<&Path>) -> Result<()> {
    let report = inspect(home);
    if let Some(path) = save {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer_pretty(&mut file, &report)?;
        writeln!(file)?;
        file.as_file().sync_all()?;
        file.persist_noclobber(path)?;
    }
    crate::output::json(&serde_json::to_value(report)?)?;
    Ok(())
}

pub(crate) fn size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut amount = bytes as f64;
    for unit in ["KiB", "MiB", "GiB", "TiB"] {
        amount /= 1024.;
        if amount < 1024. || unit == "TiB" {
            return format!("{amount:.1} {unit}");
        }
    }
    unreachable!()
}

pub fn rows(report: &Report) -> Vec<String> {
    let disk = &report.storage;
    let mut lines = vec![
        ui_format!(
            "Local files   {}   ·   {} allocated   ·   {} files",
            size(disk.bytes),
            size(disk.allocated_bytes),
            disk.files
        ),
        ui_format!(
            "Results   {}   ·   Work directories   {}   ·   Snapshots   {}",
            size(disk.results_bytes),
            size(disk.attempts_bytes),
            size(disk.snapshots_bytes)
        ),
    ];
    if disk.partial || disk.skipped > 0 {
        lines.push(ui_format!(
            "Partial scan   ·   {} entries skipped   ·   links excluded",
            disk.skipped
        ));
    }
    lines.push(String::new());
    lines.push(ui_format!(
        "Last known state   ·   up to {} recent records per table",
        report.recent_limit
    ));
    if let Some(jobs) = &report.jobs {
        lines.push(ui_format!(
            "Jobs   {} active   ·   {} failed or timed out   ·   {} unknown",
            jobs.active,
            jobs.failed,
            jobs.unknown
        ));
        if jobs.unknown > 0 {
            lines.push(ui_text!("Check the original job before submitting again.").into());
        }
    }
    if let Some(matrix) = &report.matrix {
        lines.push(ui_format!(
            "Matrix   {} failed   ·   {} blocked   ·   {} awaiting collection",
            matrix.failed,
            matrix.blocked,
            matrix.collect_existing
        ));
        if matrix.collect_existing > 0 {
            lines.push(
                ui_text!("Inspect /history, fix the destination, then use /resume RUN.").into(),
            );
        }
    }
    if let Some(p) = &report.pipelines {
        lines.push(ui_format!(
            "Pipelines   {} active   ·   {} need review   ·   /activity",
            p.active,
            p.needs_review
        ));
    }
    if let Some(a) = &report.approvals {
        lines.push(ui_format!(
            "Pending script reviews   {}   ·   /inbox",
            a.pending
        ));
    }
    if let Some(t) = &report.tracking {
        lines.push(ui_format!(
            "Saved checks   {} tasks   ·   {} approvals   ·   /tracking",
            t.tasks,
            t.approvals
        ));
    }
    if !report.unavailable.is_empty() {
        lines.push(ui_format!(
            "Unavailable local stores   {}",
            report.unavailable.join(", ")
        ));
    }
    lines.push(String::new());
    lines.push(ui_text!("Export counts, version and platform locally. No upload.").into());
    lines.push("sundancer diagnostics --save report.json".into());
    lines
}
