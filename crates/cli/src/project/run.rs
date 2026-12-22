use super::*;
use history::Run;

async fn check(dev: &Device, o: &Offer, delivered: bool, send: bool) -> Result<ci::Decision> {
    if !send || delivered {
        return ci::status(dev, o).await;
    }
    if o.expires_ms <= now_ms() {
        return ci::status(dev, o).await;
    }
    o.share_source(dev)?;
    let d = ci::offer(dev, o).await?;
    if o.worker == o.controller && d.state == State::Pending {
        let review = ci::review(dev, &o.id, Dial::default()).await?;
        return ci::approve(dev, review, &o.confirmation()?);
    }
    Ok(d)
}

struct Observed {
    summary: Value,
    systems: Vec<(String, String)>,
    blocked: bool,
}

async fn approvals(dev: &Device, rec: &mut Record, history: Option<&History>) -> Result<Observed> {
    let mut workers = Vec::new();
    let mut systems = Vec::new();
    let mut blocked = false;
    let mut changed = false;
    for t in &mut rec.targets {
        let o = &t.request;
        let mut row = json!({"device":o.worker,"alias":t.alias});
        match check(dev, o, t.delivered, history.is_some()).await {
            Ok(d) => {
                if history.is_some() {
                    if d.state != State::Pending {
                        o.close_source(dev)?;
                    }
                    changed |= !t.delivered;
                    t.delivered = true;
                }
                row["state"] = json!(d.state);
                if let Some(info) = d.program {
                    row["remaining_runs"] = json!(info.remaining_runs);
                    if d.state == State::Approved {
                        systems.push((info.os, info.arch));
                    }
                }
                blocked |= !matches!(d.state, State::Approved | State::Pending);
            }
            Err(e) => {
                let expired = o.expires_ms <= now_ms() && !t.delivered;
                blocked |= expired;
                row["state"] = json!(if expired { "expired" } else { "unavailable" });
                row["reason"] = json!(format!("{e:#}"));
            }
        }
        workers.push(row);
    }
    if changed && let Some(h) = history {
        h.save(rec)?;
    }
    let (state, next) = if blocked {
        ("blocked","Review the worker decisions and run sundancer ci --renew --preview with the original targets".into())
    } else if systems.len() == rec.targets.len() {
        ("ready", "sundancer ci resume".into())
    } else {
        (
            "pending",
            format!(
                "On each pending worker run sundancer ci review {0} and sundancer ci approve {0}. Restore unavailable routes, then run sundancer ci resume here.",
                rec.id
            ),
        )
    };
    Ok(Observed {
        summary: json!({"state":state,"workers":workers,"next":next,"id":rec.id,"snapshot":rec.policy.snapshot}),
        systems,
        blocked,
    })
}

pub(super) async fn status(dev: &Device, project: &Path, machine: bool) -> Result<()> {
    let Some(mut rec) = History::open(dev, project)?.load(dev)? else {
        return view::print(
            machine,
            &json!({"state":"idle","next":"sundancer ci --preview"}),
        );
    };
    if rec.run.is_some() {
        return report::show(dev, &rec, machine, false).await;
    }
    let observation = approvals(dev, &mut rec, None).await?;
    view::print(machine, &observation.summary)?;
    ensure!(!observation.blocked, "CI approval blocked");
    Ok(())
}

