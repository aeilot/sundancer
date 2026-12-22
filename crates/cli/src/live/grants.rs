//! Device-local permissions. A model proposal cannot use this path.
use super::{Answer, Fleet, Sheet, Work, picker};
use crate::net;
use anyhow::{Context, Result, ensure};
use clap::Parser;
use sundancer_beacon::{Device, now_ms};
use sundancer_runtime::{
    ArgRule, Grant, GrantPreview, Ledger,
    plan::{Choice, ProgramInfo},
};

fn time_left(expires: i64) -> String {
    let seconds = expires.saturating_sub(now_ms()).saturating_add(999) / 1000;
    match seconds {
        ..=0 => ui_text!("expired").into(),
        1..60 => ui_format!("{seconds}s", seconds = seconds,),
        60..3600 => ui_format!("{}m", seconds / 60),
        _ => ui_format!("{}h {}m", seconds / 3600, (seconds % 3600) / 60),
    }
}

pub(super) fn available(choice: &Choice) -> bool {
    choice.program.expires_ms > now_ms() && choice.program.remaining_runs != Some(0)
}

pub(super) fn programs(items: Vec<Choice>, mut notes: Vec<String>) -> Answer {
    if items.is_empty() {
        notes.insert(
            0,
            ui_text!("No programs available. Use /request @device or approve a script on the worker with /grant.").into(),
        );
        return Answer::Page(ui_text!("Approved programs").into(), notes);
    }
    let mut menu = picker::Picker::new(ui_text!("Approved programs"));
    for c in items {
        let g = &c.program;
        let count = match (g.remaining_runs, g.max_runs) {
            (Some(0), _) => ui_text!("exhausted").into(),
            (Some(1), Some(1)) => ui_text!("1 attempt").into(),
            (Some(left), Some(total)) => {
                ui_format!("{left}/{total} attempts", left = left, total = total,)
            }
            (_, Some(total)) => ui_format!("{total} max", total = total,),
            _ => ui_text!("uncapped").into(),
        };
        menu.add(
            format!("@{}", c.alias),
            format!("{} / {}", g.mission, g.grant),
            format!("{count} · {}", time_left(g.expires_ms)),
            picker::Action::Program(Box::new(c)),
        );
    }
    if !notes.is_empty() {
        menu.add(
            ui_text!("Other devices"),
            ui_text!("Check unavailable or unapproved devices"),
            ui_text!("Details"),
            picker::Action::Details(ui_text!("Other devices"), notes),
        );
    }
    Answer::Picker(menu)
}

fn arguments(rules: &[ArgRule]) -> String {
    if rules.is_empty() {
        return ui_text!("none").into();
    }
    rules
        .iter()
        .map(|rule| match rule {
            ArgRule::Range(a, b) => format!("{a}..{b}"),
            ArgRule::Choice(values) => values
                .iter()
                .map(|v| format!("{v:?}"))
                .collect::<Vec<_>>()
                .join(ui_text!(" or ")),
        })
        .collect::<Vec<_>>()
        .join("   ·   ")
}

pub(super) fn attempt_budget(g: &ProgramInfo) -> String {
    match (g.remaining_runs, g.max_runs) {
        (Some(1), Some(1)) => ui_text!("1 attempt left").into(),
        (Some(0), Some(1)) => ui_text!("No attempts left").into(),
        (Some(left), Some(total)) => ui_format!(
            "{left} of {total} attempts left",
            left = left,
            total = total,
        ),
        (None, Some(1)) => ui_text!("1 attempt total").into(),
        (_, Some(total)) => ui_format!("{total} attempts total", total = total,),
        _ => ui_text!("uncapped attempts").into(),
    }
}

fn file_access(policy: &sundancer_runtime::inputs::Policy) -> Vec<String> {
    let mut lines = Vec::new();
    for e in &policy.exports {
        lines.push(ui_format!("Export   {}  →  {}", e.artifact, e.device));
    }
    for r in &policy.imports {
        lines.push(ui_format!(
            "Input   {} / {} / {}  →  {}  ·  ≤ {} bytes",
            r.device,
            r.grant,
            r.artifact,
            r.alias,
            r.max_bytes
        ));
    }
    lines
}

