//! A worker may delegate narrowly scoped review decisions to another fleet
//! member. The owner alone issues delegations. Network requests never run
//! models or select a worker interpreter, backend, command or source.
mod store;
pub use store::{allow, audit, list, revoke};

use crate::{Ledger, Refusal, client::Worker, project, review, valid_id};
use anyhow::{Result, ensure};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sundancer_beacon::{Device, Dial, now_ms};

#[derive(Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Pending,
    Show {
        id: String,
        file: Option<String>,
    },
    Approve {
        id: String,
        confirmation: String,
    },
    Decline {
        id: String,
        confirmation: String,
    },
    /// The reviewer reports the provider label. It is not an attestation.
    Auto {
        id: String,
        confirmation: String,
        agent: String,
    },
}

#[derive(Serialize)]
struct Pending {
    id: String,
    controller: String,
    controller_rev: u64,
    expires_ms: i64,
    mission: String,
    max_runs: u32,
    timeout_secs: u64,
    kind: String,
}

/// Use the same checks for local and remote reviewers. Only an in-process
/// call can enter as the owner. Peer identity never comes from the payload.
pub async fn remote(dev: &Device, worker: &str, dial: Dial, action: Action) -> Result<Value> {
    let reviewer = dev.id().to_string();
    if worker == reviewer {
        return process(dev, &reviewer, action).await;
    }
    let connection = Worker::dial(dev, worker, dial).await?;
    let reply = connection.call("approvals.review", json!(action)).await;
    connection.close().await;
    let value = reply?;
    ensure!(
        value["worker"] == worker && value["reviewer"] == reviewer,
        "approval reply from unexpected worker or for a different reviewer"
    );
    Ok(value)
}

pub(crate) async fn handle(dev: &Device, peer: &str, method: &str, body: Value) -> Result<Value> {
    ensure!(method == "approvals.review", Refusal("UNSUPPORTED"));
    ensure!(
        peer != dev.id().to_string() && dev.member(peer).is_ok(),
        Refusal("DENIED")
    );
    process(dev, peer, crate::params(body)?).await
}

enum Prepared {
    Script(Box<review::Review>),
    Project(Box<project::Review>),
}

impl Prepared {
    async fn load(dev: &Device, r: &Pending) -> Result<Self> {
        // Check that the authorized request still matches after any transfer.
        let same = |peer: &str, mission: &str, runs: u32, secs: u64, expires: i64| {
            peer == r.controller
                && mission == r.mission
                && runs == r.max_runs
                && secs == r.timeout_secs
                && expires == r.expires_ms
        };
        if r.kind == "ci" {
            let v = project::review(dev, &r.id, Dial::default()).await?;
            let o = v.request();
            ensure!(
                same(
                    &o.controller,
                    &o.policy.mission,
                    o.policy.max_runs,
                    o.policy.timeout_secs,
                    o.expires_ms
                ),
                Refusal("CONFLICT")
            );
            Ok(Self::Project(Box::new(v)))
        } else {
            let v = review::review(dev, &r.id, None, None)?;
            let o = &v.offer;
            ensure!(
                same(
                    &v.grant.details().peer,
                    &o.mission,
                    o.max_runs,
                    o.timeout_secs,
                    o.expires_ms
                ),
                Refusal("CONFLICT")
            );
            Ok(Self::Script(Box::new(v)))
        }
    }

    fn token(&self, dev: &Device, auth: &store::Authority) -> Result<String> {
        let inner = match self {
            Self::Script(v) => v.confirmation(dev)?,
            Self::Project(v) => v.request().confirmation()?,
        };
        Ok(project::digest(&serde_json::to_vec(&(
            "sundancer/approval/1",
            auth,
            inner,
        ))?))
    }

    fn show(&self, dev: &Device, mut body: Value, file: Option<&str>) -> Result<Value> {
        body["warning"] = json!(
            "Native execution with the worker account's file and network permissions. No OS sandbox."
        );
        match self {
            Self::Script(v) => {
                ensure!(file.is_none(), Refusal("INVALID_ARGUMENT"));
                body["offer"] = json!(v.offer);
                body["interpreter"] = json!(v.grant.details().executable());
            }
            Self::Project(v) => {
                let policy = &v.request().policy;
                body["offer"] = json!(v.request());
                body["interpreter"] = json!("/bin/sh");
                body["argv"] = json!(policy.args());
                if let Some(file) = file {
                    let content = project::read_file(dev, v.snapshot(), file)?;
                    body["source"] = json!({"path":file,"content":content});
                } else {
                    body["manifest"] = json!(v.snapshot().manifest()?);
                }
            }
        }
        ensure!(
            serde_json::to_vec(&body)?.len() < 250 * 1024,
            Refusal("TOO_LARGE")
        );
        Ok(body)
    }

