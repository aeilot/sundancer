use super::*;
use crate::{
    client::{self, Worker},
    sharing,
};
use anyhow::{Context, bail};
use rusqlite::{OptionalExtension, TransactionBehavior::Immediate, params};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use sundancer_beacon::{Dial, now_ms};

const DAY: i64 = 86_400_000;

/// The offer is inert metadata. Its authenticated sender is the only peer
/// that can later run the reviewed suite. No path on the recipient is a
/// caller-supplied destination.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Offer {
    pub id: String,
    pub controller: String,
    pub controller_rev: u64,
    pub worker: String,
    pub worker_rev: u64,
    pub policy: Policy,
    pub share: Option<String>,
    pub expires_ms: i64,
}

impl Offer {
    fn verify(&self, dev: &Device) -> Result<()> {
        self.policy.validate()?;
        ensure!(
            valid_id(&self.id)
                && self.id.starts_with("ci-")
                && self.expires_ms <= now_ms() + DAY + 300_000,
            "invalid CI offer"
        );
        ensure!(
            dev.member(&self.controller).ok() == Some(self.controller_rev)
                && dev.member(&self.worker).ok() == Some(self.worker_rev),
            "CI membership changed, review the recipients again"
        );
        match &self.share {
            None => ensure!(
                self.controller == self.worker,
                "a remote worker requires a share"
            ),
            Some(id) => ensure!(
                self.controller != self.worker && valid_id(id),
                "invalid CI share"
            ),
        }
        Ok(())
    }
    pub fn confirmation(&self) -> Result<String> {
        Ok(digest(&serde_json::to_vec(&(
            "sundancer/ci/worker/1",
            self,
        ))?))
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Pending,
    Approved,
    Declined,
    Expired,
    Revoked,
    Exhausted,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub id: String,
    pub state: State,
    pub fingerprint: String,
    pub program: Option<ProgramInfo>,
}

fn receive(dev: &Device, peer: &str, offer: &Offer) -> Result<()> {
    ensure!(
        offer.controller == peer && offer.worker == dev.id().to_string(),
        Refusal("DENIED")
    );
    offer.verify(dev).map_err(|_| Refusal("INVALID_ARGUMENT"))?;
    let body = serde_json::to_string(offer)?;
    ensure!(body.len() <= 16 * 1024, Refusal("INVALID_ARGUMENT"));
    let mut ledger = Ledger::open(dev.home())?;
    let tx = ledger.db.transaction_with_behavior(Immediate)?;
    let now = now_ms();
    let same: Option<bool> = tx
        .query_row(
            "SELECT peer=?2 AND member_rev=?3 AND offer=?4 FROM project_reviews WHERE id=?1",
            params![offer.id, peer, offer.controller_rev, body],
            |r| r.get(0),
        )
        .optional()?;
    match same {
        Some(false) => bail!(Refusal("CONFLICT")),
        Some(true) => return Ok(()),
        None => {}
    }
    ensure!(offer.expires_ms > now, Refusal("EXPIRED"));
    // Only inert offers are retired here. Receipts and grant accounting
    // have their own indefinite retention, including spent attempts.
    tx.execute(
        "DELETE FROM project_reviews WHERE state!='approved' AND expires_ms<=?1",
        [now],
    )?;
    let count: usize = tx.query_row(
        "SELECT count(*) FROM project_reviews WHERE peer=?1 AND state='pending'",
        [peer],
        |r| r.get(0),
    )?;
    ensure!(count < 64, Refusal("BUSY"));
    let existing: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM grants WHERE id=?1)",
        [&offer.id],
        |r| r.get(0),
    )?;
    ensure!(!existing, Refusal("CONFLICT"));
    tx.execute(
        "INSERT INTO project_reviews(id,peer,member_rev,offer,expires_ms,state)
        VALUES(?1,?2,?3,?4,?5,'pending')",
        params![offer.id, peer, offer.controller_rev, body, offer.expires_ms],
    )?;
    tx.commit()?;
    Ok(())
}

