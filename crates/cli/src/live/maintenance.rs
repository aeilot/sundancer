//! The interactive thread only receives summaries. A restart, a notification
//! helper or an update check must not block editing or replace a review.
use super::{Answer, Live, Work, language};
use crate::{notifications, recovery, update};
use anyhow::{Result, ensure};
use serde_json::Value;
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use sundancer_beacon::Device;

pub(super) enum Action {
    Recovery(recovery::Command),
    Notices(notifications::Command),
    Update(bool),
    Service,
}

impl Action {
    pub(super) async fn run(self, dev: &Device) -> Result<Answer> {
        let state = |v: &Value| {
            if v["enabled"] == true {
                ui_text!("Enabled")
            } else {
                ui_text!("Disabled")
            }
        };
        let (title, rows) = match self {
            Self::Service => {
                let info = crate::service::status(dev)?;
                let running = if info["running"] == true {
                    ui_text!("running")
                } else {
                    ui_text!("stopped")
                };
                let manager = info["manager"].as_str().unwrap_or_default();
                let definition = language::state(info["definition"].as_str().unwrap_or_default());
                let rows = vec![
                    format!("{manager}   ·   {definition}   ·   {running}"),
                    info["path"].as_str().unwrap_or_default().into(),
                    ui_text!("Open the default worker at login. Existing custom workers stay under manual control.").into(),
                    "sundancer service install --dry-run".into(),
                    "sundancer service install".into(),
                    "sundancer service uninstall".into(),
                ];
                (ui_text!("Login service"), rows)
            }
            Self::Recovery(cmd) => {
                let info = cmd.execute(dev)?;
                let mut rows = vec![
                    format!("{}   ·   /recovery on | off", state(&info)),
                    ui_text!("Resume interrupted script controllers. Paused runs and model calls need your review.").into(),
                    String::new(),
                ];
                for row in info["controllers"].as_array().into_iter().flatten() {
                    let command = if row["kind"] == "pipeline" {
                        "/pipeline"
                    } else {
                        "/watch"
                    };
                    rows.push(format!(
                        "{}   ·   {command} {}   ·   {}",
                        row["mission"].as_str().unwrap_or_default(),
                        row["id"].as_str().unwrap_or_default(),
                        language::state(row["state"].as_str().unwrap_or_default())
                    ));
                }
                if rows.len() == 3 {
                    rows.push(ui_text!("No tracked controllers.").into());
                }
                (ui_text!("Controller recovery"), rows)
            }
            Self::Notices(cmd) => {
                let info = cmd.execute(dev).await?;
                let mut rows = vec![
                    format!("{}   ·   /notifications on | off", state(&info)),
                    ui_text!("Only generic approval and result notices appear on your desktop.")
                        .into(),
                ];
                if info["last_success"] == false {
                    rows.push(
                        ui_text!("Notification delivery failed. Check desktop permissions.").into(),
                    );
                }
                (ui_text!("Desktop notifications"), rows)
            }
            Self::Update(check) => {
                let info = update::report(check).await?;
                let mut rows = vec![format!(
                    "Sundancer {}   ·   {}",
                    env!("CARGO_PKG_VERSION"),
                    info["channel"].as_str().unwrap_or_default()
                )];
                if let Some(latest) = info["latest"].as_str() {
                    rows.push(format!(
                        "GitHub   {latest}   ·   {}",
                        language::state(info["state"].as_str().unwrap_or_default())
                    ));
                } else {
                    rows.push("/update check   ·   GitHub".into());
                }
                rows.extend([
                    String::new(),
                    ui_text!("Finish active tasks and stop services before upgrading.").into(),
                    info["guidance"].as_str().unwrap_or_default().into(),
                ]);
                (ui_text!("Check for updates"), rows)
            }
        };
        Ok(Answer::Page(title.into(), rows))
    }
}

#[derive(Default)]
pub(super) struct Pulse {
    last: Option<Instant>,
    result: Option<mpsc::Receiver<Result<usize>>>,
    failed: bool,
}

impl Live {
    pub(super) fn maintenance(&mut self, cmd: &str, args: &str) -> Result<()> {
        let action = match cmd {
            "/service" => {
                ensure!(args.is_empty(), "/service");
                Action::Service
            }
            "/update" => {
                ensure!(matches!(args, "" | "check"), "/update [check]");
                Action::Update(args == "check")
            }
            "/notifications" => Action::Notices(match args {
                "" => notifications::Command::Status,
                "on" => notifications::Command::Enable,
                "off" => notifications::Command::Disable,
                _ => anyhow::bail!("/notifications [on|off]"),
            }),
            _ => Action::Recovery(match args {
                "" => recovery::Command::Status,
                "on" => recovery::Command::Enable,
                "off" => recovery::Command::Disable,
                _ => anyhow::bail!("/recovery [on|off]"),
            }),
        };
        self.dispatch(Work::Maintenance(action))
    }

    pub(super) fn background(&mut self) -> bool {
        if let Some(rx) = &self.pulse.result {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(mpsc::TryRecvError::Disconnected) => {
                    Err(anyhow::anyhow!("background worker stopped"))
                }
            };
            self.pulse.result = None;
            let was_failed = std::mem::replace(&mut self.pulse.failed, result.is_err());
            if self.idle() {
                match result {
                    Ok(n) if n > 0 => {
                        self.note(ui_format!("Restored {} controllers   ·   /recovery", n));
                        return true;
                    }
                    Err(_) if !was_failed => {
                        self.note(ui_text!(
                            "Background check failed. See /recovery and /notifications."
                        ));
                        return true;
                    }
                    _ => {}
                }
            }
        }
        if self
            .pulse
            .last
            .is_some_and(|last| last.elapsed() < Duration::from_secs(12))
        {
            return false;
        }
        self.pulse.last = Some(Instant::now());
        let extra = self.alerts.desktop();
        let dev = self.dev.clone();
        let (tx, rx) = mpsc::channel();
        self.pulse.result = Some(rx);
        thread::spawn(move || {
            let run = || -> Result<usize> {
                let report = recovery::sweep(&dev, true)?;
                let n = report["controllers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|r| r["state"] == "restarted")
                    .count();
                if notifications::status(dev.home())?["enabled"] == true {
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()?
                        .block_on(notifications::poll(&dev, extra, false))?;
                }
                Ok(n)
            };
            let _ = tx.send(run());
        });
        false
    }
}
