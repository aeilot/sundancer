//! Direct jobs for an existing agent or a human operator. One task is one
//! durable attempt on one device. There is no controller process to keep alive.
use crate::{
    Artifact, Ledger, Refusal, Submit,
    client::{self, Source, Worker},
    ids, params,
    plan::ProgramInfo,
    strata::{self, Entry, Manifest},
    terminal, valid_id, valid_name,
};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use rusqlite::params;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{path::Path, sync::Arc};
use sundancer_beacon::{Device, Dial, now_ms};
use sundancer_ignition::Store;

pub const INLINE_LIMIT: u64 = 128 * 1024;
pub const PAGE_SIZE: usize = 50;

mod connections;
pub use connections::Connections;

// Matrix attempt IDs end in -aN. Keep this mapping stable across restarts
// and expose it in receipts so lower-level CLI tools can inspect the same job.
pub fn validate_task(task: &str) -> Result<()> {
    ensure!(
        valid_id(task) && task.len() <= 55,
        "task must be 1–55 ASCII letters, digits, _ or -"
    );
    Ok(())
}

pub(crate) fn attempt(task: &str) -> Result<String> {
    validate_task(task)?;
    Ok(format!("direct-{task}-1"))
}

/// The worker's definite refusal. `None` or `BUSY` leaves the outcome open.
pub fn refusal(err: &anyhow::Error) -> Option<&str> {
    client::failure_code(err).filter(|code| *code != "BUSY")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct List {
    mission: Option<String>,
    #[serde(default)]
    offset: u32,
}

/// Only this controller's direct attempts with a still-valid grant are visible.
/// Filter before paging. Never collect artifact bytes while listing tasks.
pub(crate) fn list(dev: &Device, peer: &str, value: Value) -> Result<Value> {
    let req: List = params(value)?;
    if let Some(mission) = &req.mission {
        ids(&[mission])?;
    }
    let rev = dev.member(peer).map_err(|_| Refusal("DENIED"))?;
    let ledger = Ledger::open(dev.home())?;
    let store = Store::open(dev.home())?;
    let visibility =
        if ledger.has_personal()? && crate::personal::epoch(dev, &ledger, peer)?.is_none() {
            "AND NOT EXISTS (SELECT 1 FROM personal_commands WHERE grant_id=a.grant_id)"
        } else {
            ""
        };
    let mut stmt = ledger.db.prepare(&format!(
        "SELECT a.mission, a.task, a.grant_id, a.created_ms, a.phase, a.job,
                (SELECT count(*) FROM artifacts WHERE job=a.job)
         FROM attempts a JOIN grants g ON g.id=a.grant_id
         WHERE a.peer=?1 AND a.attempt='direct-' || a.task || '-1'
           AND g.peer=a.peer AND g.mission=a.mission AND g.member_rev=?2
           AND g.revoked_ms IS NULL AND g.expires_ms>?3
           AND (?4 IS NULL OR a.mission=?4)
           {visibility}
         ORDER BY a.rowid DESC LIMIT ?5 OFFSET ?6",
    ))?;
    let mut rows = stmt.query(params![
        peer,
        rev,
        now_ms(),
        req.mission,
        PAGE_SIZE + 1,
        req.offset
    ])?;
    let mut tasks = Vec::new();
    let mut next = None;
    while let Some(row) = rows.next()? {
        if tasks.len() == PAGE_SIZE {
            next = Some(u64::from(req.offset) + PAGE_SIZE as u64);
            break;
        }
        let mut state: String = row.get(4)?;
        if matches!(state.as_str(), "launched" | "finished") {
            state = store.status(&row.get::<_, String>(5)?)?.state;
        }
        tasks.push(json!({
            "mission":row.get::<_,String>(0)?, "task":row.get::<_,String>(1)?,
            "grant":row.get::<_,String>(2)?, "created_ms":row.get::<_,i64>(3)?,
            "artifact_count":if crate::recorded_outcome(&state) { row.get::<_,u32>(6)? } else { 0 },
            "state":state, "terminal":terminal(&state)
        }));
    }
    Ok(json!({"tasks":tasks, "next_offset":next}))
}

/// A connection to a single authenticated worker. Local tasks use the node's
/// private control socket and pass through the same grant checks.
pub struct Harness<'a> {
    pub(crate) controller: &'a Device,
    device: String,
    pub(crate) worker: Arc<Worker>,
    reuse: Option<connections::Return<'a>>,
}

