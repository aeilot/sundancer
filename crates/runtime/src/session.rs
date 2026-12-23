//! Coding conversations that stay open while an approved task is running.
//!
//! A grant names one client, one conversation and a finite message budget.
//! The inbox lives in the attempt's private directory. The provider's own
//! conversation ID is recorded only on the worker, bound to the controller,
//! its membership, the project and the task that last completed it.
use crate::{
    Grant, Ledger, Refusal,
    ledger::{self, open_nofollow, private_dir},
    params, project, terminal, valid_id,
};
use anyhow::{Result, bail, ensure};
use rusqlite::{OptionalExtension, params as sql};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};
use sundancer_beacon::{Device, now_ms};
use sundancer_ignition::Store;

pub const AGENTS: [&str; 2] = ["codex", "claude"];
pub const MAX_MESSAGES: u32 = 16;
pub const MAX_MESSAGE_BYTES: u32 = 8 * 1024;
pub const IDLE_SECS: u64 = 10;
const MAX_STATE: u64 = 512 * 1024;

/// Authority to exchange messages with one approved coding task.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    pub agent: String,
    /// A Sundancer name for the conversation, never a provider session ID.
    pub reference: String,
    /// The task that must be the last completed round of this conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    pub project: String,
    pub max_messages: u32,
    pub max_bytes: u32,
    pub idle_secs: u64,
}

