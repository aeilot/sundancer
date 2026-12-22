//! Local Docker Engine, either a new image instance or an existing container.
use super::client;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    env,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Image,
    Container,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub kind: Kind,
    pub name: String,
    pub id: String,
    client: PathBuf,
    socket: String,
}

fn read(cmd: &mut Command) -> Result<String> {
    let output = cmd
        .stdin(Stdio::null())
        .output()
        .context("could not start Docker")?;
    ensure!(
        output.status.success(),
        "Docker unavailable or target missing. Check docker info and the selected ID"
    );
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

fn socket(bin: &Path) -> Result<String> {
    let host = if let Ok(host) = env::var("DOCKER_HOST")
        && !host.is_empty()
        && env::var_os("DOCKER_CONTEXT").is_none()
    {
        host
    } else {
        read(Command::new(bin).args([
            "context",
            "inspect",
            "--format",
            "{{.Endpoints.docker.Host}}",
        ]))?
    };
    ensure!(
        host.starts_with("unix:///") && host.chars().all(crate::review::printable),
        "select a local Docker Unix socket"
    );
    Ok(host)
}

fn command(bin: &Path, host: &str) -> Command {
    let mut cmd = Command::new(bin);
    cmd.env_remove("DOCKER_CONTEXT")
        .env_remove("DOCKER_HOST")
        .arg("--host")
        .arg(host);
    cmd
}

fn reference(s: &str) -> bool {
    (1..=256).contains(&s.len())
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.:/@".contains(&c))
}

fn digest(id: &str, kind: Kind) -> bool {
    let hash = match kind {
        Kind::Image => id.strip_prefix("sha256:").unwrap_or_default(),
        Kind::Container => id,
    };
    hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Read only public selectors, never container configuration or environment.
pub fn list() -> Result<Value> {
    let bin = client("docker")?;
    let host = socket(&bin)?;
    let entries = |args: &[&str]| -> Result<Vec<String>> {
        let text = read(command(&bin, &host).args(args))?;
        Ok(text
            .lines()
            .filter(|s| reference(s))
            .take(512)
            .map(str::to_owned)
            .collect())
    };
    let images = entries(&["image", "ls", "--format", "{{.Repository}}:{{.Tag}}"])?;
    let running = entries(&[
        "container",
        "ls",
        "--filter",
        "status=running",
        "--format",
        "{{.Names}}",
    ])?;
    Ok(json!({"images":images,"containers":running}))
}

impl Target {
    pub fn resolve(kind: Kind, name: &str) -> Result<Self> {
        ensure!(reference(name), "invalid Docker name or ID");
        let bin = client("docker")?;
        let host = socket(&bin)?;
        let mut target = Self {
            kind,
            name: name.into(),
            id: String::new(),
            client: bin,
            socket: host,
        };
        target.id = target.inspect(name)?;
        Ok(target)
    }

    fn inspect(&self, name: &str) -> Result<String> {
        let mut cmd = command(&self.client, &self.socket);
        match self.kind {
            Kind::Image => cmd.args(["image","inspect","--format","{{if eq .Os \"linux\"}}{{.Id}}{{end}}"]),
            Kind::Container => cmd.args(["container","inspect","--format",
                "{{if and .State.Running (not .State.Paused) (not .HostConfig.Privileged) (eq .Platform \"linux\")}}{{.Id}}{{end}}"]),
        };
        let id = read(cmd.arg(name))?;
        ensure!(
            digest(&id, self.kind),
            "select a local Linux image or a running, non-privileged Linux container"
        );
        Ok(id)
    }

    pub fn verify(&self) -> Result<()> {
        ensure!(
            digest(&self.id, self.kind) && self.inspect(&self.id)? == self.id,
            "the approved Docker target is no longer available"
        );
        Ok(())
    }

    pub fn label(&self) -> String {
        let kind = match self.kind {
            Kind::Image => "docker-image",
            Kind::Container => "docker-container",
        };
        let id = self.id.trim_start_matches("sha256:");
        format!("{kind}/{}", id.chars().take(12).collect::<String>())
    }

    pub(super) fn command(&self) -> Result<Command> {
        self.verify()?;
        let mut cmd = command(&self.client, &self.socket);
        match self.kind {
            Kind::Image => {
                cmd.args([
                    "run",
                    "--rm",
                    "--pull=never",
                    "--network=none",
                    "--cap-drop=ALL",
                    "--security-opt=no-new-privileges",
                    "--read-only",
                    "--pids-limit=128",
                    "--memory=512m",
                    "--cpus=2",
                    "--tmpfs",
                    "/tmp:rw,noexec,nosuid,nodev,size=256m,mode=1777",
                    "--entrypoint=/usr/bin/env",
                ]);
            }
            Kind::Container => {
                cmd.arg("exec");
            }
        }
        cmd.args(["-i", "--user", "65534:65534", "--workdir", "/tmp"])
            .arg(&self.id);
        if self.kind == Kind::Container {
            cmd.arg("/usr/bin/env");
        }
        Ok(cmd)
    }
}

#[test]
fn docker_references_are_single_names() {
    assert!(!reference("--privileged"));
    assert!(!reference("name\nother"));
}