fn decision(dev: &Device, peer: &str, id: &str) -> Result<Decision> {
    let ledger = Ledger::open(dev.home())?;
    let revision = dev.member(peer).map_err(|_| Refusal("DENIED"))?;
    let (state, body): (String, String) = ledger
        .db
        .query_row(
            "SELECT state,offer FROM project_reviews WHERE id=?1 AND peer=?2 AND member_rev=?3",
            params![id, peer, revision],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or(Refusal("NOT_FOUND"))?;
    let o: Offer = serde_json::from_str(&body)?;
    o.verify(dev).map_err(|_| Refusal("DENIED"))?;
    let mut program = None;
    let state = match state.as_str() {
        "declined" => State::Declined,
        "pending" if now_ms() >= o.expires_ms => State::Expired,
        "pending" => State::Pending,
        "approved" => match ledger.authorize(dev, peer, &o.policy.mission, id) {
            Ok(g) => {
                ensure!(
                    g.run.as_deref() == Some("ci.sh")
                        && g.interpreter.as_deref() == Some("/bin/sh"),
                    Refusal("CONFLICT")
                );
                let p = ProgramInfo::read(&ledger, &g)?;
                o.policy
                    .check_grant(id, &p)
                    .map_err(|_| Refusal("CONFLICT"))?;
                let remaining = p.remaining_runs;
                program = Some(p);
                if remaining == Some(0) {
                    State::Exhausted
                } else {
                    State::Approved
                }
            }
            Err(e) => match client::failure_code(&e) {
                Some("EXPIRED") => State::Expired,
                Some("DENIED") => State::Revoked,
                _ => return Err(e),
            },
        },
        _ => bail!(Refusal("CONFLICT")),
    };
    Ok(Decision {
        id: id.into(),
        state,
        program,
        fingerprint: o.confirmation()?,
    })
}

pub(crate) fn handle(dev: &Device, peer: &str, method: &str, value: Value) -> Result<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Query {
        id: String,
    }
    let id = match method {
        "ci.offer" => {
            let o: Offer = crate::params(value)?;
            receive(dev, peer, &o)?;
            o.id
        }
        "ci.status" => crate::params::<Query>(value)?.id,
        _ => bail!(Refusal("UNSUPPORTED")),
    };
    Ok(json!(decision(dev, peer, &id)?))
}

/// A read alone cannot deliver an offer. A repeated delivery is inert
/// unless both the membership revisions and full body still match.
async fn request(dev: &Device, o: &Offer, send: bool) -> Result<Decision> {
    o.verify(dev)?;
    ensure!(
        o.controller == dev.id().to_string(),
        "not the original CI controller"
    );
    let (method, body) = if send {
        ("ci.offer", json!(o))
    } else {
        ("ci.status", json!({"id":o.id}))
    };
    let value = if o.controller == o.worker {
        handle(dev, &o.controller, method, body)?
    } else {
        let worker = Worker::dial(dev, &o.worker, Dial::default()).await?;
        let result = worker.call(method, body).await;
        worker.close().await;
        result?
    };
    let receipt: Decision = serde_json::from_value(value)?;
    ensure!(
        receipt.id == o.id && receipt.fingerprint == o.confirmation()?,
        "worker returned a different CI request"
    );
    if receipt.state == State::Approved {
        let p = receipt.program.as_ref().context("missing CI grant")?;
        o.policy.check_grant(&o.id, p)?;
        ensure!(
            p.remaining_runs
                .is_some_and(|n| n > 0 && n <= o.policy.max_runs),
            "CI worker lacks a verified remaining budget"
        );
    }
    Ok(receipt)
}

pub async fn offer(dev: &Device, o: &Offer) -> Result<Decision> {
    request(dev, o, true).await
}
pub async fn status(dev: &Device, o: &Offer) -> Result<Decision> {
    request(dev, o, false).await
}

pub fn pending(dev: &Device) -> Result<Vec<Offer>> {
    let ledger = Ledger::inbox(dev.home())?;
    if !ledger.table_exists(None, "project_reviews")? {
        return Ok(Vec::new());
    }
    let mut stmt = ledger.prepare(
        "SELECT offer FROM project_reviews WHERE state='pending' AND expires_ms>?1 ORDER BY rowid",
    )?;
    let mut active = Vec::new();
    for row in stmt.query_map([now_ms()], |r| r.get::<_, String>(0))? {
        let o: Offer = serde_json::from_str(&row?)?;
        if o.worker == dev.id().to_string() && o.verify(dev).is_ok() {
            active.push(o);
        }
    }
    Ok(active)
}

pub struct Review {
    offer: Offer,
    grant: GrantPreview,
    snapshot: Snapshot,
    pub transfer: Option<Value>,
}
impl Review {
    pub fn request(&self) -> &Offer {
        &self.offer
    }
    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }
}

