//! Per-Mission Raft groups. Only committed assignments reach a Worker.
mod snapshot;
mod store;

use serde::{Deserialize, Serialize};
use std::{fmt, net::SocketAddr};

pub use store::{Machine, Store};

/// A device in a Mission group: its full EndpointId.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Peer(pub String);

impl fmt::Display for Peer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

// The openraft storage suite names nodes by number.
#[cfg(test)]
impl From<u64> for Peer {
    fn from(n: u64) -> Self {
        Peer(n.to_string())
    }
}

/// A voter. Addresses are hints; identity is always the EndpointId.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voter {
    pub addrs: Vec<SocketAddr>,
}

impl fmt::Display for Voter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.addrs)
    }
}

/// One attempt for one device. `by` is the device whose grant authorizes it,
/// checked by the Worker against its own policy; a leader adds no authority.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assignment {
    pub task: String,
    pub attempt: String,
    pub device: String,
    pub grant: String,
    pub args: Vec<String>,
    #[serde(default)]
    pub priority: i64,
    pub by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue: Option<crate::OfflineQueue>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    Assign(Assignment),
    Cluster(Box<crate::cluster::Change>),
}

impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Command::Cluster(c) => write!(f, "cluster job {}", c.key().id),
            Command::Assign(a) => write!(f, "assign {} to {}", a.attempt, a.device),
        }
    }
}

/// Whether the command changed state. A replayed assignment is not fresh.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Applied {
    pub fresh: bool,
}

openraft::declare_raft_types!(
    pub Cfg:
        D = Command,
        R = Applied,
        NodeId = Peer,
        Node = Voter,
);

mod net;

use crate::{Ledger, Refusal, Submit, ledger::private_dir, valid_id};
use anyhow::{Result, bail};
use openraft::type_config::async_runtime::WatchReceiver;
use openraft::{
    Config, Raft, ServerState,
    errors::{ClientWriteError, RaftError},
    raft::{AppendEntriesRequest, StreamAppendResult, TransferLeaderRequest, VoteRequest},
    type_config::alias::{SnapshotMetaOf, SnapshotOf, VoteOf},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use sundancer_beacon::{Device, EndpointId, wire::Failure};
use tokio::time::{sleep, timeout};

/// Test hook: when set, RPCs to and from the listed devices are dropped,
/// simulating a network partition while every process keeps running.
pub(crate) fn blocked(peer: &str) -> bool {
    let Some(path) = std::env::var_os("SUNDANCER_TEST_PARTITION") else {
        return false;
    };
    std::fs::read_to_string(path)
        .map(|t| t.lines().any(|l| l.trim() == peer))
        .unwrap_or(false)
}

pub struct Group {
    pub mission: String,
    pub raft: Raft<Cfg, Machine>,
    pub store: Store,
    incoming: Mutex<snapshot::Incoming>,
}

impl Group {
    /// Diagnostics only. A recent acknowledgement is not a write permit.
    pub(super) fn observation(&self) -> Value {
        use openraft::Instant as _;
        let metrics = self.raft.metrics();
        let m = metrics.borrow_watched();
        let age = m
            .last_quorum_acked
            .as_ref()
            .map(|at| at.elapsed().as_millis() as u64);
        let state = if m.state.is_leader() {
            if self.raft.voter_ids().count() == 1 || age.is_some_and(|ms| ms < 1500) {
                "leader"
            } else {
                "quorum_unconfirmed"
            }
        } else if m.current_leader.is_some() {
            "replica"
        } else {
            "electing"
        };
        json!({"state":state,"leader":m.current_leader,"term":m.current_term,
            "quorum_ack_age_ms":age,"applied":m.last_applied.as_ref().map(|l|l.index)})
    }
}

/// Every Mission group this device holds, started with the node.
pub struct Groups {
    dev: Device,
    pub(crate) cluster: Arc<crate::cluster::Local>,
    dir: PathBuf,
    map: Mutex<HashMap<String, Arc<Group>>>,
    opening: tokio::sync::Mutex<()>,
    pub(super) ready: Arc<tokio::sync::Notify>,
}

fn config(mission: &str) -> Result<Arc<Config>> {
    Ok(Arc::new(
        Config {
            cluster_name: format!("sundancer-{mission}"),
            // Four maximum-sized queue updates fit in one 256 KiB frame.
            max_payload_entries: 4,
            // Queue updates are larger than the old single assignments. A
            // returning voter should not need thousands of small appends.
            snapshot_policy: openraft::SnapshotPolicy::LogsSinceLast(512),
            max_in_snapshot_log_to_keep: 128,
            install_snapshot_timeout: 10_000,
            heartbeat_interval: 150,
            election_timeout_min: 750,
            election_timeout_max: 1500,
            enable_pre_vote: Some(true),
            ..Default::default()
        }
        .validate()?,
    ))
}

fn known(code: &str) -> &'static str {
    match code {
        "DENIED" => "DENIED",
        "NOT_FOUND" => "NOT_FOUND",
        "CONFLICT" => "CONFLICT",
        "INVALID_ARGUMENT" => "INVALID_ARGUMENT",
        "NO_QUORUM" => "NO_QUORUM",
        "NOT_READY" => "NOT_READY",
        _ => "BUSY",
    }
}

