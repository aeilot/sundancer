//! Jobs for the UI's background thread. No network operation or model turn
//! runs in the input/render loop.
use super::{Answer, Fleet, Work};
use crate::{controller, net};
use anyhow::{Context, Result, bail, ensure};
use clap::Parser;
use serde_json::json;
use std::{path::PathBuf, time::Duration};
use sundancer_beacon::{Device, Dial, now_ms};
use sundancer_ignition::Store;
use sundancer_runtime::{
    analysis, control,
    matrix::{Runs, Settings, Spec, Target},
    plan::{self, Choice},
    workflow,
};

#[derive(Parser)]
#[command(name = "/run", disable_version_flag = true)]
struct Run {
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
                    skipped.push(format!("@{alias} · no matching grant"));
                }
                list.append(&mut matches);
            }
            Err(e) => skipped.push(format!("@{alias} · {e}")),
        }
    }
    Ok((list, skipped))
}

async fn run(dev: &Device, fleet: &Fleet, line: &str) -> Result<Answer> {
    let words = shlex::split(line).context("unclosed quote in /run")?;
    let input =
        Run::try_parse_from(std::iter::once("/run").chain(words.iter().map(String::as_str)))?;
    let mut params = Vec::new();
    let mut repeats = None;
    let mut selected = Vec::new();
    for item in &input.values {
        if item.starts_with('@') {
            selected.push(fleet.resolve(item)?);
        } else if let Some(n) = item.strip_prefix('x').filter(|n| !n.contains('=')) {
            ensure!(repeats.is_none(), "supply one repeat count");
            repeats = Some(n.parse::<u32>().context("use x5 for five repeats")?);
        } else {
            params.push(net::parse_param(item).map_err(anyhow::Error::msg)?);
        }
    }
    let id = input.id.unwrap_or_else(identifier);
    let mut config = settings(dev, &id);
    config.per_device = Some(input.per_device);
    config.offline = input.offline;
    if let Some(dir) = input.into {
        config.into = std::path::absolute(dir)?;
    }
    let name = input.name.trim_start_matches('@');
    let mut warnings = Vec::new();
    let spec = if workflow::list(dev.home())?.iter().any(|w| w.name == name) {
        ensure!(
            selected.is_empty() && input.expect.is_empty() && !input.each,
            "saved workflow keeps devices, mode and expected files"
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
        }
        ensure!(
            !options.is_empty(),
            "No active grant for {name}. Check /grants, approve a script with /grant or create one with /draft."
        );
        let mut targets = Vec::<Target>::new();
        for option in options {
            ensure!(
                !targets.iter().any(|t| t.device == option.device),
                "Multiple grants on @{}. Choose --grant ID.",
                option.alias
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
            "a selected device lacks this grant"
        );
        ensure!(
            !input.each || targets.len() >= 2,
            "a comparison needs at least two granted devices"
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

async fn node(dev: &Device) -> Result<String> {
    let available = || async {
        control::local(dev.home(), "node.capabilities", json!({}))
            .await
            .is_ok()
    };
    if available().await {
        return Ok("This device is already serving.".into());
    }
    let store = Store::open(dev.home())?;
    let job = controller::spawn(
        dev.home(),
        &store,
        format!("node-{}", now_ms()),
        vec!["node".into(), "serve".into()],
    )?;
    for _ in 0..50 {
        if available().await {
            return Ok(format!(
                "Serving as {}  ·  job {}",
                &dev.id().to_string()[..8],
                job.id
            ));
        }
        if !store.inspect(&job.id)?.active() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(80)).await;
    }
    bail!("Check sundancer job logs {} --stderr", job.id)
}

fn draft_page(draft: sundancer_runtime::draft::Draft) -> Answer {
    let interpreter = if draft.path.extension().is_some_and(|ext| ext == "sh") {
        "/bin/sh"
    } else {
        "/path/to/python3"
    };
    let mut lines = vec![
        "Saved without execution. Review the file before granting access.".into(),
        draft.path.display().to_string(),
        format!("Agent   {}   ·   {} handoffs", draft.agent, draft.handoffs),
        format!("Arguments   {}", draft.parameters.join("  ")),
        format!("Outputs   {}", draft.outputs.join("  ")),
        format!(
            "For /grant   --draft {} --interpreter {interpreter}",
            draft.id
        ),
        String::new(),
        "Model description".into(),
        draft.summary,
        String::new(),
        "Source preview".into(),
    ];
    lines.extend(draft.source.lines().map(|s| format!("  {s}")));
    Answer::Page(format!("Script draft   /   {}", draft.id), lines)
}

pub(super) async fn perform(dev: &Device, fleet: &Fleet, work: Work) -> Result<Answer> {
    match work {
        Work::Direct(req) => req.perform(dev, fleet).await,
        Work::Share(action) => super::share::perform(dev, fleet, action).await,
        Work::Run(line) => run(dev, fleet, &line).await,
        Work::Start(plan) => {
            let result = controller::start(
                dev,
                &plan.spec,
                plan.settings.clone(),
                Some(&plan),
                "matrix",
            )?;
            Ok(Answer::Started(
                plan.spec.run,
                result["job"].as_str().unwrap_or_default().into(),
            ))
        }
        Work::Serve => Ok(Answer::Message(node(dev).await?)),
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
            ensure!(result?["endpoint"] == peer, "unexpected device identity");
            Ok(Answer::Message(format!(
                "Address verified for @{}. Reconnects will use the saved route.",
                fleet.label(&peer)
            )))
        }
        Work::Join(invite, via, stop) => {
            let owner = invite.owner.clone();
            let remaining = invite.expires_ms.saturating_sub(now_ms());
            ensure!(remaining > 0, "invitation expired");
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
                _ = stop.notified() => Some("Stopped waiting. The owner may still see the request until it expires."),
                _ = tokio::time::sleep(Duration::from_millis(remaining as u64)) => Some("Invitation expired. Ask the owner for a new invitation."),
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
                Ok(_) => "Worker ready. No work authorized.".to_string(),
                Err(e) => format!("Use /node to start the worker. {e}"),
            };
            Ok(Answer::Message(format!(
                "Paired with {}. {message}",
                &owner[..8]
            )))
        }
        Work::PreviewGrant(args) => Ok(Answer::Grant(Box::new(super::grants::preview(
            dev, fleet, &args,
        )?))),
        Work::ApproveGrant(preview) => {
            let g = sundancer_runtime::Ledger::open(dev.home())?.approve_grant(dev, *preview)?;
            Ok(Answer::Message(format!(
                "Granted {} to @{}. Use /grants here to review.",
                g.id,
                fleet.label(&g.peer)
            )))
        }
        Work::RevokeGrant(id) => {
            sundancer_runtime::Ledger::open(dev.home())?.revoke(&id)?;
            Ok(Answer::Message(format!(
                "Revoked {id}. Running processes continue."
            )))
        }
        Work::Grants => {
            let (items, mut lines) = catalogue(dev, fleet, &[], None).await?;
            for c in items {
                let g = c.program;
                lines.push(format!(
                    "@{}   {} / {}   {} {}   {}",
                    c.alias,
                    g.mission,
                    g.grant,
                    g.os,
                    g.arch,
                    g.digest.chars().take(12).collect::<String>()
                ));
                lines.push(format!("     arguments  {}", json!(g.args)));
                if let Some(left) = g.remaining_runs {
                    lines.push(format!("     {left} attempts left"));
                }
            }
            Ok(Answer::Page("Approved programs".into(), lines))
        }
        Work::Refresh => {
            let v = sundancer_runtime::pilot::limits::refresh(dev.home(), &dev.id().to_string())
                .await?;
            let (mut lines, _, _) = super::usage(dev)?;
            lines.push(format!(
                "Source   {}   ·   no model call",
                v["source"].as_str().unwrap_or_default()
            ));
            Ok(Answer::Page("Usage".into(), lines))
        }
        Work::Report(run) => {
            let runs = Runs::open(dev.home())?;
            let root = runs.settings(&run)?.into;
            let report = runs.report(&run)?;
            let mut lines = vec![
                format!(
                    "{} / {} verified    {} missing or invalid    {} attempts",
                    report.verified, report.summary.tasks, report.missing, report.summary.attempts
                ),
                format!("Results   {}", root.display()),
                String::new(),
            ];
            if let Some(progress) = &report.summary.retest {
                lines.push(format!(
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
            let tag = |stage| if stage == 2 { "Retest   " } else { "" };
            if !report.comparisons.is_empty() {
                lines.push("Relative throughput   ·   complete matching groups".into());
                for pair in &report.comparisons {
                    lines.push(format!(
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
            Ok(Answer::Page(format!("Report   /   {run}"), lines))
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
            let mut lines = vec!["Use /drafts ID to review. No model call.".into()];
            for d in sundancer_runtime::draft::list(dev.home())? {
                lines.push(format!(
                    "{}   ·   {}   ·   {}",
                    d.id,
                    d.agent,
                    d.path.display()
                ));
            }
            if lines.len() == 1 {
                lines.push("No drafts yet. Use /draft sh or /draft python and a goal.".into());
            }
            Ok(Answer::Page("Local drafts".into(), lines))
        }
        Work::Analyze(run, question, agents, prior) => {
            let results = Runs::open(dev.home())?.settings(&run)?.into;
            let decision = analysis::analyze_with(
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
            )
            .await?;
            let answer = &decision["output"];
            let mut lines = vec![answer["summary"].as_str().unwrap_or_default().to_owned()];
            if let Some(steps) = decision["steps"].as_array() {
                lines.push(String::new());
                for step in steps {
                    let agent = super::agent_label(step["agent"].as_str().unwrap_or_default());
                    let status = step["status"].as_str().unwrap_or_default();
                    lines.push(format!("{agent}  ·  {status}"));
                }
            }
            if let Some(skipped) = decision["skipped"].as_array() {
                lines.extend(
                    skipped
                        .iter()
                        .filter_map(|s| s.as_str())
                        .map(|s| format!("Skipped   {s}")),
                );
            }
            for group in ["findings", "next_steps"] {
                if let Some(items) = answer[group].as_array() {
                    lines.push(String::new());
                    lines.extend(
                        items
                            .iter()
                            .filter_map(|i| i.as_str())
                            .map(|s| format!("· {s}")),
                    );
                }
            }
            Ok(Answer::Page(
                format!(
                    "Analysis   /   {}   ·   {} handoffs",
                    super::agent_label(decision["agent"].as_str().unwrap_or_default()),
                    decision["handoffs"]
                ),
                lines,
            ))
        }
        Work::Goal(goal, agents) => {
            let selected = goal
                .split_whitespace()
                .filter(|s| {
                    s.starts_with('@')
                        && !matches!(*s, "@claude" | "@codex")
                        && !s.starts_with("@mission-")
                })
                .map(|name| fleet.resolve(name))
                .collect::<Result<Vec<_>>>()?;
            let mut missions = goal
                .split_whitespace()
                .filter_map(|s| s.strip_prefix("@mission-"));
            let mission = missions.next();
            ensure!(missions.next().is_none(), "select one mission per plan");
            let (grants, mut notes) = catalogue(dev, fleet, &selected, mission).await?;
            if grants.is_empty() && agents.iter().all(|a| !a.contains('@')) {
                return super::share::design_goal(dev, fleet, goal, agents).await;
            }
            ensure!(
                selected.is_empty() || notes.is_empty(),
                "{}. Use /design for a new script.",
                notes.join(", ")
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
            let plural = if count == 1 { "" } else { "s" };
            notes.insert(0, format!(
                "Planner   {agent}   ·   {count} handoff{plural}   ·   /usage for recorded tokens"
            ));
            notes.extend(
                planner
                    .skipped
                    .into_iter()
                    .map(|s| format!("Skipped   {s}")),
            );
            Ok(Answer::Plan(Box::new(plan), notes))
        }
    }
}
