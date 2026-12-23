//! The TUI uses the same command and review tokens as project CI. A click
//! can open a project or preview a request. Only a reviewed confirmation
//! dispatches a job or grants access.
use super::{
    Answer, Live, Sheet, Work, language,
    picker::{Action, Picker},
    render::clean,
};
use crate::project::{interactive::Request, registry};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::path::Path;
use sundancer_beacon::Device;
use sundancer_runtime::{conversation::Workspace, project, valid_id};

pub(super) struct Operation {
    workspace: Workspace,
    request: Request,
    token: Option<String>,
}

impl Operation {
    pub(super) fn commits(&self) -> bool {
        self.token.is_some()
    }

    pub(super) async fn run(mut self: Box<Self>, dev: &Device, root: &Path) -> Result<Answer> {
        ensure!(
            self.workspace.path() == root,
            "project changed, review CI again"
        );
        let v = self
            .request
            .execute(dev, &self.workspace, self.token.clone())
            .await?;
        let lines = rows(&v);
        let title = match &self.request {
            Request::Start { .. } if v["state"] == "preview" => {
                if v["action"] == "resume" {
                    ui_text!("Continue this saved CI request with its original files?")
                } else {
                    ui_text!("Share the listed files, approve local tests and request one run?")
                }
            }
            Request::Review { approve: true, .. } if self.token.is_none() => {
                ui_text!("Allow these CI tests on this device?")
            }
            Request::Decline(_) if self.token.is_none() => ui_text!("Decline this CI request?"),
            _ => return Ok(Answer::Page(ui_text!("Project CI").into(), lines)),
        };
        self.token = Some(
            v["confirmation"]
                .as_str()
                .context("missing CI review token")?
                .into(),
        );
        Ok(Answer::Confirm(title.into(), lines, Work::Ci(self)))
    }
}

fn rows(v: &Value) -> Vec<String> {
    let field = |key: &str| v[key].as_str().unwrap_or_default();
    let mut lines = vec![format!(
        "CI   ·   {}   {}",
        language::state(field("state")),
        language::state(field("action"))
    )];
    for k in [
        "id",
        "pipeline",
        "controller",
        "worker",
        "expires_ms",
        "snapshot",
    ] {
        if let Some(value) = v.get(k).filter(|x| !x.is_null()) {
            let text = value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_owned);
            lines.push(format!("{k}   {text}"));
        }
    }
    if let Some(p) = v.get("policy") {
        lines.extend([
            ui_text!("Native process with your file and network permissions. No OS sandbox.")
                .into(),
            format!("{}   ·   /bin/sh ci.sh   {}", p["mission"], v["argv"]),
            ui_format!(
                "{} runs   ·   timeout {}s   ·   grant {}s",
                p["max_runs"],
                p["timeout_secs"],
                p["ttl_secs"]
            ),
            ui_format!("Outputs   {}", p["outputs"]),
            format!("snapshot   {}", p["snapshot"]),
        ]);
        if let Some(lock) = v["dependency_lock_sha256"].as_str() {
            lines.push(format!(
                "Python   {}   ·   uv.lock {lock}",
                p["dependencies"]
            ));
            if p["dependencies"]["offline"] == false {
                lines.push(ui_text!("uv can download packages on this worker.").into());
            }
        }
        for key in ["checks", "min_passed", "parallelism"] {
            if !v[key].is_null() {
                lines.push(format!("{key}   {}", v[key]));
            }
        }
        for target in v["targets"].as_array().into_iter().flatten() {
            lines.push(format!(
                "{}   {}   #{}",
                target["alias"].as_str().unwrap_or_default(),
                target["device"].as_str().unwrap_or_default(),
                target["membership"]
            ));
        }
        for (key, amount) in [
            ("capture", "stored_bytes"),
            ("transfer", "downloaded_bytes"),
        ] {
            if let Some(s) = v.get(key).filter(|s| s.is_object()) {
                lines.push(ui_format!(
                    "{} B new   ·   {} B reused",
                    s[amount],
                    s["reused_bytes"]
                ));
            }
        }
        lines.push(String::new());
        for file in v["files"].as_array().into_iter().flatten() {
            let marker = if file["executable"] == true { "*" } else { "" };
            lines.push(format!(
                "{}{marker}   {} B   {}",
                file["path"].as_str().unwrap_or_default(),
                file["size"],
                file["digest"].as_str().unwrap_or_default()
            ));
        }
        if let Some(stamp) = v["confirmation"].as_str() {
            lines.push(format!("SHA-256   {stamp}"));
        }
    }
    if let Some(source) = v["source"]["content"].as_str() {
        lines.push(ui_text!("Source preview").into());
        lines.extend(
            source
                .lines()
                .enumerate()
                .map(|(i, line)| format!("{:4}  │  {}", i + 1, clean(line))),
        );
    }
    for worker in v["workers"].as_array().into_iter().flatten() {
        let mut row = format!(
            "{}   ·   {}",
            worker["alias"].as_str().unwrap_or_default(),
            language::state(worker["state"].as_str().unwrap_or_default())
        );
        if let Some(n) = worker["tests_passed"].as_u64() {
            row.push_str(&format!("   ·   {}", ui_format!("{} tests passed", n)));
        }
        if let Some(version) = worker["dependencies"]["python"].as_str() {
            row.push_str(&format!("   ·   Python {version}"));
        }
        if worker["verified"] == true {
            row.push_str("   ✓");
        }
        lines.push(row);
        if let Some(reason) = worker["reason"].as_str().filter(|s| !s.is_empty()) {
            lines.push(clean(reason));
        }
    }
    match field("state") {
        "pending" | "ready" if field("pipeline").is_empty() && field("action").is_empty() => {
            lines.push(ui_text!("Review worker decisions before /ci resume.").into())
        }
        "review" if v["worker"].is_string() => lines.extend([
            format!("/ci review {} project/PATH", field("id")),
            format!("/ci approve {}", field("id")),
            format!("/ci decline {}", field("id")),
        ]),
        "blocked" => lines.push("/ci renew".into()),
        "idle" => lines.push("/ci".into()),
        _ if !field("pipeline").is_empty() => {
            lines.push(format!("/ci status   ·   /pipeline {}", field("pipeline")))
        }
        _ => {}
    }
    lines
}

