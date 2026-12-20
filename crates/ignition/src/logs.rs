//! Drain both pipes fairly. A noisy job must not block cancellation or lose
//! its final bytes, even when its parent Worker has gone away.
use super::{Store, open_job_file, read_job_file};
use anyhow::{Context, Result};
use nix::{
    errno::Errno,
    fcntl::{FcntlArg, OFlag, fcntl},
    poll::{PollFd, PollFlags, poll},
};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom, Write},
    os::fd::{AsFd, OwnedFd},
    path::{Path, PathBuf},
    process::Child,
    time::{Duration, Instant},
};

pub const DEFAULT_LOG_BYTES: u64 = 8 * 1024 * 1024;
const BUFFER_SIZE: usize = 64 * 1024;

struct Segment {
    path: PathBuf,
    file: File,
    written: u64,
    limit: u64,
    previous: u64,
    dropped: u64,
}

impl Segment {
    fn open(path: PathBuf, limit: u64) -> io::Result<Self> {
        let file = open_job_file(path.clone())?;
        let written = file.metadata()?.len();
        Ok(Self {
            path,
            file,
            written,
            limit,
            previous: 0,
            dropped: 0,
        })
    }

    fn write(&mut self, mut data: &[u8]) -> io::Result<()> {
        while !data.is_empty() {
            if self.written >= self.limit {
                // Readers only hold this lock while opening a pair of descriptors.
                let guard = open_job_file(self.path.with_file_name("logs.lock"))?;
                guard.lock()?;
                fs::rename(&self.path, self.path.with_extension("log.1"))?;
                self.file = open_job_file(self.path.clone())?;
                self.dropped += self.previous;
                self.previous = self.written;
                self.written = 0;
            }
            let count = (self.limit - self.written).min(data.len() as u64) as usize;
            self.file.write_all(&data[..count])?;
            self.written += count as u64;
            data = &data[count..];
        }
        Ok(())
    }
}

struct Stream {
    pipe: Option<File>,
    sink: Option<Segment>,
}

impl Stream {
    fn new(path: PathBuf, limit: u64) -> io::Result<Self> {
        Ok(Self {
            pipe: None,
            sink: Some(Segment::open(path, limit)?),
        })
    }

    fn attach(&mut self, pipe: impl Into<OwnedFd>) -> Result<()> {
        let file = File::from(pipe.into());
        fcntl(&file, FcntlArg::F_SETFL(OFlag::O_NONBLOCK))?;
        self.pipe = Some(file);
        Ok(())
    }

    fn drain(&mut self, buf: &mut [u8]) {
        let Some(pipe) = self.pipe.as_mut() else {
            return;
        };
        // Cap one pass so a continuously writable stream cannot starve its peer.
        for _ in 0..4 {
            match pipe.read(buf) {
                Ok(0) => {
                    self.pipe = None;
                    return;
                }
                Ok(n) => {
                    if let Some(sink) = &mut self.sink
                        && let Err(e) = sink.write(&buf[..n])
                    {
                        // Keep draining after a disk error so the program can exit.
                        eprintln!("log write failed: {e}");
                        self.sink = None;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    eprintln!("log read failed: {e}");
                    self.pipe = None;
                    self.sink = None;
                    return;
                }
            }
        }
    }
}

pub(crate) struct Capture {
    streams: [Stream; 2],
    buffer: Box<[u8]>,
}

impl Capture {
    pub(crate) fn open(path: &Path, limit: u64) -> io::Result<Self> {
        Ok(Self {
            streams: [
                Stream::new(path.join("stdout.log"), limit)?,
                Stream::new(path.join("stderr.log"), limit)?,
            ],
            buffer: vec![0; BUFFER_SIZE].into_boxed_slice(),
        })
    }

    pub(crate) fn attach(&mut self, child: &mut Child) -> Result<()> {
        self.streams[0].attach(child.stdout.take().context("missing stdout")?)?;
        self.streams[1].attach(child.stderr.take().context("missing stderr")?)?;
        Ok(())
    }

