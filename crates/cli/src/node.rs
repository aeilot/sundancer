//! Manage only the default background worker launched by this workspace.
//! No signal is sent to a PID. Ignition owns cancellation and process cleanup.
use crate::controller;
use anyhow::{Result, bail, ensure};
use serde::Serialize;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use sundancer_beacon::{Device, now_ms};
use sundancer_ignition::{Job, Spec, Store};
use sundancer_runtime::{Ledger, control};

#[derive(Debug, Serialize, PartialEq)]
pub(crate) struct Status {
    pub endpoint: String,
    pub state: &'static str,
    pub version: Option<String>,
    pub cli_version: &'static str,
    pub nearby_pairing: bool,
    pub job: Option<String>,
}

impl Status {
    pub fn check_managed(&self) -> Result<()> {
        ensure!(
            self.state != "unresponsive",
            ui_text!(
                "worker not responding. Check sundancer node status and job logs. No process was stopped",
                "工作节点没有响应。请查看 sundancer node status 和作业日志。未停止任何进程"
            )
        );
        ensure!(
            self.state == "stopped" || self.job.is_some(),
            ui_text!(
                "worker is in the foreground or managed elsewhere. Stop it in its own terminal after work finishes. No process was stopped",
                "工作节点正在前台或由其他程序管理。请等待任务完成，在原终端停止它。未停止任何进程"
            )
        );
        Ok(())
    }
}

async fn probe(dev: &Device) -> Option<Value> {
    let check = async {
        let v = match control::local(dev.home(), "worker.status", json!({})).await {
            Ok(v) => v,
            Err(_) => control::local(dev.home(), "node.capabilities", json!({}))
                .await
                .ok()?,
        };
        (v["endpoint"] == dev.id().to_string()).then_some(v)
    };
    tokio::time::timeout(Duration::from_secs(3), check)
        .await
        .ok()
        .flatten()
}

// Older versions don't report a PID on the private control channel.
// A default worker can start on loopback with mDNS unavailable. Its receipt
// must describe this device, but mDNS availability is not proof of ownership.
fn legacy_receipt_matches(bytes: &[u8], endpoint: &str) -> bool {
    let Ok(receipt) = serde_json::from_slice::<Value>(bytes) else {
        return false;
    };
    receipt["endpoint"] == endpoint
        && receipt["mdns"].is_boolean()
        && receipt["addresses"].is_array()
}

fn managed(dev: &Device, store: &Store, job: &Job, info: &Value) -> Result<bool> {
    if !job.active()
        || job.pid.is_none()
        || !job
            .id
            .strip_prefix("node-")
            .is_some_and(|t| t.parse::<u64>().is_ok())
    {
        return Ok(false);
    }
    if let Some(pid) = info["pid"].as_u64() {
        if job.pid.map(u64::from) != Some(pid) {
            return Ok(false);
        }
    } else {
        let mut out = vec![];
        store.log_tail(&job.id, false, Some(16384), &mut out)?;
        if !legacy_receipt_matches(&out, &dev.id().to_string()) {
            return Ok(false);
        }
    }
    for binary in [Some(std::env::current_exe()?), job.executable()]
        .into_iter()
        .flatten()
    {
        let spec = Spec::new(
            Some(job.id.clone()),
            vec![binary.into_os_string(), "node".into(), "serve".into()],
            None,
        )?
        .with_cwd(Some(dev.home().canonicalize()?))?;
        if spec.matches_job(job)? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) async fn status(dev: &Device) -> Result<Status> {
    let mut s = Status {
        endpoint: dev.id().to_string(),
        state: "stopped",
        version: None,
        cli_version: env!("CARGO_PKG_VERSION"),
        nearby_pairing: false,
        job: None,
    };
    let Some(info) = probe(dev).await else {
        if dev.listener_active()? {
            s.state = "unresponsive";
        }
        return Ok(s);
    };
    s.state = "running";
    s.version = info["version"].as_str().map(String::from);
    s.nearby_pairing = info["nearby_pairing"] == true;
    let store = Store::open(dev.home())?;
    for job in store.list()? {
        if managed(dev, &store, &job, &info)? {
            ensure!(
                s.job.is_none(),
                ui_text!(
                    "more than one worker matched. Check job list",
                    "匹配到多个工作节点。请查看 job list"
                )
            );
            s.job = Some(job.id);
        }
    }
    Ok(s)
}

pub(crate) struct Serving {
    pub message: String,
    pub nearby: bool,
}

fn stop(dev: &Device, id: &str) -> Result<()> {
    let store = Store::open(dev.home())?;
    Ledger::open(dev.home())?.restart_idle_worker(&store, || {
        ensure!(
            store.cancel(id)?.active(),
            ui_text!("the worker already exited", "工作节点已退出")
        );
        let deadline = Instant::now() + Duration::from_secs(6);
        while store.status(id)?.active() || dev.listener_active()? {
            ensure!(
                Instant::now() < deadline,
                ui_text!(
                    "shutdown is still pending. Check sundancer node status",
                    "正在关闭。请查看 sundancer node status"
                )
            );
            std::thread::sleep(Duration::from_millis(60));
        }
        Ok(())
    })
}

async fn launch(dev: &Device) -> Result<Serving> {
    let store = Store::open(dev.home())?;
    let job = controller::spawn(
        dev.home(),
        &store,
        format!("node-{}", now_ms()),
        vec!["node".into(), "serve".into()],
    )?;
    for _ in 0..75 {
        if let Some(info) = probe(dev).await
            && info["pid"].as_u64() == store.status(&job.id)?.pid.map(u64::from)
            && info["pid"].is_number()
        {
            return Ok(Serving {
                message: ui_format!(
                    "Serving as {}  ·  job {}",
                    "正在提供服务，设备 {}  ·  作业 {}",
                    &dev.id().to_string()[..8],
                    job.id
                ),
                nearby: info["nearby_pairing"] == true,
            });
        }
        if !store.status(&job.id)?.active() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(80)).await;
    }
    bail!("Check sundancer job logs {} --stderr", job.id)
}

