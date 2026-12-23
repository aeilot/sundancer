//! One assignment and one continuing conversation per device.
//!
//! The approved workspace fixes who receives a message. Nothing returned by
//! a worker or model can choose a recipient, a file or another execution.
use super::*;
use sundancer_runtime::{
    harness::{Harness, refusal},
    pipeline::Pipeline,
    session as wire_session,
    session::Scope,
    valid_id,
};
use uuid::Uuid;

const MAX_GOAL: usize = 16 * 1024;
const REPLY_WAIT: Duration = Duration::from_secs(20);

/// The same typed request from the command line, MCP and the terminal Master.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Request {
    pub on: String,
    pub agent: String,
    pub goal: String,
    /// Leave an earlier conversation on this device and start another.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fresh: bool,
}

/// Frozen in the workspace and covered by its confirmation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Assignment {
    pub device: String,
    pub alias: String,
    pub agent: String,
    pub goal: String,
    pub reference: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    pub max_messages: u32,
    pub max_bytes: u32,
    pub idle_secs: u64,
}

/// A Sundancer reference. The provider's own ID exists only on the worker.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Thread {
    pub reference: String,
    pub agent: String,
    pub worker_rev: u64,
    pub workspace: String,
    pub last: String,
}

impl Assignment {
    pub fn scope(&self, project: &str) -> Scope {
        Scope {
            agent: self.agent.clone(),
            reference: self.reference.clone(),
            after: self.after.clone(),
            project: project.into(),
            max_messages: self.max_messages,
            max_bytes: self.max_bytes,
            idle_secs: self.idle_secs,
        }
    }
}

/// Split at the first separators only. A goal may contain both of them.
fn parse(text: &str) -> Result<Request> {
    let form = "use --assign '@device=codex:goal' or '@device=claude:goal'";
    let (on, rest) = text.split_once('=').context(form)?;
    let (agent, goal) = rest.split_once(':').context(form)?;
    Ok(Request {
        on: on.trim().into(),
        agent: agent.trim().into(),
        goal: goal.into(),
        fresh: false,
    })
}

impl Edit {
    pub(super) fn assigned(&self) -> Result<Vec<Request>> {
        let mut requests = self.requests.clone();
        for text in &self.assign {
            requests.push(parse(text)?);
        }
        if let Some(path) = &self.assignments {
            let mut text = String::new();
            let limit = 1024 * 1024;
            if path == Path::new("-") {
                io::stdin().take(limit).read_to_string(&mut text)?;
            } else {
                Ledger::open_artifact(path)?
                    .take(limit)
                    .read_to_string(&mut text)?;
            }
            let listed: Vec<Request> =
                serde_json::from_str(&text).context("invalid assignments")?;
            ensure!(!listed.is_empty(), "list at least one assignment");
            requests.extend(listed);
        }
        for name in &self.new_session {
            requests
                .iter_mut()
                .find(|r| &r.on == name)
                .with_context(|| format!("{name} has no assignment"))?
                .fresh = true;
        }
        Ok(requests)
    }
}

/// Resolve every alias once, before anything is captured or sent.
pub(super) fn assign(
    dev: &Device,
    requests: Vec<Request>,
    on: &[String],
    conversations: &BTreeMap<String, Thread>,
) -> Result<Vec<Assignment>> {
    if requests.is_empty() {
        return Ok(Vec::new());
    }
    let fleet = Fleet::read(dev)?;
    let targets = fleet.select(&on.iter().map(String::as_str).collect::<Vec<_>>())?;
    let mut found = BTreeMap::new();
    for request in requests {
        ensure!(
            request.on.starts_with('@') && request.on != "@all",
            "assign each device by name"
        );
        let device = fleet.resolve(&request.on)?;
        ensure!(
            targets.contains(&device),
            "{} is not one of the selected devices",
            request.on
        );
        ensure!(
            wire_session::AGENTS.contains(&request.agent.as_str()),
            "choose codex or claude for {}",
            request.on
        );
        ensure!(
            wire_session::valid_text(&request.goal, MAX_GOAL),
            "give {} a goal of at most 16 KiB",
            request.on
        );
        let prior = conversations.get(&device).filter(|_| !request.fresh);
        if let Some(thread) = prior {
            ensure!(
                thread.agent == request.agent,
                "{} last used {}. Keep it, or start over with --new-session {}",
                request.on,
                thread.agent,
                request.on
            );
            ensure!(
                dev.member(&device)? == thread.worker_rev,
                "{} was paired again since its last conversation. Use --new-session {}",
                request.on,
                request.on
            );
        }
        let assignment = Assignment {
            alias: format!("@{}", fleet.label(&device)),
            device: device.clone(),
            agent: request.agent,
            goal: request.goal,
            reference: prior.map_or_else(
                || format!("sn-{}", Uuid::new_v4().simple()),
                |t| t.reference.clone(),
            ),
            after: prior.map(|t| t.last.clone()),
            from: prior.map(|t| t.workspace.clone()),
            max_messages: wire_session::MAX_MESSAGES,
            max_bytes: wire_session::MAX_MESSAGE_BYTES,
            idle_secs: wire_session::IDLE_SECS,
        };
        ensure!(
            found.insert(device, assignment).is_none(),
            "more than one assignment for {}",
            request.on
        );
    }
    targets
        .iter()
        .map(|id| {
            found
                .remove(id)
                .with_context(|| format!("@{} has no assignment", fleet.label(id)))
        })
        .collect()
}

