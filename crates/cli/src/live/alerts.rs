//! A local inbox projected from authoritative stores. Persist only read
//! markers for local events, never a copy of a worker's task history.
use super::{Fleet, Live, Sheet, direct, picker};
use anyhow::{Result, ensure};
use std::{
    collections::{BTreeSet, VecDeque},
    fs,
    path::Path,
    time::{Duration, Instant},
};
use sundancer_beacon::Device;
use sundancer_runtime::{
    activity::follow::{Bookmark, MAX_TASKS, Task},
    conversation::Conversation,
    matrix::Runs,
    pipeline::Pipelines,
    review::Pending,
};
use tempfile::NamedTempFile;

const FILE: &str = "terminal-alerts.json";

#[derive(Clone, Debug, PartialEq, Eq)]
enum Kind {
    Pipeline,
    Run,
    Plan,
    Script,
    Ci,
    Direct(Task),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Alert {
    kind: Kind,
    mission: String,
    id: String,
    state: String,
}

impl Alert {
    fn key(&self) -> String {
        format!(
            "{:?}/{}/{}/{}",
            self.kind, self.mission, self.id, self.state
        )
    }
    fn item(&self, fleet: &Fleet) -> (String, picker::Action) {
        use picker::Action;
        let id = &self.id;
        let mission = &self.mission;
        match &self.kind {
            Kind::Run => (ui_format!("Run {id}", id = id,), Action::Run(id.clone())),
            Kind::Pipeline => (
                ui_format!("Pipeline {id}", id = id,),
                Action::Pipeline(id.clone()),
            ),
            Kind::Plan => (
                ui_format!("Plan {id}", id = id,),
                Action::ReviewPlan(mission.clone(), id.clone()),
            ),
            Kind::Script => (
                ui_format!("Script {id}", id = id,),
                Action::ReviewScript(id.clone()),
            ),
            Kind::Ci => (format!("CI   {id}"), Action::CiReview(id.clone())),
            Kind::Direct(t) => (
                format!("@{} / {id}", fleet.label(&t.device)),
                Action::Task(direct::Request::status(&t.device, mission, id)),
            ),
        }
    }
}

#[derive(Default)]
pub(super) struct Feed {
    seen: BTreeSet<String>,
    local: Vec<Alert>,
    background: VecDeque<direct::Activity>,
    direct: VecDeque<Alert>,
    away: BTreeSet<String>,
    last: Option<Instant>,
}

fn read(home: &Path) -> Option<BTreeSet<String>> {
    let p = home.join(FILE);
    let meta = p.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > 256 * 1024 {
        return None;
    }
    serde_json::from_slice(&fs::read(p).ok()?).ok()
}

impl Feed {
    fn save(&mut self, home: &Path) -> Result<()> {
        let p = home.join(FILE);
        ensure!(
            p.symlink_metadata().is_err() || p.symlink_metadata()?.is_file(),
            ui_text!("expected a regular notification file")
        );
        let mut file = NamedTempFile::new_in(home)?;
        serde_json::to_writer(&mut file, &self.seen)?;
        file.persist(p)?;
        Ok(())
    }

    pub(super) fn tick(
        &mut self,
        dev: &Device,
        inbox: &[Pending],
        current: Option<&mut direct::Activity>,
        force: bool,
    ) -> Result<()> {
        let roster = dev.roster()?;
        let owner = dev.id().to_string();
        if let Some(task) = current
            && task.key.in_roster(&owner, &roster)
            && task.refresh(dev)
        {
            self.finished(task);
        }
        for _ in 0..self.background.len() {
            let mut task = self.background.pop_front().expect("watch count");
            if !task.key.in_roster(&owner, &roster) {
                let _ = Bookmark::Task(task.key.clone()).forget(dev);
                continue;
            }
            if task.refresh(dev) {
                self.finished(&task);
            } else if task.active() {
                self.background.push_back(task);
            }
        }
        if !force
            && self
                .last
                .is_some_and(|at| at.elapsed() < Duration::from_secs(2))
        {
            return Ok(());
        }
        self.direct
            .retain(|a| matches!(&a.kind,Kind::Direct(t) if t.in_roster(&owner, &roster)));
        let mut cards = vec![];
        for (mission, id) in Conversation::pending_reviews(dev.home())? {
            cards.push(Alert {
                kind: Kind::Plan,
                mission,
                id,
                state: "awaiting approval".into(),
            });
        }
        for r in inbox.iter().take(64) {
            cards.push(Alert {
                kind: Kind::Script,
                mission: r.mission.clone(),
                id: r.id.clone(),
                state: "script review".into(),
            });
        }
        for offer in sundancer_runtime::project::pending(dev)?
            .into_iter()
            .take(64)
        {
            cards.push(Alert {
                kind: Kind::Ci,
                mission: offer.policy.mission,
                id: offer.id,
                state: "awaiting approval".into(),
            });
        }
        for (mission, id, state) in Pipelines::open(dev.home())?.finished()? {
            cards.push(Alert {
                kind: Kind::Pipeline,
                mission,
                id,
                state,
            });
        }
        for (mission, id, state) in Runs::for_display(dev.home())?.finished()? {
            cards.push(Alert {
                kind: Kind::Run,
                mission,
                id,
                state,
            });
        }
        let first = self.last.is_none();
        let saved = read(dev.home());
        let initial = first && saved.is_none();
        let mut seen = saved.unwrap_or_else(|| self.seen.clone());
        if initial {
            for a in &cards {
                if matches!(a.kind, Kind::Run | Kind::Pipeline) {
                    seen.insert(a.key());
                }
            }
        }
        if first && !initial {
            self.away = cards
                .iter()
                .map(Alert::key)
                .filter(|k| !seen.contains(k))
                .collect();
        }
        self.seen = seen;
        self.local = cards;
        self.last = Some(Instant::now());
        if initial {
            // A damaged preference file must not prevent opening the terminal.
            let _ = self.save(dev.home());
        }
        Ok(())
    }
    pub(super) fn watch(&mut self, task: direct::Activity) {
        if task.active() {
            self.background.retain(|item| item.key != task.key);
            if self.background.len() >= MAX_TASKS - 1 {
                self.background.pop_front();
            }
            self.background.push_back(task);
        }
    }
    pub(super) fn stop(&mut self, dev: &Device) {
        for task in self.background.drain(..) {
            let _ = Bookmark::Task(task.key).forget(dev);
        }
    }

