//! File access for the local master is brokered here. Provider processes
//! keep their private cwd and never receive filesystem tools. No remote
//! caller can grant trust or set a workspace.
use super::Conversation;
use anyhow::{Context, Result, ensure};
use rusqlite::OptionalExtension;
use rustix::fs::{AtFlags, Dir, FileType, statat};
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
    pub fn identity(&self) -> &str {
        &self.identity
    }
    pub fn mission(&self) -> String {
        format!("project-{}", &self.identity[..12])
    }

    /// Local navigation only. Selecting a conversation never changes directory trust.
    pub fn remember_chat(&self, mission: &str) -> Result<()> {
        ensure!(crate::valid_id(mission), "invalid mission");
        self.root()?;
        Conversation::connection(&self.home)?.execute(
            "INSERT OR REPLACE INTO workspace_chats(workspace,mission) VALUES(?1,?2)",
            [&self.identity, mission],
        )?;
        Ok(())
    }

    /// An explicit resume may only infer the chat for this exact checkout.
    /// Ignore cancelled prompts and empty named chats. Legacy home-wide
    /// terminal focus cannot establish that a chat belongs to this directory.
    pub fn last_chat(&self) -> Result<Option<String>> {
        self.root()?;
        let db = Conversation::connection(&self.home)?;
        let last: Option<String> = db
            .query_row(
                "SELECT w.mission FROM workspace_chats w WHERE w.workspace=?1
             AND EXISTS(SELECT 1 FROM turns t WHERE t.mission=w.mission)
             ORDER BY w.position DESC LIMIT 1",
                [&self.identity],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(name) = last {
            ensure!(crate::valid_id(&name), "invalid mission");
            return Ok(Some(name));
        }
        // Before 1.7 the implicit project conversation used a stable directory key.
        let old = self.mission();
        let known: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM turns WHERE mission=?1)",
            [&old],
            |r| r.get(0),
        )?;
        Ok(known.then_some(old))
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
        crate::local_files::open_child(parent, name)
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
            .map_or(
                if req.first_line == 1 { 0 } else { text.len() },
                |(i, _)| i + 1,
            );
        let body = &text[begin..];
        let end = body.floor_char_boundary(CHUNK.min(body.len()));
        Ok(
            json!({"path":name,"first_line":req.first_line,"text":&body[..end],"truncated":end<body.len()}),
        )
    }
}

pub(super) fn permitted(name: &str) -> bool {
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
        let mut from = req("ok");
        from.first_line = 1;
        assert_eq!(w.read(&from)?["text"], "first\nsecond\n");
        from.first_line = 4;
        assert_eq!(w.read(&from)?["text"], "");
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