pub(super) fn message_id() -> String {
    format!("m-{}", &Uuid::new_v4().simple().to_string()[..16])
}

pub(super) fn input(text: &str) -> Result<String> {
    if text != "-" {
        return Ok(text.to_owned());
    }
    let mut text = String::new();
    io::stdin().take(64 * 1024).read_to_string(&mut text)?;
    Ok(text.trim_end_matches('\n').to_owned())
}

/// Turn a protocol code into the next useful action.
fn reason(code: &str) -> String {
    match code {
        "UNSUPPORTED" => "update Sundancer on this device to 1.7.3 or later",
        "CLIENT_MISSING" => "install the coding client in this worker's PATH",
        "PYTHON_MISSING" => "install Python 3 on this worker",
        "SESSION_LOST" => {
            "this device no longer has the conversation. Start over with --new-session"
        }
        "SESSION_CHANGED" => {
            "the conversation has moved on or belongs to another identity. Continue its latest workspace or use --new-session"
        }
        "SESSION_BUSY" => "another round is still using this conversation",
        "CLOSED" => "this device no longer accepts messages. Continue it with cow run --from",
        "CONFLICT" => "this message ID was already used for different text",
        "BUDGET_EXCEEDED" => "the approved number of messages is used up",
        "EXPIRED" => "the approval expired",
        "DENIED" => "the approval was revoked or does not allow messages",
        "NOT_FOUND" => "the task has not reached this device yet. Try again shortly",
        "INVALID_ARGUMENT" => "the worker rejected this message",
        _ => return format!("the worker refused ({code})"),
    }
    .into()
}

/// Controller-side record of what was sent. It never replaces the worker's
/// own receipt, and explains an outcome that could not be confirmed.
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    messages: Vec<Note>,
    /// The last state this controller saw, for a device that is now offline.
    #[serde(default)]
    seen: Option<Value>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Note {
    id: String,
    text: String,
    created_ms: i64,
    stored: bool,
}

async fn within<T>(wait: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::time::timeout(REPLY_WAIT, wait)
        .await
        .context("no reply from this device")?
}

impl Saved {
    /// The conversations a following round can continue on each device.
    pub(super) fn conversations(&self, workers: &Value) -> Result<BTreeMap<String, Thread>> {
        let origin = &self.session.origin;
        let mut latest = origin.conversations.clone();
        for (i, target) in self.rec.targets.iter().enumerate() {
            let offer = &target.request;
            let Some(task) = origin.assignment(&offer.worker) else {
                continue;
            };
            latest.insert(
                offer.worker.clone(),
                Thread {
                    reference: task.reference.clone(),
                    agent: task.agent.clone(),
                    worker_rev: offer.worker_rev,
                    workspace: self.session.id.clone(),
                    last: workers[i]["task"].as_str().context("missing task")?.into(),
                },
            );
        }
        Ok(latest)
    }