pub(super) fn details(c: &Choice) -> Vec<String> {
    let g = &c.program;
    let budget = attempt_budget(g);
    let mut lines = vec![
        format!("@{}   ·   {} / {}", c.alias, g.mission, g.grant),
        format!(
            "{budget}   ·   {}",
            if g.expires_ms <= now_ms() {
                ui_text!("expired").into()
            } else {
                ui_format!("expires in {}", time_left(g.expires_ms))
            }
        ),
        String::new(),
        ui_format!("Arguments   {}", arguments(&g.args)),
        ui_format!(
            "Outputs   {}",
            if g.outputs.is_empty() {
                ui_text!("all eligible files").into()
            } else {
                g.outputs.join(", ")
            }
        ),
        ui_format!(
            "Timeout   {}",
            g.timeout_secs
                .map_or(ui_text!("unlimited").into(), |n| ui_format!("{n}s", n = n,))
        ),
        ui_format!("Worker   {} {}   ·   {}", g.os, g.arch, g.pool),
        if g.backend.starts_with("docker-") || g.backend.starts_with("boxlite/") {
            crate::containers::execution(&g.backend)
        } else if g.sandbox {
            ui_format!("Execution   {}   ·   sandbox enabled", g.backend)
        } else {
            ui_format!("Execution   {}   ·   no sandbox", g.backend)
        },
        format!("SHA-256   {}", g.digest),
        ui_format!("Device   {}", c.device),
        String::new(),
        if !g.file_policy.imports.is_empty() {
            ui_text!("This grant requires file inputs. Use /pipeline start FILE.").into()
        } else if !available(c) {
            ui_text!(
                "No new attempts. Press A to request a new grant or L to inspect previous tasks."
            )
            .into()
        } else {
            ui_text!("T fills an editable command. Review it separately before starting.").into()
        },
    ];
    lines.splice(4..4, file_access(&g.file_policy));
    lines
}

pub(super) fn task_draft(fleet: &Fleet, choice: &Choice) -> Result<(String, String)> {
    let g = &choice.program;
    ensure!(
        g.file_policy.imports.is_empty(),
        ui_text!("This grant requires file inputs. Use /pipeline start FILE.")
    );
    ensure!(
        fleet.resolve(&choice.alias)? == choice.device,
        ui_text!("device name changed, reopen /grants")
    );
    ensure!(
        available(choice),
        ui_text!("No new attempts available. Check /grants.")
    );
    ensure!(
        sundancer_runtime::valid_id(&g.mission) && sundancer_runtime::valid_id(&g.grant),
        ui_text!("invalid program identifier")
    );
    let mut draft = format!(
        "/task @{} {} {} t-{}",
        choice.alias,
        g.mission,
        g.grant,
        now_ms()
    );
    for (i, rule) in g.args.iter().enumerate() {
        let fixed = match rule {
            ArgRule::Choice(v) if v.len() == 1 => v[0].clone(),
            ArgRule::Range(a, b) if a == b => a.to_string(),
            _ => {
                return Ok((
                    format!("{draft} "),
                    ui_format!(
                        "Append arguments in order   ·   {}",
                        arguments(&g.args[i..])
                    ),
                ));
            }
        };
        ensure!(
            fixed.chars().all(sundancer_runtime::review::printable) && !fixed.contains("sd1."),
            ui_text!("argument cannot be displayed safely")
        );
        draft.push(' ');
        draft.push_str(&shlex::try_quote(&fixed)?);
    }
    Ok((
        draft,
        ui_text!("Enter to review the task. Nothing has started.").into(),
    ))
}

#[derive(Parser)]
#[command(name = "/grant", disable_version_flag = true)]
pub(super) struct GrantLine {
    #[command(subcommand)]
    command: net::GrantCmd,
}

const USAGE: &str =
    "Use /grant MISSION @controller --script PATH --arg 1..10 --output FILE --max-runs 10";

#[cfg(test)]
pub(super) fn preview(dev: &Device, fleet: &Fleet, args: &str) -> Result<GrantPreview> {
    preview_in(dev, fleet, args, &std::env::current_dir()?, None)
}

pub(super) fn preview_in(
    dev: &Device,
    fleet: &Fleet,
    args: &str,
    root: &std::path::Path,
    execution: Option<sundancer_runtime::execution::Target>,
) -> Result<GrantPreview> {
    let words = shlex::split(args).context(ui_text!("unclosed quote in /grant"))?;
    let [mission, peer, options @ ..] = words.as_slice() else {
        anyhow::bail!(USAGE)
    };
    ensure!(peer.starts_with('@'), USAGE);
    let peer = fleet.resolve(peer)?;
    let prefix = ["/grant", "add", "--mission", mission, "--peer", &peer];
    let mut parsed =
        GrantLine::try_parse_from(prefix.into_iter().chain(options.iter().map(String::as_str)))?;
    if let net::GrantCmd::Add {
        script, execution, ..
    } = &mut parsed.command
    {
        for path in [script, &mut execution.microvm].into_iter().flatten() {
            *path = root.join(&*path);
        }
    }
    net::grant_request(dev, parsed.command, execution)
}

