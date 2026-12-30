//! Pairing permits asking for a review. A decision requires local authority
//! or a separate worker-issued delegation. No request triggers a model call.
//! The sender's delivery and the recipient's decision survive terminal exits.
mod command;
mod hardware;
mod script;
use crate::{
    ArgRule, Grant, GrantPreview, Ledger, NewGrant, Options, Program, Refusal,
    client::Worker,
    matrix::{Settings, Spec, Target},
    plan::{self, Plan},
    valid_id, valid_name,
};
use anyhow::{Context, Result, bail, ensure};
use rusqlite::{OptionalExtension, params};
pub use script::{SCRIPTS, Script};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    env,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};
use sundancer_beacon::{Device, now_ms};

const DAY: i64 = 86_400_000;

fn executable(path: &Path) -> bool {
    path.is_absolute()
        && path
            .metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

pub(crate) fn installed(program: &Path) -> bool {
    if program.is_absolute() {
        return executable(program);
    }
    program.components().count() == 1
        && env::split_paths(&env::var_os("PATH").unwrap_or_default())
            .any(|dir| executable(&dir.join(program)))
}

fn interpreter(language: &str) -> Option<PathBuf> {
    Script::named(language)?.interpreter()
}

/// Coarse capabilities only. No host paths, environment, identifiers of
/// installed accounts, or commands executed on behalf of a peer.
pub fn capabilities(dev: &Device, options: &Options) -> Value {
    let accelerator = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("Apple Silicon")
    } else if Path::new("/dev/nvidiactl").exists() {
        Some("NVIDIA device")
    } else {
        None
    };
    json!({
        "endpoint":dev.id().to_string(), "backend":"native","sandbox":false,
        "cluster_protocol":1,"slots":options.slots, "offline_queue":true, "script_review":true, "guest_review":true, "task_list":true,
        "nearby_pairing":true, "fixed_command":true, "single_script":true, "delegated_reviews":true, "locked_python": true,
        "agent_sessions": crate::session::AGENTS.iter()
            .map(|name| (name.to_string(), json!(installed(Path::new(name))))).collect::<serde_json::Map<_, _>>(),
        "uv": installed(Path::new("uv")),
        "version":env!("CARGO_PKG_VERSION"), "os":env::consts::OS, "arch":env::consts::ARCH,
        "resources":hardware::sample(dev, &options.slots),
        "parallelism":std::thread::available_parallelism().ok().map(usize::from),
        "accelerator_hint":accelerator, "sh":interpreter("sh").is_some(),
        "python":interpreter("python").is_some(), "sampled_ms":now_ms()
    })
}

pub async fn inspect(dev: &Device, device: &str, config: &Settings) -> Result<Value> {
    let worker = Worker::connect(dev, device, config).await?;
    let result = worker.call("node.capabilities", json!({})).await;
    worker.close().await;
    let value = result?;
    ensure!(value["endpoint"] == device, "unexpected worker identity");
    Ok(value)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub language: String,
    pub source: String,
    pub params: Vec<(String, Vec<String>)>,
    pub repeats: u32,
    pub outputs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retest: Option<crate::refine::Rule>,
}

pub fn printable(c: char) -> bool {
    !c.is_control()
        && !matches!(c, '\u{061c}'|'\u{200b}'..='\u{200f}'|'\u{2028}'..='\u{202e}'|'\u{2060}'..='\u{206f}'|'\u{feff}')
}

impl Recipe {
    pub fn digest(&self) -> String {
        format!("{:x}", Sha256::digest(self.source.as_bytes()))
    }