    pub(super) fn message_scope(&self) -> String {
        let origin = &self.session.origin;
        let Some(first) = origin.assignments.first() else {
            return String::new();
        };
        let mut text = format!(
            "While its agent works, each device accepts up to {} more messages of {} KiB. It returns its result after {} quiet seconds or when told to finish. No message extends the {} second limit.",
            first.max_messages,
            first.max_bytes / 1024,
            first.idle_secs,
            self.rec.config.timeout_secs
        );
        if self.rec.config.parallelism < self.rec.targets.len() {
            text.push_str(&format!(
                " Only {} of {} devices run at a time in this project.",
                self.rec.config.parallelism,
                self.rec.targets.len()
            ));
        }
        text
    }

    /// Ask every device before any of them receives work. The first start
    /// needs an answer from all. A later resume can wait for an offline one.
    pub(super) async fn preflight(&self, dev: &Device, strict: bool) -> Result<()> {
        if !self.rec.assigned() {
            return Ok(());
        }
        node::ensure_running(dev).await?;
        let mut problems = Vec::new();
        for target in &self.rec.targets {
            let offer = &target.request;
            let Some(scope) = &offer.policy.session else {
                continue;
            };
            let result = within(async {
                let worker = Harness::connect(dev, &offer.worker, Dial::default()).await?;
                let reply = worker.check_session(&offer.policy.mission, scope).await;
                worker.close().await;
                reply
            })
            .await;
            let problem = match &result {
                Ok(v) if v["ready"] == true => continue,
                Ok(v) => reason(v["reason"].as_str().unwrap_or("UNKNOWN")),
                Err(e) => match refusal(e) {
                    Some(code) => reason(code),
                    None if strict => format!("cannot be reached: {e:#}"),
                    None => continue,
                },
            };
            problems.push(format!("{}: {problem}", target.alias));
        }
        ensure!(
            problems.is_empty(),
            "nothing was started. {}",
            problems.join("; ")
        );
        Ok(())
    }