impl<'a> Harness<'a> {
    pub async fn connect(dev: &'a Device, device: &str, dial: Dial) -> Result<Self> {
        ensure!(
            device != dev.id().to_string() || dial.via.is_none(),
            "local tasks do not take a route"
        );
        Ok(Self {
            controller: dev,
            device: device.to_owned(),
            worker: Arc::new(Worker::dial(dev, device, dial).await?),
            reuse: None,
        })
    }

    pub(crate) fn is_local(&self) -> bool {
        self.device == self.controller.id().to_string()
    }

    pub async fn close(self) {
        self.worker.close().await;
    }

    /// Only request capabilities. Pool inventory never needs the grant catalog.
    pub async fn capabilities(&self) -> Result<Value> {
        let node = self.worker.call("node.capabilities", json!({})).await?;
        if node["endpoint"] != self.device {
            return Err(Refusal("WRONG_DEVICE").into());
        }
        Ok(node)
    }

    /// Grant descriptors omit host paths, interpreters and source code.
    pub async fn programs(&self) -> Result<Value> {
        let node = self.capabilities().await?;
        let programs: Vec<ProgramInfo> =
            serde_json::from_value(self.worker.call("grant.list", json!({})).await?)?;
        Ok(json!({"device":self.device, "capabilities":node, "programs":programs}))
    }

    pub async fn tasks(&self, mission: Option<&str>, offset: u32) -> Result<Value> {
        let mut page = self
            .worker
            .call("task.list", json!({"mission":mission,"offset":offset}))
            .await?;
        let tasks = page
            .get_mut("tasks")
            .and_then(Value::as_array_mut)
            .context("invalid task list")?;
        for task in tasks {
            // A previous worker can count files for an unconfirmed exit.
            if task["state"] == "unknown" {
                task["artifact_count"] = json!(0);
            }
        }
        page["device"] = json!(self.device);
        Ok(page)
    }

    /// Replay the same task and arguments to recover a lost acknowledgement.
    /// A different grant or arguments cannot replace an accepted attempt.
    pub async fn start(
        &self,
        mission: &str,
        task: &str,
        grant: &str,
        args: Vec<String>,
    ) -> Result<Value> {
        self.start_with_admission(mission, task, grant, args, false, &[])
            .await
    }

    pub(crate) async fn start_with_admission(
        &self,
        mission: &str,
        task: &str,
        grant: &str,
        args: Vec<String>,
        defer_launch: bool,
        inputs: &[crate::inputs::Binding],
    ) -> Result<Value> {
        ids(&[mission, grant])?;
        // The target may not yet have learned about the controller's group.
        // A direct request must not replace a committed assignment.
        ensure!(
            !crate::plan::replicated(self.controller, mission)?,
            "replicated mission requires a committed assignment"
        );
        let req = Submit {
            mission_id: mission.to_owned(),
            task_id: task.to_owned(),
            attempt_id: attempt(task)?,
            grant_id: grant.to_owned(),
            args,
            priority: 0,
            queue: None,
        };
        let status = if inputs.is_empty() {
            self.worker.submit_direct(&req, defer_launch).await?
        } else {
            // A worker without this method cannot safely execute a consumer.
            let delivery = crate::inputs::Delivery {
                task: req.clone(),
                inputs: inputs.to_vec(),
            };
            self.worker
                .call("task.with-inputs", json!(delivery))
                .await?
        };
        ensure!(
            status["grant_id"] == grant && status["args"] == json!(req.args),
            "unexpected task receipt"
        );
        self.receipt(mission, task, status)
    }

    pub async fn status(&self, mission: &str, task: &str) -> Result<Value> {
        ids(&[mission])?;
        let status = self.worker.status(mission, &attempt(task)?).await?;
        self.receipt(mission, task, status)
    }

    async fn session(&self, method: &str, body: Value) -> Result<Value> {
        self.worker.call(method, body).await
    }

    /// Confirm that the client is installed and that a conversation to be
    /// continued is still there. Older workers answer `UNSUPPORTED`.
    pub async fn check_session(
        &self,
        mission: &str,
        session: &crate::session::Scope,
    ) -> Result<Value> {
        ids(&[mission])?;
        self.session(
            "session.check",
            json!({"mission_id":mission,"session":session}),
        )
        .await
    }

    /// Repeating the same ID and text returns the original delivery. A reply
    /// means the worker has stored the message, not that a client read it.
    pub async fn tell(
        &self,
        mission: &str,
        task: &str,
        message: &str,
        text: &str,
    ) -> Result<Value> {
        ids(&[mission, message])?;
        let reply = self
            .session(
                "session.send",
                json!({"mission_id":mission,"attempt_id":attempt(task)?,
                    "message_id":message,"text":text}),
            )
            .await?;
        let digest = crate::project::digest(text.as_bytes());
        ensure!(
            reply["messages"].as_array().is_some_and(|rows| rows
                .iter()
                .any(|m| m["id"] == message && m["sha256"] == digest.as_str())),
            "worker did not confirm this message"
        );
        Ok(reply)
    }