    /// Validate the *same* finite value sets used in the grant and matrix.
    pub fn samples(&self) -> Result<usize> {
        if self.language == "command" {
            self.command_args()?;
            return Ok(1);
        }
        ensure!(
            Script::named(&self.language).is_some(),
            "use sh, python, bash, javascript or ruby"
        );
        ensure!(
            !self.source.trim().is_empty()
                && self.source.len() <= 65536
                && self.source.lines().count() <= 2048
                && self
                    .source
                    .chars()
                    .all(|c| printable(c) || matches!(c, '\n' | '\t')),
            "source must be readable UTF-8, at most 64 KiB and 2048 lines, without hidden controls"
        );
        ensure!((1..=1000).contains(&self.repeats), "use 1 to 1000 repeats");
        ensure!(
            self.params.len() <= 32
                && (!self.params.is_empty() || (self.repeats == 1 && self.retest.is_none())),
            "specify up to 32 parameters, or none for a single run"
        );
        let mut names = HashSet::new();
        let mut count = self.repeats as usize;
        for (name, values) in &self.params {
            ensure!(
                valid_id(name) && names.insert(name),
                "invalid or duplicate parameter"
            );
            let mut seen = HashSet::new();
            ensure!(
                (1..=64).contains(&values.len())
                    && values.iter().all(|v| (1..=256).contains(&v.len())
                        && v.chars().all(printable)
                        && seen.insert(v)),
                "each parameter needs 1 to 64 distinct printable values"
            );
            count *= values.len();
            ensure!(count <= 1024, "use at most 1024 samples");
        }
        let mut files = HashSet::new();
        ensure!(
            (1..=64).contains(&self.outputs.len())
                && self
                    .outputs
                    .iter()
                    .all(|n| valid_name(n) && files.insert(n.to_ascii_lowercase())),
            "list distinct top-level output files"
        );
        if let Some(rule) = self.retest {
            rule.validate_sweep(count / self.repeats as usize, &self.outputs)?;
            count += rule.top * rule.repeats as usize;
            ensure!(count <= 1024, "use at most 1024 samples including retests");
        }
        Ok(count)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Offer {
    pub id: String,
    pub mission: String,
    pub recipe: Recipe,
    pub max_runs: u32,
    pub timeout_secs: u64,
    pub expires_ms: i64,
}

impl Offer {
    fn validate(&self) -> Result<()> {
        let samples = self.recipe.samples()?;
        ensure!(
            self.id
                .strip_prefix("p-")
                .is_some_and(|s| s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                && valid_id(&self.mission),
            "invalid request or mission ID"
        );
        ensure!(
            (samples..=100_000).contains(&(self.max_runs as usize))
                && (1..=86400).contains(&self.timeout_secs),
            "invalid attempt budget or timeout"
        );
        ensure!(
            (1..=DAY + 300_000).contains(&self.expires_ms.saturating_sub(now_ms())),
            "request expired or clocks differ"
        );
        ensure!(
            serde_json::to_vec(self)?.len() <= 128 * 1024,
            "request too large"
        );
        Ok(())
    }

    fn preview(
        &self,
        dev: &Device,
        peer: &str,
        path: Option<PathBuf>,
        pool: Option<String>,
        execution: Option<crate::execution::Target>,
    ) -> Result<GrantPreview> {
        self.validate()?;
        // Resolve the interpreter inside the pinned image, never on the host.
        let command = self.recipe.language == "command";
        let program = if command {
            ensure!(
                path.is_none() && execution.is_none(),
                "fixed commands run natively without an interpreter override"
            );
            None
        } else if execution.is_some() {
            path
        } else {
            Some(
                path.or_else(|| interpreter(&self.recipe.language))
                    .filter(|p| executable(p))
                    .context("choose a local executable with --interpreter /absolute/path")?,
            )
        };
        let new = NewGrant {
            id: Some(self.id.clone()),
            peer: peer.parse()?,
            mission: self.mission.clone(),
            interpreter: program,
            program: Program::Source(self.recipe.source.clone()),
            args: self
                .recipe
                .params
                .iter()
                .map(|(_, v)| ArgRule::Choice(v.clone()))
                .collect(),
            pool,
            outputs: self.recipe.outputs.clone(),
            max_runs: Some(self.max_runs),
            timeout_secs: Some(self.timeout_secs),
            ttl_secs: 86400,
        };
        let grant = Ledger::open(dev.home())?.preview_grant(dev, new)?;
        if command {
            return grant.fixed_command(&self.recipe.command_path()?);
        }
        match execution {
            Some(target) => grant.with_interpreter_for(
                target,
                Script::named(&self.recipe.language).context("unknown script language")?,
            ),
            None => Ok(grant),
        }
    }
}

/// All recipient transitions require the original peer's membership revision.
/// New messages are bounded in size, lifetime and number per sender.
fn receive(dev: &Device, peer: &str, offer: &Offer) -> Result<Value> {
    offer.validate().map_err(|_| Refusal("INVALID_ARGUMENT"))?;
    let revision = dev.member(peer).map_err(|_| Refusal("DENIED"))?;
    let mut ledger = Ledger::open(dev.home())?;
    let tx = ledger
        .db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let now = now_ms();
    tx.execute("DELETE FROM review_inbox WHERE expires_ms<=?1", [now])?;
    let encoded = serde_json::to_string(offer)?;
    let prior: Option<bool> = tx
        .query_row(
            "SELECT peer=?2 AND member_rev=?3 AND offer=?4 FROM review_inbox WHERE id=?1",
            params![offer.id, peer, revision, encoded],
            |r| r.get(0),
        )
        .optional()?;
    match prior {
        Some(false) => bail!(Refusal("CONFLICT")),
        Some(true) => {}
        None => {
            let count: usize = tx.query_row(
                "SELECT count(*) FROM review_inbox WHERE peer=?1",
                [peer],
                |r| r.get(0),
            )?;
            ensure!(count < 64, Refusal("BUDGET_EXCEEDED"));
            tx.execute(
                "INSERT INTO review_inbox VALUES (?1,?2,?3,?4,?5,'pending')",
                params![offer.id, peer, revision, encoded, offer.expires_ms],
            )?;
        }
    }
    tx.commit()?;
    status(&ledger, dev, peer, &offer.id)
}

fn status(ledger: &Ledger, dev: &Device, peer: &str, id: &str) -> Result<Value> {
    let revision = dev.member(peer).map_err(|_| Refusal("DENIED"))?;
    let (state, encoded): (String, String) = ledger
        .db
        .query_row(
            "SELECT state,offer FROM review_inbox
            WHERE id=?1 AND peer=?2 AND member_rev=?3 AND expires_ms>?4",
            params![id, peer, revision, now_ms()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or(Refusal("NOT_FOUND"))?;
    let offer: Offer = serde_json::from_str(&encoded)?;
    if state == "approved" {
        ledger.authorize(dev, peer, &offer.mission, id)?;
    }
    Ok(json!({"id":id, "state":state, "digest":offer.recipe.digest()}))
}

pub(crate) fn handle(dev: &Device, peer: &str, method: &str, value: Value) -> Result<Value> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Query {
        id: String,
    }
    match method {
        "review.offer" => receive(dev, peer, &crate::params(value)?),
        "review.status" => {
            let q: Query = crate::params(value)?;
            status(&Ledger::open(dev.home())?, dev, peer, &q.id)
        }
        _ => bail!(Refusal("UNSUPPORTED")),
    }
}

#[derive(Serialize)]
pub struct Pending {
    pub peer: String,
    pub id: String,
    pub mission: String,
    pub expires_ms: i64,
}

pub fn pending(dev: &Device) -> Result<Vec<Pending>> {
    let inbox = Ledger::inbox(dev.home())?;
    let mut stmt = inbox.prepare(
        "SELECT id,peer,member_rev,json_extract(offer,'$.mission'),expires_ms FROM review_inbox
        WHERE state='pending' AND expires_ms>?1 ORDER BY rowid",
    )?;
    let rows = stmt.query_map([now_ms()], |r| {
        Ok((
            r.get::<_, u64>(2)?,
            Pending {
                peer: r.get(1)?,
                id: r.get(0)?,
                mission: r.get(3)?,
                expires_ms: r.get(4)?,
            },
        ))
    })?;
    let roster = dev.roster()?;
    let mut out = Vec::new();
    for row in rows {
        let (rev, request) = row?;
        if roster.members.get(&request.peer) == Some(&rev) {
            out.push(request);
        }
    }
    Ok(out)
}

pub struct Review {
    pub offer: Offer,
    pub grant: GrantPreview,
}

impl Review {
    /// Bind a noninteractive confirmation to the whole reviewed scope and
    /// the recipient's local choices, including its membership revision.
    /// This is a change detector. It confers no network authority.
    pub fn confirmation(&self, dev: &Device) -> Result<String> {
        let grant = self.grant.details();
        let scope = (
            "sundancer.review.v1",
            dev.id().to_string(),
            &grant.peer,
            grant.member_rev,
            grant.executable(),
            &grant.pool,
            &grant.execution,
            &self.offer,
        );
        Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(&scope)?)))
    }
}

pub fn review(
    dev: &Device,
    id: &str,
    path: Option<PathBuf>,
    pool: Option<String>,
) -> Result<Review> {
    review_in(dev, id, path, pool, None)
}

pub fn review_in(
    dev: &Device,
    id: &str,
    path: Option<PathBuf>,
    pool: Option<String>,
    execution: Option<crate::execution::Target>,
) -> Result<Review> {
    let ledger = Ledger::open(dev.home())?;
    let (peer, rev, encoded): (String, u64, String) = ledger
        .db
        .query_row(
            "SELECT peer,member_rev,offer FROM review_inbox
            WHERE id=?1 AND state='pending' AND expires_ms>?2",
            params![id, now_ms()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .context("no pending request with that ID")?;
    let offer: Offer = serde_json::from_str(&encoded)?;
    let grant = offer.preview(dev, &peer, path, pool, execution)?;
    ensure!(
        grant.details().member_rev == rev && offer.id == id,
        "membership or request changed"
    );
    Ok(Review { offer, grant })
}

pub fn approve(dev: &Device, review: Review) -> Result<Grant> {
    approve_checked(dev, review, |_| Ok(()))
}

/// Charge any delegated authority in the same transaction as the grant.
pub(crate) fn approve_checked(
    dev: &Device,
    review: Review,
    check: impl FnOnce(&Ledger) -> Result<()>,
) -> Result<Grant> {
    let ledger = Ledger::open(dev.home())?;
    let tx = ledger.db.unchecked_transaction()?;
    let g = review.grant.details();
    ensure!(
        tx.execute(
            "UPDATE review_inbox SET state='approved' WHERE id=?1 AND peer=?2 AND member_rev=?3 AND
        offer=?4 AND state='pending' AND expires_ms>?5",
            params![
                g.id,
                g.peer,
                g.member_rev,
                serde_json::to_string(&review.offer)?,
                now_ms()
            ]
        )? == 1,
        "request expired, changed or already handled"
    );
    check(&ledger)?;
    let result = ledger.approve_grant(dev, review.grant)?;
    tx.commit()?;
    Ok(result)
}

pub fn decline(dev: &Device, id: &str) -> Result<()> {
    ensure!(Ledger::open(dev.home())?.db.execute(
        "UPDATE review_inbox SET state='declined' WHERE id=?1 AND state='pending' AND expires_ms>?2",
        params![id,now_ms()])? == 1, "no pending request with that ID");
    Ok(())
}

/// The receiver sees only its own offer. The target list and all local
/// execution settings stay on the controller.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Delivery {
    pub offer: Offer,
    pub targets: Vec<(String, u64)>,
    /// Local presentation preference. Never part of a network offer.
    #[serde(default)]
    pub mission_chat: bool,
    /// In split mode the stored offer contains just one partition. Each
    /// recipient gets only the argument at its position in the target list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub partitions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
}

pub struct Dispatch {
    pub delivery: Delivery,
    pub local: Option<GrantPreview>,
}

pub struct Limits {
    pub id: String,
    pub timeout_secs: u64,
    pub copies: u32,
    pub local_path: Option<PathBuf>,
    pub local_pool: Option<String>,
    pub local_execution: Option<crate::execution::Target>,
}

impl Limits {
    pub fn new(timeout_secs: u64, copies: u32) -> Self {
        Self {
            id: format!("p-{}", &uuid::Uuid::new_v4().simple().to_string()[..16]),
            timeout_secs,
            copies,
            local_path: None,
            local_pool: None,
            local_execution: None,
        }
    }
}

impl Dispatch {
    /// Pin each distinct value to exactly one participant. Construct the
    /// local preview with the same restricted value the grant will use.
    pub fn split(
        dev: &Device,
        mut recipe: Recipe,
        mission: String,
        devices: Vec<String>,
        limits: Limits,
    ) -> Result<Self> {
        recipe.samples()?;
        ensure!(
            devices.len() >= 2
                && recipe.params.len() == 1
                && recipe.params[0].1.len() == devices.len()
                && recipe.repeats == 1
                && recipe.retest.is_none()
                && limits.copies == 1,
            "splitting requires one distinct argument per device and one attempt each"
        );
        let local = devices
            .iter()
            .position(|id| *id == dev.id().to_string())
            .unwrap_or(0);
        let partitions = std::mem::take(&mut recipe.params[0].1);
        recipe.params[0].1.push(partitions[local].clone());
        let mut request = Self::prepare(dev, recipe, mission, devices, limits)?;
        request.delivery.partitions = partitions;
        request.delivery.mission_chat = true;
        Ok(request)
    }

    pub fn prepare(
        dev: &Device,
        recipe: Recipe,
        mission: String,
        devices: Vec<String>,
        limits: Limits,
    ) -> Result<Self> {
        let Limits {
            id,
            timeout_secs,
            copies,
            local_path,
            local_pool,
            local_execution,
        } = limits;
        let samples = recipe.samples()?;
        ensure!(
            (1..=16).contains(&devices.len()) && samples * devices.len() <= 1024,
            "select 1 to 16 devices and at most 1024 samples in total"
        );
        let offer = Offer {
            id,
            mission,
            recipe,
            max_runs: (samples as u32)
                .checked_mul(copies)
                .context("budget too large")?,
            timeout_secs,
            expires_ms: now_ms() + DAY,
        };
        offer.validate()?;
        let mut targets = Vec::new();
        let mut local = None;
        let mut seen = HashSet::new();
        for device in devices {
            ensure!(seen.insert(device.clone()), "duplicate target");
            let rev = dev.member(&device)?;
            if device == dev.id().to_string() {
                local = Some(offer.preview(
                    dev,
                    &device,
                    local_path.clone(),
                    local_pool.clone(),
                    local_execution.clone(),
                )?);
            }
            targets.push((device, rev));
        }
        ensure!(
            local.is_some() || (local_path.is_none() && local_pool.is_none()),
            "choose an interpreter or pool only for a local target"
        );
        Ok(Self {
            delivery: Delivery {
                offer,
                targets,
                mission_chat: false,
                partitions: Vec::new(),
                origin: None,
            },
            local,
        })
    }

    /// Called only after approval on the sending device. Save the exact
    /// delivery before the first network call, including any local grant.
    pub fn confirm(self, dev: &Device) -> Result<Delivery> {
        let ledger = Ledger::open(dev.home())?;
        let tx = ledger.db.unchecked_transaction()?;
        let delivery = self.delivery;
        delivery.check_targets(dev)?;
        tx.execute("DELETE FROM review_outbox WHERE expires_ms<=?1", [now_ms()])?;
        // A crash can follow this transaction but precede marking the chat
        // turn as shared. Recover the existing approval by immutable ID,
        // without extending its lifetime, changing its target or granting again.
        if delivery.origin.is_some()
            && let Some(saved) = tx
                .query_row(
                    "SELECT delivery FROM review_outbox WHERE id=?1",
                    [&delivery.offer.id],
                    |r| r.get::<_, String>(0),
                )
                .optional()?
        {
            let previous: Delivery = serde_json::from_str(&saved)?;
            let mut expected = delivery;
            expected.offer.expires_ms = previous.offer.expires_ms;
            ensure!(expected == previous, "another request already uses this ID");
            previous.check_targets(dev)?;
            if let Some(local) = self.local {
                let grant = local.details();
                let old = ledger.authorize(dev, &grant.peer, &grant.mission, &grant.id)?;
                ensure!(
                    old.execution == grant.execution
                        && old.executable() == grant.executable()
                        && old.pool == grant.pool
                        && old.args == grant.args
                        && old.outputs == grant.outputs
                        && old.digest == grant.digest
                        && old.max_runs == grant.max_runs
                        && old.timeout_secs == grant.timeout_secs,
                    "local approval already exists with different settings. Use /sent"
                );
            }
            return Ok(previous);
        }
        tx.execute(
            "INSERT INTO review_outbox VALUES(?1,?2,?3)",
            params![
                delivery.offer.id,
                serde_json::to_string(&delivery)?,
                delivery.offer.expires_ms
            ],
        )?;
        if let Some(grant) = self.local {
            ledger.approve_grant(dev, grant)?;
        }
        tx.commit()?;
        Ok(delivery)
    }
}

pub fn sent(dev: &Device) -> Result<Vec<Delivery>> {
    let ledger = Ledger::open(dev.home())?;
    let mut stmt = ledger.db.prepare(
        "SELECT delivery FROM review_outbox WHERE expires_ms>?1 ORDER BY rowid DESC LIMIT 64",
    )?;
    let rows = stmt.query_map([now_ms()], |r| r.get::<_, String>(0))?;
    rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
}

impl Delivery {
    fn offer_for(&self, index: usize) -> Result<Offer> {
        let mut offer = self.offer.clone();
        if !self.partitions.is_empty() {
            let part = self
                .partitions
                .get(index)
                .context("missing device partition")?;
            let [(_, values)] = offer.recipe.params.as_mut_slice() else {
                bail!("expected one partition parameter")
            };
            *values = vec![part.clone()];
        }
        offer.validate()?;
        Ok(offer)
    }

    /// The matrix preview must never multiply a split plan across devices.
    pub(crate) fn single(&self, index: usize) -> Result<Self> {
        Ok(Self {
            offer: self.offer_for(index)?,
            targets: vec![self.targets.get(index).context("unknown target")?.clone()],
            partitions: Vec::new(),
            mission_chat: true,
            origin: self.origin.clone(),
        })
    }

    fn check_targets(&self, dev: &Device) -> Result<()> {
        self.offer.validate()?;
        if !self.partitions.is_empty() {
            ensure!(
                self.mission_chat
                    && self.targets.len() >= 2
                    && self.targets.len() == self.partitions.len()
                    && self.partitions.iter().collect::<HashSet<_>>().len() == self.targets.len()
                    && self.offer.max_runs == 1
                    && self.offer.recipe.params.len() == 1,
                "invalid partition assignment"
            );
        }
        for (device, rev) in &self.targets {
            ensure!(
                dev.member(device)? == *rev,
                "target membership changed, start a fresh review"
            );
        }
        Ok(())
    }

    pub fn load(dev: &Device, id: &str) -> Result<Self> {
        let encoded: String = Ledger::open(dev.home())?
            .db
            .query_row(
                "SELECT delivery FROM review_outbox WHERE id=?1 AND expires_ms>?2",
                params![id, now_ms()],
                |r| r.get(0),
            )
            .optional()?
            .context("no active request with that ID, see /sent")?;
        let delivery: Self = serde_json::from_str(&encoded)?;
        delivery.check_targets(dev)?;
        Ok(delivery)
    }

    pub fn spec(&self) -> Spec {
        let offer = &self.offer;
        Spec {
            retest: offer.recipe.retest,
            run: offer.id.clone(),
            mission: offer.mission.clone(),
            params: offer.recipe.params.clone(),
            repeats: offer.recipe.repeats,
            max_attempts: 1,
            expect: offer.recipe.outputs.clone(),
            each_target: self.targets.len() > 1,
            targets: self
                .targets
                .iter()
                .map(|(device, _)| Target {
                    device: device.clone(),
                    grant: offer.id.clone(),
                })
                .collect(),
        }
    }

    /// A fresh send (or an explicit retry) reuses the immutable request ID.
    /// Passive checks never resend source. No response here can start work.
    pub async fn check(&self, dev: &Device, config: &Settings, send: bool) -> Result<Vec<String>> {
        self.check_targets(dev)?;
        let classify = |error| {
            if send {
                error
            } else {
                crate::activity::follow::classify(error)
            }
        };
        let mut pending = Vec::new();
        for (index, (device, revision)) in self.targets.iter().enumerate() {
            if *device == dev.id().to_string() {
                continue;
            }
            let worker = Worker::connect(dev, device, config)
                .await
                .map_err(classify)
                .with_context(|| format!("cannot reach {}", &device[..8]))?;
            ensure!(
                dev.member(device)? == *revision,
                "membership changed during delivery"
            );
            let reply = if send {
                worker
                    .call("review.offer", json!(self.offer_for(index)?))
                    .await
            } else {
                worker
                    .call("review.status", json!({"id":self.offer.id}))
                    .await
            };
            worker.close().await;
            let reply = reply
                .map_err(classify)
                .with_context(|| format!("review on {}", &device[..8]))?;
            ensure!(
                reply["id"] == self.offer.id && reply["digest"] == self.offer.recipe.digest(),
                "worker acknowledged different source"
            );
            match reply["state"].as_str() {
                Some("pending") => pending.push(device.clone()),
                Some("approved") => {}
                Some("declined") => bail!("{} declined this script", &device[..8]),
                _ => bail!("invalid review status"),
            }
        }
        Ok(pending)
    }

    pub async fn preview(&self, dev: &Device, config: Settings) -> Result<Plan> {
        self.check_targets(dev)?;
        ensure!(
            self.partitions.is_empty(),
            "review each partition on its assigned device"
        );
        let plan = plan::preview(dev, self.spec(), config).await?;
        let digest = self.offer.recipe.digest();
        ensure!(
            plan.programs.values().all(|p| p.digest == digest
                && p.outputs == self.offer.recipe.outputs
                && p.max_runs == Some(self.offer.max_runs)
                && p.timeout_secs == Some(self.offer.timeout_secs)
                && p.snapshot.is_none()
                && p.args.len() == self.offer.recipe.params.len()
                && p.args
                    .iter()
                    .zip(&self.offer.recipe.params)
                    .all(|(arg, (_, values))| matches!(arg,ArgRule::Choice(v) if v==values))),
            "a worker's grant does not match the reviewed proposal"
        );
        Ok(plan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request() -> Offer {
        Offer {
            id: "p-0123456789abcdef".into(),
            mission: "compare".into(),
            recipe: Recipe {
                retest: None,
                language: "sh".into(),
                source: "echo ok\n".into(),
                params: vec![("n".into(), vec!["1".into(), "2".into()])],
                repeats: 1,
                outputs: vec!["result.txt".into()],
            },
            max_runs: 2,
            timeout_secs: 60,
            expires_ms: now_ms() + DAY,
        }
    }

    #[test]
    fn both_stages_are_in_the_budget_before_review() -> Result<()> {
        let mut o = request();
        o.recipe.retest = Some(crate::refine::Rule { top: 1, repeats: 3 });
        assert!(o.recipe.samples().is_err());
        o.recipe.outputs.push("benchmark.json".into());
        assert_eq!(o.recipe.samples()?, 5);
        assert!(o.validate().is_err());
        o.max_runs = 5;
        o.validate()?;
        o.recipe.retest = Some(crate::refine::Rule { top: 3, repeats: 1 });
        assert!(o.recipe.samples().is_err());
        o.recipe.retest = Some(crate::refine::Rule {
            top: 2,
            repeats: 1000,
        });
        assert!(o.recipe.samples().is_err());
        Ok(())
    }

    #[test]
    fn a_source_request_is_inert_and_immutable() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dev = Device::open(&root.path().join("node"))?;
        let peer = dev.id().to_string();
        let mut o = request();
        let offer = || handle(&dev, &peer, "review.offer", json!(o));
        assert_eq!(offer()?["state"], "pending");
        assert_eq!(offer()?["state"], "pending");
        assert_eq!(pending(&dev)?.len(), 1);
        let first = review(&dev, &o.id, None, None)?;
        let stale = review(&dev, &o.id, None, None)?;
        let ledger = Ledger::open(dev.home())?;
        assert!(ledger.grants()?.is_empty());
        assert_eq!(dev.home().join("runtime/scripts").read_dir()?.count(), 0);
        assert!(handle(&dev, &peer, "review.approve", json!({"id":o.id})).is_err());
        let grant = approve(&dev, first)?;
        assert!(approve(&dev, stale).is_err());
        assert_eq!(offer()?["state"], "approved");
        assert_eq!(grant.digest, o.recipe.digest());
        assert!(grant.admits(&["1".into()]));
        assert!(!grant.admits(&["3".into()]));
        assert_eq!(grant.outputs, o.recipe.outputs);
        assert_eq!(grant.max_runs, Some(2));
        assert_eq!(ledger.grants()?.len(), 1);
        ledger.revoke(&o.id)?;
        assert!(offer().is_err());
        o.recipe.source.push_str("echo changed\n");
        let error = receive(&dev, &peer, &o).unwrap_err();
        assert_eq!(error.downcast_ref::<Refusal>(), Some(&Refusal("CONFLICT")));
        Ok(())
    }

    #[test]
    fn a_declined_or_expired_offer_cannot_renew_itself() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dev = Device::open(&root.path().join("node"))?;
        let peer = dev.id().to_string();
        let mut o = request();
        receive(&dev, &peer, &o)?;
        let preview = review(&dev, &o.id, None, None)?;
        decline(&dev, &o.id)?;
        assert!(approve(&dev, preview).is_err());
        assert_eq!(receive(&dev, &peer, &o)?["state"], "declined");
        assert!(pending(&dev)?.is_empty());
        assert!(Ledger::open(dev.home())?.grants()?.is_empty());
        o.expires_ms = now_ms() - 1;
        assert!(receive(&dev, &peer, &o).is_err());
        Ok(())
    }

    #[test]
    fn invalid_scopes_and_invisible_source_are_rejected() {
        let o = request();
        for (name, value) in [
            ("source", json!("run\u{202e}now")),
            ("source", json!("run\rhidden")),
            ("source", json!("\u{1b}[1m")),
            ("source", json!("x".repeat(65537))),
            ("params", json!([["x", ["1", "1"]]])),
            ("outputs", json!(["a", "A"])),
            ("outputs", json!(["../.ssh"])),
            ("outputs", json!([])),
        ] {
            let mut bad = json!(o);
            bad["recipe"][name] = value;
            assert!(
                serde_json::from_value::<Offer>(bad)
                    .unwrap()
                    .validate()
                    .is_err()
            );
        }
        for name in ["peer", "path", "command", "interpreter", "pool", "approved"] {
            let mut bad = json!(o);
            bad[name] = json!("no");
            assert!(serde_json::from_value::<Offer>(bad).is_err());
        }
    }
}
