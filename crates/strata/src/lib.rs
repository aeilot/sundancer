//! Strata: content-addressed snapshots of experiment inputs.
//!
//! A snapshot pins the bytes of small mutable inputs (scripts, configs) and
//! records large external inputs by reference with optional verification.
//! Materializing a snapshot gives each task a private, writable directory;
//! external inputs stay in place and are read only with explicit opt-in.
use anyhow::{Context, Result, bail, ensure};
use nix::{libc, unistd::Uid};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fmt,
    fs::{self, File, OpenOptions},
    io::{self, Read},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt, symlink},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

mod manifest;
pub use manifest::Manifest;
use manifest::{content_id, validate_entries, validate_label, verify_external};

pub const MAX_ENTRIES: usize = 10_000;
pub const MAX_COPIED_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Entry {
    /// Bytes owned by the snapshot.
    File {
        path: String,
        digest: String,
        size: u64,
        executable: bool,
    },
    /// An input that stays where it is. `version` is what the user declared;
    /// Optional SHA-256 pins a regular file's contents at admission.
    External {
        path: String,
        location: String,
        version: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        digest: Option<String>,
    },
}

impl Entry {
    pub fn path(&self) -> &str {
        match self {
            Self::File { path, .. } | Self::External { path, .. } => path,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub id: String,
    pub entries: Vec<Entry>,
    pub created_ms: i64,
}

impl Snapshot {
    pub fn entry(&self, path: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.path() == path)
    }
}

/// What to put in a new snapshot.
pub enum Source {
    /// Copy a file, or every regular file below a directory, under `path`.
    Copy { path: String, from: PathBuf },
    /// Refer to data in place.
    External {
        path: String,
        location: PathBuf,
        version: Option<String>,
    },
}

/// Availability of one input in a materialized view.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub path: String,
    pub kind: String,
    pub digest: Option<String>,
    pub location: Option<String>,
    pub version: Option<String>,
    /// True only for bytes checked against a digest at materialization.
    pub verified: bool,
}

/// An external input is missing. A missing input is never treated as empty.
#[derive(Debug)]
pub struct Unavailable(pub String);
impl fmt::Display for Unavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "input {} is unavailable", self.0)
    }
}
impl std::error::Error for Unavailable {}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn hex(bytes: impl AsRef<[u8]>) -> String {
    bytes.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// Relative, normalized, portable logical paths. `a/b.txt` is fine; `../x`,
/// `/x`, `a//b`, `.hidden` and spaces are not.
pub fn valid_path(path: &str) -> bool {
    (1..=255).contains(&path.len())
        && path.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('.')
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        })
}

pub fn valid_id(id: &str) -> bool {
    id.len() == 34 && id.starts_with("s-") && id[2..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn private_dir(path: &Path) -> Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_dir() && meta.uid() == Uid::effective().as_raw(),
        "expected a private directory: {}",
        path.display()
    );
    Ok(())
}

fn open_regular(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    Ok(file)
}

pub fn digest_file(path: &Path) -> Result<(String, u64)> {
    let mut file = open_regular(path)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        hash.update(&buf[..n]);
    }
    Ok((hex(hash.finalize()), total))
}

pub struct Strata {
    root: PathBuf,
}

impl Strata {
    pub fn open(home: &Path) -> Result<Self> {
        let root = home.join("strata");
        for dir in ["objects", "snapshots", "labels", "tmp"] {
            private_dir(&root.join(dir))?;
        }
        Ok(Self { root })
    }

    fn object(&self, digest: &str) -> PathBuf {
        self.root.join("objects").join(digest)
    }

    fn tmp(&self) -> PathBuf {
        self.root
            .join("tmp")
            .join(uuid::Uuid::new_v4().simple().to_string())
    }

    /// Store one file by content. fs::copy can use a filesystem clone.
    fn ingest(&self, from: &Path) -> Result<(String, u64, bool)> {
        let meta = fs::symlink_metadata(from)?;
        ensure!(meta.is_file(), "{} is not a regular file", from.display());
        let executable = meta.mode() & 0o111 != 0;
        ensure!(
            meta.len() <= MAX_COPIED_BYTES,
            "input too large, use an external entry"
        );
        let tmp = self.tmp();
        fs::copy(from, &tmp).with_context(|| format!("copy {}", from.display()))?;
        // Digest the copy, not the source, which may still be changing.
        let (digest, size) = digest_file(&tmp)?;
        let target = self.object(&digest);
        if target.try_exists()? {
            fs::remove_file(&tmp)?;
            ensure!(
                digest_file(&target)? == (digest.clone(), size),
                "stored object failed verification"
            );
        } else {
            fs::set_permissions(&tmp, fs::Permissions::from_mode(0o400))?;
            fs::rename(&tmp, &target)?;
        }
        Ok((digest, size, executable))
    }

