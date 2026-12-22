//! Private bookmarks for read-only checks across terminal sessions. Losing
//! this file can only interrupt notifications, never change execution.
use crate::{harness, ledger::private_dir, review::Delivery, valid_id};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};
use std::time::Duration;
use sundancer_beacon::{Device, Dial, Roster, wire::Failure};

pub const MAX_TASKS: usize = 16;
pub const MAX_REVIEWS: usize = 8;

/// Only connection setup and read-only RPCs may use this classification.
/// A refusal or a bad receipt must never start another polling cycle.
#[derive(Debug)]
pub struct Disconnected;

impl std::fmt::Display for Disconnected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("worker unavailable")
    }
}

pub(crate) fn classify(error: anyhow::Error) -> anyhow::Error {
    let retry = if let Some(failure) = error.downcast_ref::<Failure>() {
        failure.retryable && matches!(failure.code.as_str(), "BUSY" | "NOT_READY" | "NO_QUORUM")
    } else if let Some(refusal) = error.downcast_ref::<crate::Refusal>() {
        matches!(refusal.0, "BUSY" | "NOT_READY" | "NO_QUORUM")
    } else {
        true
    };
    if retry {
        error.context(Disconnected)
    } else {
        error
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Task {
    pub device: String,
    pub revision: u64,
    pub mission: String,
    pub id: String,
}

impl Task {
    pub fn new(dev: &Device, device: &str, mission: &str, id: &str) -> Result<Self> {
        ensure!(valid_id(mission), "invalid mission");
        harness::validate_task(id)?;
        Ok(Self {
            device: device.into(),
            revision: dev.member(device)?,
            mission: mission.into(),
            id: id.into(),
        })
    }

    pub fn in_roster(&self, owner: &str, roster: &Roster) -> bool {
        roster.members.contains_key(owner)
            && roster.members.get(&self.device) == Some(&self.revision)
    }

    pub fn current(&self, dev: &Device) -> Result<bool> {
        Ok(self.in_roster(&dev.id().to_string(), &dev.roster()?))
    }

    /// Check the exact attempt. Status reads cannot submit work. After a
    /// route fails the caller can allow discovery for this identity alone.
    pub async fn status(&self, dev: &Device, discover: bool) -> Result<serde_json::Value> {
        let attempt = harness::attempt(&self.id)?;
        ensure!(
            valid_id(&self.mission) && self.current(dev)?,
            "stale task membership"
        );
        let dial = Dial {
            no_mdns: !discover,
            ..Default::default()
        };
        let h = harness::Harness::connect(dev, &self.device, dial)
            .await
            .map_err(classify)?;
        ensure!(self.current(dev)?, "task membership changed");
        let status = h
            .worker
            .status(&self.mission, &attempt)
            .await
            .map_err(classify);
        let receipt = status.and_then(|v| h.receipt(&self.mission, &self.id, v));
        h.close().await;
        ensure!(self.current(dev)?, "task membership changed");
        receipt
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Bookmark {
    Task(Task),
    Approval(String),
}

fn open(dev: &Device) -> Result<Connection> {
    let root = dev.home().canonicalize()?.join("runtime");
    private_dir(&root)?;
    let db = Connection::open_with_flags(
        root.join("following.db"),
        OpenFlags::default() | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    db.busy_timeout(Duration::from_millis(200))?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS following(
         owner TEXT NOT NULL, device TEXT NOT NULL, revision INTEGER NOT NULL,
         mission TEXT NOT NULL, item TEXT NOT NULL,
         UNIQUE(owner,device,revision,mission,item)
        ) STRICT;",
    )?;
    Ok(db)
}

impl Bookmark {
    // Deliveries are local. The outbox already binds them to every target
    // revision. The empty device cannot collide with a member's identity.
    fn fields(&self) -> (&str, u64, &str, &str, usize) {
        match self {
            Self::Task(t) => (&t.device, t.revision, &t.mission, &t.id, MAX_TASKS),
            Self::Approval(id) => ("", 0, "", id, MAX_REVIEWS),
        }
    }

    pub fn remember(&self, dev: &Device) -> Result<()> {
        let mut db = open(dev)?;
        let owner = dev.id().to_string();
        let (peer, rev, mission, id, limit) = self.fields();
        ensure!(valid_id(id), "invalid tracking ID");
        if let Self::Task(t) = self {
            ensure!(
                t.current(dev)? && valid_id(mission),
                "invalid task membership"
            );
            harness::validate_task(id)?;
        }
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT OR REPLACE INTO following(owner,device,revision,mission,item)
            VALUES(?1,?2,?3,?4,?5)",
            params![owner, peer, rev, mission, id],
        )?;
        tx.execute(
            "DELETE FROM following WHERE rowid IN (
            SELECT rowid FROM following WHERE owner=?1 AND (device='')=?2
            ORDER BY rowid DESC LIMIT -1 OFFSET ?3)",
            params![owner, peer.is_empty(), limit],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn forget(&self, dev: &Device) -> Result<()> {
        let (peer, rev, mission, id, _) = self.fields();
        open(dev)?.execute(
            "DELETE FROM following WHERE owner=?1 AND device=?2
            AND revision=?3 AND mission=?4 AND item=?5",
            params![dev.id().to_string(), peer, rev, mission, id],
        )?;
        Ok(())
    }
}

/// Most recent first. Never revive a subscription across a leave and rejoin.
pub fn restore(dev: &Device) -> Result<Vec<Bookmark>> {
    let db = open(dev)?;
    let mut stmt = db.prepare(
        "SELECT device,revision,mission,item FROM following WHERE owner=?1
         ORDER BY rowid DESC LIMIT ?2",
    )?;
    let rows = stmt
        .query_map(
            params![dev.id().to_string(), MAX_TASKS + MAX_REVIEWS],
            |row| {
                let device: String = row.get(0)?;
                let id: String = row.get(3)?;
                Ok(if device.is_empty() {
                    Bookmark::Approval(id)
                } else {
                    Bookmark::Task(Task {
                        device,
                        revision: row.get(1)?,
                        mission: row.get(2)?,
                        id,
                    })
                })
            },
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(stmt);
    drop(db);
    let mut out = Vec::new();
    let roster = dev.roster()?;
    let owner = dev.id().to_string();
    for entry in rows {
        let live = match &entry {
            Bookmark::Task(t) => {
                t.in_roster(&owner, &roster)
                    && valid_id(&t.mission)
                    && harness::validate_task(&t.id).is_ok()
            }
            Bookmark::Approval(id) if valid_id(id) => match Delivery::load(dev, id) {
                // A busy outbox is not proof that an approval expired.
                Err(e) if e.is::<rusqlite::Error>() => return Err(e),
                result => result.is_ok(),
            },
            Bookmark::Approval(_) => false,
        };
        if live {
            out.push(entry);
        } else {
            entry.forget(dev)?;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polling_stops_on_a_refusal_even_with_a_spurious_retry_flag() {
        for code in [
            "DENIED",
            "NOT_FOUND",
            "EXPIRED",
            "INTEGRITY",
            "CONFLICT",
            "UNKNOWN",
            "BUSY",
        ] {
            let e = Failure {
                code: code.into(),
                message: String::new(),
                retryable: true,
            };
            assert_eq!(classify(e.into()).is::<Disconnected>(), code == "BUSY");
        }
        assert!(
            classify(std::io::Error::from(std::io::ErrorKind::ConnectionReset).into())
                .is::<Disconnected>()
        );
    }

    #[test]
    fn bookmarks_are_bounded_scoped_and_deduplicated() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let dev = Device::open(&temp.path().join("controller"))?;
        let id = dev.id().to_string();
        let bookmark = |i: usize| -> Result<Bookmark> {
            Ok(Bookmark::Task(Task::new(
                &dev,
                &id,
                "lab",
                &format!("task-{i}"),
            )?))
        };
        assert!(Task::new(&dev, &id, "lab", "../../invalid").is_err());
        for i in 0..=MAX_TASKS {
            bookmark(i)?.remember(&dev)?;
        }
        bookmark(1)?.remember(&dev)?;
        let items = restore(&dev)?;
        assert_eq!(items.len(), MAX_TASKS);
        assert_eq!(items[0], bookmark(1)?);
        assert!(!items.contains(&bookmark(0)?));
        bookmark(1)?.forget(&dev)?;
        assert_eq!(restore(&dev)?.len(), MAX_TASKS - 1);
        open(&dev)?.execute("UPDATE following SET revision=revision+1", [])?;
        assert!(restore(&dev)?.is_empty());
        assert_eq!(
            open(&dev)?.query_row("SELECT count(*) FROM following", [], |r| r.get::<_, u32>(0))?,
            0
        );
        Ok(())
    }
}
