use super::*;
use serde::{Deserialize, Serialize};
use std::{fs::File, io::Read};
use sundancer_runtime::{Ledger, valid_id};
use uuid::Uuid;

pub(super) struct History {
    dir: PathBuf,
    // Each editing worker receives its own fixed alias in the reviewed
    // command. Ordinary project runs continue to use one identical argv.
    worker_arg: bool,
}

impl History {
    pub fn open(dev: &Device, project: &Path) -> Result<Self> {
        Ok(Self {
            dir: ci::state_dir(dev, project)?,
            worker_arg: false,
        })
    }

    pub(super) fn workspace(dir: PathBuf, worker_arg: bool) -> Self {
        Self { dir, worker_arg }
    }

    fn destination(&self, policy: &Policy, alias: &str) -> Result<Policy> {
        let mut dest = policy.clone();
        if self.worker_arg {
            let Suite::Command(argv) = &mut dest.test else {
                bail!("editing workers require a fixed command")
            };
            argv.push(alias.into());
            dest.validate()?;
        }
        Ok(dest)
    }

    /// The only fields an assignment may vary between workers are its own
    /// snapshot and its own conversation. Everything else stays shared.
    fn bound(&self, policy: &Policy, target: &Destination) -> Result<Policy> {
        let mut dest = self.destination(policy, &target.alias)?;
        let actual = &target.request.policy;
        if actual.session.is_some() {
            ensure!(self.worker_arg, "only editing workers take assignments");
            dest.snapshot.clone_from(&actual.snapshot);
            dest.session.clone_from(&actual.session);
            dest.validate()?;
        }
        Ok(dest)
    }

    pub fn lock(&self) -> Result<File> {
        let path = self.dir.join("writer.lock");
        let file = match File::create_new(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ledger::open_artifact(&path)?,
            Err(e) => return Err(e.into()),
        };
        file.try_lock()
            .context("a CI operation is already active, use sundancer ci status")?;
        Ok(file)
    }

    pub(super) fn key(&self) -> Result<&str> {
        self.dir
            .file_name()
            .and_then(|s| s.to_str())
            .context("invalid project key")
    }

