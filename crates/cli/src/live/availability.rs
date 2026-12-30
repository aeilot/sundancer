//! Passive hints for paired workers. These observations never authorize work.
use super::Fleet;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use sundancer_beacon::{Device, Dial, now_ms};
use sundancer_runtime::{harness::Harness, plan::ProgramInfo};

const INTERVAL: Duration = Duration::from_secs(12);
const BATCH: usize = 4;
type Check = (String, Option<(Vec<ProgramInfo>, Value)>);

struct Grant {
    expires: i64,
    remaining: Option<u32>,
    unread: bool,
}

#[derive(Default)]
struct Peer {
    reachable: bool,
    observed: bool,
    received: Option<Instant>,
    find_route: bool,
    last_change: Option<Instant>,
    capabilities: Option<Value>,
    // Removing a nickname or using an attempt does not create a new grant.
    grants: BTreeMap<(String, String), Grant>,
}

#[derive(Default)]
pub(super) struct Availability {
    peers: BTreeMap<String, Peer>,
    pending: Option<mpsc::Receiver<Check>>,
    next: Option<Instant>,
    cursor: usize,
}

impl Availability {
    /// A freshly confirmed nearby peer may not yet have a saved return
    /// route. Resolve only that identity, then reuse the verified address.
    pub(super) fn paired(&mut self, id: &str) {
        let p = self.peers.entry(id.to_owned()).or_default();
        p.observed = true;
        p.find_route = true;
        self.next = None;
    }
    fn observe(&mut self, id: String, programs: Option<Vec<ProgramInfo>>, at: i64) {
        let known = self.peers.contains_key(&id);
        let peer = self.peers.entry(id).or_default();
        if known && peer.reachable != programs.is_some() {
            peer.last_change = Some(Instant::now());
        }
        peer.received = Some(Instant::now());
        peer.reachable = programs.is_some();
        peer.find_route &= !peer.reachable;
        // Keep the previous identities across an outage. A grant issued while
        // disconnected should surface once, without repeating older ones.
        let Some(programs) = programs else { return };
        let mut active = BTreeMap::new();
        for program in programs {
            if program.expires_ms <= at || program.remaining_runs == Some(0) {
                continue;
            }
            let key = (program.mission, program.grant);
            let unread = peer
                .grants
                .get(&key)
                .map_or(peer.observed, |known| known.unread);
            active.insert(
                key,
                Grant {
                    expires: program.expires_ms,
                    remaining: program.remaining_runs,
                    unread,
                },
            );
        }
        peer.grants = active;
        peer.observed = true;
    }

    fn fresh(&self, peer: &Peer) -> bool {
        let cycles = self.peers.len().max(1).div_ceil(BATCH) as u32;
        let max_age = INTERVAL * (2 * cycles) + Duration::from_secs(12);
        peer.received.is_some_and(|t| t.elapsed() <= max_age)
    }

    pub(super) fn status(&self, id: &str) -> Option<(bool, usize)> {
        let peer = self.peers.get(id).filter(|p| self.fresh(p))?;
        let at = now_ms();
        Some((
            peer.reachable,
            peer.grants.values().filter(|g| g.expires > at).count(),
        ))
    }

    pub(super) fn capabilities(&self, id: &str) -> Option<&Value> {
        let peer = self.peers.get(id)?;
        peer.capabilities
            .as_ref()
            .filter(|_| peer.reachable && self.fresh(peer))
    }

    /// Reuse the passive observations. Typing must not contact a worker,
    /// clear an unread grant, or imply that the worker will admit this job.
    pub(super) fn programs(&self, id: &str) -> impl Iterator<Item = (&str, &str)> {
        let at = now_ms();
        self.peers
            .get(id)
            .filter(|p| p.reachable && self.fresh(p))
            .into_iter()
            .flat_map(|p| p.grants.iter())
            .filter(move |(_, g)| g.expires > at && g.remaining != Some(0))
            .map(|((mission, grant), _)| (mission.as_str(), grant.as_str()))
    }

