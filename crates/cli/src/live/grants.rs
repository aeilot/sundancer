//! Device-local permissions. A model proposal cannot use this path.
use super::{Fleet, Sheet, Work};
use crate::net;
use anyhow::{Context, Result, ensure};
use clap::Parser;
use sundancer_beacon::{Device, now_ms};
use sundancer_runtime::{ArgRule, Grant, GrantPreview, Ledger};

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
    let mut entries = vec!["Use /revoke ID to stop new requests for a grant.".into()];
    for g in Ledger::open(dev.home())?.grants()?.into_iter().rev() {
        let state = if g.revoked_ms.is_some() {
            "revoked"
        } else if g.expires_ms <= now_ms() {
            "expired"
        } else if dev.member(&g.peer).ok() != Some(g.member_rev) {
            "left fleet"
        } else {
            "issued"
        };
        entries.push(format!(
            "{}   ·   {}   ·   @{}   ·   {state}",
            g.id,
            g.mission,
            fleet.label(&g.peer)
        ));
    }
    Ok(Sheet::Page("Grants on this device".into(), entries))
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
