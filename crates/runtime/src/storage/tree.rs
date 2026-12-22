//! Prune through directory descriptors. No strings from user scripts ever
//! become absolute paths. A malformed entry protects the entire candidate.
use anyhow::{Result, ensure};
use rustix::fs::{self, AtFlags, Dir, FileType, Mode, OFlags, Stat};
use std::{
    ffi::{CStr, CString},
    fs::File,
    path::Path,
};

use super::Usage;

fn flags() -> OFlags {
    OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK
}

pub(super) fn root(home: &Path) -> Result<File> {
    Ok(fs::open(home, flags(), Mode::empty())?.into())
}

fn child(parent: &File, name: &CStr) -> rustix::io::Result<File> {
    #[cfg(target_os = "linux")]
    let fd = fs::openat2(
        parent,
        name,
        flags(),
        Mode::empty(),
        fs::ResolveFlags::BENEATH | fs::ResolveFlags::NO_SYMLINKS | fs::ResolveFlags::NO_XDEV,
    )?;
    #[cfg(not(target_os = "linux"))]
    let fd = fs::openat(parent, name, flags(), Mode::empty())?;
    Ok(fd.into())
}

pub(super) fn descend(parent: &File, name: &str) -> Result<Option<File>> {
    ensure!(!name.is_empty() && !matches!(name, "." | "..") && !name.contains('/'));
    let dir = match child(parent, &CString::new(name)?) {
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        result => result?,
    };
    ensure!(
        fs::fstat(&dir)?.st_dev == fs::fstat(parent)?.st_dev,
        "different filesystem"
    );
    Ok(Some(dir))
}

#[derive(PartialEq)]
struct Stamp {
    device: u64,
    inode: u64,
    directory: bool,
    bytes: u64,
    modified: i128,
}

impl Stamp {
    #[allow(clippy::unnecessary_cast)]
    fn from(meta: &Stat) -> Result<Self> {
        let directory = match FileType::from_raw_mode(meta.st_mode) {
            FileType::Directory => true,
            FileType::RegularFile if meta.st_nlink == 1 => false,
            _ => anyhow::bail!("linked or special file"),
        };
        Ok(Self {
            device: meta.st_dev as u64,
            inode: meta.st_ino as u64,
            directory,
            bytes: if directory {
                0
            } else {
                meta.st_size.try_into()?
            },
            modified: i128::from(meta.st_mtime) * 1_000_000_000 + i128::from(meta.st_mtime_nsec),
        })
    }
}

/// A single attempt may contain a build tree. Bound depth, memory and the
/// number of directory entries even when it is full of empty files.
struct Entry {
    name: CString,
    stamp: Stamp,
    entries: Vec<Entry>,
}

impl Entry {
    fn scan(
        parent: &File,
        name: &CStr,
        stamp: Stamp,
        budget: &mut usize,
        depth: usize,
    ) -> Result<Self> {
        ensure!(depth <= 64 && *budget > 0, "scan limit");
        *budget -= 1;
        let mut entries = Vec::new();
        if stamp.directory {
            let dir = child(parent, name)?;
            ensure!(
                Stamp::from(&fs::fstat(&dir)?)? == stamp,
                "directory changed"
            );
            for item in Dir::read_from(&dir)? {
                let item = item?;
                let part = item.file_name();
                if matches!(part.to_bytes(), b"." | b"..") {
                    continue;
                }
                let meta = fs::statat(&dir, part, AtFlags::SYMLINK_NOFOLLOW)?;
                let id = Stamp::from(&meta)?;
                ensure!(id.device == stamp.device, "different filesystem");
                entries.push(Self::scan(&dir, part, id, budget, depth + 1)?);
            }
        }
        Ok(Self {
            name: name.into(),
            stamp,
            entries,
        })
    }

    fn eligible(&self, cutoff: i128) -> bool {
        self.stamp.modified <= cutoff && self.entries.iter().all(|e| e.eligible(cutoff))
    }

    fn visit(&self, parent: &File, removed: &mut Usage) -> Result<()> {
        let name = self.name.as_c_str();
        let meta = fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW)?;
        ensure!(Stamp::from(&meta)? == self.stamp, "cache changed");
        if self.stamp.directory {
            let dir = child(parent, name)?;
            ensure!(
                Stamp::from(&fs::fstat(&dir)?)? == self.stamp,
                "directory changed"
            );
            for entry in &self.entries {
                entry.visit(&dir, removed)?;
            }
            let meta = fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW)?;
            ensure!(
                meta.st_dev == fs::fstat(&dir)?.st_dev && meta.st_ino == fs::fstat(&dir)?.st_ino
            );
            fs::unlinkat(parent, name, AtFlags::REMOVEDIR)?;
        } else {
            fs::unlinkat(parent, name, AtFlags::empty())?;
            removed.file(self.stamp.bytes);
        }
        Ok(())
    }

    fn count(&self, usage: &mut Usage) {
        if !self.stamp.directory {
            usage.file(self.stamp.bytes);
        }
        for e in &self.entries {
            e.count(usage);
        }
    }
}

pub(super) struct Scan {
    pub remaining: usize,
    pub cutoff_ms: i64,
    pub apply: bool,
}

impl Scan {
    pub fn candidate(
        &mut self,
        dir: &File,
        name: &CStr,
        finished_ms: i64,
        row: &mut super::Project,
    ) -> Result<()> {
        let stat = match fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) {
            Err(rustix::io::Errno::NOENT) => return Ok(()),
            result => result?,
        };
        let stamp = Stamp::from(&stat)?;
        ensure!(
            stat.st_dev == fs::fstat(dir)?.st_dev,
            "different filesystem"
        );
        ensure!(
            stamp.directory == matches!(name.to_bytes(), b"work" | b"incoming"),
            "unexpected cache type"
        );
        let tree = Entry::scan(dir, name, stamp, &mut self.remaining, 0)?;
        tree.count(&mut row.cache);
        if finished_ms > self.cutoff_ms || !tree.eligible(i128::from(self.cutoff_ms) * 1_000_000) {
            return Ok(());
        }
        // Never unlink a transfer lock while the delivery that owns it is
        // still acknowledging a fast job. A terminal attempt cannot start a
        // second transfer with this identity.
        let _lock = if name == c"incoming" {
            let incoming = child(dir, name)?;
            Some(lock(&incoming, c".transfer.lock")?)
        } else {
            None
        };
        tree.count(&mut row.eligible);
        if self.apply {
            tree.visit(dir, &mut row.removed)?;
        }
        Ok(())
    }
}

pub(super) fn lock(dir: &File, name: &CStr) -> Result<File> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
    let file = File::from(fs::openat(dir, name, flags, Mode::empty())?);
    ensure!(!Stamp::from(&fs::fstat(&file)?)?.directory);
    file.try_lock()?;
    Ok(file)
}
