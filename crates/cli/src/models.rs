//! A saved model is a preference for one local provider, not a new pool
//! or permission to call it. These commands never start a provider CLI.
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::{env, path::Path};
use sundancer_runtime::pilot::{Adapter, LOCAL_AGENTS, model};

pub(crate) fn settings(home: &Path, agent: Option<&str>, id: Option<&str>) -> Result<Value> {
    if let (Some(agent), Some(id)) = (agent, id) {
        let key = model::key(agent);
        ensure!(
            env::var_os(&key).is_none(),
            "{key} overrides the saved model"
        );
        let previous = Adapter::configured(home, agent).ok().and_then(|a| a.model);
        model::save(home, agent, id)?;
        if let Some(old) = previous
            && old != id
        {
            remember(home, agent, old);
        }
    }
    let mut rows = vec![];
    for name in LOCAL_AGENTS {
        if agent.is_some_and(|n| n != name) {
            continue;
        }
        let adapter = Adapter::configured(home, name)?;
        rows.push(json!({
            "agent": name, "model": adapter.model,
            "source": if env::var_os(model::key(name)).is_some() { "environment" }
                      else if adapter.model.is_some() { "saved" } else { "cli" }
        }));
    }
    ensure!(!rows.is_empty(), "use codex, claude, gemini or opencode");
    Ok(Value::Array(rows))
}

pub(crate) fn label(home: &Path, name: &str) -> String {
    match Adapter::selected(home, name) {
        Ok(a) => a
            .model
            .unwrap_or_else(|| ui_text!("CLI default", "CLI 默认模型").into()),
        Err(_) => ui_text!("invalid model setting", "模型设置无效").into(),
    }
}

// Consult only the CLI's public model metadata. Never invoke a provider,
// read an authentication file or transmit a project to populate a menu.
fn cached(path: &Path) -> Value {
    let load = || -> Option<Value> {
        use std::io::Read;
        let info = path.symlink_metadata().ok()?;
        let limit = 4 * 1024 * 1024;
        if !info.is_file() || info.len() > limit {
            return None;
        }
        serde_json::from_reader(std::fs::File::open(path).ok()?.take(limit)).ok()
    };
    load().unwrap_or(Value::Null)
}

fn remember(home: &Path, agent: &str, previous: String) {
    let path = home.join(format!("recent-models-{agent}.json"));
    let mut entries = vec![previous];
    for v in cached(&path).as_array().into_iter().flatten() {
        if let Some(item) = v.as_str()
            && model::validate(agent, item).is_ok()
            && !entries.iter().any(|a| a == item)
        {
            entries.push(item.into());
        }
    }
    entries.truncate(12);
    // History is optional. A failure here cannot undo a saved setting.
    if let Ok(mut f) = tempfile::NamedTempFile::new_in(home)
        && serde_json::to_writer(f.as_file_mut(), &entries).is_ok()
    {
        let _ = f.persist(path);
    }
}

pub(crate) struct Choice {
    pub id: String,
    pub detail: &'static str,
}

pub(crate) fn choices(home: &Path, agent: &str) -> Result<Vec<Choice>> {
    let adapter = Adapter::configured(home, agent)?;
    let mut rows = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut add = |id: &str, detail: &'static str| {
        if rows.len() < 64
            && (id == "default" || model::validate(agent, id).is_ok())
            && seen.insert(id.to_owned())
        {
            rows.push(Choice {
                id: id.into(),
                detail,
            });
        }
    };
    if let Some(current) = adapter.model.as_deref() {
        add(current, ui_text!("Current model", "当前模型"));
    }
    add("default", ui_text!("CLI default", "CLI 默认模型"));
    let recent = ui_text!("Recent model", "最近使用");
    for value in cached(&home.join(format!("recent-models-{agent}.json")))
        .as_array()
        .into_iter()
        .flatten()
    {
        if let Some(model) = value.as_str() {
            add(model, recent);
        }
    }
    let dir = |key: &str, relative: &str| {
        env::var_os(key)
            .map(std::path::PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|h| Path::new(&h).join(relative)))
    };
    match agent {
        "codex" => {
            if let Some(base) = dir("CODEX_HOME", ".codex") {
                for item in cached(&base.join("models_cache.json"))["models"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    if item["visibility"] == "list"
                        && let Some(id) = item["slug"].as_str()
                    {
                        add(id, ui_text!("Codex cache", "Codex 缓存"));
                    }
                }
            }
        }
        "opencode" => {
            if let Some(base) = dir("XDG_STATE_HOME", ".local/state") {
                let state = cached(&base.join("opencode/model.json"));
                for key in ["favorite", "recent"] {
                    for item in state[key].as_array().into_iter().flatten() {
                        if let (Some(provider), Some(id)) =
                            (item["providerID"].as_str(), item["modelID"].as_str())
                        {
                            add(&format!("{provider}/{id}"), "OpenCode");
                        }
                    }
                }
            }
        }
        "claude" => {
            for id in ["sonnet", "opus", "haiku"] {
                add(id, ui_text!("Claude alias", "Claude 别名"));
            }
        }
        "gemini" => {
            for id in ["gemini-2.5-flash", "gemini-2.5-pro"] {
                add(id, ui_text!("Example ID", "示例模型名"));
            }
        }
        _ => {}
    }
    Ok(rows)
}
