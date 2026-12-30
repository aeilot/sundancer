//! Raft RPCs over authenticated Beacon sessions, with independent heartbeats.
use super::{Cfg, Peer, Voter, blocked};
use anyhow::{Result, bail};
use openraft::{
    AnyError, RaftNetworkFactory, RaftNetworkV2,
    errors::{RPCError, ReplicationClosed, StreamingError, Unreachable},
    network::RPCOption,
    raft::{
        AppendEntriesRequest, AppendResult, SnapshotResponse, StreamAppendResult,
        TransferLeaderRequest, TransferLeaderResponse, VoteRequest, VoteResponse,
    },
    type_config::alias::{SnapshotOf, VoteOf},
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::{collections::BTreeMap, future::Future, sync::Arc, time::Duration};
use sundancer_beacon::{Device, Dial, EndpointId, Session};
use tokio::{
    sync::Mutex,
    task::JoinSet,
    time::{Instant, timeout_at},
};

pub struct Factory {
    dev: Device,
    mission: String,
    connections: BTreeMap<Peer, Arc<Mutex<Connection>>>,
}

impl Factory {
    pub fn new(dev: Device, mission: &str) -> Self {
        Self {
            dev,
            mission: mission.to_owned(),
            connections: BTreeMap::new(),
        }
    }

    fn link(&self, target: Peer, node: &Voter, connection: Arc<Mutex<Connection>>) -> Link {
        Link {
            dev: self.dev.clone(),
            mission: self.mission.clone(),
            target,
            hints: node.addrs.clone(),
            connection,
        }
    }
}

impl RaftNetworkFactory<Cfg> for Factory {
    type Network = Link;

    // OpenRaft creates short-lived clients for elections and handoffs.
    // Reuse the replication connection for the same Mission and voter.
    async fn new_client(&mut self, target: Peer, node: &Voter) -> Link {
        let connection = self.connections.entry(target.clone()).or_default().clone();
        self.link(target, node, connection)
    }

    // A slow replication batch or snapshot must never queue a heartbeat.
    async fn new_heartbeat_client(&mut self, target: Peer, node: &Voter) -> Link {
        self.link(target, node, Arc::default())
    }

    async fn new_snapshot_client(&mut self, target: Peer, node: &Voter) -> Link {
        self.link(target, node, Arc::default())
    }
}

pub struct Link {
    dev: Device,
    mission: String,
    target: Peer,
    hints: Vec<std::net::SocketAddr>,
    connection: Arc<Mutex<Connection>>,
}

#[derive(Default)]
struct Connection {
    connecting: JoinSet<Result<Session>>,
    session: Option<Session>,
}

fn unreachable(e: impl std::fmt::Display) -> Unreachable<Cfg> {
    Unreachable::new(&AnyError::error(e.to_string()))
}

/// Call `method` on `target` within `ttl`. Used by the Raft network and to
/// forward proposals to the leader.
pub async fn call_once(
    dev: &Device,
    target: &Peer,
    hints: &[std::net::SocketAddr],
    method: &str,
    params: Value,
    ttl: Duration,
) -> Result<Value> {
    let link = Link {
        dev: dev.clone(),
        mission: String::new(),
        target: target.clone(),
        hints: hints.to_vec(),
        connection: Arc::default(),
    };
    let out = link.call(method, params, ttl).await;
    if let Some(s) = link.connection.lock().await.session.take() {
        s.close().await;
    }
    out
}

impl Connection {
    // Only the authenticated dial can outlive an RPC. A short heartbeat
    // deadline must not restart a slow QUIC handshake on every retry.
    async fn connect(&mut self, link: &Link) -> Result<&Session> {
        self.session.take_if(|s| s.conn.close_reason().is_some());
        if self.session.is_none() {
            if self.connecting.is_empty() {
                let peer: EndpointId = link.target.0.parse()?;
                let dial = Dial {
                    hints: link.hints.clone(),
                    no_mdns: !link.hints.is_empty(),
                    ..Default::default()
                };
                let dev = link.dev.clone();
                self.connecting
                    .spawn(async move { dial.node(&dev, peer).await });
            }
            // join_next is cancellation-safe. Dropping the connection aborts the dial.
            self.session = Some(self.connecting.join_next().await.expect("pending dial")??);
        }
        Ok(self.session.as_ref().expect("connected"))
    }
}

impl Link {
    async fn call(&self, method: &str, params: Value, ttl: Duration) -> Result<Value> {
        if blocked(&self.target.0) {
            bail!("partitioned");
        }
        let deadline = Instant::now() + ttl;
        let mut connection = timeout_at(deadline, self.connection.lock()).await?;
        let session = timeout_at(deadline, connection.connect(self)).await??;
        // The local fleet roster may have changed since authentication.
        self.dev.member(&self.target.0)?;
        if Instant::now() >= deadline {
            bail!("timed out");
        }
        let result = timeout_at(deadline, session.call(method, params)).await;
        // Beacon validates the response ID before returning a refusal.
        // Keep that session warm so repeated NOT_READY responses don't
        // spend the next heartbeat budget on handshakes during recovery.
        let broken = match &result {
            Ok(Ok(_)) => false,
            Ok(Err(error)) => !error.is::<sundancer_beacon::wire::Failure>(),
            Err(_) => true,
        };
        if broken && let Some(s) = connection.session.take() {
            drop(connection);
            s.close().await;
        }
        result?
    }

    async fn rpc<T: DeserializeOwned>(
        &mut self,
        method: &str,
        mut params: Value,
        ttl: Duration,
    ) -> Result<T, Unreachable<Cfg>> {
        params["mission"] = json!(self.mission);
        let value = self.call(method, params, ttl).await.map_err(unreachable)?;
        serde_json::from_value(value).map_err(unreachable)
    }
}

impl RaftNetworkV2<Cfg> for Link {
    type SnapshotData = Vec<u8>;

    async fn append_entries(
        &mut self,
        rpc: AppendEntriesRequest<Cfg>,
        option: RPCOption,
    ) -> Result<AppendResult<Cfg>, RPCError<Cfg>> {
        let r: StreamAppendResult<Cfg> = self
            .rpc("raft.append", json!({"rpc": rpc}), option.soft_ttl())
            .await?;
        Ok(r.map_err(Into::into))
    }

    async fn vote(
        &mut self,
        rpc: VoteRequest<Cfg>,
        option: RPCOption,
    ) -> Result<VoteResponse<Cfg>, RPCError<Cfg>> {
        Ok(self
            .rpc("raft.vote", json!({"rpc": rpc}), option.soft_ttl())
            .await?)
    }

    async fn pre_vote(
        &mut self,
        rpc: VoteRequest<Cfg>,
        option: RPCOption,
    ) -> Result<VoteResponse<Cfg>, RPCError<Cfg>> {
        Ok(self
            .rpc("raft.prevote", json!({"rpc": rpc}), option.soft_ttl())
            .await?)
    }

    async fn full_snapshot(
        &mut self,
        vote: VoteOf<Cfg>,
        snapshot: SnapshotOf<Cfg, Vec<u8>>,
        cancel: impl Future<Output = ReplicationClosed> + Send + 'static,
        option: RPCOption,
    ) -> Result<SnapshotResponse<Cfg>, StreamingError<Cfg>> {
        let data = String::from_utf8(snapshot.snapshot).map_err(unreachable)?;
        // Legacy groups may still have 1.x voters. Keep the original RPC
        // for assignment-only images that fit with JSON escaping.
        let legacy = !data.contains("\"cluster_jobs\":")
            && data.len() < sundancer_beacon::wire::MAX_FRAME
            && serde_json::to_vec(&data).map_err(unreachable)?.len() + 8192
                < sundancer_beacon::wire::MAX_FRAME;
        if data.len() > super::snapshot::CHUNK && !legacy {
            tokio::pin!(cancel);
            let mut response = None;
            for part in super::snapshot::Part::split(data.as_bytes()) {
                let params = json!({"vote":vote,"meta":snapshot.meta,"part":part});
                response = tokio::select! {
                    stopped = &mut cancel => return Err(stopped.into()),
                    reply = self.rpc::<Option<SnapshotResponse<Cfg>>>(
                        "raft.snapshot.part",
                        params,
                        option.soft_ttl().max(Duration::from_secs(10)),
                    ) => reply?,
                };
            }
            return Ok(response.ok_or_else(|| unreachable("incomplete mission snapshot"))?);
        }
        let params = json!({"vote": vote, "meta": snapshot.meta, "data": data});
        Ok(self
            .rpc(
                "raft.snapshot",
                params,
                option.soft_ttl().max(Duration::from_secs(10)),
            )
            .await?)
    }

    async fn transfer_leader(
        &mut self,
        req: TransferLeaderRequest<Cfg>,
        option: RPCOption,
    ) -> Result<TransferLeaderResponse<Cfg>, RPCError<Cfg>> {
        Ok(self
            .rpc("raft.transfer", json!({"rpc": req}), option.soft_ttl())
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sundancer_beacon::{Invitation, Listener, read_request, reply, wire};
    use tokio::time::timeout;

    #[tokio::test]
    async fn heartbeats_and_snapshots_do_not_queue_behind_replication() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let mut factory = Factory::new(Device::open(&temp.path().join("home"))?, "test");
        let target = Peer::from(1);
        let node = Voter::default();
        let replication = factory.new_client(target.clone(), &node).await;
        let heartbeat = factory.new_heartbeat_client(target.clone(), &node).await;
        let snapshot = factory.new_snapshot_client(target, &node).await;
        let _busy = replication.connection.lock().await;
        let _transfer = snapshot.connection.try_lock()?;
        let _pulse = heartbeat.connection.try_lock()?;
        Ok(())
    }

    async fn paired(dir: &std::path::Path) -> Result<(Device, Device, Listener)> {
        let owner = Device::open(&dir.join("owner"))?;
        let peer = Device::open(&dir.join("peer"))?;
        let pairing = Listener::bind(&owner, "127.0.0.1:0".parse()?, false).await?;
        let invite = Invitation::decode(&owner.invite(Some(peer.id()), 60)?)?;
        let dial = Dial {
            no_mdns: true,
            ..Dial::default()
        };
        let (_, joined) = timeout(Duration::from_secs(10), async {
            tokio::join!(
                async { Session::accept(&owner, pairing.accept().await.unwrap()).await },
                dial.join(&peer, invite)
            )
        })
        .await?;
        joined?;

        let listener = Listener::bind(&peer, "127.0.0.1:0".parse()?, false).await?;
        Ok((owner, peer, listener))
    }

    #[tokio::test]
    async fn replication_resumes_on_the_same_session_after_a_refusal() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let (owner, peer, listener) = paired(temp.path()).await?;
        let mut factory = Factory::new(owner, "heal");
        let node = Voter {
            addrs: listener.addresses.clone(),
        };
        let link = factory.new_client(Peer(peer.id().to_string()), &node).await;
        // Only one handshake. Each retry must open a fresh stream, and the
        // rejected request must never be acknowledged or replayed.
        let serve = async {
            let session = Session::accept(&peer, listener.accept().await.unwrap()).await?;
            for attempt in 1..=3 {
                let (mut tx, mut rx) = session.conn.accept_bi().await?;
                let (_, req) = read_request(&mut rx, session.max).await?;
                assert_eq!(req.method, "raft.append");
                assert_eq!(req.params["attempt"], attempt);
                let frame = if attempt < 3 {
                    wire::failure(&req.id, "NOT_READY")
                } else {
                    wire::success(&req.id, json!(true))
                };
                reply(&mut tx, &frame, session.max).await?;
            }
            Ok::<_, anyhow::Error>(session)
        };
        let send = async {
            for attempt in 1..=3 {
                let result = link
                    .call(
                        "raft.append",
                        json!({"attempt":attempt}),
                        Duration::from_secs(5),
                    )
                    .await;
                if attempt < 3 {
                    let err = result.unwrap_err();
                    assert_eq!(
                        err.downcast_ref::<wire::Failure>().unwrap().code,
                        "NOT_READY"
                    );
                } else {
                    assert_eq!(result?, true);
                }
            }
            Ok::<_, anyhow::Error>(())
        };
        let (_, session) = timeout(Duration::from_secs(10), async {
            tokio::try_join!(send, serve)
        })
        .await??;

        // A response with the wrong ID is a protocol error, even when it
        // contains a recognized failure code. Discard that connection.
        let invalid = async {
            let (mut tx, mut rx) = session.conn.accept_bi().await?;
            read_request(&mut rx, session.max).await?;
            reply(&mut tx, &wire::failure("wrong", "NOT_READY"), session.max).await
        };
        let call = link.call("raft.append", json!({}), Duration::from_secs(5));
        let (result, sent) = timeout(Duration::from_secs(10), async {
            tokio::join!(call, invalid)
        })
        .await?;
        sent?;
        assert!(!result.unwrap_err().is::<wire::Failure>());
        assert!(link.connection.lock().await.session.is_none());
        Ok(())
    }

    #[tokio::test]
    async fn expired_rpc_preserves_the_dial_but_never_sends_its_payload() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let (owner, peer, listener) = paired(temp.path()).await?;
        let mut factory = Factory::new(owner.clone(), "slow");
        let target = Peer(peer.id().to_string());
        let node = Voter {
            addrs: listener.addresses.clone(),
        };
        let first = factory.new_client(target.clone(), &node).await;

        // Accept just one connection and withhold the handshake until the
        // first RPC has expired. OpenRaft can discard that client entirely.
        let (expired, incoming) = timeout(Duration::from_secs(10), async {
            tokio::join!(
                first.call("expired", json!({}), Duration::from_millis(50)),
                listener.accept()
            )
        })
        .await?;
        assert!(expired.unwrap_err().is::<tokio::time::error::Elapsed>());
        drop(first);

        let current = factory.new_client(target, &node).await;
        let serve = async {
            let session = Session::accept(&peer, incoming.unwrap()).await?;
            let (mut tx, mut rx) = session.conn.accept_bi().await?;
            let (_, request) = read_request(&mut rx, session.max).await?;
            assert_eq!(request.method, "current");
            reply(
                &mut tx,
                &wire::success(&request.id, json!(true)),
                session.max,
            )
            .await?;
            Ok::<_, anyhow::Error>(session)
        };
        let call = current.call("current", json!({}), Duration::from_secs(5));
        let (result, _session) = timeout(Duration::from_secs(10), async {
            tokio::try_join!(call, serve)
        })
        .await??;
        assert_eq!(result, true);

        // Even a live connection cannot be used after local removal.
        owner.remove(peer.id())?;
        let denied = current
            .call("removed", json!({}), Duration::from_secs(1))
            .await
            .unwrap_err();
        assert_eq!(denied.to_string(), "not a fleet member");
        Ok(())
    }
}
