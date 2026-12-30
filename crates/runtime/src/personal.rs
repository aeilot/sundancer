//! Personal workers trust one authenticated controller until revoked.
//! Only the local owner can change that relationship. Each submitted command
//! becomes a pinned, one-use program for the existing admission machinery.
use crate::{Context, Ledger, NewGrant, Program, Refusal, Submit, harness, project, valid_name};
use anyhow::{Result, ensure};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;
use sundancer_beacon::{Device, now_ms};
use sundancer_ignition::Store;

pub const MISSION: &str = "personal";
const DENIED: Refusal = Refusal("DENIED");
const INVALID: Refusal = Refusal("INVALID_ARGUMENT");

impl Ledger {
    pub(crate) fn has_personal(&self) -> Result<bool> {
        // Read the schema in SQLite. A cached table_exists result can miss
        // tables just created by the controller in a different process.
        Ok(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='personal_commands')",
            [], |row| row.get(0)
        )?)
    }
}

fn open(dev: &Device) -> Result<Ledger> {
    let mut ledger = Ledger::open(dev.home())?;
    if ledger.has_personal()? {
        return Ok(ledger);
    }
    // Additive tables. Existing nodes can still read ordinary grants and
    // receipts without a schema migration. No roster entry implies trust.
    let tx = ledger
        .db
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS personal_controllers (
            peer TEXT PRIMARY KEY, member_rev INTEGER NOT NULL,
            worker TEXT NOT NULL, worker_rev INTEGER NOT NULL,
            epoch TEXT NOT NULL, created_ms INTEGER NOT NULL, revoked_ms INTEGER
        ) STRICT;
        CREATE TABLE IF NOT EXISTS personal_commands (
            grant_id TEXT PRIMARY KEY REFERENCES grants(id), peer TEXT NOT NULL,
            request_digest TEXT NOT NULL
        ) STRICT;
        CREATE INDEX IF NOT EXISTS personal_by_peer ON personal_commands(peer);",
    )?;
    tx.commit()?;
    Ok(ledger)
}

pub(crate) fn epoch(dev: &Device, ledger: &Ledger, peer: &str) -> Result<Option<String>> {
    let worker = dev.id().to_string();
    if peer == worker {
        return Ok(Some("local".into()));
    }
    if !ledger.has_personal()? {
        return Ok(None);
    }
    let roster = dev.roster()?;
    Ok(ledger
        .db
        .query_row(
            "SELECT epoch FROM personal_controllers WHERE peer=?1 AND member_rev=?2
         AND worker=?3 AND worker_rev=?4 AND revoked_ms IS NULL",
            params![
                peer,
                roster.members.get(peer),
                worker,
                roster.members.get(&worker)
            ],
            |row| row.get(0),
        )
        .optional()?)
}

pub(crate) fn access(dev: &Device, peer: &str) -> Result<Option<String>> {
    if peer == dev.id().to_string() {
        return Ok(Some("local".into()));
    }
    epoch(dev, &Ledger::open(dev.home())?, peer)
}

/// A removed worker can rejoin with the same ID. Its previous controller's
/// membership may still be valid, even when the worker's own revision changed.
pub(crate) fn check_grant(dev: &Device, ledger: &Ledger, peer: &str, id: &str) -> Result<()> {
    if peer != dev.id().to_string()
        && ledger.has_personal()?
        && ledger.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM personal_commands WHERE grant_id=?1)",
            [id],
            |row| row.get::<_, bool>(0),
        )?
    {
        ensure!(epoch(dev, ledger, peer)?.is_some(), DENIED);
    }
    Ok(())
}

fn withdraw_commands(tx: &rusqlite::Transaction<'_>, peer: &str) -> Result<()> {
    tx.execute(
        "UPDATE grants SET revoked_ms=?1 WHERE revoked_ms IS NULL AND id IN
         (SELECT grant_id FROM personal_commands WHERE peer=?2)",
        params![now_ms(), peer],
    )?;
    Ok(())
}

pub fn trust(dev: &Device, peer: &str) -> Result<Value> {
    let worker = dev.id().to_string();
    ensure!(worker != peer, "local work is already available");
    let mut ledger = open(dev)?;
    let tx = ledger
        .db
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let roster = dev.roster()?;
    let revision = roster.members.get(peer).ok_or(DENIED)?;
    let worker_rev = roster.members.get(&worker).ok_or(DENIED)?;
    let changed = tx.execute(
        "INSERT INTO personal_controllers(peer,member_rev,worker,worker_rev,epoch,created_ms)
         VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(peer) DO UPDATE SET
         member_rev=excluded.member_rev, worker=excluded.worker, worker_rev=excluded.worker_rev,
         epoch=excluded.epoch, created_ms=excluded.created_ms, revoked_ms=NULL
         WHERE revoked_ms IS NOT NULL OR worker<>excluded.worker
         OR member_rev<>excluded.member_rev OR worker_rev<>excluded.worker_rev",
        params![
            peer,
            revision,
            worker,
            worker_rev,
            uuid::Uuid::new_v4().to_string(),
            now_ms()
        ],
    )?;
    if changed == 1 {
        withdraw_commands(&tx, peer)?;
    }
    tx.commit()?;
    Ok(json!({"controller":peer,"worker":worker,"trusted":true}))
}