    pub(super) fn unwatch(&mut self, key: &Task) {
        self.background.retain(|item| &item.key != key);
        self.direct
            .retain(|a| !matches!(&a.kind,Kind::Direct(t) if t==key));
    }

    pub(super) fn following(&self) -> impl Iterator<Item = &direct::Activity> {
        self.background.iter()
    }

    pub(super) fn reviews(
        &self,
        fleet: &Fleet,
    ) -> impl Iterator<Item = (String, String, picker::Action)> {
        self.local
            .iter()
            .filter(|a| matches!(a.kind, Kind::Plan | Kind::Script | Kind::Ci))
            .map(|a| {
                let (label, action) = a.item(fleet);
                (label, a.mission.clone(), action)
            })
    }
    pub(super) fn ci_requests(&self) -> impl Iterator<Item = (&str, &str)> {
        self.local
            .iter()
            .filter(|a| a.kind == Kind::Ci)
            .map(|a| (a.id.as_str(), a.mission.as_str()))
    }

    pub(super) fn plans(&self, mission: &str) -> impl Iterator<Item = &str> {
        self.local
            .iter()
            .filter(move |a| a.kind == Kind::Plan && a.mission == mission)
            .map(|a| a.id.as_str())
    }

    pub(super) fn finished_tasks(&self) -> impl Iterator<Item = &Task> {
        self.direct.iter().filter_map(|a| match &a.kind {
            Kind::Direct(task) => Some(task),
            _ => None,
        })
    }
    pub(super) fn desktop(&self) -> Vec<crate::notifications::Event> {
        self.direct
            .iter()
            .filter_map(|a| match &a.kind {
                Kind::Direct(t) => Some(crate::notifications::Event::task(t, &a.state)),
                _ => None,
            })
            .collect()
    }

    fn finished(&mut self, task: &direct::Activity) {
        let entry = Alert {
            kind: Kind::Direct(task.key.clone()),
            mission: task.field("mission").into(),
            id: task.field("task").into(),
            state: task.field("state").into(),
        };
        if !self.direct.contains(&entry) {
            if task.restored {
                self.away.insert(entry.key());
            }
            self.direct.push_front(entry);
            self.direct.truncate(32);
        }
    }
    fn unread(&self) -> impl Iterator<Item = &Alert> {
        self.direct
            .iter()
            .chain(self.local.iter().filter(|a| !self.seen.contains(&a.key())))
    }
    pub(super) fn notice(&self) -> Option<String> {
        let mut items = self.unread();
        let a = items.next()?;
        let n = items.count();
        let prefix = if self.away.contains(&a.key()) {
            ui_text!("While away")
        } else {
            ui_text!("Update")
        };
        let suffix = if n > 0 {
            format!("  +{n}")
        } else {
            String::new()
        };
        Some(format!(
            "{prefix}   ·   {}   ·   {}{suffix}",
            a.mission,
            super::language::state(&a.state)
        ))
    }
    pub(super) fn active(&self) -> bool {
        !self.background.is_empty()
    }
}

impl Live {
    pub(super) fn show_alerts(&mut self) -> Result<()> {
        let inbox = sundancer_runtime::review::pending(&self.dev)?;
        // An explicit refresh should include the decision just made elsewhere.
        self.alerts
            .tick(&self.dev, &inbox, self.direct.as_mut(), true)?;
        let feed = &mut self.alerts;
        let mut menu = picker::Picker::new(ui_text!("Notifications"));
        if feed.local.is_empty() && feed.direct.is_empty() {
            self.page(
                ui_text!("Notifications"),
                vec![ui_text!("No updates yet.").into()],
            );
            return Ok(());
        }
        for a in feed
            .unread()
            .chain(feed.local.iter().filter(|a| feed.seen.contains(&a.key())))
        {
            let (detail, action) = a.item(&self.fleet);
            let label = if feed.seen.contains(&a.key()) {
                a.mission.clone()
            } else {
                format!("● {}", a.mission)
            };
            menu.add(label, detail, super::language::state(&a.state), action);
        }
        feed.seen = feed.local.iter().map(Alert::key).collect();
        feed.away.clear();
        for a in feed.direct.drain(..) {
            if let Kind::Direct(t) = a.kind {
                let _ = Bookmark::Task(t).forget(&self.dev);
            }
        }
        if feed.save(self.dev.home()).is_err() {
            self.note(ui_text!(
                "Could not save read status. Notifications may reappear."
            ));
        }
        self.sheet = Some(Sheet::Picker(menu));
        Ok(())
    }
}
