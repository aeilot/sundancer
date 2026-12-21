//! Raft RPCs over authenticated Beacon sessions, one cached session per target.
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
use std::{future::Future, time::Duration};
use sundancer_beacon::{Device, Dial, EndpointId, Session};
use tokio::time::timeout;

pub struct Factory {
    pub dev: Device,
    pub mission: String,
}

impl RaftNetworkFactory<Cfg> for Factory {
    type Network = Link;

    async fn new_client(&mut self, target: Peer, node: &Voter) -> Link {
        Link {
            dev: self.dev.clone(),
            mission: self.mission.clone(),
            target,
            hints: node.addrs.clone(),
            session: None,
        }
    }
}

pub struct Link {
    dev: Device,
    mission: String,
    target: Peer,
    hints: Vec<std::net::SocketAddr>,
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
    let mut link = Link {
        dev: dev.clone(),
        mission: String::new(),
        target: target.clone(),
        hints: hints.to_vec(),
        session: None,
    };
    let out = link.call(method, params, ttl).await;
    if let Some(s) = link.session.take() {
        s.close().await;
    }
    out
}

impl Link {
    async fn call(&mut self, method: &str, params: Value, ttl: Duration) -> Result<Value> {
        if blocked(&self.target.0) {
            bail!("partitioned");
        }
        let fut = async {
            if self.session.is_none() {
                let peer: EndpointId = self.target.0.parse()?;
                let dial = Dial {
                    hints: self.hints.clone(),
                    no_mdns: !self.hints.is_empty(),
                    ..Default::default()
                };
                self.session = Some(dial.node(&self.dev, peer).await?);
            }
            self.session
                .as_ref()
                .expect("session")
                .call(method, params)
                .await
        };
        match timeout(ttl, fut).await {
            Ok(Ok(v)) => Ok(v),
            Ok(Err(e)) => {
                self.reset().await;
                Err(e)
            }
            Err(_) => {
                self.reset().await;
                bail!("timed out")
            }
        }
    }

    async fn reset(&mut self) {
        if let Some(s) = self.session.take() {
            s.close().await;
        }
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
        _cancel: impl Future<Output = ReplicationClosed> + Send + 'static,
        option: RPCOption,
    ) -> Result<SnapshotResponse<Cfg>, StreamingError<Cfg>> {
        let data = String::from_utf8(snapshot.snapshot).map_err(unreachable)?;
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