    pub(super) fn changes(&self, fleet: &Fleet) -> Option<String> {
        let changes: Vec<_> = self
            .peers
            .iter()
            .filter(|(id, p)| {
                fleet.members.contains_key(*id)
                    && p.last_change.is_some_and(|at| at.elapsed() < INTERVAL)
            })
            .map(|(id, p)| {
                format!(
                    "@{} {}",
                    fleet.label(id),
                    super::language::state(if p.reachable { "online" } else { "unreachable" })
                )
            })
            .collect();
        (!changes.is_empty()).then(|| changes.join("   ·   "))
    }

    pub(super) fn notice(&self, fleet: &Fleet) -> Option<String> {
        let at = now_ms();
        let mut unread = self
            .peers
            .iter()
            .filter(|(_, p)| p.reachable && self.fresh(p))
            .flat_map(|(id, p)| p.grants.iter().map(move |(key, grant)| (id, key, grant)))
            .filter(|(_, _, g)| g.unread && g.expires > at);
        let (id, (mission, name), grant) = unread.next()?;
        let others = unread.count();
        let count = match grant.remaining {
            Some(1) => ui_text!("1 attempt left").into(),
            Some(n) => ui_format!("{n} attempts left", n = n,),
            None => ui_text!("uncapped").into(),
        };
        let extra = if others == 0 {
            String::new()
        } else {
            ui_format!("   +{others} more", others = others,)
        };
        Some(ui_format!(
            "New grant   @{}   {mission} / {name}   ·   {count}{extra}",
            fleet.label(id),
            mission = mission,
            name = name,
            count = count,
            extra = extra,
        ))
    }

    pub(super) fn read(&mut self, id: &str, program: &ProgramInfo) {
        if let Some(peer) = self.peers.get_mut(id)
            && let Some(grant) = peer
                .grants
                .get_mut(&(program.mission.clone(), program.grant.clone()))
        {
            grant.unread = false;
        }
    }

