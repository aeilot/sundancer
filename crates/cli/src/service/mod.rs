//! Optional, per-user login integration. Never run a service manager from
//! status, a dry-run, TUI startup, package installation or an upgrade.
mod definition;
#[cfg(test)]
mod tests;

use crate::{local_state, node, notifications, recovery};
use anyhow::{Context, Result, ensure};
use clap::Subcommand;
use definition::{LABEL, Platform, UNIT};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{ErrorKind, Read, Write},
    os::unix::fs::MetadataExt,
    path::PathBuf,
    process::Stdio,
    time::Duration,
};
use sundancer_beacon::Device;
use sundancer_runtime::{Ledger, project::digest};
use tokio::{
    process::Command as Process,
    signal::unix::{SignalKind, signal},
    time::{sleep, timeout},
};

const RECORD: &str = "login-service.json";
const LEASE: &str = "login-service.lock";

#[derive(Subcommand)]
pub enum Command {
    /// Check the service definition and the foreground service lock.
    Status,
    /// Start the default worker, recovery and opted-in notifications at login.
    Install {
        /// Show the proposed per-user definition without registering it.
        #[arg(long)]
        dry_run: bool,
    },
    /// Unregister this workspace's unmodified definition. Jobs keep running.
    Uninstall {
        /// Inspect ownership without unloading or removing anything.
        #[arg(long)]
        dry_run: bool,
    },
    /// Run the service in this terminal. Ctrl+C stops maintenance.
    Run,
}

struct Setup {
    platform: Platform,
    manager: PathBuf,
    file: PathBuf,
    home: PathBuf,
    uid: u32,
}

impl Setup {
    fn new(dev: &Device) -> Result<Self> {
        let platform = Platform::current();
        let user = PathBuf::from(env::var_os("HOME").context("set HOME")?);
        let config = env::var_os("XDG_CONFIG_HOME")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from);
        Ok(Self {
            platform,
            manager: platform.manager().into(),
            file: platform.destination(&user, config)?,
            home: dev.home().canonicalize()?,
            uid: dev.home().metadata()?.uid(),
        })
    }

    fn key(&self, bytes: &[u8]) -> Result<String> {
        Ok(digest(&serde_json::to_vec(&(
            &self.file,
            &self.home,
            digest(bytes),
        ))?))
    }

    fn installed(&self) -> Result<&'static str> {
        let f = match Ledger::open_artifact(&self.file) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok("absent"),
            Err(_) => return Ok("unmanaged"),
            Ok(f) => f,
        };
        if f.metadata()?.uid() != self.uid {
            return Ok("unmanaged");
        }
        let mut bytes = Vec::new();
        f.take(65537).read_to_end(&mut bytes)?;
        let hash: Option<String> = local_state::load(&self.home, RECORD)?;
        Ok(if bytes.len() <= 65536 && hash == Some(self.key(&bytes)?) {
            "installed"
        } else {
            "unmanaged"
        })
    }

    fn status(&self) -> Result<Value> {
        let running = match Ledger::open_artifact(&self.home.join(LEASE)) {
            Err(e) if e.kind() == ErrorKind::NotFound => false,
            Err(e) => return Err(e.into()),
            Ok(file) => match file.try_lock() {
                Ok(()) => false,
                Err(fs::TryLockError::WouldBlock) => true,
                Err(fs::TryLockError::Error(e)) => return Err(e.into()),
            },
        };
        Ok(
            json!({"manager":self.platform.name(),"path":self.file,"definition":self.installed()?,"running":running}),
        )
    }

    fn remember(&self, hash: Option<String>) -> Result<()> {
        local_state::change(
            &self.home,
            RECORD,
            "login-record.lock",
            |r: &mut Option<String>| {
                *r = hash;
                Ok(())
            },
        )
    }

    async fn invoke(&self, args: &[&str]) -> Result<bool> {
        let status = timeout(
            Duration::from_secs(30),
            Process::new(&self.manager)
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .kill_on_drop(true)
                .status(),
        )
        .await
        .context("service manager timeout")?
        .context("cannot start your user service manager")?;
        Ok(status.success())
    }

    async fn loaded(&self) -> Result<bool> {
        match self.platform {
            Platform::Launchd => {
                self.invoke(&["print", &format!("gui/{}/{LABEL}", self.uid)])
                    .await
            }
            Platform::Systemd => self.invoke(&["--user", "is-active", "--quiet", UNIT]).await,
        }
    }

    async fn reload(&self) -> Result<()> {
        if self.platform == Platform::Systemd {
            ensure!(
                self.invoke(&["--user", "daemon-reload"]).await?,
                "systemd user daemon-reload failed"
            );
        }
        Ok(())
    }

    async fn register(&self, install: bool) -> Result<()> {
        let path = self.file.to_str().context("invalid service path")?;
        let ok = match (self.platform, install) {
            (Platform::Launchd, true) => {
                self.invoke(&["bootstrap", &format!("gui/{}", self.uid), path])
                    .await?
            }
            (Platform::Launchd, false) => {
                self.invoke(&["bootout", &format!("gui/{}", self.uid), path])
                    .await?
            }
            (Platform::Systemd, true) => self.invoke(&["--user", "enable", "--now", UNIT]).await?,
            (Platform::Systemd, false) => {
                self.invoke(&["--user", "disable", "--now", UNIT]).await?
            }
        };
        ensure!(
            ok,
            "{} refused the operation. Check your login session, then retry or use sundancer service uninstall",
            self.platform.name()
        );
        Ok(())
    }

    async fn apply(&self, install: bool, dry: bool, body: &str) -> Result<Value> {
        let _guard = if dry {
            None
        } else {
            let f = local_state::lock(&self.home, "login-setup.lock")?;
            f.try_lock()
                .context("another login service change is in progress")?;
            Some(f)
        };
        let mut status = self.status()?;
        ensure!(
            status["definition"] != "unmanaged",
            "existing service file is not this workspace's unmodified definition, leaving it intact"
        );
        if dry {
            status["dry_run"] = json!(true);
            status["operation"] = json!(if install { "install" } else { "uninstall" });
            if install {
                status["proposed"] = json!(body);
            }
            return Ok(status);
        }
        if install {
            if status["definition"] == "absent" {
                // Fail before creating a definition if its ownership ledger
                // cannot be read, even when a previous file is missing.
                local_state::load::<Option<String>>(&self.home, RECORD)?;
                ensure!(
                    !self.loaded().await?,
                    "a service with this name is already active"
                );
                let parent = self.file.parent().context("invalid service location")?;
                ensure!(body.len() <= 65536, "login service definition is too large");
                fs::create_dir_all(parent)?;
                ensure!(
                    parent.symlink_metadata()?.is_dir() && parent.metadata()?.uid() == self.uid,
                    "expected an owned service directory"
                );
                let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
                tmp.write_all(body.as_bytes())?;
                tmp.as_file().sync_all()?;
                tmp.persist_noclobber(&self.file)?;
                self.remember(Some(self.key(body.as_bytes())?))?;
            } else {
                ensure!(
                    local_state::load::<Option<String>>(&self.home, RECORD)?
                        == Some(self.key(body.as_bytes())?),
                    "service configuration changed, uninstall the existing definition before reinstalling"
                );
            }
            self.reload().await?;
            if self.platform == Platform::Systemd || !self.loaded().await? {
                self.register(true).await?;
            }
        } else if status["definition"] == "installed" {
            if self.platform == Platform::Systemd || self.loaded().await? {
                self.register(false).await?;
            }
            ensure!(
                self.installed()? == "installed",
                "service file changed during removal"
            );
            fs::remove_file(&self.file)?;
            self.remember(None)?;
            self.reload().await?;
        }
        self.status()
    }
}

