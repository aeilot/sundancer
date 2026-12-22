//! Read-only per-attempt progress streams. The opening request finishes
//! before the server sends a header, deltas and occasional heartbeats.
use crate::{AttemptRef, Context, Ledger, Refusal, client::Worker, code, params, terminal};
use anyhow::{Result, bail, ensure};
use rusqlite::{OptionalExtension, TransactionBehavior::Immediate, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use sundancer_beacon::{SendStream, now_ms, reply, wire};
use tokio::{
    sync::{Notify, mpsc},
    task::{JoinHandle, spawn_blocking},
    time::{Instant, timeout},
};

const HISTORY: i64 = 32;
const HEARTBEAT: Duration = Duration::from_secs(5);
const IO_TIMEOUT: Duration = Duration::from_secs(11);

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Subscription {
    mission_id: String,
    source_id: String,
    after_seq: i64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub seq: i64,
    pub state: String,
    pub revision: i64,
    pub progress: Option<Value>,
    pub at_ms: i64,
    pub snapshot: bool,
}

fn event(r: &rusqlite::Row<'_>) -> rusqlite::Result<Event> {
    let progress: Option<String> = r.get(3)?;
    Ok(Event {
        seq: r.get(0)?,
        state: r.get(1)?,
        revision: r.get(2)?,
        progress: progress.and_then(|s| serde_json::from_str(&s).ok()),
        at_ms: r.get(4)?,
        snapshot: false,
    })
}

impl Ledger {
    /// Changes to sampled resource counters alone don't grow the journal.
    /// A stale concurrent observer cannot rewind a terminal state.
    fn changes(&mut self, job: &str, after: i64, status: &Value) -> Result<(Vec<Event>, bool)> {
        let tx = self.db.transaction_with_behavior(Immediate)?;
        let last = tx
            .query_row(
                "SELECT seq,state,revision,progress,at_ms FROM attempt_events
            WHERE job=?1 ORDER BY seq DESC LIMIT 1",
                [job],
                event,
            )
            .optional()?;
        let state = status["state"].as_str().unwrap_or("unknown");
        let revision = status["revision"].as_i64().unwrap_or(0);
        let progress = status.get("progress").filter(|p| !p.is_null());
        let mut seq = last.as_ref().map_or(0, |e| e.seq);
        let mut ended = last.as_ref().is_some_and(|e| terminal(&e.state));
        if !ended
            && last.as_ref().is_none_or(|e| {
                e.revision <= revision
                    && (e.state != state
                        || e.revision != revision
                        || e.progress.as_ref() != progress)
            })
        {
            seq += 1;
            tx.execute(
                "INSERT INTO attempt_events VALUES(?1,?2,?3,?4,?5,?6)",
                params![
                    job,
                    seq,
                    state,
                    revision,
                    progress.map(Value::to_string),
                    now_ms()
                ],
            )?;
            if seq > HISTORY {
                tx.execute(
                    "DELETE FROM attempt_events WHERE job=?1 AND seq<=?2",
                    params![job, seq - HISTORY],
                )?;
            }
            ended = terminal(state);
        }
        ensure!(after <= seq, Refusal("CURSOR_EXPIRED"));
        let snapshot = after < seq - HISTORY;
        let mut rows = {
            let mut stmt = tx.prepare(
                "SELECT seq,state,revision,progress,at_ms FROM attempt_events
                WHERE job=?1 AND seq>?2 ORDER BY seq",
            )?;
            stmt.query_map(params![job, if snapshot { seq - 1 } else { after }], event)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        if snapshot && let Some(last) = rows.last_mut() {
            last.snapshot = true;
        }
        tx.commit()?;
        Ok((rows, ended))
    }
}

fn read_changes(
    ctx: &Context,
    peer: &str,
    s: &Subscription,
    local: bool,
) -> Result<(Vec<Event>, bool)> {
    ensure!(s.after_seq >= 0, Refusal("INVALID_ARGUMENT"));
    // Status verifies the current roster, requester, mission, grant and expiry
    // before a new view or any persisted history is made visible.
    let mut ledger = Ledger::open(ctx.dev.home())?;
    let status = ctx.status(
        &mut ledger,
        peer,
        AttemptRef {
            mission_id: s.mission_id.clone(),
            attempt_id: s.source_id.clone(),
        },
        false,
    )?;
    // A controller only starts a local watch after recording
    // the queue acknowledgement. Avoid sending that same acknowledgement
    // back through a second socket. Preserve remote history and all replays.
    if local && s.after_seq == 0 && status["state"] == "queued" {
        return Ok((Vec::new(), false));
    }
    let job = Ledger::job_id(peer, &s.mission_id, &s.source_id);
    ledger.changes(&job, s.after_seq, &status)
}

fn sample_after(previous: Duration, changed: bool) -> Duration {
    if changed {
        Duration::from_millis(250)
    } else {
        (previous * 2).min(Duration::from_secs(4))
    }
}

async fn send(tx: &mut SendStream, v: &Value, max: usize) -> Result<()> {
    timeout(IO_TIMEOUT, wire::write(tx, v, max)).await??;
    Ok(())
}

/// Each new launch has two participants, the ledger writer and the
/// supervisor reaper. A short job can exit while its attempt still reads
/// as queued. In either order, only the second participant wakes readers.
pub(super) fn completion_hint(
    exits: tokio::sync::broadcast::Sender<Arc<str>>,
) -> impl Fn(&str) + Clone {
    use std::sync::atomic::{AtomicBool, Ordering};
    let first_done = Arc::new(AtomicBool::new(false));
    move |job| {
        if first_done.swap(true, Ordering::AcqRel) {
            let _ = exits.send(job.into());
        }
    }
}

// Subscribe before reading status. Losing a hint (lag, restart or a
// supervisor launched by an earlier node) only delays the next check.
pub(super) async fn wait_exit(exits: &mut tokio::sync::broadcast::Receiver<Arc<str>>, job: &str) {
    while let Ok(id) = exits.recv().await {
        if id.as_ref() == job {
            break;
        }
    }
}

/// The private control socket carries one reply per connection. Long-poll
/// the same authorized journal as a remote subscription, one event at a
/// time. An older local worker returns UNSUPPORTED and falls back to status.
pub(crate) async fn local(ctx: Arc<Context>, value: Value) -> Result<Value> {
    let query: Subscription = params(value)?;
    let peer = ctx.dev.id().to_string();
    let job = Ledger::job_id(&peer, &query.mission_id, &query.source_id);
    let mut exits = ctx.exits.subscribe();
    let started = Instant::now();
    let mut delay = Duration::from_millis(250);
    loop {
        let (worker, who, s) = (ctx.clone(), peer.clone(), query.clone());
        let (events, ended) =
            spawn_blocking(move || read_changes(&worker, &who, &s, true)).await??;
        if let Some(event) = events.first() {
            return Ok(json!(event));
        }
        ensure!(!ended, Refusal("CURSOR_EXPIRED"));
        let Some(left) = HEARTBEAT.checked_sub(started.elapsed()) else {
            return Ok(Value::Null);
        };
        let _ = timeout(left.min(delay), wait_exit(&mut exits, &job)).await;
        delay = sample_after(delay, false);
    }
}

pub(crate) async fn serve(
    ctx: Arc<Context>,
    peer: String,
    req: wire::Request,
    mut tx: SendStream,
    max: usize,
) -> Result<()> {
    let mut s: Subscription = match params(req.params) {
        Ok(s) => s,
        Err(e) => return reply(&mut tx, &wire::failure(&req.id, code(&e)), max).await,
    };
    let job = Ledger::job_id(&peer, &s.mission_id, &s.source_id);
    let mut exits = ctx.exits.subscribe();
    let mut first = true;
    let mut sent = Instant::now();
    let mut delay = Duration::from_millis(250);
    loop {
        let (worker, who, query) = (ctx.clone(), peer.clone(), s.clone());
        let result = spawn_blocking(move || read_changes(&worker, &who, &query, false)).await?;
        let (events, ended) = match result {
            Ok(results) => results,
            Err(e) => return reply(&mut tx, &wire::failure(&req.id, code(&e)), max).await,
        };
        if first {
            send(
                &mut tx,
                &wire::success(
                    &req.id,
                    json!({"subscription_id":req.id,
                "mission_id":s.mission_id,"source_id":s.source_id}),
                ),
                max,
            )
            .await?;
            first = false;
        }
        delay = sample_after(delay, !events.is_empty());
        if !events.is_empty() {
            for e in events {
                send(&mut tx, &wire::success(&req.id, json!(e)), max).await?;
                s.after_seq = e.seq;
                sent = Instant::now();
            }
        } else {
            if sent.elapsed() >= HEARTBEAT {
                send(&mut tx, &wire::success(&req.id, Value::Null), max).await?;
                sent = Instant::now();
            }
        }
        if ended {
            tx.finish()?;
            return Ok(());
        }
        tokio::select! {
            _ = tx.stopped()=> return Ok(()),
            _ = wait_exit(&mut exits, &job) => {}
            _ = tokio::time::sleep(delay)=>{}
        }
    }
}

async fn listen(
    worker: &Worker,
    mut s: Subscription,
    tx: &mpsc::Sender<Result<Event>>,
    wake: &Notify,
) -> Result<()> {
    let mut remote = if let Worker::Remote(session) = worker {
        let (header, rx) = session
            .request(wire::EVENTS, "event.subscribe", json!(s))
            .await?;
        ensure!(
            header["mission_id"] == s.mission_id && header["source_id"] == s.source_id,
            Refusal("INTEGRITY")
        );
        let id = header["subscription_id"]
            .as_str()
            .ok_or(Refusal("INTEGRITY"))?;
        Some((rx, session.max, id.to_owned()))
    } else {
        None
    };
    loop {
        let payload = if let Some((rx, max, id)) = &mut remote {
            let frame = timeout(IO_TIMEOUT, wire::read(rx, *max)).await??;
            wire::response(frame, id)?
        } else {
            worker.call("event.wait", json!(s)).await?
        };
        if payload.is_null() {
            continue;
        }
        let event: Event = serde_json::from_value(payload)?;
        if event.seq <= s.after_seq {
            continue;
        }
        ensure!(
            event.snapshot || event.seq == s.after_seq + 1,
            "out of order progress"
        );
        s.after_seq = event.seq;
        let ended = terminal(&event.state);
        if tx.send(Ok(event)).await.is_err() {
            return Ok(());
        }
        wake.notify_one();
        if ended {
            return Ok(());
        }
    }
}

pub(crate) struct Watch {
    rx: mpsc::Receiver<Result<Event>>,
    task: JoinHandle<()>,
}

impl Watch {
    /// Analysis has no script progress events. End the stream on completion,
    /// timeout or an older peer so the driver reconciles by original ID.
    pub fn analyst(worker: Arc<Worker>, id: String, seconds: u64, wake: Arc<Notify>) -> Self {
        let (tx, rx) = mpsc::channel(1);
        let task = tokio::spawn(async move {
            let _ = timeout(
                Duration::from_secs(seconds + 5),
                crate::delegation::wait_ready(&worker, &id),
            )
            .await;
            drop(tx);
            wake.notify_one();
        });
        Self { rx, task }
    }

    pub fn start(
        worker: Arc<Worker>,
        mission: &str,
        attempt: &str,
        after: i64,
        wake: Arc<Notify>,
    ) -> Self {
        let query = Subscription {
            mission_id: mission.into(),
            source_id: attempt.into(),
            after_seq: after,
        };
        let (tx, rx) = mpsc::channel(16);
        let task = tokio::spawn(async move {
            if let Err(e) = listen(&worker, query, &tx, &wake).await {
                let _ = tx.send(Err(e)).await;
                wake.notify_one();
            }
        });
        Self { rx, task }
    }

    pub fn read(&mut self) -> Result<Option<Event>> {
        match self.rx.try_recv() {
            Ok(v) => v.map(Some),
            Err(mpsc::error::TryRecvError::Empty) => Ok(None),
            Err(mpsc::error::TryRecvError::Disconnected) => bail!("progress stream closed"),
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sundancer_pilot::quota::Quota;

    #[test]
    fn a_fast_exit_waits_for_its_own_launch_commit() {
        let (tx, mut rx) = tokio::sync::broadcast::channel(4);
        let commit_fast = completion_hint(tx.clone());
        let exit_fast = commit_fast.clone();
        let commit_slow = completion_hint(tx);
        let exit_slow = commit_slow.clone();
        exit_fast("fast");
        commit_slow("slow");
        assert!(rx.is_empty());
        commit_fast("fast");
        assert_eq!(&*rx.try_recv().unwrap(), "fast");
        exit_slow("slow");
        assert_eq!(&*rx.try_recv().unwrap(), "slow");
        assert!(rx.is_empty());
    }

    fn fixture(home: &std::path::Path) -> Result<Ledger> {
        let ledger = Ledger::open(home)?;
        ledger.db.execute("INSERT INTO grants(id,peer,member_rev,mission,script,digest,args,created_ms,expires_ms)
            VALUES ('g','owner',1,'m','script',?1,'[]',1,9999999999999)",["a".repeat(64)])?;
        ledger.db.execute(
            "INSERT INTO attempts(peer,mission,attempt,task,grant_id,args,job,created_ms)
                VALUES ('owner','m','a','t','g','[]','job',1)",
            [],
        )?;
        Ok(ledger)
    }

    #[test]
    fn a_slow_reader_gets_a_snapshot_and_replays_only_unseen_changes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut ledger = fixture(dir.path())?;
        let state = |i: i64| json!({"state":"running","revision":2,"progress":{"n":i}});
        for i in 0..50 {
            ledger.changes("job", i, &state(i))?;
        }
        let (old, _) = ledger.changes("job", 3, &state(49))?;
        assert_eq!(old.len(), 1);
        assert!(old[0].snapshot);
        assert_eq!(old[0].seq, 50);
        drop(ledger);
        let mut ledger = Ledger::open(dir.path())?;
        let (missed, _) = ledger.changes("job", 48, &state(49))?;
        assert_eq!(missed.iter().map(|e| e.seq).collect::<Vec<_>>(), [49, 50]);
        assert!(ledger.changes("job", 50, &state(49))?.0.is_empty());
        assert!(ledger.changes("job", 99, &state(49)).is_err());
        let (_, ended) = ledger.changes("job", 50, &json!({"state":"succeeded","revision":3}))?;
        assert!(ended);
        assert!(ledger.changes("job", 51, &state(50))?.0.is_empty());
        Ok(())
    }

    #[test]
    fn virtual_twenty_hours_of_idle_progress_and_reconnects_do_not_use_pilot() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let quota = Quota::open(dir.path())?;
        let mut ledger = fixture(dir.path())?;
        let mut clock = Duration::ZERO;
        let mut delay = Duration::from_millis(250);
        let mut sent = Duration::ZERO;
        let mut frames = 0;
        let mut cursor = 0;
        let mut reconnects = 0;
        let mut state = json!({"state":"running","revision":2,"progress":{"n":1}});
        while clock < Duration::from_secs(20 * 3600) {
            state["elapsed_ms"] = json!(clock.as_millis() as u64);
            let (events, ended) = ledger.changes("job", cursor, &state)?;
            assert!(!ended);
            delay = sample_after(delay, !events.is_empty());
            if let Some(e) = events.last() {
                cursor = e.seq;
            }
            if !events.is_empty() || clock - sent >= HEARTBEAT {
                sent = clock;
                frames += 1;
            }
            clock += delay;
            if clock.as_secs() / 3600 > reconnects {
                reconnects += 1;
                drop(ledger);
                ledger = Ledger::open(dir.path())?;
                delay = Duration::from_millis(250);
            }
        }
        assert_eq!(reconnects, 20);
        assert_eq!(cursor, 1);
        assert!(frames <= 14_401);
        assert_eq!(quota.turns(None)?, 0);
        assert_eq!(quota.usage(None)?.total(), 0);
        assert_eq!(
            ledger
                .changes("job", cursor, &json!({"state":"succeeded","revision":3}))?
                .0[0]
                .seq,
            2
        );
        Ok(())
    }
}