    pub async fn session_status(&self, mission: &str, task: &str) -> Result<Value> {
        ids(&[mission])?;
        self.session(
            "session.status",
            json!({"mission_id":mission,"attempt_id":attempt(task)?}),
        )
        .await
    }

    /// Accept no further messages. Work already accepted still completes.
    pub async fn finish_session(&self, mission: &str, task: &str) -> Result<Value> {
        ids(&[mission])?;
        self.session(
            "session.finish",
            json!({"mission_id":mission,"attempt_id":attempt(task)?}),
        )
        .await
    }

    pub async fn cancel(&self, mission: &str, task: &str) -> Result<Value> {
        // A v1 remote submitter could have chosen this attempt ID by hand.
        // Confirm the task identity before sending a cancellation.
        let current = self.status(mission, task).await?;
        if current["terminal"] == true {
            return Ok(current);
        }
        let status = self
            .worker
            .call(
                "task.cancel",
                json!({
                    "mission_id":mission, "attempt_id":attempt(task)?
                }),
            )
            .await?;
        self.receipt(mission, task, status)
    }

    pub(crate) fn receipt(&self, mission: &str, task: &str, status: Value) -> Result<Value> {
        ensure!(
            status["mission_id"] == mission
                && status["task_id"] == task
                && status["attempt_id"] == attempt(task)?,
            "unexpected task identity"
        );
        let state = status["state"].as_str().context("missing task state")?;
        let artifacts = if crate::recorded_outcome(state) && status.get("artifacts").is_some() {
            client::artifacts(&status)?
        } else {
            Vec::new()
        };
        let mut receipt = json!({
            "ref":{"kind":"task","device":self.device,"mission":mission,"task":task},
            "device":self.device, "mission":mission, "task":task,
            "attempt_id":status["attempt_id"], "grant":status["grant_id"],
            "args":status["args"], "state":state, "terminal":terminal(state),
            "created_ms":status["created_ms"], "updated_ms":status["updated_ms"],
            "exit_code":status["exit_code"], "signal":status["signal"],
            "metrics":{
                "elapsed_ms":status["elapsed_ms"], "cpu_ms":status["cpu_ms"],
                "rss_bytes":status["rss_bytes"], "peak_rss_bytes":status["peak_rss_bytes"],
                "progress":status["progress"]
            },
            "artifacts":artifacts,
            "program_digest":status["program"]["digest"],
            "program_snapshot":status["program"]["snapshot"]
        });
        if let Some(bindings) = status.get("bound_inputs") {
            receipt["bound_inputs"] = bindings.clone();
        }
        Ok(receipt)
    }

    async fn results(&self, mission: &str, task: &str) -> Result<Vec<Artifact>> {
        let status = self.status(mission, task).await?;
        ensure!(
            status["terminal"] == true,
            "task is still active, check task_status"
        );
        client::artifacts(&status)
    }

    /// Fetch files to a directory selected by a local operator, never by MCP.
    pub async fn fetch(&self, mission: &str, task: &str, into: &Path) -> Result<Value> {
        let mut files = Vec::new();
        for item in self.results(mission, task).await? {
            let path = self.worker.fetch(mission, &item, into).await?;
            files.push(json!({"name":item.name,"path":path,"size":item.size,"digest":item.digest}));
        }
        Ok(json!({"device":self.device,"mission":mission,"task":task,"files":files}))
    }

    /// Save only the file selected by a local operator. Resolve the current
    /// receipt again and bind the transfer to the reviewed digest.
    pub async fn save_result(
        &self,
        mission: &str,
        task: &str,
        name: &str,
        digest: &str,
        size: u64,
        into: &Path,
    ) -> Result<std::path::PathBuf> {
        let item = self
            .results(mission, task)
            .await?
            .into_iter()
            .find(|a| a.name == name && a.digest == digest && a.size == size)
            .context("result no longer matches the receipt")?;
        self.worker.fetch(mission, &item, into).await
    }

    pub async fn read_result(&self, mission: &str, task: &str, name: &str) -> Result<Value> {
        ensure!(valid_name(name), "invalid result name");
        let item = self
            .results(mission, task)
            .await?
            .into_iter()
            .find(|a| a.name == name)
            .context("result not found in this task")?;
        let bytes = self
            .worker
            .read(Source::Result(mission), &item, INLINE_LIMIT)
            .await?;
        let mut result = inline(&self.device, &item, &bytes);
        result["mission"] = json!(mission);
        result["task"] = json!(task);
        result["name"] = json!(name);
        Ok(result)
    }

