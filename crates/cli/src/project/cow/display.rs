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

/// One device's conversation, with what was sent and what came back.
fn session(item: &Value, lines: &mut Vec<String>) {
    let s = &item["session"];
    if s.is_object() {
        let mut row = format!("  Session   {}   {}", name(&s["agent"]), name(&s["stage"]));
        for (on, text) in [
            (s["resumed"] == true, "continued"),
            (s["accepting"] == true, "accepts messages"),
            (s["resumable"] == true, "can be continued"),
            (s["observed"] == "saved", "last known state"),
        ] {
            if on {
                row.push_str(&format!("   ·   {text}"));
            }
        }
        lines.push(row);
    }
    let sent = &item["sent"];
    for m in rows(&s["messages"]) {
        let text = rows(sent)
            .find(|n| n["id"] == m["id"])
            .map_or("", |n| name(&n["text"]));
        lines.push(format!(
            "  Message   {}   {}   {}   {}",
            name(&m["id"]),
            name(&m["state"]),
            name(&m["detail"]),
            json!(text)
        ));
    }
    for n in rows(sent)
        .filter(|n| n["stored"] != true && !rows(&s["messages"]).any(|m| m["id"] == n["id"]))
    {
        lines.push(format!(
            "  Message   {}   unconfirmed   {}",
            name(&n["id"]),
            n["text"]
        ));
    }
    if let Some(reply) = s["reply"].as_str() {
        lines.push("  Reply (untrusted)".into());
        lines.extend(reply.lines().map(|l| format!("    {l}")));
    }
    for text in [&s["error"], &item["session_note"]] {
        if let Some(text) = text.as_str() {
            lines.push(format!("  {text}"));
        }
    }
}

fn delivery(body: &Value) -> String {
    let state = body["delivery"]["state"]
        .as_str()
        .unwrap_or_else(|| name(&body["state"]));
    [
        name(&body["on"]),
        name(&body["message_id"]),
        state,
        name(&body["delivery"]["detail"]),
        name(&body["reason"]),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join("   ")
}

fn printable(lines: Vec<String>) -> Vec<String> {
    lines.iter().map(|s| visible(s)).collect()
}

pub(crate) fn lines(body: &Value) -> Vec<String> {
    if body["state"] == "messages" {
        let mut lines = vec![name(&body["workspace"]).to_owned()];
        lines.extend(rows(&body["results"]).map(delivery));
        lines.push(format!("next   {}", name(&body["next"])));
        return printable(lines);
    }
    if body["state"] == "workspaces" {
        let mut lines = vec![format!("COW   ·   {}", name(&body["root"]))];
        for w in rows(&body["workspaces"]) {
            lines.push(format!(
                "{}   {}   {}   {}",
                name(&w["workspace"]),
                name(&w["role"]["kind"]),
                name(&w["state"]),
                w["edit"]
            ));
            for d in rows(&w["devices"]) {
                lines.push(format!(
                    "  {}   {}   {}   {}",
                    name(&d["alias"]),
                    name(&d["state"]),
                    name(&d["agent"]),
                    name(&d["goal"])
                ));
            }
        }
        if lines.len() == 1 {
            lines.push("No workspaces in this project.".into());
        }
        return printable(lines);
    }
    let mut lines = vec![
        format!(
            "COW   ·   {}   ·   {}   ·   {}",
            name(&body["role"]["kind"]),
            name(&body["state"]),
            name(&body["mode"])
        ),
        format!("{}   {}", name(&body["workspace"]), name(&body["root"])),
    ];
    if body["on"].is_string() {
        lines.push(delivery(body));
    }
    for key in ["warning", "agent_warning", "test_access", "message_scope"] {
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
    if body["policy"].is_object() {
        for a in rows(&body["assignments"]) {
            lines.push(format!(
                "{}   {}   {}",
                name(&a["alias"]),
                name(&a["agent"]),
                match a["from"].as_str() {
                    Some(from) => format!("continues {from}"),
                    None => "new conversation".into(),
                }
            ));
            lines.extend(name(&a["goal"]).lines().map(|l| format!("  {l}")));
        }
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
        session(item, &mut lines);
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
    printable(lines)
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
