//! Read-only monitoring must not occupy or cancel the foreground request.
//! A completed review waits behind open panels and the operator's draft.
use super::{Answer, Fleet, Live, Sheet, direct, language, share};
use anyhow::{Result, ensure};
use std::{
    collections::VecDeque,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use sundancer_beacon::Device;
use sundancer_runtime::{
    activity::follow::{self, Bookmark, Disconnected},
    review::Delivery,
};

const INTERVAL: Duration = Duration::from_secs(2);

struct Review {
    id: String,
    next: Instant,
    failures: u8,
    result: Option<Result<Answer>>,
}

#[derive(Default)]
pub(super) struct Approvals {
    queue: VecDeque<Review>,
    flight: Option<(String, mpsc::Receiver<Result<Answer>>)>,
}

impl Approvals {
    pub(super) fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    pub(super) fn add(&mut self, id: String, restored: bool) {
        self.remove(&id);
        let delay = if restored { Duration::ZERO } else { INTERVAL };
        self.queue.push_back(Review {
            id,
            next: Instant::now() + delay,
            failures: 0,
            result: None,
        });
        if self.queue.len() > follow::MAX_REVIEWS {
            let oldest = self.queue[0].id.clone();
            self.remove(&oldest);
        }
    }

    pub(super) fn remove(&mut self, id: &str) {
        self.queue.retain(|q| q.id != id);
        if self.flight.as_ref().is_some_and(|(active, _)| active == id) {
            self.flight = None;
        }
    }

    pub(super) fn stop(&mut self, dev: &Device) -> bool {
        let active = !self.is_empty();
        self.flight = None;
        for r in self.queue.drain(..) {
            let _ = Bookmark::Approval(r.id).forget(dev);
        }
        active
    }

    fn start(&mut self, dev: &Device, fleet: &Fleet) {
        if self.flight.is_some() {
            return;
        }
        let now = Instant::now();
        let Some(item) = self
            .queue
            .iter()
            .filter(|q| q.result.is_none() && q.next <= now)
            .min_by_key(|q| q.next)
        else {
            return;
        };
        let id = item.id.clone();
        let dev = dev.clone();
        let fleet = fleet.clone();
        let locale = language::current();
        let (tx, rx) = mpsc::channel();
        self.flight = Some((id.clone(), rx));
        thread::spawn(move || {
            language::set(locale);
            let check = || -> Result<Answer> {
                let delivery = Delivery::load(&dev, &id)?;
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()?;
                rt.block_on(async {
                    tokio::time::timeout(
                        Duration::from_secs(30),
                        share::check(&dev, &fleet, delivery, false),
                    )
                    .await
                    .map_err(|e| anyhow::Error::new(e).context(Disconnected))?
                })
            };
            let _ = tx.send(check());
        });
    }

    pub(super) fn poll(&mut self, dev: &Device, fleet: &Fleet) {
        if let Some((id, rx)) = &self.flight {
            let result = match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    Err(anyhow::anyhow!(ui_text!("background request stopped")))
                }
                Ok(result) => result,
            };
            if let Some(item) = self.queue.iter_mut().find(|q| &q.id == id) {
                match result {
                    Ok(Answer::Waiting(..)) => {
                        item.failures = 0;
                        item.next = Instant::now() + INTERVAL;
                    }
                    Err(err) if err.is::<Disconnected>() => {
                        let delay =
                            (INTERVAL * (1 << item.failures.min(4))).min(Duration::from_secs(30));
                        item.next = Instant::now() + delay;
                        item.failures = item.failures.saturating_add(1);
                    }
                    ready => item.result = Some(ready),
                }
            }
            self.flight = None;
        }
        self.start(dev, fleet);
    }

    pub(super) fn ready(&mut self, dev: &Device) -> Option<Result<Answer>> {
        let i = self.queue.iter().position(|v| v.result.is_some())?;
        let item = self.queue.remove(i)?;
        let _ = Bookmark::Approval(item.id).forget(dev);
        item.result
    }

    #[cfg(test)]
    pub(super) fn inject(&mut self, id: &str, rx: mpsc::Receiver<Result<Answer>>) {
        self.add(id.to_owned(), false);
        self.flight = Some((id.to_owned(), rx));
    }
}

impl Live {
    pub(super) fn restore_tracking(&mut self) {
        let Ok(entries) = follow::restore(&self.dev) else {
            self.note(ui_text!("Tracking is only available in this session."));
            return;
        };
        for entry in entries {
            match entry {
                Bookmark::Approval(id) => self.waiting.add(id, true),
                Bookmark::Task(key) => {
                    let task = direct::Activity::restore(&self.dev, key);
                    if self.direct.is_none() {
                        self.direct = Some(task);
                    } else {
                        self.alerts.watch(task);
                    }
                }
            }
        }
    }

    pub(super) fn tracking(&mut self, args: &str) -> Result<()> {
        ensure!(matches!(args, "" | "off"), "/tracking [off]");
        if args == "off" {
            self.waiting.stop(&self.dev);
            self.alerts.stop(&self.dev);
            if let Some(task) = self.direct.as_ref()
                && task.active()
            {
                let _ = Bookmark::Task(task.key.clone()).forget(&self.dev);
                self.direct = None;
                if matches!(self.sheet, Some(Sheet::Task)) {
                    self.sheet = None;
                }
            }
            self.note(ui_text!("Tracking stopped. Running work continues."));
            return Ok(());
        }
        let mut rows = vec![
            ui_text!("Status checks only. /tracking off stops following without cancelling work.")
                .into(),
        ];
        for task in self
            .direct
            .iter()
            .chain(self.alerts.following())
            .filter(|t| t.active())
        {
            rows.push(format!(
                "/tasks @{} {} {}   ·   {}",
                self.fleet.label(task.field("device")),
                task.field("mission"),
                task.field("task"),
                task.state()
            ));
        }
        for review in &self.waiting.queue {
            let status = if review.result.is_some() {
                ui_text!("Needs review").to_owned()
            } else if review.failures > 0 {
                ui_format!(
                    "Reconnecting in {}s",
                    review
                        .next
                        .saturating_duration_since(Instant::now())
                        .as_secs()
                )
            } else {
                ui_text!("Awaiting approval").to_owned()
            };
            rows.push(format!("{}   ·   {}   /sent", review.id, status));
        }
        if rows.len() == 1 {
            rows.push(ui_text!("No active checks.").into());
        }
        self.page(ui_text!("Tracking"), rows);
        Ok(())
    }
}
