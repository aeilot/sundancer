//! Small private preferences and recovery indexes. A short writer lock
//! protects cross-process read-modify-write, readers see complete snapshots.
use anyhow::{Context, Result, ensure};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs::File,
    io::{ErrorKind, Read, Write},
    path::Path,
};
use sundancer_runtime::Ledger;

const LIMIT: u64 = 1024 * 1024;

pub(crate) fn load<T: DeserializeOwned + Default>(home: &Path, name: &'static str) -> Result<T> {
    let f = match Ledger::open_artifact(&home.join(name)) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(T::default()),
        Err(e) => return Err(e.into()),
    };
    ensure!(
        f.metadata()?.len() <= LIMIT,
        "oversized private state {name}"
    );
    serde_json::from_reader(f.take(LIMIT + 1))
        .with_context(|| format!("invalid private state {name}"))
}

pub(crate) fn lock(home: &Path, name: &'static str) -> Result<File> {
    let path = home.join(name);
    let f = match File::create_new(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Ledger::open_artifact(&path)?,
        Err(e) => return Err(e.into()),
    };
    Ok(f)
}

pub(crate) fn change<T: DeserializeOwned + Serialize + Default, R>(
    home: &Path,
    name: &'static str,
    lock_name: &'static str,
    write: impl FnOnce(&mut T) -> Result<R>,
) -> Result<R> {
    let lock = lock(home, lock_name)?;
    lock.lock()?;
    let mut value = load::<T>(home, name)?;
    let before = serde_json::to_vec(&value)?;
    let result = write(&mut value)?;
    let bytes = serde_json::to_vec(&value)?;
    if bytes != before {
        ensure!(
            bytes.len() < LIMIT as usize,
            "private state {name} too large"
        );
        let mut tmp = tempfile::NamedTempFile::new_in(home)?;
        tmp.write_all(&bytes)?;
        tmp.write_all(b"\n")?;
        tmp.as_file().sync_all()?;
        tmp.persist(home.join(name))?;
        File::open(home)?.sync_all()?;
    }
    Ok(result)
}