pub fn valid_reference(id: &str) -> bool {
    id.strip_prefix("sn-").is_some_and(|s| {
        s.len() == 32
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

impl Scope {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            AGENTS.contains(&self.agent.as_str())
                && valid_reference(&self.reference)
                && self.after.as_deref().is_none_or(valid_id)
                && self.project.len() == 64
                && self.project.bytes().all(|b| b.is_ascii_hexdigit())
                && (1..=MAX_MESSAGES).contains(&self.max_messages)
                && (1..=MAX_MESSAGE_BYTES).contains(&self.max_bytes)
                && (1..=600).contains(&self.idle_secs),
            "invalid coding conversation"
        );
        Ok(())
    }
}

/// The text of an instruction is data. It never becomes a process argument.
pub fn valid_text(text: &str, limit: usize) -> bool {
    !text.trim().is_empty()
        && text.len() <= limit
        && text
            .chars()
            .all(|c| !c.is_control() || matches!(c, '\n' | '\t' | '\r'))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    /// Stored by the worker, not yet given to the client.
    Queued,
    /// Written to the client. Its receipt is not confirmed.
    Sent,
    /// The client confirmed this exact message.
    Acknowledged,
    /// The turn containing the message completed.
    Completed,
    Failed,
    /// The client may have acted on it. Never send it again automatically.
    NeedsReview,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Message {
    id: String,
    text: String,
    state: Delivery,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    detail: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Gate {
    Open,
    Closing,
    Closed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Inbox {
    version: u32,
    gate: Gate,
    stage: String,
    #[serde(default)]
    reply: Option<String>,
    /// Why the conversation stopped, in the runner's own words.
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    turns: u32,
    /// Undelivered messages do not outlive the grant that accepted them.
    expires_ms: i64,
    messages: Vec<Message>,
}

/// Hold one advisory lock across read, change and replacement. The runner
/// uses the same lock, so closing cannot race with an accepted message.
fn locked<T>(
    ledger: &Ledger,
    job: &str,
    expires_ms: i64,
    change: impl FnOnce(&mut Inbox) -> Result<(T, bool)>,
) -> Result<T> {
    let dir = inbox_dir(ledger, job)?;
    let guard = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(dir.join("lock"))?;
    guard.lock()?;
    let path = dir.join("inbox.json");
    let (mut inbox, fresh) = match read(&path)? {
        Some(inbox) => (inbox, false),
        None => (
            Inbox {
                version: 1,
                gate: Gate::Open,
                stage: "queued".into(),
                reply: None,
                error: None,
                turns: 0,
                expires_ms,
                messages: Vec::new(),
            },
            true,
        ),
    };
    let (value, changed) = change(&mut inbox)?;
    if changed || fresh {
        replace(&dir, "inbox.json", &inbox)?;
    }
    Ok(value)
}

fn inbox_dir(ledger: &Ledger, job: &str) -> Result<PathBuf> {
    let dir = ledger
        .outputs(job)?
        .parent()
        .expect("attempt directory")
        .join("session");
    private_dir(&dir)?;
    Ok(dir)
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    let file = match open_nofollow(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        file => file?,
    };
    let mut body = Vec::new();
    file.take(MAX_STATE + 1).read_to_end(&mut body)?;
    ensure!(body.len() as u64 <= MAX_STATE, Refusal("INTEGRITY"));
    serde_json::from_slice(&body).map_err(|_| Refusal("INTEGRITY").into())
}

/// Acknowledge nothing before both the file and its name are on disk.
fn replace(dir: &Path, name: &str, value: &impl Serialize) -> Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(&serde_json::to_vec(value)?)?;
    file.as_file().sync_all()?;
    file.persist(dir.join(name))?;
    File::open(dir)?.sync_all()?;
    Ok(())
}

/// Worker-only record. `native` never leaves this device.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Binding {
    version: u32,
    reference: String,
    peer: String,
    member_rev: u64,
    mission: String,
    project: String,
    agent: String,
    #[serde(default)]
    native: Option<String>,
    /// Last round that finished successfully, recorded by the runner.
    #[serde(default)]
    last: Option<String>,
    /// The only round currently allowed to use the conversation.
    current: String,
    current_job: String,
}

fn conversation(home: &Path, reference: &str) -> Result<PathBuf> {
    ensure!(valid_reference(reference), Refusal("INVALID_ARGUMENT"));
    Ok(home.join("runtime/sessions").join(reference))
}

/// Only an approved project review can enable messages. Ordinary grants,
/// tests and CI requests have no such scope, whatever the caller claims.
fn scope(ledger: &Ledger, grant: &Grant) -> Result<Option<Scope>> {
    let body: Option<String> = ledger
        .db
        .query_row(
            "SELECT offer FROM project_reviews
             WHERE id=?1 AND peer=?2 AND member_rev=?3 AND state='approved'",
            sql![grant.id, grant.peer, grant.member_rev],
            |r| r.get(0),
        )
        .optional()?;
    let Some(body) = body else { return Ok(None) };
    let offer: project::Offer = serde_json::from_str(&body)?;
    Ok(offer.policy.session)
}

/// A round whose outcome is unknown may still have a live client process.
fn idle(ledger: &Ledger, store: &Store, job: &str) -> Result<bool> {
    let phase: Option<String> = ledger
        .db
        .query_row("SELECT phase FROM attempts WHERE job=?1", [job], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(match phase.as_deref() {
        None | Some("queued") => false,
        Some("launched" | "finished") => store
            .status(job)
            .is_ok_and(|j| crate::recorded_outcome(&j.state)),
        Some(_) => true,
    })
}

fn ended(store: &Store, phase: &str, job: &str) -> bool {
    match phase {
        "queued" => false,
        "launched" => store.status(job).is_ok_and(|j| terminal(&j.state)),
        _ => true,
    }
}

/// Bind the conversation before launch. A worker refuses a second writer, a
/// different controller or project, and any round that is not the next one.
pub(crate) fn prepare(
    dev: &Device,
    ledger: &Ledger,
    store: &Store,
    q: &ledger::Attempt,
    grant: &Grant,
) -> Result<Vec<(String, OsString)>> {
    let Some(scope) = scope(ledger, grant)? else {
        return Ok(Vec::new());
    };
    let home = dev.home().canonicalize()?;
    let dir = conversation(&home, &scope.reference)?;
    let record = read::<Binding>(&dir.join("session.json"))?;
    if record.as_ref().is_none_or(|b| b.current_job != q.job) {
        if let Some(code) = conflict(
            ledger,
            store,
            record.as_ref(),
            &scope,
            &q.peer,
            grant.member_rev,
            &q.mission,
        )? {
            bail!(Refusal(code));
        }
        private_dir(&dir)?;
        replace(
            &dir,
            "session.json",
            &Binding {
                version: 1,
                reference: scope.reference.clone(),
                peer: q.peer.clone(),
                member_rev: grant.member_rev,
                mission: q.mission.clone(),
                project: scope.project.clone(),
                agent: scope.agent.clone(),
                native: record.as_ref().and_then(|b| b.native.clone()),
                last: record.and_then(|b| b.last),
                current: q.task.clone(),
                current_job: q.job.clone(),
            },
        )?;
    }
    locked(ledger, &q.job, grant.expires_ms, |_| Ok(((), false)))?;
    Ok(vec![
        ("SUNDANCER_SESSION_DIR".into(), dir.into_os_string()),
        (
            "SUNDANCER_SESSION_INBOX".into(),
            inbox_dir(ledger, &q.job)?.canonicalize()?.into_os_string(),
        ),
    ])
}

/// A round may only continue the exact conversation that its own controller
/// left at the named task. Everything else needs an explicit fresh start.
fn conflict(
    ledger: &Ledger,
    store: &Store,
    record: Option<&Binding>,
    scope: &Scope,
    peer: &str,
    member_rev: u64,
    mission: &str,
) -> Result<Option<&'static str>> {
    Ok(match (record, &scope.after) {
        (None, None) => None,
        (None, Some(_)) => Some("SESSION_LOST"),
        (Some(b), after)
            if b.peer != peer
                || b.member_rev != member_rev
                || b.mission != mission
                || b.project != scope.project
                || b.agent != scope.agent
                || b.reference != scope.reference
                || after.is_none()
                || b.last != *after =>
        {
            Some("SESSION_CHANGED")
        }
        (Some(b), _) if b.native.is_none() => Some("SESSION_LOST"),
        (Some(b), _) => (!idle(ledger, store, &b.current_job)?).then_some("SESSION_BUSY"),
    })
}

/// What to tell the operator when a worker refuses to start a conversation.
pub fn explain(code: &str) -> Option<&'static str> {
    Some(match code {
        "SESSION_LOST" => "the coding conversation is no longer on this worker",
        "SESSION_CHANGED" => "the coding conversation belongs to another round or identity",
        "SESSION_BUSY" => "another round is still using this coding conversation",
        _ => return None,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Check {
    mission_id: String,
    session: Scope,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Send {
    mission_id: String,
    attempt_id: String,
    message_id: String,
    text: String,
}

/// Read-only. Run on every target before anything starts on any of them.
fn check(dev: &Device, peer: &str, req: Check) -> Result<Value> {
    ensure!(
        valid_id(&req.mission_id) && req.session.validate().is_ok(),
        Refusal("INVALID_ARGUMENT")
    );
    let scope = &req.session;
    let member_rev = dev.member(peer).map_err(|_| Refusal("DENIED"))?;
    let path = conversation(dev.home(), &scope.reference)?.join("session.json");
    let record = read::<Binding>(&path)?;
    let reason = if !crate::review::installed(Path::new(&scope.agent)) {
        Some("CLIENT_MISSING")
    } else if !crate::review::installed(Path::new("python3")) {
        Some("PYTHON_MISSING")
    } else {
        conflict(
            &Ledger::open(dev.home())?,
            &Store::open(dev.home())?,
            record.as_ref(),
            scope,
            peer,
            member_rev,
            &req.mission_id,
        )?
    };
    Ok(json!({"ready":reason.is_none(),"reason":reason,"agent":scope.agent}))
}

fn view(inbox: &Inbox, scope: &Scope, over: bool) -> Value {
    let messages: Vec<_> = inbox
        .messages
        .iter()
        .map(|m| {
            let (state, detail) = match m.state {
                Delivery::Queued if over => (Delivery::Failed, Some("not delivered")),
                Delivery::Sent | Delivery::Acknowledged if over => {
                    (Delivery::NeedsReview, Some("the client stopped first"))
                }
                state => (state, m.detail.as_deref()),
            };
            json!({"id":m.id,"state":state,"detail":detail,"bytes":m.text.len(),
                "sha256":project::digest(m.text.as_bytes())})
        })
        .collect();
    let gate = if over { Gate::Closed } else { inbox.gate };
    json!({
        "agent":scope.agent, "reference":scope.reference, "resumed":scope.after.is_some(),
        "gate":gate, "stage":if over && inbox.stage != "closed" { "stopped" } else { &inbox.stage },
        "turns":inbox.turns, "reply":inbox.reply, "error":inbox.error, "messages":messages,
        "accepting":gate == Gate::Open && inbox.messages.len() < scope.max_messages as usize,
        "max_messages":scope.max_messages, "max_bytes":scope.max_bytes
    })
}

pub(crate) fn handle(dev: &Device, peer: &str, method: &str, value: Value) -> Result<Value> {
    if method == "session.check" {
        return check(dev, peer, params(value)?);
    }
    let (mission, attempt, message) = match method {
        "session.send" => {
            let req: Send = params(value)?;
            (
                req.mission_id,
                req.attempt_id,
                Some((req.message_id, req.text)),
            )
        }
        "session.status" | "session.finish" => {
            let req: crate::AttemptRef = params(value)?;
            (req.mission_id, req.attempt_id, None)
        }
        _ => bail!(Refusal("UNSUPPORTED")),
    };
    crate::ids(&[&mission, &attempt])?;
    let ledger = Ledger::open(dev.home())?;
    let record = ledger.attempt(peer, &mission, &attempt)?;
    let grant = ledger.authorize(dev, peer, &mission, &record.grant_id)?;
    let scope = scope(&ledger, &grant)?.ok_or(Refusal("DENIED"))?;
    if let Some((id, text)) = &message
        && (!valid_id(id) || !valid_text(text, scope.max_bytes as usize))
    {
        bail!(Refusal("INVALID_ARGUMENT"));
    }
    let store = Store::open(dev.home())?;
    let over = ended(&store, &record.phase, &record.job);
    locked(&ledger, &record.job, grant.expires_ms, |inbox| {
        let mut changed = false;
        if let Some((id, text)) = message {
            // Look for the original first. A retry after closing must still
            // learn what happened to a message the worker already accepted.
            if let Some(prior) = inbox.messages.iter().find(|m| m.id == id) {
                ensure!(prior.text == text, Refusal("CONFLICT"));
            } else {
                ensure!(!over && inbox.gate == Gate::Open, Refusal("CLOSED"));
                ensure!(
                    inbox.messages.len() < scope.max_messages as usize,
                    Refusal("BUDGET_EXCEEDED")
                );
                inbox.messages.push(Message {
                    id,
                    text,
                    state: Delivery::Queued,
                    detail: None,
                });
                changed = true;
            }
        } else if method == "session.finish" && !over && inbox.gate == Gate::Open {
            inbox.gate = Gate::Closing;
            changed = true;
        }
        Ok((view(inbox, &scope, over), changed))
    })
}

/// Withdraw messages the runner has not taken yet. A client already working
/// on an instruction keeps the ordinary cancellation path.
pub(crate) fn withdraw(ledger: &Ledger, grant: &str) -> Result<()> {
    let jobs: Vec<String> = ledger
        .db
        .prepare("SELECT job FROM attempts WHERE grant_id=?1 AND phase IN ('queued','launched')")?
        .query_map([grant], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for job in jobs {
        let path = inbox_dir(ledger, &job)?.join("inbox.json");
        if !fs::exists(path)? {
            continue;
        }
        locked(ledger, &job, now_ms(), |inbox| {
            for message in &mut inbox.messages {
                if message.state == Delivery::Queued {
                    message.state = Delivery::Failed;
                    message.detail = Some("grant revoked".into());
                }
            }
            if inbox.gate == Gate::Open {
                inbox.gate = Gate::Closing;
            }
            Ok(((), true))
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NewGrant, Program, Submit, project::Suite};

    const REF: &str = "sn-0123456789abcdef0123456789abcdef";

    struct Fixture {
        _root: tempfile::TempDir,
        dev: Device,
        peer: String,
    }

    fn policy(session: Option<Scope>) -> project::Policy {
        project::Policy {
            mission: "code".into(),
            snapshot: "a".repeat(64),
            test: Suite::Command(vec!["python3".into()]),
            dependencies: None,
            outputs: vec!["ci.json".into()],
            timeout_secs: 60,
            ttl_secs: 600,
            max_runs: 1,
            session,
        }
    }

    fn scoped(after: Option<&str>) -> Scope {
        Scope {
            agent: "codex".into(),
            reference: REF.into(),
            after: after.map(str::to_owned),
            project: "b".repeat(64),
            max_messages: 2,
            max_bytes: 64,
            idle_secs: 10,
        }
    }

    impl Fixture {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let dev = Device::open(&root.path().join("worker")).unwrap();
            let peer = dev.id().to_string();
            Self {
                _root: root,
                dev,
                peer,
            }
        }

        fn ledger(&self) -> Ledger {
            Ledger::open(self.dev.home()).unwrap()
        }

        /// An approved request and its accepted attempt.
        fn task(&self, id: &str, session: Option<Scope>) -> ledger::Attempt {
            let mut ledger = self.ledger();
            let grant = ledger
                .grant(
                    &self.dev,
                    NewGrant {
                        id: Some(id.into()),
                        peer: self.dev.id(),
                        mission: "code".into(),
                        program: Program::Source("exit 0\n".into()),
                        interpreter: Some("/bin/sh".into()),
                        args: vec![],
                        pool: None,
                        timeout_secs: None,
                        ttl_secs: 600,
                        outputs: vec![],
                        max_runs: Some(1),
                    },
                )
                .unwrap();
            let offer = project::Offer {
                id: id.into(),
                controller: self.peer.clone(),
                controller_rev: grant.member_rev,
                worker: self.peer.clone(),
                worker_rev: grant.member_rev,
                policy: policy(session),
                share: None,
                expires_ms: now_ms() + 60_000,
            };
            ledger
                .db
                .execute(
                    "INSERT INTO project_reviews(id,peer,member_rev,offer,expires_ms,state)
                     VALUES(?1,?2,?3,?4,?5,'approved')",
                    sql![
                        id,
                        self.peer,
                        grant.member_rev,
                        serde_json::to_string(&offer).unwrap(),
                        offer.expires_ms
                    ],
                )
                .unwrap();
            ledger
                .accept(
                    &self.peer,
                    &Submit {
                        mission_id: "code".into(),
                        attempt_id: format!("direct-{id}-1"),
                        task_id: id.into(),
                        grant_id: id.into(),
                        args: vec![],
                        priority: 0,
                        queue: None,
                    },
                    &[],
                )
                .unwrap()
        }

        fn call(&self, method: &str, task: &str, extra: Value) -> Result<Value> {
            let mut body = json!({"mission_id":"code","attempt_id":format!("direct-{task}-1")});
            body.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            handle(&self.dev, &self.peer, method, body)
        }

        fn send(&self, task: &str, id: &str, text: &str) -> Result<Value> {
            self.call("session.send", task, json!({"message_id":id,"text":text}))
        }

        fn prepare(&self, task: &ledger::Attempt) -> Result<Vec<(String, OsString)>> {
            let ledger = self.ledger();
            let grant = ledger.grant_by_id(&task.grant_id)?;
            let store = Store::open(self.dev.home())?;
            prepare(&self.dev, &ledger, &store, task, &grant)
        }
    }

    fn code(result: Result<impl std::fmt::Debug>) -> &'static str {
        result.unwrap_err().downcast::<Refusal>().unwrap().0
    }

    #[test]
    fn messages_are_stored_once_in_order_within_the_approved_budget() {
        let f = Fixture::new();
        f.task("t1", Some(scoped(None)));
        f.send("t1", "m1", "先保持原序").unwrap();
        // A lost reply is recovered with the same ID, even at the limit.
        f.send("t1", "m2", "second").unwrap();
        let again = f.send("t1", "m1", "先保持原序").unwrap();
        assert_eq!(again["messages"].as_array().unwrap().len(), 2);
        assert_eq!(again["messages"][0]["id"], "m1");
        assert_eq!(again["messages"][0]["state"], "queued");
        assert_eq!(again["accepting"], false);
        assert_eq!(code(f.send("t1", "m1", "different")), "CONFLICT");
        assert_eq!(code(f.send("t1", "m3", "third")), "BUDGET_EXCEEDED");
        for text in ["", "  ", "nul\0", "esc\u{1b}[2J", &"x".repeat(65)] {
            assert_eq!(code(f.send("t1", "m4", text)), "INVALID_ARGUMENT");
        }
        assert!(!again.to_string().contains("先保持原序"));
    }

    #[test]
    fn closing_keeps_accepted_messages_and_refuses_later_ones() {
        let f = Fixture::new();
        f.task("t1", Some(scoped(None)));
        f.send("t1", "m1", "first").unwrap();
        let closed = f.call("session.finish", "t1", json!({})).unwrap();
        assert_eq!(closed["gate"], "closing");
        assert_eq!(closed["messages"][0]["state"], "queued");
        assert_eq!(code(f.send("t1", "m2", "late")), "CLOSED");
        assert_eq!(f.send("t1", "m1", "first").unwrap()["gate"], "closing");
        // Repeating finish is harmless.
        f.call("session.finish", "t1", json!({})).unwrap();
    }

    #[test]
    fn concurrent_sends_and_a_close_never_lose_an_accepted_message() {
        let f = Fixture::new();
        let mut scope = scoped(None);
        scope.max_messages = MAX_MESSAGES;
        f.task("t1", Some(scope));
        let accepted: Vec<String> = std::thread::scope(|s| {
            let sends: Vec<_> = (0..MAX_MESSAGES)
                .map(|i| {
                    let f = &f;
                    s.spawn(move || {
                        let id = format!("m{i}");
                        f.send("t1", &id, "text").is_ok().then_some(id)
                    })
                })
                .collect();
            s.spawn(|| f.call("session.finish", "t1", json!({})).unwrap());
            sends
                .into_iter()
                .filter_map(|t| t.join().unwrap())
                .collect()
        });
        let status = f.call("session.status", "t1", json!({})).unwrap();
        let mut stored: Vec<_> = status["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["id"].as_str().unwrap().to_owned())
            .collect();
        stored.sort();
        let mut accepted = accepted;
        accepted.sort();
        assert_eq!(stored, accepted);
    }

    #[test]
    fn ordinary_tasks_and_ended_or_revoked_ones_accept_no_instructions() {
        let f = Fixture::new();
        f.task("ci", None);
        assert_eq!(code(f.send("ci", "m1", "run this")), "DENIED");
        assert_eq!(code(f.call("session.status", "ci", json!({}))), "DENIED");
        assert_eq!(code(f.send("missing", "m1", "x")), "NOT_FOUND");

        let task = f.task("t1", Some(scoped(None)));
        f.send("t1", "m1", "first").unwrap();
        f.ledger()
            .set_phase(&task.job, "queued", "cancelled")
            .unwrap();
        assert_eq!(code(f.send("t1", "m2", "late")), "CLOSED");
        let view = f.send("t1", "m1", "first").unwrap();
        assert_eq!(view["messages"][0]["state"], "failed");

        let task = f.task("t2", Some(scoped(None)));
        f.send("t2", "m1", "first").unwrap();
        f.ledger().revoke("t2").unwrap();
        assert_eq!(code(f.send("t2", "m2", "late")), "DENIED");
        let dir = inbox_dir(&f.ledger(), &task.job).unwrap();
        let inbox: Inbox = read(&dir.join("inbox.json")).unwrap().unwrap();
        assert_eq!(inbox.messages[0].state, Delivery::Failed);
        assert_eq!(inbox.gate, Gate::Closing);

        f.task("t3", Some(scoped(None)));
        f.ledger()
            .db
            .execute("UPDATE grants SET expires_ms=0 WHERE id='t3'", [])
            .unwrap();
        assert_eq!(code(f.send("t3", "m1", "late")), "EXPIRED");
    }

    #[test]
    fn a_conversation_continues_only_from_its_last_completed_round() {
        let f = Fixture::new();
        let first = f.task("t1", Some(scoped(None)));
        let env = f.prepare(&first).unwrap();
        assert_eq!(env.len(), 2);
        // Launch retries prepare the same task again.
        f.prepare(&first).unwrap();
        let path = conversation(f.dev.home(), REF)
            .unwrap()
            .join("session.json");
        let edit = |change: &dyn Fn(&mut Binding)| {
            let mut b: Binding = read(&path).unwrap().unwrap();
            change(&mut b);
            replace(path.parent().unwrap(), "session.json", &b).unwrap();
        };

        // Nobody else can take a name that is in use, or skip a round.
        let again = f.task("t2", Some(scoped(None)));
        assert_eq!(code(f.prepare(&again)), "SESSION_CHANGED");
        let early = f.task("t3", Some(scoped(Some("t1"))));
        assert_eq!(code(f.prepare(&early)), "SESSION_CHANGED");

        edit(&|b| {
            b.last = Some("t1".into());
            b.native = Some("provider-id".into());
        });
        // The previous round has not reached a recorded outcome.
        assert_eq!(code(f.prepare(&early)), "SESSION_BUSY");
        f.ledger()
            .set_phase(&first.job, "queued", "cancelled")
            .unwrap();
        edit(&|b| b.member_rev += 1);
        assert_eq!(code(f.prepare(&early)), "SESSION_CHANGED");
        edit(&|b| b.member_rev -= 1);
        f.prepare(&early).unwrap();
        // The next round now holds the conversation.
        let rival = f.task("t4", Some(scoped(Some("t1"))));
        assert_eq!(code(f.prepare(&rival)), "SESSION_BUSY");

        let mut lost = scoped(Some("t1"));
        lost.reference = REF.replace('0', "1");
        let lost = f.task("t5", Some(lost));
        assert_eq!(code(f.prepare(&lost)), "SESSION_LOST");
    }

    #[test]
    fn a_scope_needs_one_command_run_and_keeps_old_policies_unchanged() {
        let plain = policy(None);
        plain.validate_settings().unwrap();
        assert!(!serde_json::to_string(&plain).unwrap().contains("session"));
        let mut p = policy(Some(scoped(None)));
        p.validate_settings().unwrap();
        p.max_runs = 2;
        assert!(p.validate_settings().is_err());
        p.max_runs = 1;
        p.test = Suite::Cargo;
        assert!(p.validate_settings().is_err());
        let mut p = policy(Some(scoped(None)));
        p.session.as_mut().unwrap().reference = "5f0c-native-id".into();
        assert!(p.validate_settings().is_err());
    }
}