    fn decline(&self, dev: &Device, check: impl FnOnce(&Ledger) -> Result<()>) -> Result<()> {
        let ledger = Ledger::open(dev.home())?;
        let tx = ledger.db.unchecked_transaction()?;
        let (statement, id, body) = match self {
            Self::Script(v) => (
                "UPDATE review_inbox SET state='declined' WHERE id=?1 AND offer=?2 AND state='pending' AND expires_ms>?3 AND peer=?4 AND member_rev=?5",
                &v.offer.id,
                serde_json::to_string(&v.offer)?,
            ),
            Self::Project(v) => (
                "UPDATE project_reviews SET state='declined' WHERE id=?1 AND offer=?2 AND state='pending' AND expires_ms>?3 AND peer=?4 AND member_rev=?5",
                &v.request().id,
                serde_json::to_string(v.request())?,
            ),
        };
        let (peer, rev) = match self {
            Self::Script(v) => (&v.grant.details().peer, v.grant.details().member_rev),
            Self::Project(v) => (&v.request().controller, v.request().controller_rev),
        };
        ensure!(
            tx.execute(statement, params![id, body, now_ms(), peer, rev])? == 1,
            Refusal("CONFLICT")
        );
        check(&ledger)?;
        tx.commit()?;
        Ok(())
    }
}

async fn process(dev: &Device, reviewer: &str, action: Action) -> Result<Value> {
    let request = match &action {
        Action::Pending => None,
        Action::Show { id, .. }
        | Action::Approve { id, .. }
        | Action::Decline { id, .. }
        | Action::Auto { id, .. } => Some(id.as_str()),
    };
    let mut items = store::inbox(dev, &store::open(dev)?.db, reviewer, request)?;
    let Some(id) = request else {
        let requests: Vec<_> = items.into_iter().map(|x| x.0).collect();
        return Ok(json!({"worker":dev.id().to_string(),"reviewer":reviewer,"requests":requests}));
    };
    let (r, auth) = items.pop().ok_or(Refusal("DENIED"))?;
    let prepared = Prepared::load(dev, &r).await?;
    let confirmation = prepared.token(dev, &auth)?;
    let mut body = json!({"id":id,"kind":r.kind,"worker":auth.worker,"reviewer":auth.reviewer,
        "controller":r.controller,"mission":r.mission,"expires_ms":r.expires_ms,
        "delegation":auth.delegation,"confirmation":confirmation});
    let (approve, stamp, agent) = match action {
        Action::Pending => unreachable!(),
        Action::Show { file, .. } => {
            ensure!(
                prepared.token(
                    dev,
                    &store::Authority::resolve(dev, &store::open(dev)?.db, reviewer, &r)?
                )? == confirmation
                    && now_ms() < r.expires_ms,
                Refusal("DENIED")
            );
            return prepared.show(dev, body, file.as_deref());
        }
        Action::Approve { confirmation, .. } => (true, confirmation, None),
        Action::Auto {
            confirmation,
            agent,
            ..
        } => {
            ensure!(valid_id(&agent), Refusal("INVALID_ARGUMENT"));
            (true, confirmation, Some(agent))
        }
        Action::Decline { confirmation, .. } => (false, confirmation, None),
    };
    ensure!(stamp == confirmation, Refusal("CONFLICT"));
    body["state"] = json!(if approve { "approved" } else { "declined" });
    body["agent"] = json!(agent);
    body["decided_ms"] = json!(now_ms());
    body["max_runs"] = json!(r.max_runs);
    let check = |ledger: &Ledger| auth.commit(dev, &ledger.db, &r, &body, approve);
    if approve {
        match prepared {
            Prepared::Script(v) => {
                review::approve_checked(dev, *v, check)?;
            }
            Prepared::Project(v) => {
                let token = v.request().confirmation()?;
                v.approve_checked(dev, &token, check)?;
            }
        }
    } else {
        prepared.decline(dev, check)?;
    }
    Ok(body)
}
