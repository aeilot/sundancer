//! A per-device worktree switcher. The checkout cannot select a private
//! conversation or override the saved set of device identities.
use super::*;
use crate::local_state;
use serde::{Deserialize, Serialize};
use sundancer_runtime::{conversation::Workspace, valid_id};

const FILE: &str = "projects.json";
const MAX_PROJECTS: usize = 64;

#[derive(Subcommand)]
pub enum Command {
    /// Show remembered roots. No files or worker data are sent.
    List,
    /// Read configuration and the most recent pinned request for this worktree.
    Status {
        #[arg(default_value = ".")]
        path: PathBuf,
    },
    /// Remember this root for /project. Optionally pin private CI target identities.
    Open {
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long, value_delimiter = ',', conflicts_with = "use_config")]
        on: Vec<String>,
        /// Forget the private device override and use sundancer.json.
        #[arg(long)]
        use_config: bool,
    },
    /// Remove only the shortcut and device preference. Trust and run history are separate.
    Forget {
        #[arg(default_value = ".")]
        path: PathBuf,
    },
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pin {
    device: String,
    revision: u64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Recent {
    pub path: PathBuf,
    pub identity: String,
    pub name: String,
    devices: Vec<Pin>,
}
type Index = Vec<Recent>;

pub(crate) fn list(dev: &Device) -> Result<Index> {
    let index: Index = local_state::load(dev.home(), FILE)?;
    ensure!(
        index.len() <= MAX_PROJECTS
            && index.iter().all(|p| p.path.is_absolute()
                && p.identity.len() == 64
                && valid_id(&p.identity)
                && valid_id(&p.name)
                && p.devices.len() <= 32),
        "invalid project index"
    );
    Ok(index)
}

fn edit<T>(dev: &Device, f: impl FnOnce(&mut Index) -> Result<T>) -> Result<T> {
    local_state::change(dev.home(), FILE, "projects.lock", f)
}

pub(crate) fn get(dev: &Device, w: &Workspace) -> Result<Option<Recent>> {
    Ok(list(dev)?
        .into_iter()
        .find(|p| p.identity == w.identity() && p.path == w.path()))
}

pub(super) fn selectors(dev: &Device, key: &str) -> Result<Option<Vec<String>>> {
    let Some(p) = list(dev)?
        .into_iter()
        .find(|p| p.identity == key && !p.devices.is_empty())
    else {
        return Ok(None);
    };
    let mut ids = Vec::new();
    for pin in p.devices {
        ensure!(
            dev.member(&pin.device).ok() == Some(pin.revision),
            "project membership changed, select the devices again with sundancer project open . --on @device"
        );
        ids.push(format!("@{}", pin.device));
    }
    Ok(Some(ids))
}

pub(super) fn remember(
    dev: &Device,
    w: &Workspace,
    cfg: &Config,
    on: &[String],
    reset: bool,
) -> Result<Recent> {
    ensure!(
        History::open(dev, w.path())?.key()? == w.identity(),
        "worktree changed, open it again"
    );
    let mut devices = Vec::new();
    if !on.is_empty() {
        let fleet = Fleet::read(dev)?;
        let ids = fleet.select(&on.iter().map(String::as_str).collect::<Vec<_>>())?;
        ensure!((1..=32).contains(&ids.len()), "choose 1 to 32 workers");
        for device in ids {
            devices.push(Pin {
                revision: dev.member(&device)?,
                device,
            });
        }
    }
    edit(dev, |entries| {
        let previous = entries.iter().find(|p| p.identity == w.identity());
        if let Some(p) = previous
            && on.is_empty()
            && !reset
        {
            devices.clone_from(&p.devices);
        }
        let project = Recent {
            path: w.path().to_owned(),
            identity: w.identity().into(),
            name: cfg.name.clone(),
            devices,
        };
        // Never evict a private device pin behind the user's back.
        entries.retain(|p| p.path != w.path());
        ensure!(
            entries.len() < MAX_PROJECTS,
            "too many saved projects, remove a shortcut with sundancer project forget PATH"
        );
        entries.insert(0, project.clone());
        Ok(project)
    })
}

pub(crate) fn open(dev: &Device, w: &Workspace, on: &[String], reset: bool) -> Result<Recent> {
    remember(dev, w, &Config::load(w.path())?, on, reset)
}

pub(crate) fn describe(dev: &Device, w: &Workspace) -> Result<Value> {
    let cfg = Config::load(w.path())?;
    let hist = History::open(dev, w.path())?;
    ensure!(hist.key()? == w.identity(), "worktree changed");
    let recent = get(dev, w)?;
    let pinned = selectors(dev, w.identity());
    let current = hist.load(dev)?;
    let latest = current.map(|rec| {
        let grants: Vec<_> = rec
            .targets
            .iter()
            .map(|t| {
                json!({"worker":t.request.worker,
            "alias":t.alias,"request":t.request.id,"delivered":t.delivered})
            })
            .collect();
        json!({"snapshot":rec.policy.snapshot,"id":rec.id,
            "pipeline":rec.run.map(|r|r.id),"requests":grants})
    });
    Ok(
        json!({"path":w.path(),"name":cfg.name,"remembered":recent.is_some(),
        "chat":w.last_chat()?,
        "devices":recent.as_ref().map(|p|&p.devices),"membership_current":pinned.is_ok(),
        "next":if pinned.is_ok() {"sundancer ci --preview"} else {"sundancer project open . --on @device"},
        "on":pinned.ok().map(|override_ids|override_ids.unwrap_or(cfg.on)),"latest":latest}),
    )
}

impl Command {
    pub fn execute(self, dev: &Device) -> Result<Value> {
        let workspace = |p: &Path| Workspace::open(dev.home(), p);
        match self {
            Self::List => Ok(json!({"projects":list(dev)?})),
            Self::Forget { path } => {
                let path = path.canonicalize().or_else(|_| std::path::absolute(path))?;
                let removed = edit(dev, |entries| {
                    let count = entries.len();
                    entries.retain(|p| p.path != path);
                    Ok(entries.len() != count)
                })?;
                Ok(json!({"removed":removed}))
            }
            Self::Status { path } => describe(dev, &workspace(&path)?),
            Self::Open {
                path,
                on,
                use_config,
            } => {
                let w = workspace(&path)?;
                open(dev, &w, &on, use_config)?;
                describe(dev, &w)
            }
        }
    }
}
