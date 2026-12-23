//! Keep the decision, exact commands and target at the top. JSON mode
//! provides the unabridged machine representation.
use super::*;

fn visible(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if sundancer_runtime::review::printable(c) {
            out.push(c);
        } else {
            out.extend(c.escape_default());
        }
    }
    out
}

fn rows(values: &Value) -> impl Iterator<Item = &Value> {
    values.as_array().into_iter().flatten()
}

fn name(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

pub(crate) fn lines(body: &Value) -> Vec<String> {
    let mut lines = vec![
        format!(
            "COW   ·   {}   ·   {}   ·   {}",
            name(&body["role"]["kind"]),
            name(&body["state"]),
            name(&body["mode"])
        ),
        format!("{}   {}", name(&body["workspace"]), name(&body["root"])),
    ];
    for key in ["warning", "agent_warning"] {
        if let Some(text) = body[key].as_str() {
            lines.push(text.into());
        }
    }
    if body["use_delegation"] == true {
        lines.push("Use existing worker delegations for this exact request.".to_owned());
    }
    if body["state"] == "applied" || !body["applied"].is_null() {
        lines.push("Changes applied. Your branch and index are unchanged.".to_owned());
    }
    if let Some(base) = body["git_workspace"]["base"].as_str() {
        lines.push(format!("Private Git worktrees   ·   base {base}"));
        lines.push(format!(
            "History   {}",
            name(&body["git_workspace"]["directory"])
        ));
    }
    if let Some(workers) = body["git_history"]["workers"].as_object() {
        for (alias, commit) in workers {
            lines.push(format!(
                "{alias}   {}   {}",
                name(&commit["branch"]),
                name(&commit["commit"])
            ));
        }
    }
    if let Some(id) = body["git_history"]["candidate"]["commit"].as_str() {
        lines.push(format!("Git candidate   {id}"));
    }
    if let Some(other) = body["previous"].as_str() {
        lines.push(format!("Continues   {other}"));
    }
    if let Some(parent) = body["role"]["parent"].as_str() {
        lines.push(format!("For   {parent}   {}", name(&body["role"]["path"])));
    }
    if let Some(tested) = body["tested"].as_object() {
        lines.push(format!(
            "Verified   {}   {}",
            name(&tested["pipeline"]),
            name(&body["candidate"])
        ));
    }
    if let Some(cmd) = body["goal"].as_str() {
        lines.push(format!("Goal   {}", json!(cmd)));
    }
    let p = &body["policy"];
    if p.is_object() {
        lines.push(format!(
            "{}   ·   one run per device   ·   {}s timeout   ·   {}s grant",
            name(&p["mission"]),
            p["timeout_secs"],
            p["ttl_secs"]
        ));
        if !p["dependencies"].is_null() {
            lines.push(format!(
                "Dependencies   {}   {}",
                p["dependencies"],
                name(&body["dependency_lock_sha256"])
            ));
        }
        for target in rows(&body["targets"]) {
            lines.push(format!(
                "{}   {}   #{}",
                name(&target["alias"]),
                name(&target["device"]),
                target["membership"]
            ));
            lines.push(format!("  /bin/sh ci.sh   {}", target["argv"]));
        }
        lines.push(format!("Outputs   {}", p["outputs"]));
        if body["checks"]
            .as_object()
            .is_some_and(|checks| !checks.is_empty())
        {
            lines.push(format!("Checks   {}", body["checks"]));
        }
        if !body["min_passed"].is_null() {
            lines.push(format!("Minimum passed   {}", body["min_passed"]));
        }
    }
    if rows(&body["edit"]).next().is_some() {
        lines.push(format!("Edit paths   {}", body["edit"]));
    }
    if !body["changed"].is_null() {
        lines.push(format!("Changed   {}", body["changed"]));
    }
    for item in rows(&body["workers"]) {
        lines.push(format!(
            "{}   {}   {}   {}",
            name(&item["alias"]),
            name(&item["state"]),
            name(&item["stage"]),
            name(&item["reason"])
        ));
        if !item["storage"].is_null() {
            lines.push(format!("  {}   {}", item["storage"], item["changed"]));
        }
        if !item["task"].is_null() {
            lines.push(format!("  {}", name(&item["task"])));
        }
    }
    for key in ["delegated_reviews", "resolutions"] {
        if body[key]
            .as_object()
            .is_some_and(|values| !values.is_empty())
        {
            lines.push(format!("{key}   {}", body[key]));
        }
    }
    if let Some(conflicts) = body["conflicts"].as_object() {
        for (path, conflict) in conflicts {
            lines.push(format!("Conflict   {path}   {}", name(&conflict["reason"])));
            lines.push(format!("  Base   {}", conflict["base"]));
            lines.push(format!("  Worktree   {}", conflict["live"]));
            for (worker, file) in conflict["workers"].as_object().into_iter().flatten() {
                lines.push(format!("  {worker}   {file}"));
            }
        }
    }
    if let Some(diff) = body["diff"].as_str() {
        lines.extend(diff.split_terminator('\n').map(str::to_owned));
    }
    for key in [
        "request",
        "pipeline",
        "test",
        "approval",
        "recovery_record",
        "next",
    ] {
        if let Some(s) = body[key].as_str() {
            lines.push(format!("{key}   {s}"));
        }
    }
    if let Some(files) = body["files"].as_array() {
        let total = files.iter().filter_map(|f| f["size"].as_u64()).sum::<u64>();
        lines.push(format!(
            "{}   ·   {} files   ·   {} bytes",
            name(&p["snapshot"]),
            files.len(),
            total
        ));
        for file in files {
            lines.push(format!(
                "{}   {} B   {}{}",
                name(&file["path"]),
                file["size"],
                name(&file["digest"]),
                if file["executable"] == true {
                    "   executable"
                } else {
                    ""
                }
            ));
        }
    }
    lines.iter().map(|s| visible(s)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn worker_controls_are_visible_and_never_interpreted() {
        let value = json!({"diff":"+entry\u{1b}[2J\u{202e}\n-\told\r\n"});
        let result = lines(&value);
        assert!(
            result
                .iter()
                .flat_map(|l| l.chars())
                .all(sundancer_runtime::review::printable)
        );
        assert!(result.join("\n").contains("\\u{1b}"));
    }
}
