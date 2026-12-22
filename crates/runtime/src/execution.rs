//! Operator-selected Linux execution environments. A remote task supplies
//! only an existing grant and literal arguments. No runtime flags, client
//! paths, environment variables or bind mounts are accepted from a peer.
use crate::{Grant, Ledger, ledger::MAX_SCRIPT, valid_name};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use sundancer_beacon::Device;

fn client(binary: &str) -> Result<PathBuf> {
    let path = env::var_os("PATH").context("missing PATH")?;
    env::split_paths(&path)
        .map(|p| p.join(binary))
        .find(|p| {
            p.is_absolute()
                && p.metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
        .with_context(|| format!("{binary} CLI not found"))
}

pub mod docker;
pub mod microvm;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Target {
    Docker(docker::Target),
    Microvm(microvm::Target),
}

impl Target {
    pub fn label(&self) -> String {
        match self {
            Self::Docker(d) => d.label(),
            Self::Microvm(m) => format!(
                "boxlite/{}",
                m.id.trim_start_matches("sha256:")
                    .chars()
                    .take(12)
                    .collect::<String>()
            ),
        }
    }
    pub fn name(&self) -> &str {
        match self {
            Self::Docker(d) => &d.name,
            Self::Microvm(m) => &m.name,
        }
    }
    pub fn id(&self) -> &str {
        match self {
            Self::Docker(d) => &d.id,
            Self::Microvm(m) => &m.id,
        }
    }
    pub fn verify(&self) -> Result<()> {
        match self {
            Self::Docker(d) => d.verify(),
            Self::Microvm(m) => m.verify(),
        }
    }
    fn launch(
        &self,
        home: &Path,
        grant: &Grant,
        bytes: usize,
        args: &[String],
    ) -> Result<(Command, Option<File>)> {
        let (mut cmd, lease) = match self {
            Self::Docker(d) => (d.command()?, None),
            Self::Microvm(m) => {
                let (cmd, lease) = m.command(home)?;
                (cmd, Some(lease))
            }
        };
        cmd.args([
            "-i",
            "PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
            "HOME=/tmp",
        ]);
        for key in [
            "SUNDANCER_MISSION_ID",
            "SUNDANCER_TASK_ID",
            "SUNDANCER_ATTEMPT_ID",
            "SUNDANCER_JOB_ID",
        ] {
            cmd.arg(format!("{key}={}", env::var(key)?));
        }
        cmd.args([
            "/bin/sh",
            "-c",
            include_str!("execution/run.sh"),
            "sundancer",
        ])
        .arg(bytes.to_string())
        .arg(grant.timeout_secs.unwrap_or(3600).to_string())
        .arg(grant.outputs.join(" "))
        .arg(
            grant
                .interpreter
                .as_deref()
                .context("select an interpreter")?,
        )
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
        Ok((cmd, lease))
    }
}

// The container never supplies a host path. One length prefix per approved
// name, -1 for missing, bounded stdout, no extraction of paths or archives.
fn receive(reader: &mut impl BufRead, out: &Path, names: &[String]) -> Result<()> {
    let mut limit = 256 * 1024 * 1024u64;
    for name in std::iter::once(None).chain(names.iter().map(Some)) {
        let mut length = String::new();
        reader.by_ref().take(24).read_line(&mut length)?;
        ensure!(length.ends_with('\n'), "incomplete guest output");
        let length = length.trim();
        if length == "-1" && name.is_some() {
            continue;
        }
        let n = length
            .parse::<u64>()
            .context("invalid guest output length")?;
        limit = limit
            .checked_sub(n)
            .context("guest output exceeds 256 MiB")?;
        let copied = if let Some(name) = name {
            ensure!(valid_name(name), "invalid output name");
            let mut file = OpenOptions::new()
                .create_new(true)
                .mode(0o600)
                .write(true)
                .open(out.join(name))?;
            io::copy(&mut reader.by_ref().take(n), &mut file)?
        } else {
            ensure!(n <= 1024 * 1024, "guest stdout exceeds 1 MiB");
            io::copy(&mut reader.by_ref().take(n), &mut io::stdout().lock())?
        };
        ensure!(copied == n, "truncated guest output");
    }
    ensure!(reader.fill_buf()?.is_empty(), "unexpected guest output");
    Ok(())
}

/// Internal payload for one supervised job. Reload authority locally rather
/// than deserializing a command or a guest configuration from its arguments.
pub fn execute(home: &Path, peer: &str, mission: &str, attempt: &str) -> Result<i32> {
    let dev = Device::open(home)?;
    let ledger = Ledger::open(home)?;
    let task = ledger.attempt(peer, mission, attempt)?;
    ensure!(
        task.job == env::var("SUNDANCER_JOB_ID")?
            && matches!(task.phase.as_str(), "queued" | "launched"),
        "not an active attempt"
    );
    let grant = ledger.authorize(&dev, peer, mission, &task.grant_id)?;
    let target = grant.execution.as_ref().context("not a guest grant")?;
    ensure!(
        grant.admits(&task.args) && !grant.outputs.is_empty(),
        "invalid container arguments"
    );
    let argv = ledger.argv(&grant, &task.args, None)?;
    let mut script = Vec::new();
    File::open(&argv[1])?
        .take(MAX_SCRIPT + 1)
        .read_to_end(&mut script)?;
    use sha2::{Digest, Sha256};
    ensure!(
        script.len() as u64 <= MAX_SCRIPT
            && format!("{:x}", Sha256::digest(&script)) == grant.digest,
        "script changed"
    );
    let out = ledger.outputs(&task.job)?;
    let staging = tempfile::tempdir_in(out.parent().context("output directory")?)?;
    let (mut cmd, _lease) = target.launch(home, &grant, script.len(), &task.args)?;
    let mut child = cmd.spawn()?;
    let result = (|| -> Result<()> {
        let mut stdin = child.stdin.take().context("guest input")?;
        // Keep stdin open while the task runs. The watcher in a long-lived
        // container uses EOF to stop the owned process group on disconnect.
        stdin.write_all(&script)?;
        let stdout = child.stdout.take().context("guest output")?;
        receive(&mut BufReader::new(stdout), staging.path(), &grant.outputs)
    })();
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    if result.is_err() && !status.success() {
        bail!(
            "Guest execution failed ({status}). Check /bin/sh, env, timeout, setsid, the interpreter and writable /tmp"
        );
    }
    result?;
    for name in &grant.outputs {
        let path = staging.path().join(name);
        if path.try_exists()? {
            fs::hard_link(&path, out.join(name))?;
        }
    }
    status.code().context("Guest stopped unexpectedly")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn container_output_is_framed_and_cannot_supply_host_paths() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let names = ["zero".into(), "binary".into(), "missing".into()];
        receive(&mut &b"0\n0\n3\na\0b-1\n"[..], dir.path(), &names)?;
        assert_eq!(fs::read(dir.path().join("binary"))?, b"a\0b");
        assert!(!dir.path().join("missing").exists());
        for data in [
            "2",
            "0\n999999999\n",
            "0\n5\na",
            "0\n0\nextra",
            "0\n-1\nextra",
        ] {
            assert!(receive(&mut data.as_bytes(), dir.path(), &["unused".into()]).is_err());
        }
        Ok(())
    }
}