    pub fn create(&self, sources: Vec<Source>, label: Option<&str>) -> Result<Snapshot> {
        self.create_with_checks(sources, label, false)
    }

    pub fn create_with_checks(
        &self,
        sources: Vec<Source>,
        label: Option<&str>,
        verify_external: bool,
    ) -> Result<Snapshot> {
        validate_label(label)?;
        let mut entries: BTreeMap<String, Entry> = BTreeMap::new();
        let mut copied = 0u64;
        let add = |entry: Entry, entries: &mut BTreeMap<String, Entry>| -> Result<()> {
            let path = entry.path().to_owned();
            ensure!(valid_path(&path), "invalid snapshot path {path}");
            ensure!(
                entries.insert(path.clone(), entry).is_none(),
                "duplicate snapshot path {path}"
            );
            ensure!(entries.len() <= MAX_ENTRIES, "too many entries");
            Ok(())
        };
        for source in sources {
            match source {
                Source::Copy { path, from } => {
                    let meta = fs::symlink_metadata(&from)
                        .with_context(|| format!("read {}", from.display()))?;
                    let files: Vec<(String, PathBuf)> = if meta.is_dir() {
                        walk(&from)?
                            .into_iter()
                            .map(|(rel, abs)| (format!("{path}/{rel}"), abs))
                            .collect()
                    } else {
                        vec![(path, from)]
                    };
                    for (path, from) in files {
                        let (digest, size, executable) = self.ingest(&from)?;
                        copied += size;
                        ensure!(
                            copied <= MAX_COPIED_BYTES,
                            "copied inputs exceed {MAX_COPIED_BYTES} bytes; refer to large data with an external entry"
                        );
                        add(
                            Entry::File {
                                path,
                                digest,
                                size,
                                executable,
                            },
                            &mut entries,
                        )?;
                    }
                }
                Source::External {
                    path,
                    location,
                    version,
                } => {
                    ensure!(location.is_absolute(), "external location must be absolute");
                    ensure!(
                        location.try_exists()?,
                        "external input {} not found",
                        location.display()
                    );
                    if let Some(v) = &version {
                        ensure!(
                            (1..=128).contains(&v.len()) && !v.chars().any(char::is_control),
                            "invalid version"
                        );
                    }
                    let digest = if verify_external {
                        Some(
                            digest_file(&location)
                                .with_context(|| {
                                    format!("external input {path} must be a regular file")
                                })?
                                .0,
                        )
                    } else {
                        None
                    };
                    let location = location
                        .to_str()
                        .context("external location must be UTF-8")?
                        .to_owned();
                    add(
                        Entry::External {
                            path,
                            location,
                            version,
                            digest,
                        },
                        &mut entries,
                    )?;
                }
            }
        }
        self.publish(entries.into_values().collect(), label)
    }

    fn publish(&self, entries: Vec<Entry>, label: Option<&str>) -> Result<Snapshot> {
        validate_label(label)?;
        validate_entries(&entries, false)?;
        let id = content_id(&entries)?;
        let path = self.root.join("snapshots").join(format!("{id}.json"));
        let snapshot = match self.read(&path)? {
            Some(existing) => existing,
            None => {
                let snapshot = Snapshot {
                    id: id.clone(),
                    entries,
                    created_ms: now_ms(),
                };
                let tmp = self.tmp();
                fs::write(&tmp, serde_json::to_vec_pretty(&snapshot)?)?;
                fs::rename(&tmp, &path)?;
                snapshot
            }
        };
        if let Some(label) = label {
            let file = self.root.join("labels").join(label);
            match fs::read_to_string(&file) {
                Ok(old) if old.trim() != id => {
                    bail!("snapshot name {label} already refers to {}", old.trim())
                }
                Ok(_) => {}
                Err(err) if err.kind() == io::ErrorKind::NotFound => {
                    let tmp = self.tmp();
                    fs::write(&tmp, &id)?;
                    let linked = fs::hard_link(&tmp, &file);
                    fs::remove_file(tmp)?;
                    if let Err(err) = linked {
                        ensure!(
                            err.kind() == io::ErrorKind::AlreadyExists
                                && fs::read_to_string(&file)?.trim() == id,
                            "snapshot name {label} is not available"
                        );
                    }
                }
                Err(err) => return Err(err.into()),
            }
        }
        Ok(snapshot)
    }

