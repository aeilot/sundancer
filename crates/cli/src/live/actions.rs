//! Jobs for the UI's background thread. No network operation or model turn
//! runs in the input/render loop.
use super::{Answer, Fleet, Work};
use crate::{controller, net, node::ensure_running as node};
use anyhow::{Context, Result, bail, ensure};
use clap::Parser;
use serde_json::json;
use std::{path::PathBuf, time::Duration};
use sundancer_beacon::{Device, Dial, now_ms};
use sundancer_runtime::{
    analysis,
    matrix::{Runs, Settings, Spec, Target},
    plan::{self, Choice},
    workflow,
};

#[derive(Parser)]
#[command(name = "/run", disable_version_flag = true)]
pub(super) struct Run {
    #[command(flatten)]
    rule: net::Retest,
    /// An authorized mission, or a saved workflow name.
    name: String,
    /// Parameters, repeats (x5), and optional @device selections.
    values: Vec<String>,
    #[arg(long)]
    id: Option<String>,
    #[arg(long)]
    each: bool,
    #[arg(long)]
    grant: Option<String>,
    #[arg(long)]
    expect: Vec<String>,
    #[arg(long)]
    attempts: Option<u32>,
    #[arg(long, default_value_t = 1)]
    per_device: usize,
    #[arg(long)]
    offline: bool,
    #[arg(long)]
    into: Option<PathBuf>,
}

fn identifier() -> String {
    format!("r{}", now_ms())
}

pub(super) fn settings(dev: &Device, run: &str) -> Settings {
    Settings::for_run(dev, run)
}

async fn catalogue(
    dev: &Device,
    fleet: &Fleet,
    selected: &[String],
    mission: Option<&str>,
) -> Result<(Vec<Choice>, Vec<String>)> {
    let mut list = Vec::new();
    let mut skipped = Vec::new();
    let settings = settings(dev, "preview");
    for (device, alias) in &fleet.members {
        if !selected.is_empty() && !selected.contains(device) {
            continue;
        }
        match plan::grants(dev, device, &settings).await {
            Ok(entries) => {
                let mut matches: Vec<_> = entries
                    .into_iter()
                    .filter(|g| mission.is_none_or(|m| m == g.mission))
                    .map(|program| Choice {
                        device: device.clone(),
                        alias: alias.clone(),
                        program,
                    })
                    .collect();
                if matches.is_empty() {
                    skipped.push(ui_format!(
                        "@{alias} · no matching grant. Try /request @{alias}",
                        alias = alias,
                    ));
                }
                list.append(&mut matches);
            }
            Err(e) => skipped.push(format!("@{alias} · {e}")),
        }
    }
    Ok((list, skipped))
}