pub fn revoke(dev: &Device, peer: &str) -> Result<Value> {
    let mut ledger = open(dev)?;
    let tx = ledger
        .db
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let now = now_ms();
    ensure!(
        tx.execute(
            "UPDATE personal_controllers SET revoked_ms=?1 WHERE peer=?2 AND revoked_ms IS NULL",
            params![now, peer],
        )? == 1,
        "no active personal controller"
    );
    withdraw_commands(&tx, peer)?;
    tx.commit()?;
    Ok(json!({"controller":peer,"trusted":false}))
}

pub fn controllers(dev: &Device) -> Result<Vec<String>> {
    let ledger = Ledger::open(dev.home())?;
    if !ledger.has_personal()? {
        return Ok(Vec::new());
    }
    let roster = dev.roster()?;
    let worker = dev.id().to_string();
    let mut peers = Vec::new();
    let mut stmt = ledger.db.prepare(
        "SELECT peer, member_rev FROM personal_controllers
        WHERE worker=?1 AND worker_rev=?2 AND revoked_ms IS NULL ORDER BY peer",
    )?;
    let mut rows = stmt.query(params![worker, roster.members.get(&worker)])?;
    while let Some(row) = rows.next()? {
        let peer = row.get::<_, String>(0)?;
        if roster.members.get(&peer) == Some(&row.get(1)?) {
            peers.push(peer);
        }
    }
    Ok(peers)
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub task: String,
    pub script: String,
    pub directory: Option<String>,
    pub outputs: Vec<String>,
    pub timeout_secs: u64,
    pub epoch: String,
}

impl Command {
    /// Pin both identities before dispatch. A controller that loses the
    /// acknowledgement can check the exact attempt without executing it again.
    pub fn receipt_identity(&self, controller: &Device) -> Result<(String, String)> {
        Ok((
            self.grant_id(&controller.id().to_string()),
            project::digest(self.source()?.as_bytes()),
        ))
    }

