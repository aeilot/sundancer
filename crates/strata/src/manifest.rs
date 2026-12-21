//! Portable manifests contain logical paths and checksums only. Every
//! external file must be rebound to an explicitly chosen local location.
use super::*;
use std::collections::BTreeSet;

fn valid_digest(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

pub(super) fn validate_label(label: Option<&str>) -> Result<()> {
    if let Some(name) = label {
        ensure!(
            valid_path(name) && !name.contains('/') && !name.starts_with("s-"),
            "invalid snapshot name"
        );
    }
    Ok(())
}

pub(super) fn content_id(entries: &[Entry]) -> Result<String> {
    let mut hash = Sha256::new();
    hash.update(b"sundancer/snapshot/1\0");
    hash.update(serde_json::to_vec(entries)?);
    Ok(format!("s-{}", &hex(hash.finalize())[..32]))
}

pub(super) fn validate_entries(entries: &[Entry], portable: bool) -> Result<()> {
    ensure!(
        (1..=MAX_ENTRIES).contains(&entries.len()),
        "invalid number of snapshot entries"
    );
    let mut paths = BTreeSet::new();
    let mut size = 0u64;
    let mut previous = "";
    for entry in entries {
        let name = entry.path();
        ensure!(
            valid_path(name) && name > previous && paths.insert(name.to_ascii_lowercase()),
            "invalid or duplicate snapshot path"
        );
        previous = name;
        match entry {
            Entry::File {
                size: len, digest, ..
            } => {
                ensure!(valid_digest(digest), "invalid file checksum");
                ensure!(
                    *len <= MAX_COPIED_BYTES - size,
                    "snapshot exceeds the size limit"
                );
                size += len;
            }
            Entry::External {
                location,
                version,
                digest,
                ..
            } => {
                ensure!(
                    if portable {
                        location.is_empty()
                    } else {
                        Path::new(location).is_absolute() && !location.contains('\0')
                    },
                    "invalid external location"
                );
                ensure!(
                    digest.as_deref().is_none_or(valid_digest),
                    "invalid external checksum"
                );
                ensure!(
                    version.as_ref().is_none_or(
                        |s| (1..=128).contains(&s.len()) && !s.chars().any(char::is_control)
                    ),
                    "invalid external version"
                );
            }
        }
    }
    // Prefix checks must work even with intervening paths like a.txt
    // between a and a/b. Also handle case-insensitive filesystems.
    for name in &paths {
        for (i, _) in name.match_indices('/') {
            ensure!(
                !paths.contains(&name[..i]),
                "snapshot path is both a file and a directory"
            );
        }
    }
    Ok(())
}

pub(super) fn verify_external(name: &str, location: &str, digest: Option<&str>) -> Result<()> {
    let path = Path::new(location);
    let available = if let Some(expected) = digest {
        digest_file(path).is_ok_and(|(got, _)| got == expected)
    } else {
        path.try_exists().unwrap_or(false)
    };
    ensure!(available, Unavailable(name.to_owned()));
    Ok(())
}

impl Snapshot {
    pub fn check(&self) -> Result<()> {
        validate_entries(&self.entries, false)?;
        ensure!(
            self.id == content_id(&self.entries)?,
            "snapshot integrity check failed"
        );
        Ok(())
    }

    pub fn manifest(&self) -> Result<Manifest> {
        self.check()?;
        let mut entries = self.entries.clone();
        for entry in &mut entries {
            if let Entry::External { location, .. } = entry {
                location.clear();
            }
        }
        Ok(Manifest {
            id: content_id(&entries)?,
            entries,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub id: String,
    pub entries: Vec<Entry>,
}

impl Manifest {
    pub fn check(&self) -> Result<()> {
        validate_entries(&self.entries, true)?;
        ensure!(
            self.id == content_id(&self.entries)?,
            "manifest integrity check failed"
        );
        Ok(())
    }

    pub fn objects(&self) -> Result<BTreeMap<String, u64>> {
        self.check()?;
        let mut files = BTreeMap::new();
        for item in &self.entries {
            if let Entry::File { digest, size, .. } = item {
                ensure!(
                    files
                        .insert(digest.clone(), *size)
                        .is_none_or(|old| old == *size),
                    "inconsistent object size"
                );
            }
        }
        Ok(files)
    }

    pub fn bind(&self, mut bindings: BTreeMap<String, PathBuf>) -> Result<Vec<Entry>> {
        self.check()?;
        let mut entries = self.entries.clone();
        for item in &mut entries {
            if let Entry::External {
                path,
                location,
                digest,
                ..
            } = item
            {
                let source = bindings
                    .remove(path)
                    .with_context(|| format!("set --external {path}=LOCAL_PATH"))?;
                *location = std::path::absolute(source)?
                    .to_str()
                    .context("external path must be UTF-8")?
                    .to_owned();
                verify_external(path, location, digest.as_deref())?;
            }
        }
        ensure!(bindings.is_empty(), "unused external binding");
        validate_entries(&entries, false)?;
        Ok(entries)
    }
}

impl Strata {
    pub fn objects_dir(&self) -> PathBuf {
        self.root.join("objects")
    }

    pub fn open_object(&self, digest: &str) -> Result<File> {
        ensure!(valid_digest(digest), "invalid digest");
        Ok(open_regular(&self.object(digest))?)
    }

    fn check_files(&self, entries: &[Entry]) -> Result<()> {
        validate_entries(entries, false)?;
        for entry in entries {
            if let Entry::File {
                path, digest, size, ..
            } = entry
            {
                let (got, len) = digest_file(&self.object(digest))?;
                ensure!(&got == digest && len == *size, "corrupt object for {path}");
            }
        }
        Ok(())
    }

    pub fn import(&self, entries: Vec<Entry>, name: Option<&str>) -> Result<Snapshot> {
        self.check_files(&entries)?;
        self.publish(entries, name)
    }

    /// Check an existing snapshot without materializing any copies. A declared
    /// external version alone is never reported as verified.
    pub fn verify(&self, snap: &Snapshot) -> Result<Vec<String>> {
        snap.check()?;
        self.check_files(&snap.entries)?;
        let mut unverified = Vec::new();
        for entry in &snap.entries {
            if let Entry::External {
                path,
                location,
                digest,
                ..
            } = entry
            {
                verify_external(path, location, digest.as_deref())?;
                if digest.is_none() {
                    unverified.push(path.clone());
                }
            }
        }
        Ok(unverified)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn check_all_ancestors_and_reject_nonportable_paths() {
        let file = |path: &str| Entry::File {
            path: path.into(),
            digest: "a".repeat(64),
            size: 1,
            executable: false,
        };
        for names in [
            vec!["a", "a.txt", "a/b"],
            vec!["A", "a"],
            vec!["../file"],
            vec!["B", "b/one"],
        ] {
            let items = names.into_iter().map(file).collect::<Vec<_>>();
            assert!(validate_entries(&items, true).is_err());
        }
        let external = Entry::External {
            path: "data".into(),
            location: "/private".into(),
            digest: None,
            version: None,
        };
        assert!(validate_entries(&[external], true).is_err());
    }

    #[test]
    fn changed_manifest_and_existing_staging_names_do_not_modify_a_view() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let strata = Strata::open(temp.path())?;
        let source = temp.path().join("input");
        fs::write(&source, "v1")?;
        let mut snap = strata.create(
            vec![Source::Copy {
                path: "run".into(),
                from: source,
            }],
            Some("one"),
        )?;
        let sibling = temp.path().join(".view.tmp");
        fs::create_dir(&sibling)?;
        fs::write(sibling.join("user"), "hello")?;
        let view = temp.path().join("view");
        strata.materialize(&snap, &view)?;
        assert_eq!(fs::read_to_string(sibling.join("user"))?, "hello");
        if let Entry::File { path, .. } = &mut snap.entries[0] {
            *path = "changed".into()
        }
        assert!(
            strata
                .materialize(&snap, &temp.path().join("view2"))
                .is_err()
        );
        fs::write(
            strata
                .root
                .join("snapshots")
                .join(format!("{}.json", snap.id)),
            serde_json::to_vec(&snap)?,
        )?;
        assert!(strata.get("one").is_err());
        Ok(())
    }
}
