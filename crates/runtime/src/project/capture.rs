//! Read only approved paths from open descriptors. Always hash the bytes,
//! including files whose timestamps and sizes have not changed. Only new
//! content needs a temporary copy. Import verifies every cached object.
use super::*;
use crate::{client::digest_reader, ledger::private_dir, local_files::open_child};
use anyhow::Context;
use rustix::fs::Dir;
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions, Permissions},
    io::{Read, Seek},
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

/// Apply exactly the same path exclusions to proposed additions as to
/// existing inputs. Each path is relative to the captured project root.
pub fn check_edit_path(path: &str) -> Result<()> {
    ensure!(
        strata::valid_path(&format!("project/{path}")) && path.split('/').count() <= 32,
        "expected a portable project file path"
    );
    for part in path.split('/') {
        check_component(part)?;
    }
    Ok(())
}

#[derive(Default, Serialize)]
pub struct CaptureStats {
    pub stored_objects: usize,
    pub stored_bytes: u64,
    pub reused_objects: usize,
    pub reused_bytes: u64,
}

struct Capture {
    objects: PathBuf,
    home: (u64, u64),
    visited: usize,
    bytes: u64,
    entries: Vec<Entry>,
    seen: BTreeSet<String>,
    stats: CaptureStats,
}

impl Capture {
    fn new(dev: &Device, store: &Strata) -> Result<Self> {
        let home = fs::metadata(dev.home())?;
        Ok(Self {
            objects: store.objects_dir(),
            home: (home.dev(), home.ino()),
            visited: 0,
            bytes: 0,
            entries: Vec::new(),
            seen: BTreeSet::new(),
            stats: CaptureStats::default(),
        })
    }

    fn store(
        &mut self,
        path: String,
        mut input: impl Read + Seek,
        size: u64,
        executable: bool,
    ) -> Result<()> {
        let (digest, read) = digest_reader((&mut input).take(size + 1))?;
        ensure!(read == size, "project file changed during capture");
        if self.seen.insert(digest.clone()) {
            let target = self.objects.join(&digest);
            let mut stored = false;
            if !target.try_exists()? {
                input.rewind()?;
                let mut copy = tempfile::NamedTempFile::new_in(&self.objects)?;
                let copied = std::io::copy(&mut input.take(size + 1), &mut copy)?;
                ensure!(
                    copied == size && strata::digest_file(copy.path())?.0 == digest,
                    "project file changed during capture, try again"
                );
                copy.as_file()
                    .set_permissions(Permissions::from_mode(0o400))?;
                copy.as_file().sync_all()?;
                match copy.persist_noclobber(&target) {
                    Ok(_) => stored = true,
                    Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(e.into()),
                }
            }
            if stored {
                self.stats.stored_objects += 1;
                self.stats.stored_bytes += size;
            } else {
                self.stats.reused_objects += 1;
                self.stats.reused_bytes += size;
            }
        }
        self.bytes += size;
        self.entries.push(Entry::File {
            path,
            digest,
            size,
            executable,
        });
        Ok(())
    }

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
            self.entries.len() < MAX_FILES,
            "CI supports up to {MAX_FILES} files including the runner"
        );
        ensure!(
            meta.len() <= MAX_BYTES - self.bytes,
            "CI snapshot exceeds 64 MiB"
        );
        self.store(logical, &input, meta.len(), meta.mode() & 0o111 != 0)?;
        let after = input.metadata()?;
        ensure!(
            meta.modified()? == after.modified()?
                && meta.ctime() == after.ctime()
                && meta.ctime_nsec() == after.ctime_nsec()
                && after.nlink() == 1
                && meta.len() == after.len(),
            "project file changed during capture, try again"
        );
        Ok(())
    }
}

/// Only the named relative roots are traversed. No build tool or project
/// script runs during capture. The caller must authorize any later sharing.
pub fn capture(dev: &Device, project: &Path, files: &[String], test: &Suite) -> Result<Snapshot> {
    Ok(capture_incremental(dev, project, files, test)?.0)
}

pub fn capture_incremental(
    dev: &Device,
    project: &Path,
    files: &[String],
    test: &Suite,
) -> Result<(Snapshot, CaptureStats)> {
    capture_project(dev, project, files, test, None)
}

pub fn capture_project(
    dev: &Device,
    project: &Path,
    files: &[String],
    test: &Suite,
    deps: Option<&Dependencies>,
) -> Result<(Snapshot, CaptureStats)> {
    test.validate()?;
    if let Some(deps) = deps {
        deps.validate(test)?;
    }
    ensure!(
        (1..MAX_FILES).contains(&files.len()),
        "choose 1 to 1023 project paths"
    );
    let (dir, key) = root(dev, project)?;
    let store = Strata::open(dev.home())?;
    let mut pending = Capture::new(dev, &store)?;
    let script = dependencies::runner(deps);
    pending.store(
        "ci.sh".into(),
        std::io::Cursor::new(script.as_bytes()),
        script.len() as u64,
        false,
    )?;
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
    pending.entries.sort_by(|a, b| a.path().cmp(b.path()));
    let snap = store.import(pending.entries, None)?;
    check_files(&snap.manifest()?, test, deps)?;
    Ok((snap, pending.stats))
}

/// The text and executable bit form one version of a project file.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TextFile {
    pub text: String,
    pub executable: bool,
}

/// Create a new immutable snapshot from an existing project. Only edited
/// files pass through the object writer. Never recapture a live directory
/// when sending an integration candidate to a worker.
pub fn revise(
    dev: &Device,
    base: &Snapshot,
    edits: &BTreeMap<String, Option<TextFile>>,
    test: &Suite,
    deps: Option<&Dependencies>,
) -> Result<Snapshot> {
    test.validate()?;
    if let Some(deps) = deps {
        deps.validate(test)?;
    }
    base.check()?;
    let store = Strata::open(dev.home())?;
    let mut pending = Capture::new(dev, &store)?;
    for entry in &base.entries {
        if !entry
            .path()
            .strip_prefix("project/")
            .is_some_and(|p| edits.contains_key(p))
        {
            pending.entries.push(entry.clone());
        }
    }
    for (name, version) in edits {
        check_edit_path(name)?;
        if let Some(file) = version {
            ensure!(!file.text.contains('\0'), "only text files can be edited");
            let bytes = file.text.as_bytes();
            ensure!(
                bytes.len() as u64 <= MAX_BYTES - pending.bytes,
                "edits exceed 64 MiB"
            );
            pending.store(
                format!("project/{name}"),
                std::io::Cursor::new(bytes),
                bytes.len() as u64,
                file.executable,
            )?;
        }
    }
    pending.entries.sort_by(|a, b| a.path().cmp(b.path()));
    let snapshot = store.import(pending.entries, None)?;
    check_files(&snapshot.manifest()?, test, deps)?;
    Ok(snapshot)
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
