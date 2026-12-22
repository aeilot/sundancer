//! Short-lived, exclusive loans of authenticated control connections.
//! Membership, capability and grant decisions are never reused.
use super::*;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

struct Idle {
    device: String,
    revision: u64,
    via: Option<String>,
    returned: Instant,
    worker: Arc<Worker>,
}

pub(super) struct Return<'a> {
    pool: &'a Connections<'a>,
    revision: u64,
    via: Option<String>,
}

/// One controller or stdio session. Parallel requests can use distinct
/// transports without waiting behind a slow artifact transfer or long poll.
pub struct Connections<'a> {
    dev: &'a Device,
    limit: usize,
    idle: Mutex<Vec<Idle>>,
}

impl<'a> Connections<'a> {
    pub fn new(dev: &'a Device, limit: usize) -> Self {
        Self {
            dev,
            limit,
            idle: Mutex::new(Vec::new()),
        }
    }

    pub async fn open(&self, device: &str, via: Option<String>) -> Result<Harness<'_>> {
        let dial = Dial {
            no_mdns: via.is_some(),
            via: via.clone(),
            ..Default::default()
        };
        if device == self.dev.id().to_string() || self.limit == 0 {
            return Harness::connect(self.dev, device, dial).await;
        }
        let revision = self.dev.member(device)?;
        let cached = {
            let mut idle = self.idle.lock().unwrap_or_else(|e| e.into_inner());
            idle.retain(|entry| {
                entry.returned.elapsed() < Duration::from_secs(10)
                    && (entry.device != device || entry.revision == revision)
                    && matches!(entry.worker.as_ref(), Worker::Remote(s) if s.conn.close_reason().is_none())
            });
            idle.iter()
                .rposition(|entry| entry.device == device && entry.via == via)
                .map(|i| idle.remove(i).worker)
        };
        let worker = match cached {
            Some(worker) => worker,
            None => Arc::new(Worker::dial(self.dev, device, dial).await?),
        };
        Ok(Harness {
            controller: self.dev,
            device: device.to_owned(),
            worker,
            reuse: Some(Return {
                pool: self,
                revision,
                via,
            }),
        })
    }

    pub async fn close(self) {
        let idle = self.idle.into_inner().unwrap_or_else(|e| e.into_inner());
        futures_util::future::join_all(idle.into_iter().map(|s| async move {
            s.worker.close().await;
        }))
        .await;
    }
}

impl Harness<'_> {
    /// Return a successful request's transport. Failed or ambiguous requests
    /// drop their handle without automatically retrying the operation.
    pub fn release(self) {
        let Some(key) = self.reuse else { return };
        let mut idle = key.pool.idle.lock().unwrap_or_else(|e| e.into_inner());
        if idle.len() == key.pool.limit {
            idle.remove(0);
        }
        idle.push(Idle {
            device: self.device,
            revision: key.revision,
            via: key.via,
            returned: Instant::now(),
            worker: self.worker,
        });
    }
}
