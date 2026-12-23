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

pub(super) async fn current(dev: &Device, project: &Path) -> Result<Value> {
    let Some(mut rec) = History::open(dev, project)?.load(dev)? else {
        return Ok(json!({"state":"idle","next":"sundancer ci --preview"}));
    };
    if let Some(run) = &rec.run {
        return report::read(dev, &rec, run);
    }
    pending_status(dev, &mut rec).await
}

pub(super) async fn pending_status(dev: &Device, rec: &mut Record) -> Result<Value> {
    Ok(approvals(dev, rec, None).await?.summary)
}

pub(super) async fn status(dev: &Device, project: &Path, machine: bool) -> Result<()> {
    let result = current(dev, project).await?;
    view::print(machine, &result)?;
    ensure!(result["state"] != "blocked", "CI approval blocked");
    ensure!(
        result["terminal"] != true || result["state"] == "succeeded",
        "CI did not pass, inspect the worker results"
    );
    Ok(())
}

enum Selection {
    Approved(Box<Record>, String),
    Preview(Value),
}

pub(super) enum Outcome {
    Preview(Value),
    Waiting(Value),
    Launched(Box<Record>),
}

impl Command {
    fn select(
        &self,
        dev: &Device,
        h: &History,
        previous: Option<Record>,
        machine: bool,
    ) -> Result<Selection> {
        let config = Config::load(&self.project)?;
        let (source, capture) = ci::capture_project(
            dev,
            &self.project,
            &config.files,
            &config.test,
            config.dependencies.as_ref(),
        )?;
        let mut new = Record::prepare(dev, h, config, &source, &self.on, None)?;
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
            return Ok(Selection::Approved(Box::new(old.clone()), token.clone()));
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
            body["capture"] = json!(capture);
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
                return Ok(Selection::Preview(body));
            }
            confirm(
                machine,
                self.confirm.as_deref(),
                &body,
                "Share these files with the listed workers, approve any local stage and request one run?",
            )?;
        }
        if let Some(old) = reusable {
            return Ok(Selection::Approved(Box::new(old.clone()), token));
        }
        if let Some(old) = previous {
            for t in old.targets {
                t.request.close_source(dev)?;
            }
        }
        new.confirmation = token.clone();
        h.save(&new)?;
        Ok(Selection::Approved(Box::new(new), token))
    }

    pub(super) async fn run(&self, dev: &Device, machine: bool, resume: bool) -> Result<()> {
        match self.drive(dev, machine, resume).await? {
            Outcome::Preview(body) => view::print(machine, &body),
            Outcome::Waiting(body) => {
                view::print(machine, &body)?;
                bail!("CI has not started, check worker decisions and routes")
            }
            Outcome::Launched(rec) => report::show(dev, &rec, machine, !self.detach).await,
        }
    }

    pub(super) async fn drive(&self, dev: &Device, machine: bool, resume: bool) -> Result<Outcome> {
        let history = History::open(dev, &self.project)?;
        let guard = history.lock()?;
        let old = history.load(dev)?;
        let (rec, token) = if resume {
            let rec = old.context("no saved CI request")?;
            if self.preview || self.confirm.is_some() {
                rec.check_members(dev)?;
                let snapshot = rec.policy.verify(dev)?;
                let token = rec.token(Some(&rec), "continue")?;
                if self.preview {
                    let mut body = view::scope(&rec.policy, &snapshot)?;
                    body["state"] = json!("preview");
                    body["action"] = json!("resume");
                    body["id"] = json!(rec.id);
                    body["pipeline"] = json!(rec.run.as_ref().map(|r| &r.id));
                    body["targets"]=json!(rec.targets.iter().map(|t|json!({"alias":t.alias,"device":t.request.worker,"membership":t.request.worker_rev})).collect::<Vec<_>>());
                    body["confirmation"] = json!(token);
                    body["checks"] = json!(rec.config.checks);
                    body["min_passed"] = json!(rec.config.min_passed);
                    return Ok(Outcome::Preview(body));
                }
                ensure!(
                    self.confirm.as_ref() == Some(&token),
                    "CI request changed. Review again"
                );
            }
            let token = rec.confirmation.clone();
            (Box::new(rec), token)
        } else {
            match self.select(dev, &history, old, machine)? {
                Selection::Approved(rec, token) => (rec, token),
                Selection::Preview(body) => return Ok(Outcome::Preview(body)),
            }
        };
        let result = launch(dev, &history, rec, token, resume, self.wait).await;
        drop(guard);
        result
    }
}

/// The caller owns the history writer lock and has checked the user's
/// decision. Record a single stable pipeline ID before attempting launch.
pub(super) async fn launch(
    dev: &Device,
    history: &History,
    mut rec: Box<Record>,
    token: String,
    resume: bool,
    wait: bool,
) -> Result<Outcome> {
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
            let obs = approvals(dev, &mut rec, Some(history)).await?;
            if obs.systems.len() == rec.targets.len() {
                break obs.systems;
            }
            if obs.blocked || !wait || rec.targets.iter().any(|t| t.request.expires_ms <= now_ms())
            {
                return Ok(Outcome::Waiting(obs.summary));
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
    Ok(Outcome::Launched(rec))
}
