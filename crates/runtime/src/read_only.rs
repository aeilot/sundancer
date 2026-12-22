//! Shared by diagnostics and interactive history lookups. Never create or
//! upgrade stores while the user is reading local state.
use rusqlite::{Connection, OpenFlags};
use std::{fs, io::ErrorKind, path::Path, time::Duration};

// Do not run migrations or mistake a locked store for zero outstanding work.
// All SQL expressions and paths below are constants. Missing stores are normal
// before first use. A link or a damaged store is reported as unavailable.
pub(crate) fn read<T: Default>(
    home: &Path,
    relative: &'static str,
    timeout: Duration,
    query: impl FnOnce(&Connection) -> rusqlite::Result<T>,
) -> Option<T> {
    let file = home.join(relative);
    for path in file
        .ancestors()
        .take_while(|p| p.starts_with(home))
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Some(T::default()),
            Ok(meta) if path == file && meta.is_file() => {}
            Ok(meta) if path != file && meta.is_dir() => {}
            _ => return None,
        }
    }
    let db = Connection::open_with_flags(
        file,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .ok()?;
    db.busy_timeout(timeout).ok()?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;")
        .ok()?;
    query(&db).ok()
}
