//! Short-lived, exclusive loans of authenticated control connections.
//! Membership, capability and grant decisions are never reused.
use super::*;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use tokio::{runtime::Handle, task::JoinSet};

struct Idle {
    runtime: Handle,
    device: String,
    revision: u64,
    via: Option<String>,
    returned: Instant,
    worker: Arc<Worker>,
}

#[derive(Default)]
struct Cache {
    idle: Vec<Idle>,
    closing: JoinSet<()>,
}

impl Idle {
    // Dropping the client's QUIC endpoint can discard its close frame. The
    // peer then counts the session against its accept limit until timeout.
    // Drain in the background so an eviction never stalls an unrelated dial.
    fn retire(self, closing: &mut JoinSet<()>) {
        // A pipeline can still own a live event subscription on this link.
        // Only the last owner may shut down the transport.
        let Some(worker) = Arc::into_inner(self.worker) else {
            return;
        };
        while closing.try_join_next().is_some() {}
        closing.spawn_on(async move { worker.close().await }, &self.runtime);
    }
}

impl Cache {
    fn retire_all(&mut self) {
        for entry in self.idle.drain(..) {
            entry.retire(&mut self.closing);
        }
    }
}

impl Drop for Cache {
    fn drop(&mut self) {
        // Short-lived RPC pools and cancelled requests can exit without an
        // explicit close. Keep their drains alive on the node's runtime.
        self.retire_all();
        self.closing.detach_all();
    }
}

pub(super) struct Return<'a> {
    pool: &'a Connections<'a>,
    runtime: Handle,
    revision: u64,
    via: Option<String>,
}

/// One controller or stdio session. Parallel requests can use distinct
/// transports without waiting behind a slow artifact transfer or long poll.
pub struct Connections<'a> {
    dev: std::borrow::Cow<'a, Device>,
    limit: usize,
    cache: Mutex<Cache>,
}

impl<'a> Connections<'a> {
    pub fn new(dev: &'a Device, limit: usize) -> Self {
        Self {
            dev: std::borrow::Cow::Borrowed(dev),
            limit,
            cache: Mutex::default(),
        }
    }

    /// Long-lived nodes reuse authenticated transports across requests.
    /// A cloned identity avoids a self-reference in the node's Context.
    pub(crate) fn owned(dev: Device, limit: usize) -> Connections<'static> {
        Connections {
            dev: std::borrow::Cow::Owned(dev),
            limit,
            cache: Mutex::default(),
        }
    }

    pub(crate) fn device(&self) -> &Device {
        &self.dev
    }

    pub async fn open(&self, device: &str, via: Option<String>) -> Result<Harness<'_>> {
        let dial = Dial {
            no_mdns: via.is_some(),
            via: via.clone(),
            ..Default::default()
        };
        if device == self.dev.id().to_string() || self.limit == 0 {
            return Harness::connect(&self.dev, device, dial).await;
        }
        let revision = self.dev.member(device)?;
        let cached = {
            let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            let Cache { idle, closing } = &mut *cache;
            for stale in idle.extract_if(.., |entry| {
                entry.returned.elapsed() >= Duration::from_secs(10)
                    || (entry.device == device && entry.revision != revision)
                    || !matches!(entry.worker.as_ref(), Worker::Remote(s) if s.conn.close_reason().is_none())
            }) {
                stale.retire(closing);
            }
            idle.iter()
                .rposition(|entry| entry.device == device && entry.via == via)
                .map(|i| idle.remove(i).worker)
        };
        let worker = match cached {
            Some(worker) => worker,
            None => Arc::new(Worker::dial(&self.dev, device, dial).await?),
        };
        Ok(Harness {
            controller: &self.dev,
            device: device.to_owned(),
            worker,
            reuse: Some(Return {
                pool: self,
                runtime: Handle::current(),
                revision,
                via,
            }),
        })
    }

    pub async fn close(self) {
        let mut cache = self.cache.into_inner().unwrap_or_else(|e| e.into_inner());
        cache.retire_all();
        while cache.closing.join_next().await.is_some() {}
    }
}

impl Harness<'_> {
    /// Return a successful request's transport. Failed or ambiguous requests
    /// drop their handle without automatically retrying the operation.
    pub fn release(self) {
        let Some(key) = self.reuse else { return };
        let mut cache = key.pool.cache.lock().unwrap_or_else(|e| e.into_inner());
        let Cache { idle, closing } = &mut *cache;
        if idle.len() == key.pool.limit {
            idle.remove(0).retire(closing);
        }
        idle.push(Idle {
            runtime: key.runtime,
            device: self.device,
            revision: key.revision,
            via: key.via,
            returned: Instant::now(),
            worker: self.worker,
        });
    }
}
