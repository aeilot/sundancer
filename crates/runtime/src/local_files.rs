//! Descriptor-relative access shared by the project uploader and the
//! read-only workspace browser. Each caller still chooses its own allowlist.
use anyhow::{Result, ensure};
use rustix::fs::{AtFlags, FileType, Mode, OFlags, openat, statat};
use std::{fs::File, os::unix::fs::MetadataExt};

pub(crate) fn open_child(parent: &File, name: &str) -> Result<File> {
    ensure!(
        !name.is_empty() && !name.starts_with('.') && !name.contains('/'),
        "expected a single visible path component"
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
