//! File access for the local master is brokered here. Provider processes
//! keep their private cwd and never receive filesystem tools. No remote
//! caller can grant trust or set a workspace.
use super::Conversation;
use anyhow::{Context, Result, ensure};
use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags, openat, statat};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{File, OpenOptions},
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

const CHUNK: usize = 8192;
const MAX_FILE: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Trust {
    Restricted,
    Session,
    Saved,
}

#[derive(Clone, Debug)]
pub struct Workspace {
    path: PathBuf,
    home: PathBuf,
    identity: String,
    trust: Trust,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ReadRequest {
    pub path: String,
    pub first_line: u32,
}

fn open(path: &Path) -> Result<(File, String)> {
    let dir = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
        .open(path)?;
    let meta = dir.metadata()?;
    let mut digest = Sha256::new();
    digest.update(meta.dev().to_le_bytes());
    digest.update(meta.ino().to_le_bytes());
    digest.update(path.as_os_str().as_encoded_bytes());
    Ok((dir, format!("{:x}", digest.finalize())))
}

impl Workspace {
    pub fn open(home: &Path, path: &Path) -> Result<Self> {
        let path = path
            .canonicalize()
            .context("cannot open working directory")?;
        ensure!(
            path.to_str()
                .is_some_and(|s| s.chars().all(crate::review::printable)),
            "use a printable working directory"
        );
        let (_, identity) = open(&path)?;
        let mut workspace = Self {
            path,
            home: home.canonicalize()?,
            identity,
            trust: Trust::Restricted,
        };
        if workspace.saved()? {
            workspace.trust = Trust::Saved;
        }
        Ok(workspace)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn trust(&self) -> Trust {
        self.trust
    }
    pub fn mission(&self) -> String {
        format!("project-{}", &self.identity[..12])
    }

    fn saved(&self) -> Result<bool> {
        Ok(Conversation::connection(&self.home)?.query_row(
            "SELECT EXISTS(SELECT 1 FROM trusted_workspaces WHERE identity=?1)",
            [&self.identity],
            |r| r.get(0),
        )?)
    }

    pub fn set_trust(&mut self, trust: Trust) -> Result<()> {
        if trust != Trust::Restricted {
            ensure!(
                self.path.parent().is_some() && !self.path.starts_with(&self.home),
                "choose a project outside Sundancer's private data directory"
            );
            self.root()?;
        }
        Conversation::connection(&self.home)?.execute(
            if trust == Trust::Saved {
                "INSERT OR IGNORE INTO trusted_workspaces VALUES(?1)"
            } else {
                "DELETE FROM trusted_workspaces WHERE identity=?1"
            },
            [&self.identity],
        )?;
        self.trust = trust;
        Ok(())
    }

    fn root(&self) -> Result<File> {
        let (root, id) = open(&self.path)?;
        ensure!(
            id == self.identity,
            "working directory changed, reopen and review trust"
        );
        Ok(root)
    }

    pub(super) fn check(&self, home: &Path) -> Result<()> {
        ensure!(
            home.canonicalize()? == self.home
                && self.trust != Trust::Restricted
                && (self.trust != Trust::Saved || self.saved()?),
            "workspace access is restricted"
        );
        self.root()?;
        Ok(())
    }

    /// Resolve each component relative to an already-open directory. Never
    /// follow a link, enter the controller's state, or open a device or FIFO.
    fn child(&self, parent: &File, base: &Path, name: &str) -> Result<File> {
        ensure!(
            permitted(name) && !base.join(name).starts_with(&self.home),
            "path not shared"
        );
        let stat = statat(parent, name, AtFlags::SYMLINK_NOFOLLOW)?;
        let kind = FileType::from_raw_mode(stat.st_mode);
        let mut flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        if kind == FileType::Directory {
            flags |= OFlags::DIRECTORY;
        } else {
            ensure!(
                kind == FileType::RegularFile && stat.st_nlink == 1,
                "not a regular file"
            );
        }
        let file = File::from(openat(parent, name, flags, Mode::empty())?);
        let meta = file.metadata()?;
        // Darwin has a signed dev_t, while Linux may already use u64 for both.
        #[allow(clippy::unnecessary_cast)]
        let identity = (stat.st_dev as u64, stat.st_ino as u64);
        ensure!(
            (meta.dev(), meta.ino()) == identity
                && (meta.is_dir() || (meta.is_file() && meta.nlink() == 1)),
            "file changed"
        );
        Ok(file)
    }

    pub(super) fn read(&self, req: &ReadRequest) -> Result<Value> {
        self.check(&self.home)?;
        let name = req.path.as_str();
        ensure!(
            !name.is_empty() && name.len() <= 512 && name.split('/').count() <= 16,
            "invalid workspace path"
        );
        let mut file = self.root()?;
        let mut base = self.path.clone();
        if name != "." {
            for part in name.split('/') {
                file = self.child(&file, &base, part)?;
                base.push(part);
            }
        }
        let meta = file.metadata()?;
        if meta.is_dir() {
            let mut entries = vec![];
            let mut length = 0;
            let mut more = false;
            for (i, item) in Dir::read_from(&file)?.enumerate() {
                if i >= 1024 || entries.len() >= 80 || length >= CHUNK - 300 {
                    more = true;
                    break;
                }
                let item = item?;
                let Ok(part) = item.file_name().to_str() else {
                    continue;
                };
                if !permitted(part) || base.join(part).starts_with(&self.home) {
                    continue;
                }
                let Ok(stat) = statat(&file, part, AtFlags::SYMLINK_NOFOLLOW) else {
                    continue;
                };
                let value = match FileType::from_raw_mode(stat.st_mode) {
                    FileType::Directory => format!("{part}/"),
                    FileType::RegularFile if stat.st_nlink == 1 => part.to_owned(),
                    _ => continue,
                };
                length += value.len() + 3;
                entries.push(value);
            }
            entries.sort();
            return Ok(json!({"path":name,"entries":entries,"truncated":more}));
        }
        ensure!(
            meta.is_file() && meta.len() <= MAX_FILE && req.first_line > 0,
            "file unavailable"
        );
        let mut text = String::new();
        file.take(MAX_FILE + 1).read_to_string(&mut text)?;
        ensure!(
            text.len() <= MAX_FILE as usize
                && text
                    .chars()
                    .all(|c| !c.is_control() || matches!(c, '\t' | '\r' | '\n'))
                && !sensitive(&text),
            "file unavailable"
        );
        let begin = text
            .match_indices('\n')
            .nth(req.first_line.saturating_sub(2) as usize)
            .filter(|_| req.first_line > 1)
            .map_or_else(
                || if req.first_line == 1 { 0 } else { text.len() },
                |(i, _)| i + 1,
            );
        let body = &text[begin..];
        let end = body.floor_char_boundary(CHUNK.min(body.len()));
        Ok(
            json!({"path":name,"first_line":req.first_line,"text":&body[..end],"truncated":end<body.len()}),
        )
    }
}

fn permitted(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('.')
        && !name.contains(['/', '\\'])
        && name.chars().all(crate::review::printable)
        && !matches!(
            lower.as_str(),
            "node_modules"
                | "target"
                | "vendor"
                | "build"
                | "__pycache__"
                | "id_rsa"
                | "id_ed25519"
                | "id_ecdsa"
                | "kubeconfig"
                | "auth.json"
                | "netrc"
        )
        && ![
            ".pem",
            ".key",
            ".env",
            ".p12",
            ".pfx",
            ".keystore",
            ".sqlite",
            ".db",
            ".der",
            ".kdbx",
        ]
        .iter()
        .any(|suffix| lower.ends_with(suffix))
        && ![
            "secret",
            "credential",
            "password",
            "token",
            "private_key",
            "private-key",
        ]
        .iter()
        .any(|word| lower.contains(word))
}

fn sensitive(s: &str) -> bool {
    [
        "PRIVATE KEY-----",
        "sd1.",
        "sk-proj-",
        "ghp_",
        "github_pat_",
        "AKIA",
        "OPENAI_API_KEY=",
        "ANTHROPIC_API_KEY=",
        "GEMINI_API_KEY=",
    ]
    .iter()
    .any(|needle| s.contains(needle))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn trust_follows_one_directory_identity_and_does_not_follow_links() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let project = dir.path().join("project");
        let home = project.join("sundancer");
        fs::create_dir_all(&home)?;
        fs::write(home.join("controller"), "private")?;
        fs::write(project.join("ok"), "first\nsecond\n")?;
        fs::write(project.join("key.txt"), "-----BEGIN PRIVATE KEY-----")?;
        fs::write(project.join(".env"), "secret")?;
        fs::write(project.join("credentials.json"), "secret")?;
        fs::write(project.join("binary"), [0, 1, 2])?;
        fs::write(dir.path().join("outside"), "private")?;
        symlink(dir.path(), project.join("link"))?;
        symlink("../outside", project.join("file"))?;
        fs::hard_link(dir.path().join("outside"), project.join("hard"))?;
        let mut w = Workspace::open(&home, &project)?;
        let req = |name: &str| ReadRequest {
            path: name.into(),
            first_line: 2,
        };
        assert!(w.read(&req("ok")).is_err());
        w.set_trust(Trust::Session)?;
        assert_eq!(w.read(&req("ok"))?["text"], "second\n");
        for name in [
            "..",
            "../outside",
            "/etc/passwd",
            "file",
            "hard",
            "link/outside",
            "key.txt",
            ".env",
            "sundancer/controller",
            "credentials.json",
            "binary",
            "./ok",
            "ok/..",
        ] {
            assert!(w.read(&req(name)).is_err(), "{name}");
        }
        assert_eq!(Workspace::open(&home, &project)?.trust, Trust::Restricted);
        w.set_trust(Trust::Saved)?;
        let mut saved = Workspace::open(&home, &project)?;
        assert_eq!(saved.trust, Trust::Saved);
        assert_eq!(
            saved.read(&req("."))?["entries"],
            json!(["binary", "key.txt", "ok"])
        );
        saved.set_trust(Trust::Restricted)?;
        assert!(w.read(&req("ok")).is_err());
        w.set_trust(Trust::Saved)?;
        fs::rename(&project, dir.path().join("old"))?;
        fs::create_dir(&project)?;
        assert!(w.root().is_err());
        Ok(())
    }
}
