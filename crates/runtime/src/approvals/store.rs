use super::*;
use rusqlite::{Connection, OptionalExtension, params};

// Optional tables in the worker ledger so the inbox transition, quota debit,
// decision receipt and execution grant share one SQLite transaction. No changes
// to existing tables or to the format understood by 1.7.0.
pub(super) fn open(dev: &Device) -> Result<Ledger> {
    let ledger = Ledger::open(dev.home())?;
    ledger.db.execute_batch("
        CREATE TABLE IF NOT EXISTS approval_delegations (
            id TEXT PRIMARY KEY, worker TEXT NOT NULL, worker_rev INTEGER NOT NULL,
            reviewer TEXT NOT NULL, reviewer_rev INTEGER NOT NULL,
            controller TEXT NOT NULL, controller_rev INTEGER NOT NULL,
            mission TEXT NOT NULL, max_runs INTEGER NOT NULL, remaining_runs INTEGER NOT NULL,
            timeout_secs INTEGER NOT NULL, created_ms INTEGER NOT NULL,
            expires_ms INTEGER NOT NULL, revoked_ms INTEGER
        ) STRICT;
        CREATE INDEX IF NOT EXISTS approval_scope ON approval_delegations(reviewer,controller,mission);
        CREATE TABLE IF NOT EXISTS approval_decisions (
            confirmation TEXT PRIMARY KEY, receipt TEXT NOT NULL
        ) STRICT;")?;
    Ok(ledger)
}

#[derive(Serialize)]
struct Delegation {
    id: String,
    worker: String,
    worker_rev: u64,
    reviewer: String,
    reviewer_rev: u64,
    controller: String,
    controller_rev: u64,
    mission: String,
    max_runs: u32,
    remaining_runs: u32,
    timeout_secs: u64,
    created_ms: i64,
    expires_ms: i64,
    revoked_ms: Option<i64>,
    active: bool,
}

fn delegations(dev: &Device, db: &Connection, id: Option<&str>) -> Result<Vec<Delegation>> {
    let roster = dev.roster()?;
    let mut stmt = db.prepare(
        "SELECT * FROM approval_delegations WHERE (?1 IS NULL OR id=?1) ORDER BY rowid DESC",
    )?;
    let rows = stmt.query_map([id], |r| {
        Ok(Delegation {
            id: r.get("id")?,
            worker: r.get("worker")?,
            worker_rev: r.get("worker_rev")?,
            reviewer: r.get("reviewer")?,
            reviewer_rev: r.get("reviewer_rev")?,
            controller: r.get("controller")?,
            controller_rev: r.get("controller_rev")?,
            mission: r.get("mission")?,
            max_runs: r.get("max_runs")?,
            remaining_runs: r.get("remaining_runs")?,
            timeout_secs: r.get("timeout_secs")?,
            created_ms: r.get("created_ms")?,
            expires_ms: r.get("expires_ms")?,
            revoked_ms: r.get("revoked_ms")?,
            active: false,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        let mut d = row?;
        d.active = d.worker == dev.id().to_string()
            && d.revoked_ms.is_none()
            && d.expires_ms > now_ms()
            && d.remaining_runs > 0
            && roster.members.get(&d.worker) == Some(&d.worker_rev)
            && roster.members.get(&d.reviewer) == Some(&d.reviewer_rev)
            && roster.members.get(&d.controller) == Some(&d.controller_rev);
        out.push(d);
    }
    Ok(out)
}

/// Only the worker operator can create this authority. A reviewer equal to
/// the controller can authorize its own requests within the specified scope.
pub fn allow(
    dev: &Device,
    reviewer: &str,
    controller: &str,
    mission: &str,
    max_runs: u32,
    timeout_secs: u64,
    ttl_secs: u64,
) -> Result<Value> {
    let worker = dev.id().to_string();
    ensure!(
        reviewer != worker && controller != worker,
        "choose a paired reviewer and submitting controller"
    );
    ensure!(
        valid_id(mission)
            && (1..=100_000).contains(&max_runs)
            && (1..=86_400).contains(&timeout_secs)
            && (1..=86_400).contains(&ttl_secs),
        "choose a mission, 1–100000 total runs and time limits of 1–86400 seconds"
    );
    let id = format!("ad-{}", uuid::Uuid::new_v4().simple());
    let now = now_ms();
    let ledger = open(dev)?;
    ledger.db.execute(
        "INSERT INTO approval_delegations
        (id,worker,worker_rev,reviewer,reviewer_rev,controller,controller_rev,mission,
         max_runs,remaining_runs,timeout_secs,created_ms,expires_ms,revoked_ms)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?9,?10,?11,?12,NULL)",
        params![
            id,
            worker,
            dev.member(&worker)?,
            reviewer,
            dev.member(reviewer)?,
            controller,
            dev.member(controller)?,
            mission,
            max_runs,
            timeout_secs,
            now,
            now + ttl_secs as i64 * 1000
        ],
    )?;
    Ok(json!(delegations(dev, &ledger.db, Some(&id))?.first()))
}

pub fn list(dev: &Device) -> Result<Value> {
    Ok(json!({"worker":dev.id().to_string(),"delegations":delegations(dev,&open(dev)?.db,None)?}))
}

pub fn revoke(dev: &Device, id: &str) -> Result<Value> {
    let ledger = open(dev)?;
    ensure!(
        ledger.db.execute(
            "UPDATE approval_delegations SET revoked_ms=?2 WHERE id=?1 AND revoked_ms IS NULL",
            params![id, now_ms()]
        )? == 1,
        "unknown or already revoked delegation"
    );
    Ok(json!(delegations(dev, &ledger.db, Some(id))?.first()))
}

pub fn audit(dev: &Device) -> Result<Value> {
    let ledger = open(dev)?;
    let mut stmt = ledger
        .db
        .prepare("SELECT receipt FROM approval_decisions ORDER BY rowid DESC LIMIT 256")?;
    let mut rows = Vec::new();
    for item in stmt.query_map([], |r| r.get::<_, String>(0))? {
        rows.push(serde_json::from_str::<Value>(&item?)?);
    }
    Ok(json!({"worker":dev.id().to_string(),"decisions":rows}))
}

#[derive(Serialize)]
pub(super) struct Authority {
    pub worker: String,
    worker_rev: u64,
    pub reviewer: String,
    reviewer_rev: u64,
    pub delegation: Option<String>,
}

impl Authority {
    pub fn resolve(dev: &Device, db: &Connection, reviewer: &str, r: &Pending) -> Result<Self> {
        let worker = dev.id().to_string();
        let worker_rev = dev.member(&worker)?;
        let reviewer_rev = dev.member(reviewer)?;
        ensure!(
            dev.member(&r.controller)? == r.controller_rev,
            Refusal("DENIED")
        );
        let delegation = if worker == reviewer {
            None
        } else {
            Some(db.query_row("SELECT id FROM approval_delegations
                WHERE worker=?1 AND worker_rev=?2 AND reviewer=?3 AND reviewer_rev=?4
                AND controller=?5 AND controller_rev=?6 AND mission=?7
                AND remaining_runs>=?8 AND timeout_secs>=?9 AND revoked_ms IS NULL AND expires_ms>?10
                ORDER BY expires_ms,id LIMIT 1",
                params![worker,worker_rev,reviewer,reviewer_rev,r.controller,r.controller_rev,
                    r.mission,r.max_runs,r.timeout_secs,now_ms()],|row|row.get(0))
                .optional()?.ok_or(Refusal("DENIED"))?)
        };
        Ok(Self {
            worker,
            worker_rev,
            reviewer: reviewer.into(),
            reviewer_rev,
            delegation,
        })
    }

    // Invoked with a write lock, after changing exactly one pending row.
    pub fn commit(
        &self,
        dev: &Device,
        db: &Connection,
        r: &Pending,
        receipt: &Value,
        approve: bool,
    ) -> Result<()> {
        ensure!(
            dev.member(&self.worker)? == self.worker_rev
                && dev.member(&self.reviewer)? == self.reviewer_rev
                && dev.member(&r.controller)? == r.controller_rev
                && now_ms() < r.expires_ms,
            Refusal("DENIED")
        );
        if let Some(id) = &self.delegation {
            ensure!(
                db.execute(
                    "UPDATE approval_delegations SET remaining_runs=remaining_runs-?1
                WHERE id=?2 AND revoked_ms IS NULL AND expires_ms>?3 AND remaining_runs>=?4",
                    params![
                        if approve { r.max_runs } else { 0 },
                        id,
                        now_ms(),
                        r.max_runs
                    ]
                )? == 1,
                Refusal("DENIED")
            );
        }
        db.execute(
            "INSERT INTO approval_decisions(confirmation,receipt) VALUES(?1,?2)",
            params![
                receipt["confirmation"].as_str(),
                serde_json::to_string(receipt)?
            ],
        )?;
        Ok(())
    }
}

pub(super) fn inbox(
    dev: &Device,
    db: &Connection,
    reviewer: &str,
    id: Option<&str>,
) -> Result<Vec<(Pending, Authority)>> {
    let mut stmt = db.prepare(
        "
        SELECT id,peer,member_rev,expires_ms,json_extract(offer,'$.mission'),
            json_extract(offer,'$.max_runs'),json_extract(offer,'$.timeout_secs'),'script'
            FROM review_inbox WHERE state='pending' AND expires_ms>?1 AND (?2 IS NULL OR id=?2)
        UNION ALL
        SELECT id,peer,member_rev,expires_ms,json_extract(offer,'$.policy.mission'),
            json_extract(offer,'$.policy.max_runs'),json_extract(offer,'$.policy.timeout_secs'),'ci'
            FROM project_reviews WHERE state='pending' AND expires_ms>?1 AND (?2 IS NULL OR id=?2)
        ORDER BY expires_ms,id",
    )?;
    let items = stmt.query_map(params![now_ms(), id], |row| {
        Ok(Pending {
            id: row.get(0)?,
            controller: row.get(1)?,
            controller_rev: row.get(2)?,
            expires_ms: row.get(3)?,
            mission: row.get(4)?,
            max_runs: row.get(5)?,
            timeout_secs: row.get(6)?,
            kind: row.get(7)?,
        })
    })?;
    let mut result = vec![];
    for item in items {
        let r = item?;
        if let Ok(a) = Authority::resolve(dev, db, reviewer, &r) {
            result.push((r, a));
        }
        if result.len() == 256 {
            break;
        }
    }
    Ok(result)
}
