//! The OS receives a fixed message, never task names, paths, source or peer
//! data. The service and terminal share a bounded set of claimed event IDs.
use crate::local_state;
use anyhow::{Context, Result, ensure};
use clap::Subcommand;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, VecDeque},
    path::Path,
    process::Stdio,
    time::Duration,
};
use sundancer_beacon::{Device, now_ms};
use sundancer_runtime::{
    activity::follow::{self, Bookmark, Task},
    conversation::Conversation,
    matrix::{Runs, Settings},
    pipeline::Pipelines,
    project, review,
};
use tokio::{process::Command as Process, time::timeout};

const FILE: &str = "notifications.json";
const MAX_SEEN: usize = 1024;

#[derive(Subcommand)]
pub enum Command {
    /// Inspect settings and the last delivery outcome. No test message.
    Status,
    /// Notify on new events while the terminal or login service is running.
    Enable,
    /// Silence this workspace. Terminal alerts continue to work.
    Disable,
    /// Send one generic notification. Does not change the preference.
    Test,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Preferences {
    enabled: bool,
    seen: VecDeque<String>,
    last_attempt_ms: Option<i64>,
    last_success: Option<bool>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Kind {
    Complete,
    Review,
    Problem,
    Test,
}

impl Kind {
    fn text(self) -> &'static str {
        match self {
            Self::Complete => "Work completed. Open Sundancer to view results.",
            Self::Review => "A decision is waiting. Open Sundancer to review it.",
            Self::Problem => "Work needs attention. Open Sundancer to inspect it.",
            Self::Test => "Desktop notifications are available.",
        }
    }
}

pub(crate) struct Event(String, Kind);

impl Event {
    fn new(key: Value, state: &str) -> Self {
        let kind = match state {
            "succeeded" => Kind::Complete,
            "review" => Kind::Review,
            _ => Kind::Problem,
        };
        Self(
            project::digest(&serde_json::to_vec(&json!([key, state])).expect("JSON event")),
            kind,
        )
    }
    pub(crate) fn task(t: &Task, state: &str) -> Self {
        Self::new(
            json!(["task", t.device, t.revision, t.mission, t.id]),
            state,
        )
    }
}

fn local(dev: &Device) -> Result<Vec<Event>> {
    let mut events = Vec::new();
    for (m, id) in Conversation::pending_reviews(dev.home())? {
        events.push(Event::new(json!(["plan", m, id]), "review"));
    }
    for p in review::pending(dev)?.into_iter().take(64) {
        events.push(Event::new(json!(["script", p.peer, p.id]), "review"));
    }
    for p in project::pending(dev)?.into_iter().take(64) {
        events.push(Event::new(json!(["ci", p.controller, p.id]), "review"));
    }
    for (m, id, state) in Pipelines::open(dev.home())?.finished()? {
        events.push(Event::new(json!(["pipeline", m, id]), &state));
    }
    for (m, id, state) in Runs::for_display(dev.home())?.finished()? {
        events.push(Event::new(json!(["matrix", m, id]), &state));
    }
    Ok(events)
}

async fn followed(dev: &Device, entry: Bookmark) -> Option<Event> {
    match entry {
        Bookmark::Task(task) => {
            let receipt = task.status(dev, true).await.ok()?;
            (receipt["terminal"] == true)
                .then(|| Event::task(&task, receipt["state"].as_str().unwrap_or("unknown")))
        }
        Bookmark::Approval(id) => {
            let request = review::Delivery::load(dev, &id).ok()?;
            let config = Settings::for_run(dev, &id);
            let pending = request.check(dev, &config, false).await.ok()?;
            pending
                .is_empty()
                .then(|| Event::new(json!(["ready", id]), "review"))
        }
    }
}

fn edit<T>(home: &Path, f: impl FnOnce(&mut Preferences) -> Result<T>) -> Result<T> {
    local_state::change(home, FILE, "notifications.lock", f)
}

impl Preferences {
    fn claim(&mut self, events: Vec<Event>) -> Option<Kind> {
        if !self.enabled {
            return None;
        }
        let mut known: BTreeSet<_> = self.seen.iter().cloned().collect();
        let observed: BTreeSet<_> = events.iter().map(|e| e.0.as_str()).collect();
        let mut notice = None;
        for Event(id, kind) in &events {
            if known.insert(id.clone()) {
                self.seen.push_back(id.clone());
                notice = notice.max(Some(*kind));
            }
        }
        // A pending decision can remain visible for weeks. Prefer evicting
        // older, resolved items so a busy worker cannot make it ring again.
        if self.seen.len() > MAX_SEEN {
            let mut remove = self.seen.len() - MAX_SEEN;
            self.seen.retain(|id| {
                if remove > 0 && !observed.contains(id.as_str()) {
                    remove -= 1;
                    false
                } else {
                    true
                }
            });
            self.seen.drain(..remove);
        }
        notice
    }
}

fn process(kind: Kind) -> Process {
    #[cfg(target_os = "macos")]
    {
        let mut cmd = Process::new("/usr/bin/osascript");
        cmd.arg("-e").arg(format!(
            r#"display notification "{}" with title "Sundancer""#,
            kind.text()
        ));
        cmd
    }
    #[cfg(not(target_os = "macos"))]
    {
        let mut cmd = Process::new("/usr/bin/notify-send");
        cmd.args(["--app-name=Sundancer", "Sundancer", kind.text()]);
        cmd
    }
}

async fn deliver(home: &Path, kind: Kind) -> Result<()> {
    deliver_with(home, process(kind)).await
}

async fn deliver_with(home: &Path, mut command: Process) -> Result<()> {
    let result = timeout(
        Duration::from_secs(6),
        command
            .current_dir(home)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .status(),
    )
    .await;
    let success = matches!(result,Ok(Ok(status)) if status.success());
    edit(home, |p| {
        p.last_attempt_ms = Some(now_ms());
        p.last_success = Some(success);
        Ok(())
    })?;
    ensure!(
        success,
        "notification delivery failed, check your desktop session and notification permissions"
    );
    Ok(())
}

pub(crate) async fn poll(dev: &Device, extra: Vec<Event>, service: bool) -> Result<()> {
    if !local_state::load::<Preferences>(dev.home(), FILE)?.enabled {
        return Ok(());
    }
    let mut events = local(dev)?;
    events.extend(extra);
    if service {
        // Only user-bookmarked reads. A disconnected peer must not
        // monopolize the polling pass or remove a bookmark.
        let mut queue = follow::restore(dev)?.into_iter();
        let mut tasks = tokio::task::JoinSet::new();
        loop {
            for item in queue.by_ref().take(4 - tasks.len()) {
                let dev = dev.clone();
                tasks.spawn(async move {
                    timeout(Duration::from_secs(5), followed(&dev, item))
                        .await
                        .ok()
                        .flatten()
                });
            }
            let Some(result) = tasks.join_next().await else {
                break;
            };
            if let Ok(Some(event)) = result {
                events.push(event);
            }
        }
    }
    // Claim before delivery so two processes or a crash cannot ring twice.
    if let Some(kind) = edit(dev.home(), |p| Ok(p.claim(events)))? {
        deliver(dev.home(), kind).await?;
    }
    Ok(())
}

pub(crate) fn status(home: &Path) -> Result<Value> {
    let p: Preferences = local_state::load(home, FILE)?;
    Ok(
        json!({"enabled":p.enabled,"last_attempt_ms":p.last_attempt_ms,
        "last_success":p.last_success,"private":true}),
    )
}

impl Command {
    pub(crate) async fn execute(self, dev: &Device) -> Result<Value> {
        match self {
            Self::Status => {}
            Self::Enable => {
                let baseline = local(dev).context("could not read current alerts")?;
                edit(dev.home(), |p| {
                    if !p.enabled {
                        p.enabled = true;
                        p.claim(baseline);
                    }
                    Ok(())
                })?;
            }
            Self::Disable => edit(dev.home(), |p| {
                *p = Preferences::default();
                Ok(())
            })?,
            Self::Test => deliver(dev.home(), Kind::Test).await?,
        }
        status(dev.home())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn delivery_outcome_does_not_change_opt_in() -> Result<()> {
        let root = tempfile::tempdir()?;
        let home = root.path();
        for success in [true, false, true] {
            let command = Process::new(if success {
                "/usr/bin/true"
            } else {
                "/usr/bin/false"
            });
            assert_eq!(deliver_with(home, command).await.is_ok(), success);
            let value = status(home)?;
            assert_eq!(value["enabled"], false);
            assert_eq!(value["last_success"], success);
            assert!(value["last_attempt_ms"].is_number());
        }
        Ok(())
    }

    #[test]
    fn a_still_pending_decision_survives_history_eviction() {
        let mut p = Preferences {
            enabled: true,
            ..Default::default()
        };
        let review = || Event::new(json!(["pending"]), "review");
        assert_eq!(p.claim(vec![review()]), Some(Kind::Review));
        for n in 0..20 {
            let mut events = vec![review()];
            events.extend((0..64).map(|i| Event::new(json!([n, i]), "succeeded")));
            assert_eq!(p.claim(events), Some(Kind::Complete));
        }
        assert_eq!(p.seen.len(), MAX_SEEN);
        assert_eq!(p.claim(vec![review()]), None);
    }

    #[test]
    fn concurrent_consumers_claim_once_and_no_identifiers_reach_the_desktop() -> Result<()> {
        let root = tempfile::tempdir()?;
        let home = root.path();
        let events = || {
            vec![
                Event::new(json!(["private-project", "sensitive-session"]), "succeeded"),
                Event::new(json!(["local-only"]), "failed"),
            ]
        };
        assert!(edit(home, |p| Ok(p.claim(events())))?.is_none());
        edit(home, |p| {
            p.enabled = true;
            Ok(())
        })?;
        let results = std::thread::scope(|s| {
            let one = s.spawn(|| edit(home, |p| Ok(p.claim(events()))));
            let two = s.spawn(|| edit(home, |p| Ok(p.claim(events()))));
            [one.join().unwrap().unwrap(), two.join().unwrap().unwrap()]
        });
        assert_eq!(
            results.into_iter().flatten().collect::<Vec<_>>(),
            vec![Kind::Problem]
        );
        assert_eq!(edit(home, |p| Ok(p.claim(events())))?, None);
        let written = std::fs::read_to_string(home.join(FILE))?;
        let arguments = format!("{:?}", process(Kind::Problem).as_std());
        for private in ["private-project", "sensitive-session", "local-only"] {
            assert!(!written.contains(private) && !arguments.contains(private));
        }
        assert!(arguments.contains("Sundancer"));
        Ok(())
    }
}
