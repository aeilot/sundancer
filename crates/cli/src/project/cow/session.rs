//! One independent CI history for each edit, conflict assignment or test.
//! A prepared workspace is inert until its exact review is accepted.
use super::*;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use sundancer_runtime::approvals::{self, Action as Review};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Role {
    Edit,
    Test {
        parent: String,
        pin: String,
    },
    Resolver {
        parent: String,
        path: String,
        pin: String,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Previous {
    pub workspace: String,
    pub anchor: Versions,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct GitBase {
    pub base: String,
    pub timestamp: i64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Origin {
    pub root: PathBuf,
    pub key: String,
    pub config: Config,
    pub baseline: String,
    pub edit: Vec<String>,
    pub mode: Mode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<GitBase>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub use_delegation: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<Previous>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<String>,
    /// The one command Claude Code may run without asking. Frozen here so an
    /// earlier record never claims more than its snapshot grants.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test: Option<String>,
    /// One client, goal and conversation per worker. Absent in older records.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assignments: Vec<Assignment>,
    /// The latest conversation on every device of earlier rounds, including
    /// devices that this round does not use.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub conversations: BTreeMap<String, Thread>,
    pub role: Role,
}

impl Origin {
    pub fn assignment(&self, device: &str) -> Option<&Assignment> {
        self.assignments.iter().find(|a| a.device == device)
    }

    pub fn check_root(&self, dev: &Device) -> Result<()> {
        ensure!(
            History::open(dev, &self.root)?.key()? == self.key,
            "original worktree was moved or replaced"
        );
        Ok(())
    }

    pub fn is_test(&self) -> bool {
        matches!(self.role, Role::Test { .. })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Resolution {
    pub pin: String,
    pub source: String,
    pub version: Option<TextFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Session {
    pub id: String,
    pub origin: Origin,
    pub accepted: bool,
    pub resolutions: BTreeMap<String, Resolution>,
    pub test: Option<String>,
    pub applied: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied_history: Option<Value>,
}

fn directory(dev: &Device, id: &str, create: bool) -> Result<PathBuf> {
    let key = id
        .strip_prefix("cw-")
        .context("expected a cw- workspace ID")?;
    ensure!(
        key.len() == 32 && key.bytes().all(|c| c.is_ascii_hexdigit()),
        "invalid workspace ID"
    );
    let mut dir = dev.home().to_owned();
    for part in ["runtime", "cow", id] {
        dir.push(part);
        if create && let Err(e) = fs::DirBuilder::new().mode(0o700).create(&dir) {
            ensure!(
                part != id && e.kind() == io::ErrorKind::AlreadyExists,
                "cannot create private workspace directory: {e}"
            );
        }
        let meta = fs::symlink_metadata(&dir).context("workspace does not exist")?;
        let mask = if part == "runtime" { 0o022 } else { 0o077 };
        ensure!(
            meta.is_dir()
                && meta.uid() == fs::metadata(dev.home())?.uid()
                && meta.permissions().mode() & mask == 0,
            "expected a private workspace directory"
        );
    }
    Ok(dir)
}

pub(super) fn save_private<T: Serialize>(dir: &Path, name: &str, value: &T) -> Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut file, value)?;
    file.as_file().sync_all()?;
    file.persist(dir.join(name))?;
    File::open(dir)?.sync_all()?;
    Ok(())
}

pub(super) struct Saved {
    pub session: Session,
    pub rec: Record,
    pub dir: PathBuf,
    pub history: History,
    _lock: Option<File>,
}

impl Saved {
    pub fn create(
        dev: &Device,
        origin: Origin,
        config: Config,
        source: &Snapshot,
        on: &[String],
        assign: Option<history::Assign<'_>>,
    ) -> Result<Self> {
        config.validate()?;
        let id = format!("cw-{}", uuid::Uuid::new_v4().simple());
        let dir = directory(dev, &id, true)?;
        let history = History::workspace(dir.clone(), !origin.is_test());
        let mut rec = Record::prepare(dev, &history, config, source, on, assign)?;
        let session = Session {
            id,
            origin,
            accepted: false,
            resolutions: BTreeMap::new(),
            test: None,
            applied: None,
            applied_history: None,
        };
        rec.confirmation = session.confirmation(&rec)?;
        history.save(&rec)?;
        let result = Saved {
            session,
            rec,
            dir,
            history,
            _lock: None,
        };
        result.save()?;
        Ok(result)
    }

    pub fn open(dev: &Device, id: &str, write: bool) -> Result<Self> {
        let dir = directory(dev, id, false)?;
        let lock = if write {
            Some(History::workspace(dir.clone(), false).lock()?)
        } else {
            None
        };
        let mut bytes = Vec::new();
        Ledger::open_artifact(&dir.join("session.json"))?
            .take(8 * 1024 * 1024)
            .read_to_end(&mut bytes)?;
        let session: Session = wire::decode(&bytes).context("invalid workspace state")?;
        let history = History::workspace(dir.clone(), !session.origin.is_test());
        let rec = history.load(dev)?.context("missing workspace history")?;
        ensure!(
            session.id == id && session.confirmation(&rec)? == rec.confirmation,
            "workspace review changed"
        );
        Ok(Self {
            session,
            rec,
            dir,
            history,
            _lock: lock,
        })
    }

    pub fn save(&self) -> Result<()> {
        save_private(&self.dir, "session.json", &self.session)
    }

    pub fn annotate(&self, mut body: Value) -> Value {
        body["workspace"] = json!(self.session.id);
        body["role"] = json!(self.session.origin.role);
        body["request"] = json!(self.rec.id);
        body["baseline"] = json!(self.session.origin.baseline);
        body["mode"] = json!(self.session.origin.mode);
        body["use_delegation"] = json!(self.session.origin.use_delegation);
        body["edit"] = json!(self.session.origin.edit);
        body["root"] = json!(self.session.origin.root);
        if let Some(git) = &self.session.origin.git {
            body["git_workspace"] =
                json!({"base":git.base,"directory":self.dir.join("history.git")});
            if let Some(history) = &self.session.applied_history {
                body["git_history"] = history.clone();
            }
        }
        if !self.session.origin.assignments.is_empty() {
            body["assignments"] = json!(self.session.origin.assignments);
        }
        if let Some(previous) = &self.session.origin.previous {
            body["previous"] = json!(previous.workspace);
        }
        body
    }

    /// What Claude Code may execute without a person present to approve it.
    fn test_access(&self) -> Option<String> {
        let origin = &self.session.origin;
        let command = |argv: &[String]| argv.iter().any(|a| a == "claude");
        let claude = origin.assignments.iter().any(|a| a.agent == "claude")
            || (origin.goal.is_some()
                && matches!(&self.rec.config.test, Suite::Command(argv) if command(argv)));
        if !claude || !matches!(origin.role, Role::Edit) {
            return None;
        }
        Some(match &origin.test {
            Some(test) => format!(
                "Claude Code may run exactly this command: {test}. It has the worker account's permissions and runs any project code the agent has edited. Other commands follow that device's own Claude Code settings."
            ),
            None => "Claude Code is not given permission to run this project's test command. Use cow test to check the result.".into(),
        })
    }

    pub fn preview(&self, dev: &Device) -> Result<Value> {
        let source = self.rec.policy.verify(dev)?;
        let mut body = view::scope(&self.rec.policy, &source)?;
        let id = &self.session.id;
        body["state"] = json!("preview");
        body["confirmation"] = json!(self.rec.confirmation);
        body["targets"] = json!(self.rec.targets.iter().map(|target| json!({
            "alias":target.alias, "device":target.request.worker, "membership":target.request.worker_rev,
            "argv":target.request.policy.args(), "snapshot":target.request.policy.snapshot,
            "session":target.request.policy.session
        })).collect::<Vec<_>>());
        body["checks"] = json!(self.rec.config.checks);
        if let Some(goal) = &self.session.origin.goal {
            body["goal"] = json!(goal);
        }
        body["min_passed"] = json!(self.rec.config.min_passed);
        body["parallelism"] = json!(self.rec.config.parallelism);
        body["expires_ms"] = json!(self.rec.targets[0].request.expires_ms);
        if self.session.origin.mode == Mode::Agents && !self.session.origin.is_test() {
            body["agent_warning"] = json!(
                "One agent process per worker. Each may share the approved inputs with its provider and spend model quota. Review provider settings first."
            );
            if let Some(text) = self.test_access() {
                body["test_access"] = json!(text);
            }
            if self.rec.assigned() {
                body["message_scope"] = json!(self.message_scope());
            }
        }
        body["next"] = json!(format!(
            "sundancer cow start {id} --confirm {}",
            self.rec.confirmation
        ));
        Ok(self.annotate(body))
    }

    pub fn status_body(&self, mut status: Value) -> Value {
        let id = &self.session.id;
        let next = if self.session.applied.is_some() {
            "Review the worktree. The index and commits were left alone.".to_owned()
        } else if status["state"] == "succeeded" {
            match &self.session.origin.role {
                Role::Edit => format!("sundancer cow diff {id}"),
                Role::Test { parent, .. } => format!("sundancer cow apply {parent}"),
                Role::Resolver { parent, path, .. } => {
                    format!("sundancer cow resolve {parent} {path} --delegate {id}")
                }
            }
        } else if status["terminal"] == true || status["state"] == "blocked" {
            "Inspect the worker reports. No changes have been applied.".to_owned()
        } else if status["controller_active"] == true {
            format!("sundancer cow status {id}")
        } else {
            if status["state"] == "pending" {
                status["approval"] = json!(format!(
                    "sundancer ci review {} on each pending worker or use a delegated reviewer",
                    self.rec.id
                ));
            }
            format!("sundancer cow resume {id}")
        };
        status["next"] = json!(next);
        status["applied"] = json!(self.session.applied);
        status["test"] = json!(self.session.test);
        self.annotate(status)
    }

    pub async fn status(&mut self, dev: &Device) -> Result<Value> {
        if !self.session.accepted {
            return self.preview(dev);
        }
        let body = match &self.rec.run {
            Some(run) => report::read(dev, &self.rec, run)?,
            None => run::pending_status(dev, &mut self.rec).await?,
        };
        let mut body = self.status_body(body);
        self.sessions(dev, &mut body).await?;
        Ok(body)
    }

    pub async fn start(mut self, dev: &Device, token: Option<&str>) -> Result<Value> {
        if let Some(token) = token {
            ensure!(
                token == self.rec.confirmation,
                "workspace approval does not match"
            );
            if !self.session.accepted {
                self.rec.check_members(dev)?;
                self.rec.policy.verify(dev)?;
                for target in &self.rec.targets {
                    target.request.policy.verify(dev)?;
                }
                ensure!(
                    self.rec
                        .targets
                        .iter()
                        .all(|t| t.request.expires_ms > now_ms()),
                    "review expired"
                );
                self.preflight(dev, true).await?;
                self.session.accepted = true;
                self.save()?;
            }
        }
        ensure!(
            self.session.accepted,
            "review this workspace and use cow start before resuming"
        );
        if self.rec.run.is_none() {
            self.preflight(dev, false).await?;
        }
        let mut result = self.launch(dev).await?;
        let mut decisions = BTreeMap::new();
        if self.session.origin.use_delegation
            && let run::Outcome::Waiting(body) = &result
            && body["state"] == "pending"
        {
            for (index, target) in self.rec.targets.iter().enumerate() {
                let offer = &target.request;
                if offer.worker == offer.controller || body["workers"][index]["state"] != "pending"
                {
                    continue;
                }
                let manifest = json!(offer.policy.verify(dev)?.manifest()?);
                let decision = match review_exact(dev, offer, &manifest).await {
                    Ok(()) => "approved".to_owned(),
                    Err(error) => format!("needs worker review: {error:#}"),
                };
                decisions.insert(target.alias.clone(), decision);
            }
            if !decisions.is_empty() {
                self.rec = self
                    .history
                    .load(dev)?
                    .context("missing workspace history")?;
                result = self.launch(dev).await?;
            }
        }
        let mut body = match result {
            run::Outcome::Launched(rec) => {
                self.rec = *rec;
                self.status(dev).await?
            }
            run::Outcome::Waiting(body) => self.status_body(body),
            run::Outcome::Preview(_) => unreachable!(),
        };
        if !decisions.is_empty() {
            body["delegated_reviews"] = json!(decisions);
        }
        Ok(body)
    }

    async fn launch(&self, dev: &Device) -> Result<run::Outcome> {
        run::launch(
            dev,
            &self.history,
            Box::new(self.rec.clone()),
            self.rec.confirmation.clone(),
            true,
            false,
        )
        .await
    }

    pub fn verified(&self, dev: &Device) -> Result<Value> {
        ensure!(self.session.accepted, "workspace is not approved");
        self.rec.check_members(dev)?;
        let run = self.rec.run.as_ref().context("workspace has not started")?;
        let report = report::read(dev, &self.rec, run)?;
        ensure!(
            report["state"] == "succeeded"
                && report["terminal"] == true
                && report["workers"]
                    .as_array()
                    .is_some_and(|rows| rows.len() == self.rec.targets.len()
                        && rows.iter().all(|w| w["verified"] == true)),
            "all workers must succeed with verified receipts, inspect cow status {}",
            self.session.id
        );
        Ok(report)
    }
}

// Only approve the exact per-worker request the operator just confirmed.
// Showing and approving independently recheck the worker's delegation.
async fn review_exact(dev: &Device, offer: &Offer, manifest: &Value) -> Result<()> {
    let call = |action| approvals::remote(dev, &offer.worker, Dial::default(), action);
    let review = call(Review::Show {
        id: offer.id.clone(),
        file: None,
    })
    .await?;
    ensure!(
        review["kind"] == "ci"
            && review["id"] == offer.id
            && review["offer"] == json!(offer)
            && &review["manifest"] == manifest
            && review["argv"] == json!(offer.policy.args())
            && review["interpreter"] == "/bin/sh"
            && review["delegation"].is_string(),
        "review differs from the approved workspace"
    );
    let confirmation = review["confirmation"]
        .as_str()
        .context("missing worker confirmation")?
        .to_owned();
    let result = call(Review::Approve {
        id: offer.id.clone(),
        confirmation,
    })
    .await?;
    ensure!(
        result["state"] == "approved"
            && result["id"] == offer.id
            && result["confirmation"] == review["confirmation"],
        "worker decision could not be confirmed"
    );
    Ok(())
}

impl Session {
    fn confirmation(&self, rec: &Record) -> Result<String> {
        fingerprint(&(
            "sundancer/cow/approve/1",
            &self.id,
            &self.origin,
            &rec.id,
            &rec.revision,
            rec.targets.iter().map(|t| &t.request).collect::<Vec<_>>(),
        ))
    }
}
