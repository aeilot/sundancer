//! A status probe briefly acquires the same file lock as a controller. Use
//! a second, short-lived lock to prevent probes from looking like controllers
//! to each other or making a newly spawned controller exit. The lifetime lock
//! and its path stay compatible with controllers started by earlier releases.
use std::fs::{File, TryLockError};
use std::io;

pub(crate) fn claim(gate: File, lease: File) -> io::Result<File> {
    gate.lock()?;
    lease.try_lock()?;
    Ok(lease)
}

pub(crate) fn active(gate: File, lease: File) -> io::Result<bool> {
    gate.lock()?;
    let observed = lease.try_lock();
    // Release a successful probe before dropping the gate.
    drop(lease);
    match observed {
        Ok(()) => Ok(false),
        Err(TryLockError::WouldBlock) => Ok(true),
        Err(TryLockError::Error(error)) => Err(error),
    }
}