pub(crate) fn status(dev: &Device) -> Result<Value> {
    Setup::new(dev)?.status()
}

impl Command {
    pub async fn execute(self, dev: &Device) -> Result<Value> {
        match self {
            Self::Run => run(dev).await,
            Self::Status => status(dev),
            Self::Install { dry_run } => {
                let setup = Setup::new(dev)?;
                let definition = setup.platform.render(
                    &definition::executable()?,
                    &setup.home,
                    &definition::search_path()?,
                )?;
                setup.apply(true, dry_run, &definition).await
            }
            Self::Uninstall { dry_run } => Setup::new(dev)?.apply(false, dry_run, "").await,
        }
    }
}

async fn run(dev: &Device) -> Result<Value> {
    let lock = local_state::lock(dev.home(), LEASE)?;
    lock.try_lock()
        .context("this workspace already has a login service")?;
    let mut term = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut owned = None;
    let mut previous = None;
    let mut stop = Box::pin(async {
        tokio::select! {_=term.recv()=>(),_=interrupt.recv()=>()}
    });
    loop {
        // Once a start has begun, keep its ownership receipt even if a
        // stop signal arrives while the new worker binds its listener.
        let worker = node::maintain(dev).await;
        if let Ok(Some(job)) = &worker {
            owned = Some(job.clone());
        }
        let device = dev.clone();
        let check = tokio::task::spawn_blocking(move || recovery::sweep(&device, true)).await?;
        let notices = tokio::select! {
            _=&mut stop=>break,
            r=notifications::poll(dev,Vec::new(),true)=>r,
        };
        let current = json!({"worker":worker.is_ok(),"recovery":check.is_ok(),"notifications":notices.is_ok()});
        if previous.as_ref() != Some(&current) {
            let _ = writeln!(std::io::stdout().lock(), "{current}");
            previous = Some(current);
        }
        tokio::select! {_=&mut stop=>break,_=sleep(Duration::from_secs(15))=>{}}
    }
    let mut left_running = false;
    if let Some(job) = owned {
        left_running = node::release(dev, &job).await.is_err();
    }
    Ok(json!({"state":"stopped","busy_worker_retained":left_running}))
}
