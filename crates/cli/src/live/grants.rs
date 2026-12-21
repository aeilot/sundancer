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
        ..=0 => "expired".into(),
        1..60 => format!("{seconds}s"),
        60..3600 => format!("{}m", seconds / 60),
        _ => format!("{}h {}m", seconds / 3600, (seconds % 3600) / 60),
    }
}

pub(super) fn available(choice: &Choice) -> bool {
    choice.program.expires_ms > now_ms() && choice.program.remaining_runs != Some(0)
}

pub(super) fn programs(items: Vec<Choice>, mut notes: Vec<String>) -> Answer {
    if items.is_empty() {
        notes.insert(
            0,
            "No programs available. Approve a script on the worker with /grant.".into(),
        );
        return Answer::Page("Approved programs".into(), notes);
    }
    let mut menu = picker::Picker::new("Approved programs");
    for c in items {
        let g = &c.program;
        let count = match (g.remaining_runs, g.max_runs) {
            (Some(0), _) => "exhausted".into(),
            (Some(left), Some(total)) => format!("{left}/{total} attempts"),
            (_, Some(total)) => format!("{total} max"),
            _ => "uncapped".into(),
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
            "Other devices",
            "Check unavailable or unapproved devices",
            "Details",
            picker::Action::Details("Other devices", notes),
        );
    }
    Answer::Picker(menu)
}

fn arguments(rules: &[ArgRule]) -> String {
    if rules.is_empty() {
        return "none".into();
    }
    rules
        .iter()
        .map(|rule| match rule {
            ArgRule::Range(a, b) => format!("{a}..{b}"),
            ArgRule::Choice(values) => values
                .iter()
                .map(|v| format!("{v:?}"))
                .collect::<Vec<_>>()
                .join(" or "),
        })
        .collect::<Vec<_>>()
        .join("   ·   ")
}

pub(super) fn details(c: &Choice) -> Vec<String> {
    let g = &c.program;
    let budget = match (g.remaining_runs, g.max_runs) {
        (Some(left), Some(total)) => format!("{left} of {total} attempts left"),
        (_, Some(total)) => format!("{total} attempts total"),
        _ => "uncapped attempts".into(),
    };
    vec![
        format!("@{}   ·   {} / {}", c.alias, g.mission, g.grant),
        format!(
            "{budget}   ·   {}",
            if g.expires_ms <= now_ms() {
                "expired".into()
            } else {
                format!("expires in {}", time_left(g.expires_ms))
            }
        ),
        String::new(),
        format!("Arguments   {}", arguments(&g.args)),
        format!(
            "Outputs   {}",
            if g.outputs.is_empty() {
                "all eligible files".into()
            } else {
                g.outputs.join(", ")
            }
        ),
        format!(
            "Timeout   {}",
            g.timeout_secs.map_or("none".into(), |n| format!("{n}s"))
        ),
        format!("Worker   {} {}   ·   {}", g.os, g.arch, g.pool),
        if g.sandbox {
            format!("Execution   {}   ·   sandbox enabled", g.backend)
        } else {
            format!("Execution   {}   ·   no sandbox", g.backend)
        },
        format!("SHA-256   {}", g.digest),
        format!("Device   {}", c.device),
        String::new(),
        if !available(c) {
            "No new attempts. Press L to inspect previous tasks.".into()
        } else {
            "T fills an editable command. Review it separately before starting.".into()
        },
    ]
}

pub(super) fn task_draft(fleet: &Fleet, choice: &Choice) -> Result<(String, String)> {
    let g = &choice.program;
    ensure!(
        fleet.resolve(&choice.alias)? == choice.device,
        "device name changed, reopen /grants"
    );
    ensure!(
        available(choice),
        "No new attempts available. Check /grants."
    );
    ensure!(
        sundancer_runtime::valid_id(&g.mission) && sundancer_runtime::valid_id(&g.grant),
        "invalid program identifier"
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
                    format!(
                        "Append arguments in order   ·   {}",
                        arguments(&g.args[i..])
                    ),
                ));
            }
        };
        ensure!(
            fixed.chars().all(sundancer_runtime::review::printable) && !fixed.contains("sd1."),
            "argument cannot be displayed safely"
        );
        draft.push(' ');
        draft.push_str(&shlex::try_quote(&fixed)?);
    }
    Ok((
        draft,
        "Enter to review the task. Nothing has started.".into(),
    ))
}

#[derive(Parser)]
#[command(name = "/grant", disable_version_flag = true)]
struct GrantLine {
    #[command(subcommand)]
    command: net::GrantCmd,
}

const USAGE: &str =
    "Use /grant MISSION @controller --script PATH --arg 1..10 --output FILE --max-runs 10";