    async fn manifest(&self, share: &str) -> Result<Manifest> {
        ids(&[share])?;
        let raw = self
            .worker
            .call("snapshot.manifest", json!({"share_id":share}))
            .await?;
        let manifest: Manifest = serde_json::from_value(raw)?;
        manifest.check()?;
        Ok(manifest)
    }

    /// Only copied objects are readable. Even metadata about external
    /// bindings stays out of this interface.
    pub async fn files(&self, share: &str, offset: u32) -> Result<Value> {
        let manifest = self.manifest(share).await?;
        let mut entries = manifest
            .entries
            .into_iter()
            .filter(|e| matches!(e, Entry::File { .. }))
            .skip(offset as usize);
        let files: Vec<_> = entries.by_ref().take(PAGE_SIZE).collect();
        let next = entries.next().map(|_| u64::from(offset) + PAGE_SIZE as u64);
        Ok(
            json!({"device":self.device,"share":share,"manifest":manifest.id,
            "files":files,"next_offset":next}),
        )
    }

    pub async fn read_file(&self, share: &str, path: &str) -> Result<Value> {
        ensure!(strata::valid_path(path), "invalid snapshot path");
        let manifest = self.manifest(share).await?;
        let Some(Entry::File { digest, size, .. }) =
            manifest.entries.into_iter().find(|e| e.path() == path)
        else {
            anyhow::bail!("file not found in this share");
        };
        let item = Artifact {
            artifact_id: digest.clone(),
            name: digest.clone(),
            digest,
            size,
        };
        let bytes = self
            .worker
            .read(Source::Snapshot(share), &item, INLINE_LIMIT)
            .await?;
        let mut result = inline(&self.device, &item, &bytes);
        result["share"] = json!(share);
        result["manifest"] = json!(manifest.id);
        result["path"] = json!(path);
        Ok(result)
    }
}

pub(crate) fn inline(device: &str, item: &Artifact, bytes: &[u8]) -> Value {
    let (encoding, content) = match std::str::from_utf8(bytes) {
        Ok(text) if !text.contains('\0') => ("utf-8", text.to_owned()),
        _ => ("base64", STANDARD.encode(bytes)),
    };
    json!({"device":device,"size":item.size,"digest":item.digest,"encoding":encoding,"content":content})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NewGrant, Program};

    #[test]
    fn pagination_filters_expired_revoked_and_previous_memberships_before_limiting() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dev = Device::open(&root.path().join("worker"))?;
        let peer = dev.id().to_string();
        let mut ledger = Ledger::open(dev.home())?;
        for grant in ["live", "expired", "old", "revoked"] {
            ledger.grant(
                &dev,
                NewGrant {
                    id: Some(grant.into()),
                    peer: dev.id(),
                    mission: "ci".into(),
                    program: Program::Source("exit 0\n".into()),
                    interpreter: Some("/bin/sh".into()),
                    args: vec![],
                    pool: None,
                    timeout_secs: None,
                    ttl_secs: 3600,
                    outputs: vec![],
                    max_runs: None,
                },
            )?;
            let count = if grant == "live" { PAGE_SIZE + 1 } else { 1 };
            for i in 0..count {
                let task = format!("{grant}-{i}");
                ledger.accept(
                    &peer,
                    &Submit {
                        mission_id: "ci".into(),
                        attempt_id: attempt(&task)?,
                        task_id: task,
                        grant_id: grant.into(),
                        args: vec![],
                        priority: 0,
                        queue: None,
                    },
                    &[],
                )?;
            }
        }
        ledger.revoke("revoked")?;
        ledger
            .db
            .execute("UPDATE grants SET expires_ms=0 WHERE id='expired'", [])?;
        ledger.db.execute(
            "UPDATE grants SET member_rev=member_rev+1 WHERE id='old'",
            [],
        )?;
        let page = list(&dev, &peer, json!({"mission":"ci"}))?;
        let tasks = page["tasks"].as_array().unwrap();
        assert_eq!(tasks.len(), PAGE_SIZE);
        assert!(
            tasks
                .iter()
                .all(|t| t["grant"] == "live" && t["state"] == "queued")
        );
        assert_eq!(page["next_offset"], PAGE_SIZE);
        let tail = list(&dev, &peer, json!({"offset":page["next_offset"]}))?;
        assert_eq!(tail["tasks"].as_array().unwrap().len(), 1);
        assert_eq!(tail["tasks"][0]["task"], "live-0");
        assert!(tail["next_offset"].is_null());
        Ok(())
    }
}