/// Pull only after an authorized review command. Check the exact identity, size,
/// layout and bundled runner before downloading a single object.
pub async fn review(dev: &Device, id: &str, dial: Dial) -> Result<Review> {
    let o = pending(dev)?
        .into_iter()
        .find(|o| o.id == id)
        .context("no current pending CI request with that ID")?;
    let transfer = if let Some(share) = &o.share {
        let session = dial
            .node(dev, o.controller.parse()?)
            .await
            .context("cannot reach the controller, check the route or use --via HOST:PORT")?;
        let result = async {
            let reply = session
                .call("snapshot.manifest", json!({"share_id":share}))
                .await?;
            let manifest: Manifest = serde_json::from_value(reply)?;
            o.policy.check_manifest(&manifest)?;
            let report =
                sharing::pull_manifest(dev, &session, share, None, BTreeMap::new(), manifest)
                    .await?;
            ensure!(report["snapshot"] == o.policy.snapshot, "CI source changed");
            Ok::<_, anyhow::Error>(report)
        }
        .await;
        session.close().await;
        Some(result?)
    } else {
        None
    };
    let grant = o.policy.preview(dev, &o.controller, &o.id)?;
    let snapshot = Strata::open(dev.home())?.get(&o.policy.snapshot)?;
    Ok(Review {
        offer: o,
        grant,
        snapshot,
        transfer,
    })
}

/// The worker operator approves the exact review. The grant and decision
/// commit in one transaction.
pub fn approve(dev: &Device, review: Review, confirmation: &str) -> Result<Decision> {
    review.approve_checked(dev, confirmation, |_| Ok(()))
}

impl Review {
    /// A delegated decision must charge its authority in this transaction.
    pub(crate) fn approve_checked(
        self,
        dev: &Device,
        confirmation: &str,
        check: impl FnOnce(&Ledger) -> Result<()>,
    ) -> Result<Decision> {
        let review = self;
        let o = &review.offer;
        let peer = &o.controller;
        ensure!(
            o.confirmation()? == confirmation,
            "confirmation does not match this worker review"
        );
        ensure!(o.worker == dev.id().to_string(), "wrong worker");
        o.verify(dev)?;
        o.policy.verify(dev)?;
        let ledger = Ledger::open(dev.home())?;
        let tx = ledger.db.unchecked_transaction()?;
        ensure!(tx.execute("UPDATE project_reviews SET state='approved'
        WHERE id=?1 AND peer=?2 AND member_rev=?3 AND offer=?4 AND state='pending' AND expires_ms>?5",
        params![o.id,peer,o.controller_rev,serde_json::to_string(o)?,now_ms()])?==1,
        "CI request expired, changed or already handled");
        check(&ledger)?;
        ledger.approve_grant(dev, review.grant)?;
        tx.commit()?;
        decision(dev, peer, &o.id)
    }
}

pub fn decline(dev: &Device, id: &str) -> Result<()> {
    ensure!(Ledger::open(dev.home())?.db.execute(
        "UPDATE project_reviews SET state='declined' WHERE id=?1 AND state='pending' AND expires_ms>?2",
        params![id,now_ms()])?==1, "no current pending CI request with that ID");
    Ok(())
}

/// The controller persists the share ID before inserting it. Retrying after
/// a crash cannot create another share, extend its lifetime or undo revocation.
impl Offer {
    pub fn share_source(&self, dev: &Device) -> Result<()> {
        let Some(id) = &self.share else { return Ok(()) };
        self.verify(dev)?;
        ensure!(
            self.controller == dev.id().to_string() && self.expires_ms > now_ms(),
            "source request expired or does not belong to this controller"
        );
        let snap = Strata::open(dev.home())?.get(&self.policy.snapshot)?;
        self.policy.check_manifest(&snap.manifest()?)?;
        let ledger = Ledger::open(dev.home())?;
        let inserted = ledger.db.execute(
            "INSERT OR IGNORE INTO snapshot_shares VALUES(?1,?2,?3,?4,?5,NULL)",
            params![
                id,
                self.policy.snapshot,
                self.worker,
                self.worker_rev,
                self.expires_ms
            ],
        )?;
        if inserted == 0 {
            let matched:bool=ledger.db.query_row("SELECT snapshot=?2 AND peer=?3 AND member_rev=?4 AND expires_ms=?5 AND revoked_ms IS NULL
                FROM snapshot_shares WHERE id=?1",params![id,self.policy.snapshot,self.worker,self.worker_rev,self.expires_ms],|r|r.get(0))?;
            ensure!(
                matched,
                "source share changed or was revoked, review a new request"
            );
        }
        Ok(())
    }

    pub fn close_source(&self, dev: &Device) -> Result<()> {
        if let Some(id) = &self.share {
            ensure!(
                self.controller == dev.id().to_string(),
                "CI controller changed"
            );
            Ledger::open(dev.home())?.db.execute(
                "UPDATE snapshot_shares SET revoked_ms=?1 WHERE id=?2 AND snapshot=?3 AND peer=?4 AND member_rev=?5 AND revoked_ms IS NULL",
                params![now_ms(),id,self.policy.snapshot,self.worker,self.worker_rev])?;
        }
        Ok(())
    }
}