pub(super) fn preview(dev: &Device, fleet: &Fleet, args: &str) -> Result<GrantPreview> {
    let words = shlex::split(args).context("unclosed quote in /grant")?;
    let [mission, peer, options @ ..] = words.as_slice() else {
        anyhow::bail!(USAGE)
    };
    ensure!(peer.starts_with('@'), USAGE);
    let peer = fleet.resolve(peer)?;
    let prefix = ["/grant", "add", "--mission", mission, "--peer", &peer];
    let parsed =
        GrantLine::try_parse_from(prefix.into_iter().chain(options.iter().map(String::as_str)))?;
    let new = net::grant_request(dev, parsed.command)?;
    Ledger::open(dev.home())?.preview_grant(dev, new)
}

pub(super) fn lines(g: &Grant, fleet: &Fleet) -> Vec<String> {
    let mut lines = vec![
        format!(
            "Mission {}   ·   grant {}   ·   pool {}",
            g.mission, g.id, g.pool
        ),
        format!("Caller @{}   {}", fleet.label(&g.peer), g.peer),
        format!("Script   {}", g.script),
        format!("SHA-256   {}", g.digest),
        format!(
            "Interpreter   {}",
            g.interpreter.as_deref().unwrap_or("direct execution")
        ),
        format!(
            "Attempts   {}   ·   timeout   {}   ·   {}s remaining",
            g.max_runs
                .map_or_else(|| "unlimited".into(), |n| n.to_string()),
            g.timeout_secs
                .map_or_else(|| "none".into(), |n| format!("{n}s")),
            (g.expires_ms - now_ms()).max(0) / 1000
        ),
        format!(
            "Share   {}",
            if g.outputs.is_empty() {
                "all eligible top-level output files".into()
            } else {
                g.outputs.join(", ")
            }
        ),
    ];
    if g.args.is_empty() {
        lines.push("Arguments   none".into());
    }
    for (idx, rule) in g.args.iter().enumerate() {
        let range = match rule {
            ArgRule::Range(lo, hi) => format!("{lo}..{hi}"),
            ArgRule::Choice(choices) => serde_json::to_string(choices).expect("argument strings"),
        };
        lines.push(format!("Argument {}   {range}", idx + 1));
    }
    lines
}

pub(super) fn review(fleet: &Fleet, preview: Box<GrantPreview>) -> Sheet {
    let mut details = lines(preview.details(), fleet);
    details.splice(
        0..0,
        [
            "Native process with your file and network permissions. No OS sandbox.".into(),
            "Trust the script and its interpreter before approving. This grants no model calls."
                .into(),
            String::new(),
        ],
    );
    Sheet::Confirm(
        "Allow a script on this device?".into(),
        details,
        Work::ApproveGrant(preview),
    )
}

pub(super) fn issued(dev: &Device, fleet: &Fleet) -> Result<Sheet> {
    let ledger = Ledger::open(dev.home())?;
    let grants = ledger.grants()?;
    let title = "Grants on this device";
    if grants.is_empty() {
        return Ok(Sheet::Page(
            title.into(),
            vec!["No grants issued yet. Review a script with /grant.".into()],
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
            "left fleet"
        } else if budget == Some(0) {
            "exhausted"
        } else {
            "issued"
        };
        let tag = if state == "issued" {
            let count = budget.map_or_else(|| "uncapped".into(), |n| format!("{n} left"));
            format!("issued · {count}")
        } else {
            state.to_owned()
        };
        let mut detail = vec![tag.clone(), String::new()];
        detail.extend(lines(&g, fleet));
        if g.revoked_ms.is_none() {
            detail.extend([
                String::new(),
                format!("Use /revoke {} to review revocation.", g.id),
            ]);
        }
        menu.add(
            format!("@{}", fleet.label(&g.peer)),
            format!("{} / {}   ·   {}", g.mission, g.id, time_left(g.expires_ms)),
            tag,
            picker::Action::Details("Local grant", detail),
        );
    }
    Ok(Sheet::Picker(menu))
}

pub(super) fn revoke(dev: &Device, fleet: &Fleet, id: &str) -> Result<Sheet> {
    let g = Ledger::open(dev.home())?
        .grant_by_id(id)
        .context("use /grants here to find the grant id")?;
    ensure!(g.revoked_ms.is_none(), "grant already revoked");
    let mut details = lines(&g, fleet);
    details.insert(
        0,
        "Further submissions and downloads stop. Running processes continue.".into(),
    );
    Ok(Sheet::Confirm(
        "Revoke this script grant?".into(),
        details,
        Work::RevokeGrant(id.to_owned()),
    ))
}
