//! One private FIFO wakes the supervisor on child exit or cancellation.
//! Bytes are hints. The durable cancellation marker and wait status decide the outcome.
use nix::{libc, sys::stat::Mode, unistd::mkfifo};
use signal_hook::{SigId, consts::SIGCHLD, low_level};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{FileTypeExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

const FIFO: &str = "wake.fifo";

pub(crate) struct Wake {
    path: PathBuf,
    pub(crate) file: File,
    signal: SigId,
}

impl Wake {
    pub(crate) fn new(dir: &Path) -> io::Result<Self> {
        let path = dir.join(FIFO);
        mkfifo(&path, Mode::S_IRUSR | Mode::S_IWUSR)?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
            .open(&path)?;
        let signal = low_level::pipe::register(SIGCHLD, file.try_clone()?)?;
        Ok(Self { path, file, signal })
    }
}

impl Drop for Wake {
    fn drop(&mut self) {
        low_level::unregister(self.signal);
        let _ = fs::remove_file(&self.path);
    }
}

pub(crate) fn notify(dir: &Path) {
    if let Ok(mut fifo) = OpenOptions::new()
        .write(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(dir.join(FIFO))
        && fifo.metadata().is_ok_and(|m| m.file_type().is_fifo())
    {
        let _ = fifo.write_all(&[1]);
    }
}