    fn journal(&self, index: usize) -> Result<Journal> {
        let file = match Ledger::open_artifact(&self.dir.join(format!("messages-{index}.json"))) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Journal::default()),
            file => file?,
        };
        let mut bytes = Vec::new();
        file.take(1024 * 1024).read_to_end(&mut bytes)?;
        wire::decode(&bytes).context("invalid message history")
    }

    /// Serialize changes from the terminal, CLI and MCP on one device only.
    fn note<T>(&self, index: usize, change: impl FnOnce(&mut Journal) -> Result<T>) -> Result<T> {
        use std::os::unix::fs::OpenOptionsExt;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .open(self.dir.join(format!("messages-{index}.lock")))?;
        lock.lock()?;
        let mut journal = self.journal(index)?;
        let value = change(&mut journal)?;
        session::save_private(&self.dir, &format!("messages-{index}.json"), &journal)?;
        Ok(value)
    }

    /// The device named now must be one that was approved then. A renamed or
    /// reused alias cannot redirect an instruction.
    fn recipient(&self, dev: &Device, on: &str) -> Result<usize> {
        ensure!(
            on.starts_with('@') && on != "@all",
            "choose one device with @name"
        );
        let device = Fleet::read(dev)?.resolve(on)?;
        let index = self
            .rec
            .targets
            .iter()
            .position(|t| t.request.worker == device)
            .with_context(|| format!("{on} has no work in this workspace"))?;
        ensure!(
            self.session.origin.assignment(&device).is_some(),
            "this workspace was not prepared for messages. Use --assign for a new one"
        );
        self.rec.check_members(dev)?;
        Ok(index)
    }

    fn pipeline(&self, dev: &Device) -> Result<Option<Pipeline>> {
        match &self.rec.run {
            Some(run) => Pipelines::open(dev.home())?.lookup(&run.id),
            None => Ok(None),
        }
    }

    /// The exact attempt approved for this device, never a caller's task ID.
    fn attempt(&self, dev: &Device, index: usize) -> Result<Option<String>> {
        Ok(self.pipeline(dev)?.and_then(|p| {
            p.stages
                .get(&format!("worker-{}", index + 1))
                .and_then(|s| s.attempts.last())
                .map(|a| a.id.clone())
        }))
    }

    pub(super) async fn tell(
        &self,
        dev: &Device,
        on: &str,
        message: &str,
        text: &str,
    ) -> Result<Value> {
        ensure!(
            valid_id(message),
            "use 1 to 64 letters, digits, _ or - in a message ID"
        );
        let index = self.recipient(dev, on)?;
        let target = &self.rec.targets[index];
        let limit = target
            .request
            .policy
            .session
            .as_ref()
            .context("missing message scope")?
            .max_bytes;
        ensure!(
            wire_session::valid_text(text, limit as usize),
            "send 1 to {limit} bytes of plain text"
        );
        let task = self
            .attempt(dev, index)?
            .with_context(|| format!("{on} has not started yet. Check cow status"))?;
        // Record the intent first. A crash after sending can be reconciled
        // with the same ID instead of creating a second instruction.
        self.note(index, |journal| {
            match journal.messages.iter().find(|m| m.id == message) {
                Some(prior) => ensure!(prior.text == text, "{}", reason("CONFLICT")),
                None => journal.messages.push(Note {
                    id: message.into(),
                    text: text.into(),
                    created_ms: now_ms(),
                    stored: false,
                }),
            }
            Ok(())
        })?;
        let offer = &target.request;
        let result = within(async {
            let worker = Harness::connect(dev, &offer.worker, Dial::default()).await?;
            let reply = worker
                .tell(&offer.policy.mission, &task, message, text)
                .await;
            worker.close().await;
            reply
        })
        .await;
        match result {
            Ok(seen) => {
                self.note(index, |journal| {
                    if let Some(note) = journal.messages.iter_mut().find(|m| m.id == message) {
                        note.stored = true;
                    }
                    journal.seen = Some(seen.clone());
                    Ok(())
                })?;
                Ok(self.reply(index, "accepted", &seen, Some(message)))
            }
            Err(e) => match refusal(&e) {
                Some(code) => {
                    // A definite refusal never becomes a pending message.
                    self.note(index, |journal| {
                        journal.messages.retain(|m| m.id != message || m.stored);
                        Ok(())
                    })?;
                    bail!("{on}: {}", reason(code))
                }
                None => Ok(self.unconfirmed(index, Some(message), &e)),
            },
        }
    }

    pub(super) async fn finish(&self, dev: &Device, on: &str) -> Result<Value> {
        let index = self.recipient(dev, on)?;
        let task = self
            .attempt(dev, index)?
            .with_context(|| format!("{on} has not started yet. Check cow status"))?;
        let offer = &self.rec.targets[index].request;
        let result = within(async {
            let worker = Harness::connect(dev, &offer.worker, Dial::default()).await?;
            let reply = worker.finish_session(&offer.policy.mission, &task).await;
            worker.close().await;
            reply
        })
        .await;
        match result {
            Ok(seen) => {
                self.note(index, |journal| {
                    journal.seen = Some(seen.clone());
                    Ok(())
                })?;
                Ok(self.reply(index, "finishing", &seen, None))
            }
            Err(e) => match refusal(&e) {
                Some(code) => bail!("{on}: {}", reason(code)),
                None => Ok(self.unconfirmed(index, None, &e)),
            },
        }
    }

    fn reply(&self, index: usize, state: &str, seen: &Value, message: Option<&str>) -> Value {
        let target = &self.rec.targets[index];
        let delivery = message.and_then(|id| {
            seen["messages"]
                .as_array()?
                .iter()
                .find(|m| m["id"] == id)
                .cloned()
        });
        self.annotate(json!({
            "state":state, "on":target.alias, "device":target.request.worker,
            "message_id":message, "delivery":delivery,
            "workers":[{"alias":target.alias,"state":"running","session":seen}],
            "next":format!("sundancer cow status {}", self.session.id)
        }))
    }

    fn unconfirmed(&self, index: usize, message: Option<&str>, error: &anyhow::Error) -> Value {
        let target = &self.rec.targets[index];
        self.annotate(json!({
            "state":"unconfirmed", "on":target.alias, "device":target.request.worker,
            "message_id":message, "reason":format!("{error:#}"),
            "next":"Repeat this command with the same message ID. A stored message is never sent twice."
        }))
    }

    /// Add each device's own assignment, delivery and reply to a status.
    pub(super) async fn sessions(&self, dev: &Device, body: &mut Value) -> Result<()> {
        let origin = &self.session.origin;
        if origin.assignments.is_empty() {
            return Ok(());
        }
        let mut live = tokio::task::JoinSet::new();
        for (i, target) in self.rec.targets.iter().enumerate() {
            let offer = &target.request;
            let task = origin
                .assignment(&offer.worker)
                .context("missing assignment")?;
            let journal = self.journal(i)?;
            let row = &mut body["workers"][i];
            if row.is_null() {
                continue;
            }
            row["assignment"] = json!({"agent":task.agent,"goal":task.goal,
                "reference":task.reference,"continues":task.from});
            if !journal.messages.is_empty() {
                row["sent"] = json!(
                    journal
                        .messages
                        .iter()
                        .map(|m| json!({
                            "id":m.id,"text":m.text,"stored":m.stored,"created_ms":m.created_ms
                        }))
                        .collect::<Vec<_>>()
                );
            }
            if row["verified"] == true {
                // Works offline from artifacts already checked by digest.
                let run = self.rec.run.as_ref().context("missing run")?;
                let stage = row["stage"].as_str().context("missing stage")?;
                let artifact = Pipelines::open(dev.home())?.artifact(&run.id, stage, SESSION)?;
                match self.receipt(i, task, &row["task"], &artifact["content"]) {
                    Ok(receipt) => {
                        row["session"] = receipt;
                        row["session"]["observed"] = json!("verified");
                    }
                    Err(e) => {
                        row["state"] = json!("invalid");
                        row["reason"] = json!(format!("{e:#}"));
                        body["state"] = json!("failed");
                    }
                }
                continue;
            }
            if let Some(seen) = journal.seen {
                row["session"] = seen;
                row["session"]["observed"] = json!("saved");
            }
            let Some(attempt) = row["task"].as_str().map(str::to_owned) else {
                continue;
            };
            let (dev, device, mission) = (
                dev.clone(),
                offer.worker.clone(),
                offer.policy.mission.clone(),
            );
            live.spawn(async move {
                let reply = within(async {
                    let worker = Harness::connect(&dev, &device, Dial::default()).await?;
                    let reply = worker.session_status(&mission, &attempt).await;
                    worker.close().await;
                    reply
                })
                .await;
                (i, reply)
            });
        }
        while let Some(result) = live.join_next().await {
            let (i, reply) = result?;
            match reply {
                Ok(seen) => {
                    self.note(i, |journal| {
                        for note in &mut journal.messages {
                            note.stored |= seen["messages"]
                                .as_array()
                                .is_some_and(|rows| rows.iter().any(|m| m["id"] == note.id));
                        }
                        journal.seen = Some(seen.clone());
                        Ok(())
                    })?;
                    body["workers"][i]["session"] = seen;
                    body["workers"][i]["session"]["observed"] = json!("live");
                }
                Err(e) => {
                    let text = match refusal(&e) {
                        Some(code) => reason(code),
                        None => format!("{e:#}"),
                    };
                    body["workers"][i]["session_note"] = json!(text);
                }
            }
        }
        if body["terminal"] == true && !matches!(body["state"].as_str(), Some("succeeded")) {
            body["next"] = json!(match &origin.previous {
                Some(previous) => format!(
                    "No changes were applied. Check the device above, then continue {} again or use --new-session for a device whose conversation moved on.",
                    previous.workspace
                ),
                None =>
                    "No changes were applied. Check the device above, then prepare a new workspace."
                        .into(),
            });
        }
        Ok(())
    }

    /// A completed round must account for every message this controller saw
    /// stored, and for the exact conversation that was approved.
    pub(super) fn receipt(
        &self,
        index: usize,
        task: &Assignment,
        attempt: &Value,
        content: &Value,
    ) -> Result<Value> {
        #[derive(Deserialize, Serialize)]
        #[serde(deny_unknown_fields)]
        struct Message {
            id: String,
            state: wire_session::Delivery,
            bytes: u64,
            sha256: String,
        }
        #[derive(Deserialize, Serialize)]
        #[serde(deny_unknown_fields)]
        struct Receipt {
            schema: u8,
            device: String,
            task: String,
            agent: String,
            reference: String,
            #[serde(deserialize_with = "Option::deserialize")]
            resumed_from: Option<String>,
            conversation: String,
            turns: u32,
            #[serde(deserialize_with = "Option::deserialize")]
            reply: Option<String>,
            messages: Vec<Message>,
        }
        let text = content.as_str().context("expected a session receipt")?;
        let receipt: Receipt = wire::decode(text.as_bytes()).context("invalid session receipt")?;
        ensure!(
            receipt.schema == 1
                && receipt.device == self.rec.targets[index].alias
                && attempt == &receipt.task
                && receipt.agent == task.agent
                && receipt.reference == task.reference
                && receipt.resumed_from == task.after
                && receipt.conversation.len() == 64
                && receipt.turns >= 1
                && receipt.messages.len() <= task.max_messages as usize
                && receipt.reply.as_ref().is_none_or(|r| r.len() <= 4096),
            "session receipt belongs to another device, task or conversation"
        );
        for note in self.journal(index)?.messages.iter().filter(|m| m.stored) {
            let digest = ci::digest(note.text.as_bytes());
            ensure!(
                receipt
                    .messages
                    .iter()
                    .any(|m| m.id == note.id && m.sha256 == digest),
                "message {} is missing from the session receipt",
                note.id
            );
        }
        let mut value = json!(receipt);
        value["stage"] = json!("closed");
        value["gate"] = json!("closed");
        value["accepting"] = json!(false);
        value["resumed"] = json!(task.after.is_some());
        value["resumable"] = json!(true);
        Ok(value)
    }
}

