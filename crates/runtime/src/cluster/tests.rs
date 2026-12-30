use super::*;
use crate::consensus::{Command, Machine, Peer, Store};
use openraft::{
    EntryPayload, RaftSnapshotBuilder,
    impls::{Entry, LogId, leader_id_adv::LeaderId},
    storage::{IOFlushed, RaftLogStorage, RaftStateMachine},
};
use tempfile::tempdir;

#[tokio::test]
async fn quorum_releases_the_caller_without_abandoning_an_inflight_read() {
    let checks = worker::Confirmations::default();
    let (started, ready) = tokio::sync::oneshot::channel();
    let (release, wait) = tokio::sync::oneshot::channel();
    let (finished, done) = tokio::sync::oneshot::channel();
    let mut slow = Box::pin(checks.read("a", || async move {
        started.send(()).unwrap();
        wait.await.unwrap();
        finished.send(()).unwrap();
        true
    }));
    tokio::select! {
        _ = &mut slow => panic!("slow voter answered before being released"),
        result = ready => result.unwrap(),
    }
    // A majority elsewhere drops the outstanding waiter, just as committed does.
    drop(slow);
    assert!(checks.read("b", || async { true }).await);
    let mut started_again = false;
    let mut queued = Box::pin(checks.read("a", || {
        started_again = true;
        async { true }
    }));
    assert!(futures_util::poll!(&mut queued).is_pending());
    drop(queued);
    assert!(!started_again);
    release.send(()).unwrap();
    done.await.unwrap();
    // A late yes cannot count for a different assignment.
    assert!(!checks.read("a", || async { false }).await);
}

#[tokio::test]
async fn a_silent_voter_times_out_without_a_vote_and_can_be_queried_again() {
    let checks = worker::Confirmations::default();
    let silent = checks.read("a", std::future::pending);
    assert!(!timeout(Duration::from_secs(10), silent).await.unwrap());
    assert!(checks.read("a", || async { true }).await);
}

fn manifest(n: usize) -> Result<Manifest> {
    let tmp = tempdir()?;
    let me = Device::open(&tmp.path().join("owner"))?.id().to_string();
    Ok(Manifest {
        key: Key {
            mission: "lab".into(),
            by: me.clone(),
            id: "job".into(),
        },
        digest: fingerprint(&"private argument"),
        voters: BTreeSet::new(),
        workers: BTreeSet::from([me.clone()]),
        readers: BTreeSet::new(),
        access: BTreeMap::from([(me, 1)]),
        priority: 1,
        created_ms: 1,
        count: n,
        requires_snapshot: false,
        max_parallel: 1,
        max_attempts: 2,
    })
}

fn assign(m: &Manifest, index: usize) -> Event {
    Event::Assign {
        index,
        device: m.key.by.clone(),
    }
}

fn observe(m: &Manifest, index: usize, n: usize, phase: Phase) -> Event {
    let mut outcome = Outcome::phase(phase);
    if phase == Phase::Succeeded {
        outcome.exit_code = Some(0);
    }
    Event::Observe {
        index,
        attempt: m.attempt(index, n),
        outcome,
    }
}

fn change(m: &Manifest, revision: u64, events: Vec<Event>) -> Change {
    Change::Update {
        key: m.key.clone(),
        revision,
        at_ms: revision as i64,
        events,
    }
}

#[test]
fn unknown_attempts_keep_their_slot_across_restart_and_cancellation() -> Result<()> {
    let root = tempdir()?;
    let m = manifest(2)?;
    let local = Local::open(root.path())?;
    assert!(local.write(&Change::Submit(m.clone()))?);
    assert!(!local.write(&Change::Submit(m.clone()))?);
    // An invalid event rejects the entire batch, including an earlier valid one.
    assert!(!local.write(&change(&m, 1, vec![assign(&m, 0), assign(&m, 1)]))?);
    let start = change(&m, 1, vec![assign(&m, 0)]);
    assert!(local.write(&start)?);
    assert!(!local.write(&start)?);
    let pending = Event::Pending {
        index: 0,
        attempt: m.attempt(0, 1),
        reason: Some(Wait::Unreachable),
    };
    assert!(local.write(&change(&m, 2, vec![pending]))?);
    drop(local);
    let local = Local::open(root.path())?;
    let read = || store::get(&local.db(), &m.key).unwrap().unwrap();
    let j = read();
    assert_eq!(j.summary()["waiting"], "unreachable");
    assert_eq!(j.summary()["attempts"], 1);
    assert_eq!(j.active().count(), 1);
    assert!(!local.write(&change(&m, 3, vec![assign(&m, 1)]))?);
    assert!(local.write(&change(&m, 3, vec![observe(&m, 0, 1, Phase::NeedsReview)]))?);
    assert!(!local.write(&change(&m, 4, vec![assign(&m, 0)]))?);
    assert!(local.write(&Change::Cancel {
        key: m.key.clone(),
        at_ms: 99
    })?);
    assert_eq!(read().summary()["cancelled"], 1);
    assert!(!read().terminal());
    assert!(local.write(&change(&m, 5, vec![observe(&m, 0, 1, Phase::Cancelled)]))?);
    assert_eq!(read().summary()["cancelled"], 2);
    assert!(read().terminal());
    assert!(!local.write(&change(&m, 6, vec![assign(&m, 1)]))?);
    local.fence(&m.attempt(0, 1))?;
    drop(local);
    let local = Local::open(root.path())?;
    assert!(local.fenced(&m.attempt(0, 1))?);
    assert!(!local.fenced(&m.attempt(0, 2))?);
    Ok(())
}