    pub fn load(&self, dev: &Device) -> Result<Option<Record>> {
        let file = match Ledger::open_artifact(&self.dir.join("current.json")) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let mut bytes = Vec::new();
        file.take(1024 * 1024 + 1).read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= 1024 * 1024, "invalid CI record");
        let rec: Record = wire::decode(&bytes).context("invalid private CI history")?;
        rec.validate(self, dev)?;
        Ok(Some(rec))
    }

    pub fn save(&self, rec: &Record) -> Result<()> {
        let bytes = serde_json::to_vec(rec)?;
        ensure!(bytes.len() <= 1024 * 1024, "CI request too large");
        let mut temp = tempfile::NamedTempFile::new_in(&self.dir)?;
        temp.write_all(&bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(self.dir.join("current.json"))?;
        File::open(&self.dir)?.sync_all()?;
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Destination {
    pub alias: String,
    pub request: Offer,
    pub delivered: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Run {
    pub id: String,
    pub confirmation: String,
    pub systems: Vec<(String, String)>,
}

impl Run {
    pub fn new(confirmation: String, systems: Vec<(String, String)>) -> Self {
        Self {
            id: format!("ci-{}", Uuid::new_v4().simple()),
            confirmation,
            systems,
        }
    }
}

/// One current revision per physical worktree. Completed attempts and
/// earlier graphs remain available in the ordinary pipeline database.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Record {
    version: u8,
    pub id: String,
    pub revision: String,
    pub confirmation: String,
    pub config: Config,
    pub policy: Policy,
    pub targets: Vec<Destination>,
    pub run: Option<Run>,
}

/// Gives one worker its private instructions, by device ID and alias.
pub(super) type Assign<'a> = &'a dyn Fn(&str, &str, Policy) -> Result<Policy>;

impl Record {
    pub fn prepare(
        dev: &Device,
        history: &History,
        config: Config,
        source: &Snapshot,
        on: &[String],
        assign: Option<Assign<'_>>,
    ) -> Result<Self> {
        let fleet = Fleet::read(dev)?;
        let defaults = if on.is_empty() {
            registry::selectors(dev, history.key()?)?
        } else {
            None
        };
        let selectors = if on.is_empty() {
            defaults.as_deref().unwrap_or(&config.on)
        } else {
            on
        };
        let ids = fleet.select(&selectors.iter().map(String::as_str).collect::<Vec<_>>())?;
        ensure!((1..=32).contains(&ids.len()), "choose 1 to 32 workers");
        let controller = dev.id().to_string();
        let controller_rev = dev.member(&controller)?;
        let id = format!("ci-{}", Uuid::new_v4().simple());
        let policy = config.policy(source.id.clone());
        let expires_ms = now_ms() + (config.ttl_secs.min(3600) as i64) * 1000;
        let mut targets = Vec::with_capacity(ids.len());
        for worker in ids {
            let alias = format!("@{}", fleet.label(&worker));
            let worker_rev = dev.member(&worker)?;
            let share = (worker != controller).then(|| format!("sh-{}", Uuid::new_v4().simple()));
            let mut dest = history.destination(&policy, &alias)?;
            if let Some(assign) = assign {
                dest = assign(&worker, &alias, dest)?;
            }
            let request = Offer {
                id: id.clone(),
                controller: controller.clone(),
                controller_rev,
                worker,
                worker_rev,
                policy: dest,
                share,
                expires_ms,
            };
            targets.push(Destination {
                alias,
                request,
                delivered: false,
            });
        }
        let mut record = Self {
            version: 1,
            id,
            revision: String::new(),
            confirmation: String::new(),
            config,
            policy,
            targets,
            run: None,
        };
        record.revision = record.fingerprint(history)?;
        Ok(record)
    }

    fn fingerprint(&self, history: &History) -> Result<String> {
        let members = self
            .targets
            .iter()
            .map(|t| {
                let o = &t.request;
                (
                    &o.controller,
                    o.controller_rev,
                    &o.worker,
                    o.worker_rev,
                    &t.alias,
                )
            })
            .collect::<Vec<_>>();
        if self.assigned() {
            let own = self
                .targets
                .iter()
                .map(|t| (&t.request.policy.snapshot, &t.request.policy.session))
                .collect::<Vec<_>>();
            return Ok(ci::digest(&serde_json::to_vec(&(
                "sundancer/cow/revision/2",
                history.key()?,
                &self.config,
                &self.policy,
                members,
                own,
            ))?));
        }
        Ok(ci::digest(&serde_json::to_vec(&(
            if history.worker_arg {
                "sundancer/cow/revision/1"
            } else {
                "sundancer/ci/revision/1"
            },
            history.key()?,
            &self.config,
            &self.policy,
            members,
        ))?))
    }

    /// Workers hold different instructions instead of one shared snapshot.
    pub fn assigned(&self) -> bool {
        self.targets
            .iter()
            .any(|t| t.request.policy.session.is_some())
    }

    pub fn token(&self, prior: Option<&Self>, operation: &str) -> Result<String> {
        let prior = prior.map(|p| (&p.id, p.run.as_ref().map(|r| &r.id)));
        Ok(ci::digest(&serde_json::to_vec(&(
            "sundancer/ci/start/1",
            &self.revision,
            prior,
            operation,
        ))?))
    }

    fn validate(&self, history: &History, dev: &Device) -> Result<()> {
        self.config.validate()?;
        self.policy.validate()?;
        ensure!(
            self.version == 1
                && valid_id(&self.id)
                && self.id.starts_with("ci-")
                && self.config.policy(self.policy.snapshot.clone()) == self.policy
                && self.revision == self.fingerprint(history)?
                && (1..=32).contains(&self.targets.len())
                && self.confirmation.len() == 64,
            "CI record has changed or is incompatible"
        );
        let controller = dev.id().to_string();
        let mut seen = std::collections::BTreeSet::new();
        for target in &self.targets {
            let o = &target.request;
            ensure!(
                o.controller == controller
                    && o.id == self.id
                    && o.policy == history.bound(&self.policy, target)?
                    && o.policy.session.is_some() == self.assigned()
                    && seen.insert(&o.worker),
                "CI request no longer matches the controller"
            );
        }
        if let Some(run) = &self.run {
            ensure!(
                run.systems.len() == self.targets.len()
                    && valid_id(&run.id)
                    && run.confirmation.len() == 64,
                "invalid CI run record"
            );
        }
        Ok(())
    }

    pub fn check_members(&self, dev: &Device) -> Result<()> {
        for t in &self.targets {
            let o = &t.request;
            ensure!(
                dev.member(&o.controller).ok() == Some(o.controller_rev)
                    && dev.member(&o.worker).ok() == Some(o.worker_rev),
                "membership changed, review a new revision"
            );
        }
        Ok(())
    }

    pub fn spec(&self, run: &Run) -> Spec {
        let stages = self
            .targets
            .iter()
            .zip(&run.systems)
            .enumerate()
            .map(|(i, (t, (os, arch)))| Stage {
                id: format!("worker-{}", i + 1),
                needs: Vec::new(),
                inputs: Vec::new(),
                targets: vec![Target {
                    device: t.request.worker.clone(),
                    grant: self.id.clone(),
                    agent: None,
                }],
                requires: Requirements {
                    snapshot: Some(t.request.policy.snapshot.clone()),
                    os: Some(os.clone()),
                    arch: Some(arch.clone()),
                    ..Default::default()
                },
                max_attempts: 1,
                args: t.request.policy.args(),
                expect: self.policy.outputs.clone(),
                digest: Some(ci::digest(self.policy.runner().as_bytes())),
                analysis: None,
            })
            .collect();
        Spec {
            id: run.id.clone(),
            mission: self.policy.mission.clone(),
            parallelism: self.config.parallelism,
            stages,
        }
    }
}