    /// Older personal workers take one script and have no upload RPC. Send
    /// *small, explicitly reviewed* inputs as inert base64 in a private task
    /// directory. These bytes become part of the worker's command record.
    pub fn attach_small_files(&mut self, files: &[(String, Vec<u8>)], darwin: bool) -> Result<()> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        use std::fmt::Write;
        ensure!(!files.is_empty() && files.len() <= 16, INVALID);
        let flag = if darwin { "-D" } else { "-d" };
        let mut setup = String::from(
            "export SUNDANCER_INPUT_DIR=\"$SUNDANCER_OUTPUT_DIR/.inputs\"\n(umask 077\nmkdir \"$SUNDANCER_INPUT_DIR\" || exit 125\n",
        );
        let mut total = 0;
        let mut names = std::collections::HashSet::new();
        for (name, bytes) in files {
            total += bytes.len();
            ensure!(
                valid_name(name) && names.insert(name.to_ascii_lowercase()) && total <= 16 * 1024,
                INVALID
            );
            writeln!(
                setup,
                "printf '%s' '{}' | /usr/bin/base64 {flag} > \"$SUNDANCER_INPUT_DIR/{name}\" || exit 125",
                STANDARD.encode(bytes)
            )?;
        }
        setup.push_str(") || exit 125\n");
        setup.push_str(&self.script);
        ensure!(setup.len() <= 32 * 1024, INVALID);
        self.script = setup;
        Ok(())
    }

    /// Pass the directory as data, including when it contains shell syntax.
    /// With no directory the existing private output directory is the cwd.
    fn source(&self) -> Result<String> {
        harness::validate_task(&self.task).map_err(|_| INVALID)?;
        ensure!(
            !self.script.trim().is_empty()
                && self.script.len() <= 32 * 1024
                && !self.script.contains('\0')
                && (1..=86_400).contains(&self.timeout_secs)
                && self.outputs.len() < crate::ledger::MAX_ARTIFACTS
                && self
                    .outputs
                    .iter()
                    .all(|s| valid_name(s) && !s.eq_ignore_ascii_case("stdout.txt")),
            INVALID
        );
        let argv = match &self.directory {
            Some(dir) => {
                ensure!(
                    Path::new(dir).is_absolute() && dir.len() <= 4096 && !dir.contains('\0'),
                    INVALID
                );
                vec![
                    "/bin/sh",
                    "-c",
                    "cd \"$1\" || exit 125\nexec /bin/sh -c \"$2\"",
                    "sundancer",
                    dir,
                    &self.script,
                ]
            }
            None => vec!["/bin/sh", "-c", &self.script],
        };
        let source = serde_json::to_string(&argv)?;
        ensure!(source.len() <= 65_536, INVALID);
        Ok(source)
    }

    fn grant_id(&self, peer: &str) -> String {
        format!("personal-{}", Ledger::job_id(peer, MISSION, &self.task))
    }

    fn prepare(&self, dev: &Device, peer: &str) -> Result<String> {
        let source = self.source()?;
        let id = self.grant_id(peer);
        let digest = project::digest(&serde_json::to_vec(self)?);
        let ledger = open(dev)?;
        let tx = rusqlite::Transaction::new_unchecked(&ledger.db, TransactionBehavior::Immediate)?;
        ensure!(
            epoch(dev, &ledger, peer)?.as_deref() == Some(&self.epoch),
            DENIED
        );
        let previous: Option<String> = tx
            .query_row(
                "SELECT request_digest FROM personal_commands WHERE grant_id=?1",
                [&id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(previous) = previous {
            ensure!(previous == digest, Refusal("CONFLICT"));
            ledger.authorize(dev, peer, MISSION, &id)?;
        } else {
            let mut outputs = self.outputs.clone();
            outputs.push("stdout.txt".into());
            let preview = ledger
                .preview_grant(
                    dev,
                    NewGrant {
                        id: Some(id.clone()),
                        peer: peer.parse()?,
                        mission: MISSION.into(),
                        program: Program::Source(source),
                        interpreter: None,
                        pool: None,
                        outputs,
                        args: vec![],
                        max_runs: Some(1),
                        timeout_secs: Some(self.timeout_secs),
                        ttl_secs: crate::ledger::MAX_TTL,
                    },
                )
                .map_err(|_| INVALID)?
                .fixed_command(Path::new("/bin/sh"))?;
            ledger.approve_grant(dev, preview)?;
            ensure!(
                epoch(dev, &ledger, peer)?.as_deref() == Some(&self.epoch),
                DENIED
            );
            tx.execute(
                "INSERT INTO personal_commands VALUES (?1,?2,?3)",
                params![id, peer, digest],
            )?;
        }
        tx.commit()?;
        Ok(id)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Logs {
    mission: String,
    task: String,
}

fn logs(dev: &Device, peer: &str, request: Logs) -> Result<Value> {
    let ledger = Ledger::open(dev.home())?;
    ensure!(epoch(dev, &ledger, peer)?.is_some(), DENIED);
    let record = ledger.attempt(peer, &request.mission, &harness::attempt(&request.task)?)?;
    ledger.authorize(dev, peer, &record.mission, &record.grant_id)?;
    let store = Store::open(dev.home())?;
    let tail = |stderr| -> Result<String> {
        let mut bytes = vec![];
        store.log_tail(&record.job, stderr, Some(16 * 1024), &mut bytes)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    };
    Ok(json!({"stdout":tail(false)?,"stderr":tail(true)?}))
}

pub(super) fn handle(ctx: &Context, peer: &str, method: &str, value: Value) -> Result<Value> {
    // The local controller prepares through its own ledger, even with a
    // pre-Personal worker. A remote caller may never assert a local identity.
    ensure!(peer != ctx.dev.id().to_string(), DENIED);
    match method {
        "personal.run" => {
            let command: Command = crate::params(value)?;
            ensure!(ctx.groups.get(MISSION).is_none(), DENIED);
            let grant_id = command.prepare(&ctx.dev, peer)?;
            ctx.submit(
                peer,
                Submit {
                    mission_id: MISSION.to_owned(),
                    attempt_id: harness::attempt(&command.task)?,
                    task_id: command.task,
                    grant_id,
                    args: vec![],
                    priority: 0,
                    queue: None,
                },
                false,
                &[],
            )
        }
        "personal.logs" => logs(&ctx.dev, peer, crate::params(value)?),
        _ => Err(Refusal("UNSUPPORTED").into()),
    }
}

impl harness::Harness<'_> {
    pub async fn run_personal(&self, command: Command) -> Result<Value> {
        ensure!(!crate::plan::replicated(self.controller, MISSION)?, DENIED);
        let peer = self.controller.id().to_string();
        if self.is_local() {
            let grant = command.prepare(self.controller, &peer)?;
            return self.start(MISSION, &command.task, &grant, vec![]).await;
        }
        let digest = project::digest(command.source()?.as_bytes());
        let status = self.worker.call("personal.run", json!(command)).await?;
        ensure!(
            status["grant_id"] == command.grant_id(&peer) && status["program"]["digest"] == digest,
            "unexpected personal task receipt"
        );
        self.receipt(MISSION, &command.task, status)
    }

    pub async fn logs(&self, mission: String, task: String) -> Result<Value> {
        let request = Logs { mission, task };
        if self.is_local() {
            return logs(self.controller, &self.controller.id().to_string(), request);
        }
        self.worker.call("personal.logs", json!(request)).await
    }
}