/// Every workspace of one project, newest first. Reads local records only.
pub(super) fn list(dev: &Device, project: &Path) -> Result<Value> {
    let root = project.canonicalize()?;
    let key = History::open(dev, &root)?.key()?.to_owned();
    let mut found = Vec::new();
    let dir = dev.home().join("runtime/cow");
    if dir.is_dir() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let Some(id) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let modified = entry
                .path()
                .join("session.json")
                .metadata()
                .and_then(|m| m.modified());
            // One damaged or unfinished record must not hide the others.
            if let Ok(modified) = modified
                && let Ok(saved) = Saved::open(dev, &id, false)
                && saved.session.origin.key == key
            {
                found.push((modified, saved));
            }
        }
    }
    found.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    let workspaces = found
        .iter()
        .take(50)
        .map(|(_, saved)| saved.summary_row(dev))
        .collect::<Result<Vec<_>>>()?;
    Ok(json!({"state":"workspaces","root":root,"workspaces":workspaces}))
}

impl Saved {
    fn summary_row(&self, dev: &Device) -> Result<Value> {
        let origin = &self.session.origin;
        let pipeline = self.pipeline(dev)?;
        let state = if self.session.applied.is_some() {
            json!("applied")
        } else if !self.session.accepted {
            json!("preview")
        } else {
            pipeline
                .as_ref()
                .map_or(json!("pending"), |p| json!(p.state))
        };
        let devices: Vec<_> = self
            .rec
            .targets
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let task = origin.assignment(&t.request.worker);
                let stage = pipeline
                    .as_ref()
                    .and_then(|p| p.stages.get(&format!("worker-{}", i + 1)));
                json!({"alias":t.alias,"device":t.request.worker,
                    "state":stage.map(|s| json!(s.state)),
                    "agent":task.map(|a| &a.agent),
                    "goal":task.map(|a| a.goal.chars().take(200).collect::<String>())})
            })
            .collect();
        Ok(
            json!({"workspace":self.session.id,"role":origin.role,"state":state,
            "mode":origin.mode,"previous":origin.previous.as_ref().map(|p| &p.workspace),
            "edit":origin.edit,"devices":devices}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_goal_keeps_every_separator_after_the_first() {
        let request = parse("@arch=claude:优先选择 a=b：先测 x:y\n再报告。").unwrap();
        assert_eq!(request.on, "@arch");
        assert_eq!(request.agent, "claude");
        assert_eq!(request.goal, "优先选择 a=b：先测 x:y\n再报告。");
        assert!(parse("@arch").is_err());
        assert!(parse("@arch=claude").is_err());
    }

    #[test]
    fn unknown_assignment_fields_are_rejected() {
        let good = json!({"on":"@local","agent":"codex","goal":"x"});
        assert!(serde_json::from_value::<Request>(good.clone()).is_ok());
        let mut bad = good;
        bad["session_id"] = json!("provider-id");
        assert!(serde_json::from_value::<Request>(bad).is_err());
    }
}