async fn run(dev: &Device, fleet: &Fleet, line: &str, root: &std::path::Path) -> Result<Answer> {
    let words = shlex::split(line).context(ui_text!("unclosed quote in /run"))?;
    let input =
        Run::try_parse_from(std::iter::once("/run").chain(words.iter().map(String::as_str)))?;
    let mut params = Vec::new();
    let mut repeats = None;
    let mut selected = Vec::new();
    for item in &input.values {
        if item.starts_with('@') {
            selected.push(item.as_str());
        } else if let Some(n) = item.strip_prefix('x').filter(|n| !n.contains('=')) {
            ensure!(repeats.is_none(), ui_text!("supply one repeat count"));
            repeats = Some(
                n.parse::<u32>()
                    .context(ui_text!("use x5 for five repeats"))?,
            );
        } else {
            params.push(net::parse_param(item).map_err(anyhow::Error::msg)?);
        }
    }
    let selected = fleet.select(&selected)?;
    let id = input.id.unwrap_or_else(identifier);
    let mut config = settings(dev, &id);
    config.per_device = Some(input.per_device);
    config.offline = input.offline;
    if let Some(dir) = input.into {
        config.into = root.join(dir);
    }
    let name = input.name.trim_start_matches('@');
    let mut warnings = Vec::new();
    let spec = if workflow::list(dev.home())?.iter().any(|w| w.name == name) {
        ensure!(
            selected.is_empty() && input.expect.is_empty() && !input.each,
            ui_text!("saved workflow keeps devices, mode and expected files")
        );
        let overrides = workflow::Overrides {
            retest: input.rule.rule(),
            params,
            repeats,
            max_attempts: input.attempts,
            grant: input.grant,
        };
        workflow::instantiate(dev.home(), name, &id, &overrides, false)?.0
    } else {
        let name = name.strip_prefix("mission-").unwrap_or(name);
        let (mut options, skipped) = catalogue(dev, fleet, &selected, Some(name)).await?;
        ensure!(
            selected.is_empty() || skipped.is_empty(),
            "{}",
            skipped.join(", ")
        );
        warnings.extend(skipped);
        if let Some(grant) = input.grant {
            options.retain(|c| c.program.grant == grant);
            ensure!(
                selected
                    .iter()
                    .all(|id| options.iter().any(|c| &c.device == id)),
                ui_text!("The selected grant is missing on a requested device.")
            );
        }
        ensure!(
            !options.is_empty(),
            ui_format!(
                "No active grant for {name}. Check /grants, use /request or approve a script with /grant on the worker.",
                name = name,
            )
        );
        let mut targets = Vec::<Target>::new();
        for option in options {
            ensure!(
                !targets.iter().any(|t| t.device == option.device),
                ui_format!("Multiple grants on @{}. Choose --grant ID.", option.alias)
            );
            targets.push(Target {
                device: option.device,
                grant: option.program.grant,
            });
        }
        ensure!(
            selected
                .iter()
                .all(|d| targets.iter().any(|t| t.device == *d)),
            ui_text!("a selected device lacks this grant")
        );
        ensure!(
            !input.each || targets.len() >= 2,
            ui_text!("a comparison needs at least two granted devices")
        );
        if selected.is_empty() {
            let local = dev.id().to_string();
            targets.sort_by_key(|t| t.device != local);
        } else {
            targets.sort_by_key(|t| selected.iter().position(|d| d == &t.device));
        }
        Spec {
            retest: input.rule.rule(),
            run: id,
            mission: name.into(),
            params,
            repeats: repeats.unwrap_or(1),
            max_attempts: input.attempts.unwrap_or(1),
            expect: input.expect,
            targets,
            each_target: input.each,
        }
    };
    if config.offline {
        config.concurrency = spec.targets.len().saturating_mul(input.per_device);
    }
    let plan = plan::preview(dev, spec, config).await?;
    Ok(Answer::Plan(Box::new(plan), warnings))
}

fn draft_page(draft: sundancer_runtime::draft::Draft) -> Answer {
    let interpreter = match sundancer_runtime::review::Script::from_path(&draft.path) {
        Some(s) if s.executable.starts_with('/') => s.executable.to_owned(),
        Some(s) => format!("/path/to/{}", s.executable),
        None => "/absolute/path/to/interpreter".to_owned(),
    };
    let mut lines = vec![
        ui_text!("Saved without execution. Review the file before granting access.").into(),
        draft.path.display().to_string(),
        ui_format!("Agent   {}   ·   {} handoffs", draft.agent, draft.handoffs),
        ui_format!("Arguments   {}", draft.parameters.join("  ")),
        ui_format!("Outputs   {}", draft.outputs.join("  ")),
        ui_format!(
            "For /grant   --draft {} --interpreter {interpreter}",
            draft.id,
            interpreter = interpreter,
        ),
        String::new(),
        ui_text!("Model description").into(),
        draft.summary,
        String::new(),
        ui_text!("Source preview").into(),
    ];
    lines.extend(draft.source.lines().map(|s| format!("  {s}")));
    Answer::Page(ui_format!("Script draft   /   {}", draft.id), lines)
}

pub(super) fn start_plan(dev: &Device, plan: &plan::Plan) -> Result<Answer> {
    let result = controller::start(dev, &plan.spec, plan.settings.clone(), Some(plan), "matrix")?;
    Ok(Answer::Started(
        plan.spec.run.clone(),
        result["job"].as_str().unwrap_or_default().into(),
    ))
}

