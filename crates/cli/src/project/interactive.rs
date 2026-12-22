//! Return structured results to the TUI without spawning a second CLI or
//! writing to the terminal. A confirmation reopens the same physical root
//! and passes through the same review validation as the command line.
use super::*;
use sundancer_runtime::conversation::Workspace;

/// Project checks are stronger than the pipeline's process and byte checks.
/// A saved CI report can fail after an otherwise successful script exit.
pub(crate) async fn overview(dev: &Device, workspace: &Workspace) -> Result<Value> {
    let saved = dev
        .home()
        .join("runtime/projects")
        .join(workspace.identity())
        .join("current.json");
    if !saved.try_exists()? {
        return Ok(Value::Null);
    }
    let history = History::open(dev, workspace.path())?;
    ensure!(history.key()? == workspace.identity(), "worktree changed");
    let Some(mut rec) = history.load(dev)? else {
        return Ok(Value::Null);
    };
    if let Some(run) = &rec.run {
        let status = report::read(dev, &rec, run).unwrap_or_else(|_| {
            json!({
                "pipeline":run.id, "id":rec.id, "state":"needs_review"
            })
        });
        return Ok(status);
    }
    // This only polls existing requests. Offline workers cannot hold the
    // overview open, send a fresh offer, grant permission or start work.
    let status =
        tokio::time::timeout(Duration::from_secs(4), run::pending_status(dev, &mut rec)).await;
    Ok(status
        .ok()
        .and_then(Result::ok)
        .unwrap_or_else(|| json!({"id":rec.id, "state":"unavailable"})))
}

#[derive(Clone)]
pub(crate) enum Request {
    Start {
        on: Vec<String>,
        renew: bool,
        resume: bool,
    },
    Status,
    Review {
        id: String,
        file: Option<String>,
        approve: bool,
    },
    Decline(String),
}

impl Request {
    pub(crate) async fn execute(
        &self,
        dev: &Device,
        workspace: &Workspace,
        token: Option<String>,
    ) -> Result<Value> {
        match self {
            Self::Review { id, file, approve } => {
                let (review, body) = inspect(dev, id, Dial::default(), file.clone()).await?;
                if let Some(stamp) = token {
                    ensure!(*approve && file.is_none(), "choose an explicit CI approval");
                    return Ok(json!(ci::approve(dev, review, &stamp)?));
                }
                Ok(body)
            }
            Self::Decline(id) => {
                let offer = ci::pending(dev)?
                    .into_iter()
                    .find(|o| &o.id == id)
                    .context("unknown CI request")?;
                let stamp = offer.confirmation()?;
                if let Some(expected) = token {
                    ensure!(expected == stamp, "CI request changed. Review again");
                    ci::decline(dev, id)?;
                    return Ok(json!({"state":"declined","id":id}));
                }
                Ok(
                    json!({"state":"review","id":id,"controller":offer.controller,"confirmation":stamp}),
                )
            }
            Self::Status | Self::Start { .. } => {
                let project = workspace.path().to_owned();
                ensure!(
                    History::open(dev, &project)?.key()? == workspace.identity(),
                    "worktree changed. Open it again"
                );
                let Self::Start { on, renew, resume } = self else {
                    return run::current(dev, &project).await;
                };
                let cmd = Command {
                    project,
                    json: true,
                    on: on.clone(),
                    renew: *renew,
                    preview: token.is_none(),
                    confirm: token,
                    wait: false,
                    detach: true,
                    action: None,
                };
                match cmd.drive(dev, true, *resume).await? {
                    run::Outcome::Preview(body) | run::Outcome::Waiting(body) => Ok(body),
                    run::Outcome::Launched(rec) => {
                        report::read(dev, &rec, rec.run.as_ref().context("no CI run")?)
                    }
                }
            }
        }
    }
}