impl Live {
    pub(super) fn open_saved(&mut self, saved: registry::Recent) -> Result<()> {
        let next = Workspace::open(self.dev.home(), &saved.path)?;
        ensure!(
            next.identity() == saved.identity,
            "project directory changed, use /open PATH"
        );
        self.use_workspace(next)?;
        self.refresh()?;
        self.projects("")
    }

    pub(super) fn projects(&mut self, args: &str) -> Result<()> {
        let words = args.split_whitespace().collect::<Vec<_>>();
        match words.as_slice() {
            [] => {}
            ["remember"] | ["config"] | ["on", _, ..] => {
                let selectors = words
                    .iter()
                    .skip(1)
                    .flat_map(|s| s.split(','))
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                registry::open(&self.dev, &self.workspace, &selectors, args == "config")?;
            }
            _ => bail!("/project [remember|on @device…|config]"),
        }
        let mut menu = Picker::new(ui_text!("Project workspace"));
        menu.add(
            self.workspace_label(),
            self.workspace.path().display().to_string(),
            "/open",
            Action::Command("/open"),
        );
        if self.workspace.path().join("sundancer.json").try_exists()? {
            let info = registry::describe(&self.dev, &self.workspace)?;
            if info["remembered"] != true {
                menu.add(
                    ui_text!("Remember this project"),
                    "sundancer.json",
                    "/project remember",
                    Action::Command("/project remember"),
                );
            }
            let targets = if info["membership_current"] == false {
                "/project on @device".into()
            } else {
                info["on"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(|name| {
                        if name.len() == 65 {
                            format!("@{}", self.fleet.label(&name[1..]))
                        } else {
                            name.to_string()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            menu.add(
                ui_text!("Review project CI"),
                format!("{}   ·   {targets}", info["name"]),
                "/ci",
                Action::Command("/ci"),
            );
            menu.add(
                ui_text!("CI status and verified results"),
                info["latest"]["pipeline"].as_str().unwrap_or("ci.json"),
                "/ci status",
                Action::Command("/ci status"),
            );
        } else {
            menu.add(
                "sundancer init",
                ui_text!("Use sundancer init in this directory to set up CI."),
                "CLI",
                Action::Details(
                    ui_text!("Project CI"),
                    vec![ui_text!("Use sundancer init in this directory to set up CI.").into()],
                ),
            );
        }
        menu.add(
            ui_text!("Incoming CI requests"),
            "/ci pending",
            "/ci pending",
            Action::Command("/ci pending"),
        );
        for saved in registry::list(&self.dev)? {
            if saved.identity != self.workspace.identity() {
                menu.add(
                    saved.name.clone(),
                    saved.path.display().to_string(),
                    "/open",
                    Action::Project(saved),
                );
            }
        }
        self.sheet = Some(Sheet::Picker(menu));
        Ok(())
    }

    pub(super) fn project_ci(&mut self, request: Request) -> Result<()> {
        self.dispatch(Work::Ci(Box::new(Operation {
            workspace: self.workspace.clone(),
            request,
            token: None,
        })))
    }

    pub(super) fn ci(&mut self, args: &str) -> Result<()> {
        let words = shlex::split(args)
            .context("/ci [@device…|status|resume|renew|pending|review|approve|decline]")?;
        let parts = words.iter().map(String::as_str).collect::<Vec<_>>();
        let request = match parts.as_slice() {
            ["pending"] => {
                let offers = project::pending(&self.dev)?;
                if offers.is_empty() {
                    self.page(
                        ui_text!("Incoming CI requests"),
                        vec![ui_text!("No updates yet.").into()],
                    );
                    return Ok(());
                }
                let mut menu = Picker::new(ui_text!("Incoming CI requests"));
                for o in offers {
                    menu.add(
                        o.policy.mission,
                        format!("@{}   {}", self.fleet.label(&o.controller), o.id),
                        "/ci review",
                        Action::CiReview(o.id),
                    );
                }
                self.sheet = Some(Sheet::Picker(menu));
                return Ok(());
            }
            ["status"] => Request::Status,
            ["resume"] => Request::Start {
                on: vec![],
                renew: false,
                resume: true,
            },
            ["review", id] | ["review", id, _] | ["approve", id] if valid_id(id) => {
                Request::Review {
                    id: (*id).into(),
                    file: words.get(2).cloned(),
                    approve: parts[0] == "approve",
                }
            }
            ["decline", id] if valid_id(id) => Request::Decline((*id).into()),
            _ => {
                let renew = parts.first() == Some(&"renew");
                let on = parts
                    .iter()
                    .skip(usize::from(renew))
                    .flat_map(|s| s.split(','))
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                ensure!(
                    on.iter().all(|s| s.starts_with('@')),
                    "/ci [@device…|status|resume|renew|pending|review|approve|decline]"
                );
                Request::Start {
                    on,
                    renew,
                    resume: false,
                }
            }
        };
        self.project_ci(request)
    }
}

/// Only match an explicit request to review CI. Longer questions stay in
/// the conversation. Preserve the case of device aliases.
pub(super) fn shortcut(input: &str) -> Option<String> {
    let words: Vec<_> = input
        .trim_end_matches(['?', '？', '.', '。'])
        .split_whitespace()
        .collect();
    let first_device = words
        .iter()
        .position(|w| w.starts_with('@'))
        .unwrap_or(words.len());
    let (action, devices) = words.split_at(first_device);
    let goal = action.join(" ").to_ascii_lowercase();
    match goal.as_str() {
        "run ci" | "run project ci" | "运行 ci" | "跑一下 ci" | "运行项目测试" | "執行 ci"
        | "ci を実行" | "ci 실행" | "ejecutar ci"
            if devices
                .iter()
                .all(|w| w.split(',').all(|v| v.starts_with('@') && v.len() > 1)) =>
        {
            Some(devices.join(" "))
        }
        "ci status" | "ci 状态" | "ci 狀態" | "ci の状態" | "ci 상태" | "estado de ci"
            if devices.is_empty() =>
        {
            Some("status".into())
        }
        _ => None,
    }
}

#[test]
fn only_exact_ci_requests_open_a_local_review() {
    assert_eq!(
        shortcut("Run CI @local @Lab").as_deref(),
        Some("@local @Lab")
    );
    assert_eq!(shortcut("跑一下 CI @all。").as_deref(), Some("@all"));
    assert_eq!(shortcut("CI status?").as_deref(), Some("status"));
    for other in [
        "run ci @local then merge",
        "run ci now",
        "run ci --confirm",
        "ci status @local",
        "how do I run CI?",
    ] {
        assert!(shortcut(other).is_none());
    }
}