pub(super) fn lines(g: &Grant, fleet: &Fleet) -> Vec<String> {
    let mut lines = vec![
        ui_format!(
            "Mission {}   ·   grant {}   ·   pool {}",
            g.mission,
            g.id,
            g.pool
        ),
        ui_format!("Caller @{}   {}", fleet.label(&g.peer), g.peer),
        ui_format!("Script   {}", g.script),
        format!("SHA-256   {}", g.digest),
        ui_format!(
            "Interpreter   {}",
            g.interpreter
                .as_deref()
                .unwrap_or(ui_text!("direct execution"))
        ),
        ui_format!(
            "Attempts   {}   ·   timeout   {}   ·   {}s remaining",
            g.max_runs
                .map_or_else(|| ui_text!("unlimited").into(), |n| n.to_string()),
            g.timeout_secs.map_or_else(
                || ui_text!("unlimited").into(),
                |n| ui_format!("{n}s", n = n,)
            ),
            (g.expires_ms - now_ms()).max(0) / 1000
        ),
        ui_format!(
            "Share   {}",
            if g.outputs.is_empty() {
                ui_text!("all eligible top-level output files").into()
            } else {
                g.outputs.join(", ")
            }
        ),
    ];
    lines.extend(file_access(&g.file_policy));
    if g.args.is_empty() {
        lines.push(ui_text!("Arguments   none").into());
    }
    for (idx, rule) in g.args.iter().enumerate() {
        let range = match rule {
            ArgRule::Range(lo, hi) => format!("{lo}..{hi}"),
            ArgRule::Choice(choices) => serde_json::to_string(choices).expect("argument strings"),
        };
        lines.push(ui_format!("Argument {}   {range}", idx + 1, range = range,));
    }
    if let Some(target) = &g.execution {
        lines.insert(
            0,
            format!("{}   {}   {}", target.label(), target.name(), target.id()),
        );
    }
    lines
}

pub(super) fn review(fleet: &Fleet, preview: Box<GrantPreview>) -> Sheet {
    let mut details = lines(preview.details(), fleet);
    details.splice(
        0..0,
        [
            crate::containers::warning(preview.details().execution.as_ref()).into(),
            ui_text!(
                "Trust the script and its interpreter before approving. This grants no model calls."
            )
            .into(),
            String::new(),
        ],
    );
    Sheet::Confirm(
        ui_text!("Allow a script on this device?").into(),
        details,
        Work::ApproveGrant(preview),
    )
}

pub(super) fn issued(dev: &Device, fleet: &Fleet) -> Result<Sheet> {
    let ledger = Ledger::open(dev.home())?;
    let grants = ledger.grants()?;
    let title = ui_text!("Grants on this device");
    if grants.is_empty() {
        return Ok(Sheet::Page(
            title.into(),
            vec![ui_text!("No grants issued yet. Review a script with /grant.").into()],
        ));
    }
    let mut menu = picker::Picker::new(title);
    for g in grants.into_iter().rev() {
        let budget = ProgramInfo::read(&ledger, &g)?.remaining_runs;
        let state = if g.revoked_ms.is_some() {
            "revoked"
        } else if g.expires_ms <= now_ms() {
            "expired"
        } else if dev.member(&g.peer).ok() != Some(g.member_rev) {
            ui_text!("left fleet")
        } else if budget == Some(0) {
            "exhausted"
        } else {
            "issued"
        };
        let tag = if state == "issued" {
            let count = budget.map_or_else(
                || ui_text!("uncapped").into(),
                |n| ui_format!("{n} left", n = n,),
            );
            ui_format!("issued · {count}", count = count,)
        } else {
            super::language::state(state).to_owned()
        };
        let mut detail = vec![tag.clone(), String::new()];
        detail.extend(lines(&g, fleet));
        if g.revoked_ms.is_none() {
            detail.extend([
                String::new(),
                ui_format!("Use /revoke {} to review revocation.", g.id),
            ]);
        }
        menu.add(
            format!("@{}", fleet.label(&g.peer)),
            format!("{} / {}   ·   {}", g.mission, g.id, time_left(g.expires_ms)),
            tag,
            picker::Action::Details(ui_text!("Local grant"), detail),
        );
    }
    Ok(Sheet::Picker(menu))
}

pub(super) fn revoke(dev: &Device, fleet: &Fleet, id: &str) -> Result<Sheet> {
    let g = Ledger::open(dev.home())?
        .grant_by_id(id)
        .context(ui_text!("use /grants here to find the grant id"))?;
    ensure!(g.revoked_ms.is_none(), ui_text!("grant already revoked"));
    let mut details = lines(&g, fleet);
    details.insert(
        0,
        ui_text!("Further submissions and downloads stop. Running processes continue.").into(),
    );
    Ok(Sheet::Confirm(
        ui_text!("Revoke this script grant?").into(),
        details,
        Work::RevokeGrant(id.to_owned()),
    ))
}