#[test]
fn only_failure_allows_a_retry_and_stale_reports_cannot_replace_it() -> Result<()> {
    let m = manifest(1)?;
    let mut j = Job::new(m.clone());
    let fail = |n| observe(&m, 0, n, Phase::Failed);
    assert!(j.apply(&change(&m, 1, vec![assign(&m, 0)]), 2));
    assert!(j.apply(&change(&m, 2, vec![fail(1)]), 3));
    assert_eq!(j.summary()["queued"], 1);
    assert!(j.apply(&change(&m, 3, vec![assign(&m, 0)]), 4));
    assert_eq!(j.last_turn, 4);
    assert_ne!(j.samples[0][0].attempt, j.samples[0][1].attempt);
    assert!(!j.apply(&change(&m, 4, vec![fail(1)]), 5));
    assert!(j.apply(&change(&m, 4, vec![fail(2)]), 6));
    assert!(j.terminal());
    assert_eq!(j.summary()["failed"], 1);
    assert_eq!(j.summary()["attempts"], 2);
    assert!(!j.apply(&change(&m, 5, vec![assign(&m, 0)]), 7));
    j.validate()?;
    j.samples[0][0].outcome = Outcome::phase(Phase::Cancelled);
    assert!(j.validate().is_err());
    Ok(())
}

#[tokio::test]
async fn raft_snapshot_restores_large_job_and_rejects_invalid_history_atomically() -> Result<()> {
    let dir = tempdir()?;
    let root = dir.path().canonicalize()?;
    let mut sender = Store::open(&root.join("sender.db"), "lab")?;
    let mut m = manifest(1024)?;
    m.voters.insert(m.key.by.clone());
    let entry = Entry {
        log_id: LogId::new(
            LeaderId {
                term: 1,
                node_id: Peer(m.key.by.clone()),
            },
            1,
        ),
        payload: EntryPayload::Normal(Command::Cluster(Box::new(Change::Submit(m.clone())))),
    };
    sender.append([entry.clone()], IOFlushed::noop()).await?;
    assert!(!store::has_jobs(&sender.db(), "lab")?);
    assert_eq!(
        sender
            .db()
            .pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))?,
        2
    );
    let mut machine = Machine(sender.clone(), Arc::default());
    machine.apply(stream::iter([Ok((entry, None))])).await?;
    let mut j = store::get(&sender.db(), &m.key)?.unwrap();
    for i in 0..1023 {
        let mut finished = observe(&m, i, 1, Phase::Succeeded);
        if let Event::Observe { outcome, .. } = &mut finished {
            outcome.artifacts.push(crate::Artifact {
                artifact_id: format!("file-{i}"),
                name: "result.txt".into(),
                size: 3,
                digest: fingerprint(&i),
            });
        }
        assert!(j.apply(
            &change(&m, j.revision, vec![assign(&m, i), finished]),
            i as u64 + 2
        ));
    }
    assert!(j.apply(&change(&m, j.revision, vec![assign(&m, 1023)]), 1025));
    assert!(j.apply(
        &Change::Cancel {
            key: m.key.clone(),
            at_ms: 99
        },
        1026
    ));
    store::restore(&sender.db(), std::slice::from_ref(&j))?;
    let snapshot = machine.build_snapshot().await?;
    assert!(snapshot.snapshot.len() > 256 * 1024);
    assert!(!std::str::from_utf8(&snapshot.snapshot)?.contains("private argument"));
    let path = root.join("receiver.db");
    let mut receiver = Machine(Store::open(&path, "lab")?, Arc::default());
    receiver
        .install_snapshot(&snapshot.meta, snapshot.snapshot.clone())
        .await?;
    let mut foreign = m.clone();
    foreign.key.mission = "other".into();
    let mut bad: Value = serde_json::from_slice(&snapshot.snapshot)?;
    // This is valid history by itself, but belongs to a different group.
    let other = Job::new(foreign);
    other.validate()?;
    bad["cluster_jobs"] = json!([other]);
    assert!(
        receiver
            .install_snapshot(&snapshot.meta, serde_json::to_vec(&bad)?)
            .await
            .is_err()
    );
    assert_eq!(store::get(&receiver.0.db(), &m.key)?.unwrap(), j);
    let mut bad: Value = serde_json::from_slice(&snapshot.snapshot)?;
    bad["cluster_jobs"][0]["samples"][3][0]["attempt"] = json!("forged");
    assert!(
        receiver
            .install_snapshot(&snapshot.meta, serde_json::to_vec(&bad)?)
            .await
            .is_err()
    );
    drop(receiver);
    assert!(Store::open(&path, "other").is_err());
    let reopened = Store::open(&path, "lab")?;
    assert_eq!(
        reopened
            .db()
            .pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))?,
        2
    );
    let restored = store::get(&reopened.db(), &m.key)?.unwrap();
    assert_eq!(restored, j);
    assert_eq!(restored.summary()["succeeded"], 1023);
    assert_eq!(restored.summary()["state"], "cancelling");
    assert_eq!(restored.active().count(), 1);
    assert!(!store::apply(&reopened.db(), &Change::Submit(m), 1027)?);
    Ok(())
}