pub(super) async fn perform(
    dev: &Device,
    fleet: &Fleet,
    work: Work,
    root: &std::path::Path,
    execution: Option<sundancer_runtime::execution::Target>,
) -> Result<Answer> {
    match work {
        Work::Approvals(op) => op.run(dev).await,
        Work::Ci(op) => op.run(dev, root).await,
        Work::Cow(op) => op.run(dev, root).await,
        Work::Maintenance(action) => action.run(dev).await,
        Work::Storage(days) => {
            let report = sundancer_runtime::storage::inspect(dev.home(), days, false, None)?;
            Ok(Answer::Page(
                ui_text!("Local storage and retention").into(),
                crate::storage::rows(&report),
            ))
        }
        Work::Diagnostics => {
            let report = sundancer_runtime::diagnostics::inspect(dev.home());
            Ok(Answer::Page(
                ui_text!("Local diagnostics").into(),
                crate::diagnostics::rows(&report),
            ))
        }
        Work::Microvm(input) => super::containers::microvm(root, &input),
        Work::Docker(input) => super::containers::perform(&input, execution),
        Work::File(action) => action.perform(dev).await,
        Work::Device(id, mission) => super::device::check(dev, id, mission).await,
        Work::Chat(action) => action.perform(dev, fleet, execution).await,
        Work::Pipeline(action) => action.perform(dev, fleet).await,
        Work::Direct(req) => req.perform(dev, fleet).await,
        Work::Share(action) => super::share::perform(dev, fleet, action, root, execution).await,
        Work::Run(line) => run(dev, fleet, &line, root).await,
        Work::Start(plan) => start_plan(dev, &plan),
        Work::Serve => Ok(Answer::Message(node(dev).await?.message)),
        Work::Restart(None) => {
            let status = crate::node::status(dev).await?;
            status.check_managed()?;
            let mut lines=vec![
                ui_format!("This device   {}",status.endpoint),
                ui_format!("Workspace   {}",dev.home().display()),
                ui_format!("Worker   {}   ·   {} → {}",status.job.as_deref().unwrap_or("stopped"),status.version.as_deref().unwrap_or("—"),status.cli_version),
                ui_text!("Only the managed worker in this workspace will change. Active or queued tasks block restart.").into(),
                ui_text!("Connections may briefly drop. Existing identity, grants and results are kept.").into(),
            ];
            if status.job.is_none() {
                lines.push(ui_text!("No worker is running. Start one in the background.").into());
            }
            Ok(Answer::Confirm(
                ui_text!("Restart local worker?").into(),
                lines,
                Work::Restart(Some(status)),
            ))
        }
        Work::Restart(Some(status)) => {
            let current = crate::node::restart(dev, Some(&status)).await?;
            Ok(Answer::Message(ui_format!(
                "Worker ready   ·   Sundancer {}   ·   {}",
                current.cli_version,
                current.job.unwrap_or_default()
            )))
        }
        Work::Explore => {
            ensure!(
                dev.roster()?.owner == dev.id().to_string(),
                ui_text!("Open /pair on the fleet owner.")
            );
            let worker = node(dev).await?;
            Ok(Answer::Nearby {
                manual_only: !worker.nearby,
            })
        }
        Work::CopyNew => {
            let text = dev.invite(None, 300)?;
            let copy = if super::clipboard::copy_invitation(&text).await {
                super::CopyStatus::Copied
            } else {
                super::CopyStatus::Unavailable
            };
            Ok(Answer::NewCopy(super::Pairing {
                expires_ms: sundancer_beacon::Invitation::decode(&text)?.expires_ms,
                text,
                copy,
                revealed: false,
            }))
        }
        Work::JoinNearby(route, expires, stop) => {
            let remaining = expires.saturating_sub(now_ms()).max(0) as u64;
            let offer = tokio::select! {
                biased;
                _ = stop.notified() => return Ok(Answer::Message(ui_text!("Pairing cancelled.").into())),
                _ = tokio::time::sleep(Duration::from_millis(remaining)) => bail!(ui_text!("Nearby pairing expired. Open /pair again.")),
                result = route.request_nearby(dev) => result.map_err(super::nearby::connection_error)?
            };
            // Once both people have confirmed, finish the receipt even if
            // the user closes the waiting indicator while it is in flight.
            offer.finish().await.map_err(|_| {
                anyhow::anyhow!(ui_text!(
                    "Pairing receipt missing. Check /fleet on both devices before retrying."
                ))
            })?;
            Ok(Answer::Paired(
                route.endpoint.clone(),
                ui_format!("Paired with {}. No work authorized.", &route.endpoint[..8]),
            ))
        }
        Work::Invite(target) => {
            node(dev).await?;
            let invitation = dev.invite(target, 300)?;
            Ok(Answer::Invitation(invitation))
        }
        Work::CopyInvitation(text) => Ok(Answer::InvitationCopied(
            super::clipboard::copy_invitation(&text).await,
        )),
        Work::Route(peer, address) => {
            let session = Dial {
                via: Some(address),
                no_mdns: true,
                ..Default::default()
            }
            .node(dev, peer.parse()?)
            .await?;
            let result = session.call("node.capabilities", json!({})).await;
            session.close().await;
            ensure!(
                result?["endpoint"] == peer,
                ui_text!("unexpected device identity")
            );
            Ok(Answer::Message(ui_format!(
                "Address verified for @{}. Reconnects will use the saved route.",
                fleet.label(&peer)
            )))
        }
        Work::Join(invite, via, stop) => {
            let owner = invite.owner.clone();
            let remaining = invite.expires_ms.saturating_sub(now_ms());
            ensure!(remaining > 0, ui_text!("invitation expired"));
            let dial = Dial {
                no_mdns: via.is_some(),
                via,
                ..Default::default()
            };
            // Drop the actual join future on cancellation, including any
            // in-flight RPC or retry delay. A committed roster wins a race
            // with Esc while the transport is closing the session.
            let stopped = tokio::select! {
                biased;
                _ = stop.notified() => Some(ui_text!("Stopped waiting. The owner may still see the request until it expires.")),
                _ = tokio::time::sleep(Duration::from_millis(remaining as u64)) => Some(ui_text!("Invitation expired. Ask the owner for a new invitation.")),
                result = dial.join(dev, invite) => {
                    result?;
                    None
                }
            };
            if let Some(reason) = stopped
                && dev.roster()?.owner != owner
            {
                return Ok(Answer::Message(reason.into()));
            }
            let message = match node(dev).await {
                Ok(_) => ui_text!("Worker ready. No work authorized.").to_string(),
                Err(e) => ui_format!("Use /node to start the worker. {e}", e = e,),
            };
            Ok(Answer::Paired(
                owner.clone(),
                ui_format!("Paired with {}. {message}", &owner[..8], message = message,),
            ))
        }
        Work::PreviewGrant(args) => Ok(Answer::Grant(Box::new(super::grants::preview_in(
            dev, fleet, &args, root, execution,
        )?))),
        Work::Analyst(action) => action.perform(dev),
        Work::ApproveGrant(preview) => {
            let g = sundancer_runtime::Ledger::open(dev.home())?.approve_grant(dev, *preview)?;
            Ok(Answer::Message(ui_format!(
                "Granted {} to @{}. Use /grants here to review.",
                g.id,
                fleet.label(&g.peer)
            )))
        }
        Work::RevokeGrant(id) => {
            sundancer_runtime::Ledger::open(dev.home())?.revoke(&id)?;
            Ok(Answer::Message(ui_format!(
                "Revoked {id}. Running processes continue.",
                id = id,
            )))
        }
        Work::Grants => {
            let (items, notes) = catalogue(dev, fleet, &[], None).await?;
            Ok(super::grants::programs(items, notes))
        }
        Work::Refresh => {
            let v = sundancer_runtime::pilot::limits::refresh(dev.home(), &dev.id().to_string())
                .await?;
            let (mut lines, _, _) = super::usage(dev, fleet)?;
            lines.push(ui_format!(
                "Source   {}   ·   no model call",
                v["source"].as_str().unwrap_or_default()
            ));
            Ok(Answer::Page(ui_text!("Usage").into(), lines))
        }
        Work::Report(run) => {
            let runs = Runs::open(dev.home())?;
            let root = runs.settings(&run)?.into;
            let report = runs.report(&run)?;
            let mut lines = vec![
                ui_format!(
                    "{} / {} verified    {} missing or invalid    {} attempts",
                    report.verified,
                    report.summary.tasks,
                    report.missing,
                    report.summary.attempts
                ),
                ui_format!("Results   {}", root.display()),
                String::new(),
            ];
            if let Some(progress) = &report.summary.retest {
                lines.push(ui_format!(
                    "Top {} on @{}   ·   {} repeats per winner",
                    progress.rule.top,
                    fleet.label(&progress.baseline),
                    progress.rule.repeats
                ));
                for (rank, w) in progress.winners.iter().enumerate() {
                    lines.push(format!(
                        "  {}. {}   ·   {:.4} {}",
                        rank + 1,
                        w.args.join(", "),
                        w.mean,
                        w.unit
                    ));
                }
                if let Some(issue) = &progress.issue {
                    lines.push(issue.clone());
                }
            }
            let tag = |stage| {
                if stage == 2 {
                    ui_text!("Retest   ")
                } else {
                    ""
                }
            };
            if !report.comparisons.is_empty() {
                lines.push(ui_text!("Relative throughput   ·   complete matching groups").into());
                for pair in &report.comparisons {
                    lines.push(ui_format!(
                        "{}{}   @{} / @{}   {:.3}×   n={} each",
                        tag(pair.stage),
                        pair.args.join(", "),
                        fleet.label(&pair.device),
                        fleet.label(&pair.baseline),
                        pair.ratio,
                        pair.samples_per_device
                    ));
                }
                lines.push(String::new());
            }
            for group in report.groups {
                let s = group.series;
                lines.push(format!(
                    "{}{} · {} / {}  {}   {:.4} {}   n={}",
                    tag(s.stage),
                    fleet.label(&s.device),
                    s.hardware,
                    s.backend,
                    s.args.join(", "),
                    group.mean,
                    s.unit,
                    group.samples.len()
                ));
            }
            for sample in report.samples {
                if let Some(issue) = sample.issue {
                    lines.push(format!("{}  ·  {issue}", sample.task));
                }
            }
            Ok(Answer::Page(
                ui_format!("Report   /   {run}", run = run,),
                lines,
            ))
        }
        Work::Draft(language, goal, agents) => {
            let draft = sundancer_runtime::draft::create(dev, &language, goal, agents).await?;
            Ok(draft_page(draft))
        }
        Work::Drafts(id) if !id.is_empty() => Ok(draft_page(sundancer_runtime::draft::review(
            dev.home(),
            &id,
        )?)),
        Work::Drafts(_) => {
            let mut lines = vec![ui_text!("Use /drafts ID to review. No model call.").into()];
            for d in sundancer_runtime::draft::list(dev.home())? {
                lines.push(format!(
                    "{}   ·   {}   ·   {}",
                    d.id,
                    d.agent,
                    d.path.display()
                ));
            }
            if lines.len() == 1 {
                lines.push(
                    ui_text!("No drafts yet. Use /draft sh or /draft python and a goal.").into(),
                );
            }
            Ok(Answer::Page(ui_text!("Local drafts").into(), lines))
        }
        Work::Analyze(run, question, agents, prior, log) => {
            let results = Runs::open(dev.home())?.settings(&run)?.into;
            let decision = analysis::analyze_with_log(
                dev.home(),
                &dev.id().to_string(),
                analysis::Request {
                    run,
                    question,
                    agents,
                    results: Some(results),
                    timeout: Duration::from_secs(300),
                },
                prior,
                log,
            )
            .await?;
            Ok(Answer::Analysis(decision))
        }
        Work::Goal(goal, agents) => {
            let selected = goal
                .split_whitespace()
                .filter(|s| {
                    s.starts_with('@')
                        && !matches!(*s, "@claude" | "@codex" | "@gemini" | "@opencode")
                        && !s.starts_with("@mission-")
                })
                .collect::<Vec<_>>();
            let selected = fleet.select(&selected)?;
            let mut missions = goal
                .split_whitespace()
                .filter_map(|s| s.strip_prefix("@mission-"));
            let mission = missions.next();
            ensure!(
                missions.next().is_none(),
                ui_text!("select one mission per plan")
            );
            let (grants, mut notes) = catalogue(dev, fleet, &selected, mission).await?;
            ensure!(
                selected.is_empty() || notes.is_empty(),
                ui_format!("{}. Use /design for a new script.", notes.join(", "))
            );
            let id = identifier();
            let config = settings(dev, &id);
            let request = analysis::Request {
                run: id,
                question: goal,
                agents,
                results: None,
                timeout: Duration::from_secs(180),
            };
            let (plan, planner) = plan::propose(dev, &grants, request, config).await?;
            let agent = planner.agent.split_once('@').map_or_else(
                || planner.agent.clone(),
                |(name, id)| format!("@{}/{name}", fleet.label(id)),
            );
            let count = planner.handoffs;
            let handoffs = super::language::handoffs(count as u64);
            notes.insert(
                0,
                ui_format!(
                    "Planner   {agent}   ·   {handoffs}   ·   /usage for recorded tokens",
                    agent = agent,
                    handoffs = handoffs
                ),
            );
            notes.extend(
                planner
                    .skipped
                    .into_iter()
                    .map(|s| ui_format!("Skipped   {s}", s = s,)),
            );
            Ok(Answer::Plan(Box::new(plan), notes))
        }
    }
}