impl Command {
    fn select(
        &self,
        dev: &Device,
        h: &History,
        previous: Option<Record>,
        machine: bool,
    ) -> Result<Option<(Record, String)>> {
        let config = Config::load(&self.project)?;
        let source = ci::capture(dev, &self.project, &config.files, &config.test)?;
        let mut new = Record::prepare(dev, h, config, &source, &self.on)?;
        let prior = previous.as_ref();
        let same = prior.filter(|p| p.revision == new.revision);
        // Replaying an accepted confirmation always reconciles the saved ID.
        if let Some(old) = same
            && let Some(token) = &self.confirm
            && token
                == old
                    .run
                    .as_ref()
                    .map_or(&old.confirmation, |run| &run.confirmation)
        {
            return Ok(Some((old.clone(), token.clone())));
        }
        let reusable = same.filter(|_| !self.renew);
        let mut operation = if self.renew {
            "renew"
        } else if reusable.is_some() {
            "rerun"
        } else {
            "authorize"
        };
        if let Some(old) = prior
            && let Some(run) = &old.run
        {
            let phase = Pipelines::open(dev.home())?
                .lookup(&run.id)?
                .map(|p| p.state);
            if !phase.is_some_and(Phase::terminal) {
                ensure!(
                    reusable.is_some(),
                    "previous CI run unfinished, use sundancer ci status or resume"
                );
                operation = "resume";
            } else if phase == Some(Phase::NeedsReview) && reusable.is_some() {
                bail!(
                    "inspect the previous CI result before requesting a fresh approval with --renew"
                );
            }
        }
        let token = if let Some(p) = reusable
            && (p.run.is_none() || operation == "resume")
        {
            operation = "resume";
            p.run
                .as_ref()
                .map_or_else(|| p.confirmation.clone(), |r| r.confirmation.clone())
        } else {
            new.token(prior, operation)?
        };
        if self.preview || reusable.is_none() || self.confirm.is_some() {
            let mut body = view::scope(&new.policy, &source)?;
            body["state"] = json!("preview");
            body["action"] = json!(operation);
            body["confirmation"] = json!(token);
            body["controller"] = json!(dev.id().to_string());
            body["targets"]=json!(new.targets.iter().map(|t|json!({"alias":t.alias,"device":t.request.worker,"membership":t.request.worker_rev})).collect::<Vec<_>>());
            body["checks"] = json!(new.config.checks);
            body["min_passed"] = json!(new.config.min_passed);
            body["parallelism"] = json!(new.config.parallelism);
            body["next"] = json!(
                "Repeat this command without --preview and add --confirm followed by the confirmation digest"
            );
            if self.preview {
                view::print(machine, &body)?;
                return Ok(None);
            }
            confirm(
                machine,
                self.confirm.as_deref(),
                &body,
                "Share these files with the listed workers, approve any local stage and request one run?",
            )?;
        }
        if let Some(old) = reusable {
            return Ok(Some((old.clone(), token)));
        }
        if let Some(old) = previous {
            for t in old.targets {
                t.request.close_source(dev)?;
            }
        }
        new.confirmation = token.clone();
        h.save(&new)?;
        Ok(Some((new, token)))
    }

    pub(super) async fn run(&self, dev: &Device, machine: bool, resume: bool) -> Result<()> {
        let history = History::open(dev, &self.project)?;
        let guard = history.lock()?;
        let old = history.load(dev)?;
        let (mut rec, token) = if resume {
            let rec = old.context("no saved CI request")?;
            let token = rec.confirmation.clone();
            (rec, token)
        } else {
            let Some(selection) = self.select(dev, &history, old, machine)? else {
                return Ok(());
            };
            selection
        };
        if let Some(run) = &rec.run
            && (resume || token == run.confirmation)
        {
            let db = Pipelines::open(dev.home())?;
            let plan = rec.spec(run);
            let current = db.lookup(&run.id)?;
            if !current.as_ref().is_some_and(|p| p.state.terminal()) {
                rec.check_members(dev)?;
                node::ensure_running(dev).await?;
                pipeline::start(dev, plan, false).await?;
            }
        } else {
            rec.check_members(dev)?;
            rec.policy.verify(dev)?;
            node::ensure_running(dev).await?;
            let mut notified = false;
            let systems = loop {
                let obs = approvals(dev, &mut rec, Some(&history)).await?;
                if obs.systems.len() == rec.targets.len() {
                    break obs.systems;
                }
                if obs.blocked
                    || !self.wait
                    || rec.targets.iter().any(|t| t.request.expires_ms <= now_ms())
                {
                    view::print(machine, &obs.summary)?;
                    bail!("CI has not started, check worker decisions and routes")
                }
                if !notified {
                    output::diagnostic(
                        "Waiting for CI approval.",
                        obs.summary["next"].as_str().unwrap_or_default(),
                        output::WARN,
                    );
                    notified = true;
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            };
            let run = Run::new(token, systems);
            let plan = pipeline::prepare(dev, rec.spec(&run), false).await?;
            rec.run = Some(run);
            // On interruption the same plan ID is recovered by ci resume.
            history.save(&rec)?;
            plan.launch(dev)?;
        }
        drop(guard);
        report::show(dev, &rec, machine, !self.detach).await
    }
}