fn remote_code(err: &anyhow::Error) -> &'static str {
    err.downcast_ref::<Failure>()
        .map_or("NO_QUORUM", |f| known(&f.code))
}

pub(crate) fn check(a: &Assignment) -> Result<()> {
    if ![&a.task, &a.attempt, &a.grant].iter().all(|v| valid_id(v))
        || a.device.parse::<EndpointId>().is_err()
        || a.by.parse::<EndpointId>().is_err()
        || a.queue
            .as_ref()
            .is_some_and(|q| !q.valid(&a.task, &a.attempt))
        || a.args.len() > 32
        || a.args.iter().any(|x| x.len() > 256 || x.contains('\0'))
    {
        bail!(Refusal("INVALID_ARGUMENT"));
    }
    Ok(())
}

impl Groups {
    pub async fn open(dev: Device) -> Result<Arc<Self>> {
        let dir = dev.home().join("runtime").join("missions");
        private_dir(&dir)?;
        let groups = Arc::new(Self {
            dir: dir.canonicalize()?,
            cluster: Arc::new(crate::cluster::Local::open(dev.home())?),
            dev,
            map: Mutex::new(HashMap::new()),
            opening: tokio::sync::Mutex::new(()),
            ready: Arc::default(),
        });
        for entry in std::fs::read_dir(&groups.dir)? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            if let Some(mission) = name.strip_suffix(".db")
                && valid_id(mission)
            {
                groups.start(mission).await?;
            }
        }
        Ok(groups)
    }

    fn me(&self) -> Peer {
        Peer(self.dev.id().to_string())
    }

    pub fn me_id(&self) -> String {
        self.me().0
    }

    pub fn get(&self, mission: &str) -> Option<Arc<Group>> {
        self.map
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(mission)
            .cloned()
    }

    pub fn all(&self) -> Vec<Arc<Group>> {
        let map = self.map.lock().unwrap_or_else(|e| e.into_inner());
        let mut all: Vec<_> = map.values().cloned().collect();
        all.sort_by(|a, b| a.mission.cmp(&b.mission));
        all
    }

    /// Serialize the first local write with creation of a Raft group.
    /// The two queues must never silently replace one another.
    pub(crate) async fn standalone(&self, change: &crate::cluster::Change) -> Result<bool> {
        let _one = self.opening.lock().await;
        if self.get(&change.key().mission).is_some() {
            bail!(Refusal("CONFLICT"));
        }
        self.cluster.write(change)
    }

    async fn start(&self, mission: &str) -> Result<Arc<Group>> {
        let _one = self.opening.lock().await;
        if let Some(g) = self.get(mission) {
            return Ok(g);
        }
        if crate::cluster::store::has_jobs(&self.cluster.db(), mission)? {
            bail!(Refusal("CONFLICT"));
        }
        let store = Store::open(&self.dir.join(format!("{mission}.db")), mission)?;
        let factory = net::Factory::new(self.dev.clone(), mission);
        let raft = Raft::new(
            self.me(),
            config(mission)?,
            factory,
            store.clone(),
            Machine(store.clone(), self.ready.clone()),
        )
        .await?;
        let group = Arc::new(Group {
            mission: mission.to_owned(),
            raft,
            store,
            incoming: Default::default(),
        });
        self.map
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(mission.to_owned(), group.clone());
        Ok(group)
    }

    /// Form a group with this device and `members` as voters.
    pub async fn create(
        &self,
        mission: &str,
        members: Vec<(String, Vec<std::net::SocketAddr>)>,
    ) -> Result<Value> {
        if !valid_id(mission) {
            bail!(Refusal("INVALID_ARGUMENT"));
        }
        let me = self.me();
        let mut voters = BTreeMap::new();
        voters.insert(
            me.clone(),
            Voter {
                addrs: self.dev.routes(&me.0)?,
            },
        );
        for (id, mut addrs) in members {
            if id.parse::<EndpointId>().is_err() || self.dev.member(&id).is_err() {
                bail!(Refusal("INVALID_ARGUMENT"));
            }
            if addrs.is_empty() {
                addrs = self.dev.routes(&id)?;
            }
            voters.insert(Peer(id), Voter { addrs });
        }
        let group = self.start(mission).await?;
        if group.raft.is_initialized().await? {
            bail!(Refusal("CONFLICT"));
        }
        group.raft.initialize(voters).await?;
        let deadline = Instant::now() + Duration::from_secs(15);
        while group.raft.current_leader().await.is_none() {
            if Instant::now() > deadline {
                bail!(Refusal("NO_QUORUM"));
            }
            sleep(Duration::from_millis(100)).await;
        }
        self.status(mission).await
    }

    /// Commit a command, forwarding to the leader if needed. Gives up with
    /// NO_QUORUM after `wait`; an entry already in a leader's log may still
    /// commit later, and replaying the same attempt then changes nothing.
    pub async fn propose(
        &self,
        mission: &str,
        cmd: Command,
        wait: Duration,
        forward: bool,
    ) -> Result<Value> {
        let Command::Assign(a) = &cmd else {
            bail!(Refusal("DENIED"));
        };
        check(a)?;
        let group = self.get(mission).ok_or(Refusal("NOT_FOUND"))?;
        if !group
            .raft
            .voter_ids()
            .chain(group.raft.learner_ids())
            .any(|id| id.0 == a.device)
        {
            bail!(Refusal("INVALID_ARGUMENT"));
        }
        let deadline = Instant::now() + wait;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                bail!(Refusal("NO_QUORUM"));
            }
            match timeout(left, group.raft.client_write(cmd.clone())).await {
                Err(_) => bail!(Refusal("NO_QUORUM")),
                Ok(Ok(resp)) => {
                    if !resp.data.fresh && group.store.assignment(&a.attempt)?.as_ref() != Some(a) {
                        bail!(Refusal("CONFLICT"));
                    }
                    return Ok(
                        json!({"mission":mission,"attempt":a.attempt,"committed":true,
                        "index":resp.log_id.index,"fresh":resp.data.fresh}),
                    );
                }
                Ok(Err(RaftError::APIError(ClientWriteError::ForwardToLeader(f)))) => {
                    match f.leader_id {
                        Some(leader) if forward && leader != self.me() => {
                            let hints = f.leader_node.map(|n| n.addrs).unwrap_or_default();
                            let params = json!({"mission":mission,"command":cmd});
                            return net::call_once(
                                &self.dev,
                                &leader,
                                &hints,
                                "mission.propose",
                                params,
                                left,
                            )
                            .await
                            .map_err(|e| Refusal(remote_code(&e)).into());
                        }
                        Some(_) if !forward => bail!(Refusal("NOT_READY")),
                        // No leader yet: an election is under way.
                        _ => sleep(Duration::from_millis(200)).await,
                    }
                }
                Ok(Err(e)) => return Err(e.into()),
            }
        }
    }

    /// A committed assignment may be refused before an attempt exists in
    /// the worker ledger. Only its original submitter can see that outcome.
    pub fn dispatch_refusal(
        &self,
        mission: &str,
        peer: &str,
        attempt: &str,
    ) -> Result<Option<Refusal>> {
        let Some(group) = self.get(mission) else {
            return Ok(None);
        };
        let Some(item) = group.store.assignment(attempt)? else {
            return Ok(None);
        };
        if item.by != peer || item.device != self.me_id() {
            return Ok(None);
        }
        Ok(match group.store.outcome(attempt)?.as_deref() {
            Some("accepted") => Some(Refusal("OUTCOME_UNKNOWN")),
            Some("refused:BUDGET_EXCEEDED") => Some(Refusal("BUDGET_EXCEEDED")),
            Some("refused:EXPIRED") => Some(Refusal("EXPIRED")),
            Some("refused:INTEGRITY") => Some(Refusal("INTEGRITY")),
            Some("refused:CONFLICT") => Some(Refusal("CONFLICT")),
            Some(_) => Some(Refusal("DENIED")),
            None => None,
        })
    }

    pub async fn status(&self, mission: &str) -> Result<Value> {
        let group = self.get(mission).ok_or(Refusal("NOT_FOUND"))?;
        let m = group.raft.metrics().borrow_watched().clone();
        let me = self.me().0;
        let state = match m.state {
            ServerState::Leader => "leader",
            ServerState::Follower => "follower",
            ServerState::Candidate => "candidate",
            ServerState::Learner => "learner",
            ServerState::Shutdown => "shutdown",
        };
        let store = group.store.clone();
        let mut assignments = Vec::new();
        for a in store.assignments()? {
            let mut v = json!(a);
            if a.device == me {
                v["local"] = json!(store.outcome(&a.attempt)?);
            }
            assignments.push(v);
        }
        Ok(json!({
            "mission": mission,
            "me": me,
            "state": state,
            "leader": m.current_leader.map(|p| p.0),
            "term": m.current_term,
            "voters": group.raft.voter_ids().map(|p| p.0).collect::<Vec<_>>(),
            "committed": m.cluster_committed.map(|l| l.index),
            "applied": m.last_applied.map(|l| l.index),
            "assignments": assignments,
        }))
    }

    pub async fn handoff(&self, mission: &str, to: &str) -> Result<Value> {
        let group = self.get(mission).ok_or(Refusal("NOT_FOUND"))?;
        let target = Peer(to.to_owned());
        if !group.raft.voter_ids().any(|p| p == target) {
            bail!(Refusal("INVALID_ARGUMENT"));
        }
        if !group.raft.is_leader() {
            bail!(Refusal("NOT_READY"));
        }
        group.raft.trigger().transfer_leader(target.clone()).await?;
        let deadline = Instant::now() + Duration::from_secs(10);
        while group.raft.current_leader().await.as_ref() != Some(&target) {
            if Instant::now() > deadline {
                bail!(Refusal("NO_QUORUM"));
            }
            sleep(Duration::from_millis(100)).await;
        }
        self.status(mission).await
    }

    /// Hand committed assignments addressed to this device to local admission.
    /// Each is checked against this device's grants for the assigning device.
    pub fn dispatch(&self, mut enqueue: impl FnMut(&str, Submit) -> Result<()>) -> Result<bool> {
        let mut retry = false;
        let me = self.me().0;
        for group in self.all() {
            for a in group.store.undispatched(&me)? {
                let req = Submit {
                    mission_id: group.mission.clone(),
                    task_id: a.task.clone(),
                    attempt_id: a.attempt.clone(),
                    grant_id: a.grant.clone(),
                    args: a.args.clone(),
                    priority: a.priority,
                    queue: a.queue.clone(),
                };
                match enqueue(&a.by, req) {
                    Ok(()) => group.store.mark(&a.attempt, "accepted")?,
                    Err(e) => {
                        if let Some(r) = e.downcast_ref::<Refusal>() {
                            group.store.mark(&a.attempt, &format!("refused:{}", r.0))?;
                        } else {
                            retry = true;
                        }
                    }
                }
            }
        }
        Ok(retry)
    }

    /// Handle a Raft or Mission RPC from an authenticated fleet member.
    pub async fn serve(&self, peer: &str, method: &str, params: Value) -> Result<Value> {
        if blocked(peer) {
            bail!(Refusal("NOT_READY"));
        }
        let mission = params
            .get("mission")
            .and_then(Value::as_str)
            .filter(|m| valid_id(m))
            .ok_or(Refusal("INVALID_ARGUMENT"))?
            .to_owned();
        let consent = || -> Result<bool> {
            Ledger::open(self.dev.home())?.may_vote(&self.dev, &mission, peer)
        };
        let group = match self.get(&mission) {
            Some(g) => g,
            None if method.starts_with("raft.") && consent()? => self.start(&mission).await?,
            None => bail!(Refusal("DENIED")),
        };
        let members: Vec<Peer> = group
            .raft
            .voter_ids()
            .chain(group.raft.learner_ids())
            .collect();
        let allowed = if members.is_empty() {
            consent()?
        } else {
            members.iter().any(|p| p.0 == peer)
        };
        if !allowed {
            bail!(Refusal("DENIED"));
        }
        let arg = |key: &str| params.get(key).cloned().unwrap_or(Value::Null);
        Ok(match method {
            "raft.append" => {
                let rpc: AppendEntriesRequest<Cfg> = crate::params(arg("rpc"))?;
                if rpc.entries.iter().any(|e|matches!(&e.payload,
                    openraft::EntryPayload::Normal(Command::Cluster(c)) if c.key().mission != mission
                )) {
                    bail!(Refusal("CONFLICT"));
                }
                let r = group.raft.append_entries(rpc).await?;
                let r: StreamAppendResult<Cfg> = r.map_err(Into::into);
                json!(r)
            }
            "raft.vote" => {
                let rpc: VoteRequest<Cfg> = crate::params(arg("rpc"))?;
                json!(group.raft.vote(rpc).await?)
            }
            "raft.prevote" => {
                let rpc: VoteRequest<Cfg> = crate::params(arg("rpc"))?;
                json!(group.raft.pre_vote(rpc).await?)
            }
            "raft.snapshot.part" => {
                let vote: VoteOf<Cfg> = crate::params(arg("vote"))?;
                let meta: SnapshotMetaOf<Cfg> = crate::params(arg("meta"))?;
                let part = crate::params(arg("part"))?;
                // Bind each partial transfer to its original sender, term
                // and applied log position as well as its content digest.
                let source = serde_json::to_string(&(peer, &vote, &meta))?;
                let bytes = group
                    .incoming
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .accept(&source, part)?;
                if let Some(snapshot) = bytes {
                    let full = SnapshotOf::<Cfg, Vec<u8>> { meta, snapshot };
                    json!(group.raft.install_full_snapshot(vote, full).await?)
                } else {
                    Value::Null
                }
            }
            "raft.snapshot" => {
                let vote: VoteOf<Cfg> = crate::params(arg("vote"))?;
                let meta: SnapshotMetaOf<Cfg> = crate::params(arg("meta"))?;
                let data: String = crate::params(arg("data"))?;
                let snapshot = SnapshotOf::<Cfg, Vec<u8>> {
                    meta,
                    snapshot: data.into_bytes(),
                };
                json!(group.raft.install_full_snapshot(vote, snapshot).await?)
            }
            "raft.transfer" => {
                let rpc: TransferLeaderRequest<Cfg> = crate::params(arg("rpc"))?;
                json!(group.raft.handle_transfer_leader(rpc).await?)
            }
            "mission.propose" => {
                let cmd: Command = crate::params(arg("command"))?;
                let Command::Assign(a) = &cmd else {
                    bail!(Refusal("DENIED"));
                };
                // A forwarded proposal speaks only for the device that sent it.
                if a.by != peer {
                    bail!(Refusal("DENIED"));
                }
                self.propose(&mission, cmd, Duration::from_secs(5), false)
                    .await?
            }
            "mission.status" => self.status(&mission).await?,
            _ => bail!(Refusal("UNSUPPORTED")),
        })
    }
}