    fn read(&self, path: &Path) -> Result<Option<Snapshot>> {
        match fs::read(path) {
            Ok(bytes) => {
                let snap: Snapshot = serde_json::from_slice(&bytes)?;
                snap.check()?;
                ensure!(
                    path.file_stem().and_then(|p| p.to_str()) == Some(&snap.id),
                    "snapshot id mismatch"
                );
                Ok(Some(snap))
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Look up by id or by name.
    pub fn get(&self, key: &str) -> Result<Snapshot> {
        let id = if valid_id(key) {
            key.to_owned()
        } else {
            ensure!(valid_path(key) && !key.contains('/'), "unknown snapshot");
            fs::read_to_string(self.root.join("labels").join(key))
                .map(|s| s.trim().to_owned())
                .map_err(|_| anyhow::anyhow!("unknown snapshot {key}"))?
        };
        ensure!(valid_id(&id), "unknown snapshot");
        self.read(&self.root.join("snapshots").join(format!("{id}.json")))?
            .with_context(|| format!("unknown snapshot {key}"))
    }

    pub fn list(&self) -> Result<Vec<(Snapshot, Vec<String>)>> {
        let mut labels: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for entry in fs::read_dir(self.root.join("labels"))? {
            let entry = entry?;
            if let (Ok(name), Ok(id)) = (
                entry.file_name().into_string(),
                fs::read_to_string(entry.path()),
            ) {
                labels.entry(id.trim().to_owned()).or_default().push(name);
            }
        }
        let mut out = Vec::new();
        for entry in fs::read_dir(self.root.join("snapshots"))? {
            let name = entry?.file_name().into_string().unwrap_or_default();
            if let Some(id) = name.strip_suffix(".json")
                && valid_id(id)
            {
                let snap = self.get(id)?;
                let names = labels.remove(id).unwrap_or_default();
                out.push((snap, names));
            }
        }
        out.sort_by_key(|(s, _)| (s.created_ms, s.id.clone()));
        Ok(out)
    }

    /// Build a private, writable view of `snapshot` at `dir`, which must not
    /// exist. Copied files are checked against their digest; external inputs
    /// are linked in place. Only explicitly pinned references are hashed.
    pub fn materialize(&self, snapshot: &Snapshot, dir: &Path) -> Result<Vec<Input>> {
        snapshot.check()?;
        ensure!(
            fs::symlink_metadata(dir).is_err_and(|e| e.kind() == io::ErrorKind::NotFound),
            "{} already exists",
            dir.display()
        );
        let parent = dir.parent().context("no parent")?;
        let staging_dir = tempfile::Builder::new()
            .prefix(".strata-")
            .tempdir_in(parent)?;
        let staging = staging_dir.path();
        let mut inputs = Vec::new();
        for entry in &snapshot.entries {
            let target = staging.join(entry.path());
            if let Some(up) = target.parent() {
                private_dir(up)?;
            }
            match entry {
                Entry::File {
                    path,
                    digest,
                    size,
                    executable,
                } => {
                    let object = self.object(digest);
                    fs::copy(&object, &target)
                        .with_context(|| format!("snapshot object for {path} is missing"))?;
                    fs::set_permissions(
                        &target,
                        fs::Permissions::from_mode(if *executable { 0o700 } else { 0o600 }),
                    )?;
                    let (got, len) = digest_file(&target)?;
                    ensure!(
                        &got == digest && len == *size,
                        "snapshot object for {path} is corrupted"
                    );
                    inputs.push(Input {
                        path: path.clone(),
                        kind: "file".into(),
                        digest: Some(digest.clone()),
                        location: None,
                        version: None,
                        verified: true,
                    });
                }
                Entry::External {
                    path,
                    location,
                    version,
                    digest,
                } => {
                    verify_external(path, location, digest.as_deref())?;
                    symlink(location, &target)?;
                    inputs.push(Input {
                        path: path.clone(),
                        kind: "external".into(),
                        digest: digest.clone(),
                        location: Some(location.clone()),
                        version: version.clone(),
                        verified: digest.is_some(),
                    });
                }
            }
        }
        fs::rename(staging, dir)?;
        Ok(inputs)
    }
}

/// Regular files below `root`, as portable relative paths. Symlinks and
/// special files are refused rather than silently skipped.
fn walk(root: &Path) -> Result<Vec<(String, PathBuf)>> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            let kind = entry.file_type()?;
            if kind.is_dir() {
                stack.push(path);
            } else if kind.is_file() {
                let rel = path.strip_prefix(root)?;
                let parts: Option<Vec<&str>> = rel
                    .components()
                    .map(|c| match c {
                        Component::Normal(s) => s.to_str(),
                        _ => None,
                    })
                    .collect();
                let rel = parts.context("non UTF-8 path")?.join("/");
                out.push((rel, path));
            } else {
                bail!("{} is not a regular file or directory", path.display());
            }
            ensure!(out.len() <= MAX_ENTRIES, "too many files");
        }
    }
    out.sort();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, Strata) {
        let dir = tempfile::tempdir().unwrap();
        let strata = Strata::open(&dir.path().join("home")).unwrap();
        (dir, strata)
    }

    #[test]
    fn snapshot_pins_content_and_views_are_isolated() -> Result<()> {
        let (dir, strata) = setup();
        let script = dir.path().join("run.sh");
        fs::write(&script, "echo v1\n")?;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755))?;
        let conf = dir.path().join("conf");
        fs::create_dir_all(conf.join("sub"))?;
        fs::write(conf.join("a.json"), "{}")?;
        fs::write(conf.join("sub/b.json"), "{}")?;
        let snap = strata.create(
            vec![
                Source::Copy {
                    path: "run.sh".into(),
                    from: script.clone(),
                },
                Source::Copy {
                    path: "conf".into(),
                    from: conf,
                },
            ],
            Some("baseline"),
        )?;
        let paths: Vec<_> = snap.entries.iter().map(Entry::path).collect();
        assert_eq!(paths, ["conf/a.json", "conf/sub/b.json", "run.sh"]);
        // Identical content is stored once.
        let objects = fs::read_dir(strata.root.join("objects"))?.count();
        assert_eq!(objects, 2);
        assert_eq!(strata.get("baseline")?, snap);

        // Editing the source afterwards does not change the snapshot.
        fs::write(&script, "echo v2\n")?;
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        strata.materialize(&snap, &a)?;
        strata.materialize(&snap, &b)?;
        assert_eq!(fs::read_to_string(a.join("run.sh"))?, "echo v1\n");
        assert!(fs::metadata(a.join("run.sh"))?.mode() & 0o100 != 0);
        // Each view is writable and private to its task.
        fs::write(a.join("run.sh"), "echo changed\n")?;
        assert_eq!(fs::read_to_string(b.join("run.sh"))?, "echo v1\n");
        let again = dir.path().join("c");
        strata.materialize(&snap, &again)?;
        assert_eq!(fs::read_to_string(again.join("run.sh"))?, "echo v1\n");

        // Same content, same id; a name cannot be moved to other content.
        let same = strata.create(
            vec![Source::Copy {
                path: "run.sh".into(),
                from: a.join("run.sh"),
            }],
            Some("baseline"),
        );
        assert!(same.is_err());
        Ok(())
    }

    #[test]
    fn external_inputs_stay_in_place_and_missing_ones_block() -> Result<()> {
        let (dir, strata) = setup();
        let data = dir.path().join("dataset");
        fs::create_dir(&data)?;
        fs::write(data.join("part-0"), vec![7u8; 4 << 20])?;
        let snap = strata.create(
            vec![Source::External {
                path: "data".into(),
                location: data.clone(),
                version: Some("v3".into()),
            }],
            None,
        )?;
        // Nothing of the dataset was read into the object store.
        assert_eq!(fs::read_dir(strata.root.join("objects"))?.count(), 0);
        let view = dir.path().join("view");
        let inputs = strata.materialize(&snap, &view)?;
        assert!(fs::symlink_metadata(view.join("data"))?.is_symlink());
        assert_eq!(fs::read(view.join("data/part-0"))?.len(), 4 << 20);
        assert!(!inputs[0].verified && inputs[0].version.as_deref() == Some("v3"));

        fs::rename(&data, dir.path().join("moved"))?;
        let err = strata
            .materialize(&snap, &dir.path().join("view2"))
            .unwrap_err();
        assert!(err.is::<Unavailable>());
        assert!(!dir.path().join("view2").exists());
        Ok(())
    }

    #[test]
    fn paths_are_portable_and_unambiguous() {
        for bad in ["", "/a", "a//b", "../a", "a/../b", ".git", "a b", "a/"] {
            assert!(!valid_path(bad), "{bad}");
        }
        assert!(valid_path("conf/sub/b.json"));
        let (dir, strata) = setup();
        let f = dir.path().join("f");
        fs::write(&f, "x").unwrap();
        let clash = strata.create(
            vec![
                Source::Copy {
                    path: "a".into(),
                    from: f.clone(),
                },
                Source::Copy {
                    path: "a/b".into(),
                    from: f,
                },
            ],
            None,
        );
        assert!(clash.is_err());
    }
}