    /// Use saved routes except when establishing the first return path
    /// after nearby pairing. No CLI invocation or unpaired contact.
    pub(super) fn tick(&mut self, dev: &Device, fleet: &Fleet) {
        self.peers.retain(|id, _| fleet.members.contains_key(id));
        while let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok((id, check)) => {
                    if fleet.members.contains_key(&id) {
                        let (programs, info) = check.unzip();
                        self.observe(id.clone(), programs, now_ms());
                        self.peers.get_mut(&id).unwrap().capabilities = info;
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => self.pending = None,
            }
        }
        let now = Instant::now();
        if fleet.members.len() < 2 || self.next.is_some_and(|next| now < next) {
            return;
        }
        let ids: Vec<_> = fleet
            .members
            .keys()
            .filter(|id| *id != &fleet.local)
            .collect();
        if ids.is_empty() {
            return;
        }
        let batch: Vec<_> = ids
            .iter()
            .cycle()
            .skip(self.cursor % ids.len())
            .take(ids.len().min(BATCH))
            .map(|id| {
                (
                    (*id).clone(),
                    self.peers.get(*id).is_some_and(|p| p.find_route),
                )
            })
            .collect();
        self.cursor = (self.cursor + batch.len()) % ids.len();
        self.next = Some(now + INTERVAL);
        let dev = dev.clone();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        thread::spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            rt.block_on(async move {
                let mut checks = tokio::task::JoinSet::new();
                for (id, discover) in batch {
                    let dev = dev.clone();
                    let tx = tx.clone();
                    checks.spawn(async move {
                        let check = async {
                            let h = Harness::connect(
                                &dev,
                                &id,
                                Dial {
                                    no_mdns: !discover,
                                    ..Default::default()
                                },
                            )
                            .await
                            .ok()?;
                            let response = h.programs().await;
                            h.close().await;
                            let mut value = response.ok()?;
                            Some((
                                serde_json::from_value(value["programs"].take()).ok()?,
                                value["capabilities"].take(),
                            ))
                        };
                        let reply = tokio::time::timeout(
                            Duration::from_secs(if discover { 12 } else { 5 }),
                            check,
                        )
                        .await;
                        let _ = tx.send((id, reply.ok().flatten()));
                    });
                }
                while checks.join_next().await.is_some() {}
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn live_samples_expire_by_local_rotation_and_drop_on_failed_probe() {
        let mut feed = Availability::default();
        for n in 0..9 {
            feed.observe(n.to_string(), Some(vec![]), now_ms());
        }
        let peer = feed.peers.get_mut("0").unwrap();
        peer.capabilities = Some(json!({"sampled_ms":1,"parallelism":4}));
        peer.received = Some(Instant::now() - Duration::from_secs(75));
        assert_eq!(feed.capabilities("0").unwrap()["parallelism"], 4);
        feed.peers.get_mut("0").unwrap().received = Some(Instant::now() - Duration::from_secs(85));
        assert_eq!(feed.status("0"), None);
        assert!(feed.capabilities("0").is_none());
        feed.observe("0".into(), Some(vec![]), now_ms());
        assert_eq!(feed.status("0"), Some((true, 0)));
        feed.observe("0".into(), None, now_ms());
        assert_eq!(feed.status("0"), Some((false, 0)));
        assert!(feed.capabilities("0").is_none());
    }

    #[test]
    fn grant_notices_survive_offline_periods_without_replaying_old_grants() {
        let mut feed = Availability::default();
        let mut fleet = Fleet::default();
        let id = "worker".to_owned();
        fleet.members.insert(id.clone(), "arch".into());
        let now = now_ms();
        let program = |name: &str, left: u32| -> ProgramInfo {
            serde_json::from_value(json!({
                "mission":"lab", "grant":name, "digest":"abc", "args":[], "pool":"default",
                "outputs":[], "max_runs":3, "remaining_runs":left,"expires_ms":now+120_000,
                "os":"linux","arch":"x86_64","backend":"native","sandbox":false
            }))
            .unwrap()
        };
        feed.observe(id.clone(), None, now);
        assert!(feed.changes(&fleet).is_none());
        feed.observe(id.clone(), Some(vec![program("old", 2)]), now);
        assert_eq!(feed.changes(&fleet).as_deref(), Some("@arch online"));
        assert!(feed.notice(&fleet).is_none());
        feed.observe(id.clone(), None, now);
        assert_eq!(feed.changes(&fleet).as_deref(), Some("@arch unreachable"));
        assert_eq!(feed.status(&id), Some((false, 1)));
        let grants = vec![
            program("old", 1),
            program("squares", 3),
            program("spent", 0),
        ];
        feed.observe(id.clone(), Some(grants.clone()), now);
        assert_eq!(feed.status(&id), Some((true, 2)));
        let msg = feed.notice(&fleet).unwrap();
        assert!(
            msg.contains("@arch")
                && msg.contains("lab / squares")
                && msg.contains("3 attempts left")
        );
        feed.read(&id, &grants[0]);
        assert!(feed.notice(&fleet).is_some());
        feed.read(&id, &grants[1]);
        fleet.members.insert(id.clone(), "other".into());
        feed.observe(id.clone(), None, now);
        feed.observe(id.clone(), Some(grants), now);
        assert!(feed.notice(&fleet).is_none());
        feed.observe(
            id.clone(),
            Some(vec![program("a", 1), program("b", 2)]),
            now,
        );
        let msg = feed.notice(&fleet).unwrap();
        assert!(msg.contains("@other") && msg.contains("+1 more"));
        feed.observe(id, Some(vec![program("a", 1)]), now + 130_000);
        assert!(feed.notice(&fleet).is_none());
    }
}
