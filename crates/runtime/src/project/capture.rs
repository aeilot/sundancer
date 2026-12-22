//! Build the exact object being reviewed. Stage from open descriptors so
//! switching a directory to a symlink during the scan cannot redirect reads.
use super::*;
use crate::{ledger::private_dir, local_files::open_child, strata::Source};
use anyhow::Context;
use rustix::fs::Dir;
use std::{
    fs::{self, File, OpenOptions, Permissions},
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

fn root(dev: &Device, project: &Path) -> Result<(File, String)> {
    let path = project
        .canonicalize()
        .context("cannot open the project directory")?;
    ensure!(
        path.parent().is_some() && !path.starts_with(dev.home().canonicalize()?),
        "choose a project outside the private Sundancer home"
    );
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(&path)?;
    let meta = file.metadata()?;
    let mut id = Sha256::new();
    id.update(meta.dev().to_le_bytes());
    id.update(meta.ino().to_le_bytes());
    id.update(path.as_os_str().as_encoded_bytes());
    Ok((file, format!("{:x}", id.finalize())))
}

/// Separate worktrees have separate history, even with identical config.
pub fn state_dir(dev: &Device, project: &Path) -> Result<PathBuf> {
    let (_, key) = root(dev, project)?;
    let mut path = dev.home().join("runtime");
    for component in ["projects", &key] {
        private_dir(&path)?;
        path.push(component);
    }
    private_dir(&path)?;
    Ok(path)
}

fn excluded(name: &str) -> bool {
    name.starts_with('.') || matches!(name, "node_modules" | "target" | "__pycache__")
}

fn check_component(name: &str) -> Result<()> {
    let lower = name.to_ascii_lowercase();
    ensure!(
        strata::valid_path(name)
            && !excluded(name)
            && !matches!(
                lower.as_str(),
                "id_rsa" | "id_ed25519" | "id_ecdsa" | "kubeconfig" | "auth.json" | "netrc"
            )
            && ![".pem", ".key", ".env", ".p12", ".pfx", ".keystore", ".kdbx"]
                .iter()
                .any(|s| lower.ends_with(s)),
        "refusing a hidden, nonportable, generated or credential file"
    );
    Ok(())
}

struct Capture<'a> {
    temp: &'a Path,
    home: (u64, u64),
    visited: usize,
    bytes: u64,
    sources: Vec<Source>,
}

impl Capture<'_> {
    fn child(&self, parent: &File, name: &str) -> Result<File> {
        check_component(name)?;
        let input = open_child(parent, name).with_context(|| {
            format!("expected a regular file or directory without links at {name}")
        })?;
        let meta = input.metadata()?;
        ensure!(
            (meta.dev(), meta.ino()) != self.home,
            "cannot include Sundancer's private home"
        );
        Ok(input)
    }

    fn add(&mut self, input: File, name: &str) -> Result<()> {
        let logical = format!("project/{name}");
        ensure!(
            strata::valid_path(&logical) && name.split('/').count() <= 32,
            "invalid or excessively deep project path"
        );
        let meta = input.metadata()?;
        if meta.is_dir() {
            for item in Dir::read_from(&input)? {
                self.visited += 1;
                ensure!(
                    self.visited <= 32768,
                    "too many directory entries, narrow the files list"
                );
                let item = item?;
                let part = item
                    .file_name()
                    .to_str()
                    .context("non-UTF-8 file name in project")?;
                if !excluded(part) {
                    self.add(self.child(&input, part)?, &format!("{name}/{part}"))?;
                }
            }
            return Ok(());
        }
        ensure!(
            self.sources.len() < MAX_FILES,
            "CI supports up to {MAX_FILES} files including the runner"
        );
        ensure!(
            meta.len() <= MAX_BYTES - self.bytes,
            "CI snapshot exceeds 64 MiB"
        );
        let from = self.temp.join(self.sources.len().to_string());
        let mut out = File::create_new(&from)?;
        let mut limited = input.take(meta.len() + 1);
        let copied = std::io::copy(&mut limited, &mut out)?;
        let after = limited.get_ref().metadata()?;
        ensure!(
            copied == meta.len() && meta.modified()? == after.modified()? && after.nlink() == 1,
            "project file changed during capture, try again"
        );
        if meta.mode() & 0o111 != 0 {
            out.set_permissions(Permissions::from_mode(0o700))?;
        }
        self.bytes += copied;
        self.sources.push(Source::Copy {
            path: logical,
            from,
        });
        Ok(())
    }
}

/// Only the named relative roots are traversed. No build tool or project
/// script runs during capture. The caller must authorize any later sharing.
pub fn capture(dev: &Device, project: &Path, files: &[String], test: &Suite) -> Result<Snapshot> {
    test.validate()?;
    ensure!(
        (1..MAX_FILES).contains(&files.len()),
        "choose 1 to 1023 project paths"
    );
    let (dir, key) = root(dev, project)?;
    let home = fs::metadata(dev.home())?;
    let temp = tempfile::tempdir_in(dev.home())?;
    let runner = temp.path().join("ci.sh");
    File::create_new(&runner)?.write_all(RUNNER.as_bytes())?;
    let mut pending = Capture {
        temp: temp.path(),
        home: (home.dev(), home.ino()),
        visited: 0,
        bytes: RUNNER.len() as u64,
        sources: vec![Source::Copy {
            path: "ci.sh".into(),
            from: runner,
        }],
    };
    for name in files {
        ensure!(
            strata::valid_path(name) && name.split('/').count() <= 32,
            "files must be portable relative paths without hidden or parent components"
        );
        let mut input = dir.try_clone()?;
        for part in name.split('/') {
            input = pending
                .child(&input, part)
                .with_context(|| format!("read project input {name}"))?;
        }
        pending.add(input, name)?;
    }
    ensure!(
        root(dev, project)?.1 == key,
        "project directory changed, review it again"
    );
    let store = Strata::open(dev.home())?;
    let snap = store.create(pending.sources, None)?;
    check_files(&snap.manifest()?, test)?;
    store.verify(&snap)?;
    Ok(snap)
}

pub fn read_file(dev: &Device, snap: &Snapshot, name: &str) -> Result<String> {
    let Some(Entry::File {
        digest: hash, size, ..
    }) = snap.entry(name)
    else {
        anyhow::bail!("file is not in this snapshot");
    };
    ensure!(
        *size <= crate::harness::INLINE_LIMIT,
        "inline review is limited to 128 KiB"
    );
    let mut bytes = Vec::new();
    Strata::open(dev.home())?
        .open_object(hash)?
        .take(size + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 == *size && digest(&bytes) == *hash,
        "snapshot file changed"
    );
    String::from_utf8(bytes).context("choose a UTF-8 file to review")
}