    pub(crate) fn pump(&mut self, timeout: Duration, wake: Option<&File>) -> Result<bool> {
        let mut descriptors = self
            .streams
            .iter()
            .filter_map(|stream| stream.pipe.as_ref())
            .chain(wake)
            .map(|pipe| PollFd::new(pipe.as_fd(), PollFlags::POLLIN))
            .collect::<Vec<_>>();
        match poll(
            &mut descriptors,
            timeout.as_millis().clamp(1, u16::MAX as u128) as u16,
        ) {
            Ok(0) | Err(Errno::EINTR) => return Ok(false),
            Err(e) => return Err(e.into()),
            Ok(_) => {}
        }
        let notified = if let Some(mut file) = wake
            && descriptors
                .last()
                .is_some_and(|fd| fd.any().unwrap_or(false))
        {
            let _ = file.read(&mut self.buffer);
            true
        } else {
            false
        };
        for stream in &mut self.streams {
            stream.drain(&mut self.buffer);
        }
        Ok(notified)
    }

    pub(crate) fn finish(&mut self) -> Option<&'static str> {
        // A background descendant may have inherited a pipe. It cannot hold the
        // foreground job open indefinitely. Drain pending bytes before publishing.
        let until = Instant::now() + Duration::from_millis(250);
        while self.streams.iter().any(|stream| stream.pipe.is_some()) {
            if Instant::now() >= until || self.pump(Duration::from_millis(20), None).is_err() {
                return Some("log capture incomplete (open or unreadable pipe)");
            }
        }
        self.streams
            .iter()
            .any(|s| s.sink.is_none())
            .then_some("log capture incomplete (I/O error)")
    }

    pub(crate) fn dropped_bytes(&self) -> [Option<u64>; 2] {
        self.streams
            .each_ref()
            .map(|s| s.sink.as_ref().map(|sink| sink.dropped))
    }
}

impl Store {
    pub fn logs(&self, id: &str, stderr: bool, dest: impl Write) -> Result<()> {
        self.log_tail(id, stderr, None, dest)?;
        Ok(())
    }

    /// Copy a bounded snapshot of the retained files, oldest first. Returns the
    /// number of retained bytes skipped by this tail request.
    pub fn log_tail(
        &self,
        id: &str,
        stderr: bool,
        limit: Option<u64>,
        mut dest: impl Write,
    ) -> Result<u64> {
        let dir = self.path(id)?;
        self.lookup(id)?.context("job not found")?;
        super::directory(&dir)?;
        let path = dir.join(if stderr { "stderr.log" } else { "stdout.log" });
        let mut snapshot = Vec::with_capacity(2);
        {
            let guard = open_job_file(dir.join("logs.lock"))?;
            guard.lock_shared()?;
            match read_job_file(&path.with_extension("log.1")) {
                Ok(file) => snapshot.push((file.metadata()?.len(), file)),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
            let file = read_job_file(&path)?;
            snapshot.push((file.metadata()?.len(), file));
        }
        let total: u64 = snapshot.iter().map(|(length, _)| length).sum();
        let skipped = total.saturating_sub(limit.unwrap_or(total));
        let mut remaining = skipped;
        for (length, mut file) in snapshot {
            let offset = remaining.min(length);
            remaining -= offset;
            file.seek(SeekFrom::Start(offset))?;
            io::copy(&mut file.take(length - offset), &mut dest)?;
        }
        Ok(skipped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_preserves_order_across_write_boundaries() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("stdout.log");
        let mut log = Segment::open(path.clone(), 4)?;
        log.write(b"abc")?;
        log.write(b"defghijkl")?;
        assert_eq!(fs::read(path.with_extension("log.1"))?, b"efgh");
        assert_eq!(fs::read(&path)?, b"ijkl");
        log.write(b"mn")?;
        assert_eq!(fs::read(path.with_extension("log.1"))?, b"ijkl");
        assert_eq!(fs::read(path)?, b"mn");
        Ok(())
    }
}