pub(crate) async fn ensure_running(dev: &Device) -> Result<Serving> {
    let _guard = dev.lifecycle_lease()?;
    if let Some(v) = probe(dev).await {
        let nearby = v["nearby_pairing"] == true;
        let message = if nearby {
            ui_text!("This device is already serving.", "本机工作节点已启动。")
        } else {
            ui_text!(
                "This device is already serving. Use /restart to upgrade its worker for nearby pairing.",
                "本机工作节点已运行。可用 /restart 升级工作节点以支持附近配对。"
            )
        };
        return Ok(Serving {
            message: message.into(),
            nearby,
        });
    }
    ensure!(
        !dev.listener_active()?,
        ui_text!(
            "a worker holds this workspace. Check sundancer node status",
            "工作区已被一个工作节点占用。请查看 sundancer node status"
        )
    );
    launch(dev).await
}

pub(crate) async fn restart(dev: &Device, reviewed: Option<&Status>) -> Result<Status> {
    let _guard = dev.lifecycle_lease()?;
    let old = status(dev).await?;
    ensure!(
        reviewed.is_none_or(|expected| expected == &old),
        ui_text!(
            "worker changed. Review /restart again",
            "工作节点已变化，请重新审阅 /restart"
        )
    );
    old.check_managed()?;
    if let Some(job) = old.job {
        stop(dev, &job)?;
    }
    launch(dev).await?;
    let running = status(dev).await?;
    ensure!(
        running.job.is_some() && running.version.as_deref() == Some(env!("CARGO_PKG_VERSION")),
        ui_text!(
            "could not confirm the new worker. Check sundancer node status",
            "无法确认新工作节点。请查看 sundancer node status"
        )
    );
    Ok(running)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_worker_identity_is_independent_of_discovery() {
        for mdns in [false, true] {
            let receipt = json!({
                "endpoint": "owner",
                "addresses": ["127.0.0.1:39123"],
                "mdns": mdns,
            });
            let bytes = serde_json::to_vec(&receipt).unwrap();
            assert!(legacy_receipt_matches(&bytes, "owner"));
            assert!(!legacy_receipt_matches(&bytes, "other"));
        }
        for value in [
            json!({ "endpoint": "owner" }),
            json!({ "endpoint": "owner", "addresses": [], "mdns": "true" }),
            json!({ "endpoint": "owner", "addresses": "invalid", "mdns": true }),
        ] {
            assert!(!legacy_receipt_matches(
                &serde_json::to_vec(&value).unwrap(),
                "owner"
            ));
        }
        assert!(!legacy_receipt_matches(b"partial", "owner"));
    }
}
