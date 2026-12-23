use super::*;

pub(super) fn scope(policy: &Policy, snapshot: &Snapshot) -> Result<Value> {
    let manifest = snapshot.manifest()?;
    policy.check_manifest(&manifest)?;
    let mut value = json!({"policy":policy,"files":manifest.entries,"argv":policy.args(),
        "runner":"/bin/sh ci.sh","warning":"Native execution has full worker account permissions. No OS sandbox. Review all source and build hooks."});
    if let Some(session) = &policy.session {
        value["conversation"] = json!(format!(
            "{}{}. This controller may send up to {} messages of {} bytes while the task runs. Each may use model quota.",
            session.agent,
            if session.after.is_some() {
                " continues its own conversation"
            } else {
                " starts a new conversation"
            },
            session.max_messages,
            session.max_bytes
        ));
    }
    if let Some(deps) = &policy.dependencies {
        value["dependency_lock_sha256"] = json!(ci::lock_digest(snapshot)?);
        if !deps.offline {
            value["warning"] = json!(
                "Native execution with full worker account permissions. uv may download locked packages. Review source, lockfile and build hooks."
            );
        }
    }
    Ok(value)
}

pub(super) fn print(machine: bool, value: &Value) -> Result<()> {
    if machine {
        writeln!(io::stdout().lock(), "{value}")?;
        return Ok(());
    }
    if value["policy"].is_object() {
        return review(value);
    }
    if let Some(requests) = value["requests"].as_array() {
        if requests.is_empty() {
            println!("No pending project CI requests.");
        }
        for o in requests {
            let id = o["id"].as_str().context("missing request ID")?;
            println!(
                "{}  {}  {}\n  sundancer ci review {id}",
                o["policy"]["mission"].as_str().unwrap_or_default(),
                o["controller"].as_str().unwrap_or_default(),
                o["policy"]["test"]
            );
        }
        return Ok(());
    }
    if let Some(items) = value["workers"].as_array() {
        let state = value["state"].as_str().unwrap_or_default();
        let style = output::stdout(match state {
            "succeeded" => output::OK,
            "failed" | "needs_review" => output::ERROR,
            _ => output::WARN,
        });
        let mut out = io::stdout().lock();
        writeln!(
            out,
            "{style}CI  {state}{style:#}  {}",
            output::field(
                value["pipeline"]
                    .as_str()
                    .or(value["id"].as_str())
                    .unwrap_or_default()
            )
        )?;
        for w in items {
            write!(
                out,
                "  {:16}  {:14}",
                output::field(w["alias"].as_str().unwrap_or_default()),
                output::field(w["state"].as_str().unwrap_or_default())
            )?;
            if let Some(n) = w["tests_passed"].as_u64() {
                write!(out, "  {n} passed")?;
            }
            if let Some(version) = w["dependencies"]["python"].as_str() {
                write!(
                    out,
                    "  Python {version}  ·  {} packages",
                    w["dependencies"]["packages"]
                        .as_object()
                        .map_or(0, |p| p.len())
                )?;
            }
            if let Some(code) = w["exit_code"].as_i64() {
                write!(out, "  exit {code}")?;
            }
            if let Some(left) = w["remaining_runs"].as_u64() {
                write!(out, "  {left} uses left")?;
            }
            if let Some(reason) = w["reason"].as_str() {
                write!(out, "  {}", output::field(reason))?;
            }
            writeln!(out)?;
        }
        if let Some(next) = value["next"].as_str() {
            writeln!(out, "{}", output::field(next))?;
        }
        return Ok(());
    }
    output::json(value)?;
    Ok(())
}

fn review(v: &Value) -> Result<()> {
    let mut out = io::stdout().lock();
    let label = output::stdout(output::LABEL);
    let warn = output::stdout(output::WARN);
    let policy = &v["policy"];
    let title = v["action"].as_str().unwrap_or("worker review");
    writeln!(
        out,
        "{label}Project CI  ·  {title}{label:#}  {}",
        policy["mission"].as_str().unwrap_or_default()
    )?;
    for (key, operation) in [("capture", "stored"), ("transfer", "downloaded")] {
        if let Some(stats) = v.get(key).filter(|s| s.is_object()) {
            writeln!(
                out,
                "Sync        {} objects {} ({} B)   ·   {} reused ({} B)",
                stats[format!("{operation}_objects")],
                operation,
                stats[format!("{operation}_bytes")],
                stats["reused_objects"],
                stats["reused_bytes"]
            )?;
        }
    }
    writeln!(
        out,
        "Snapshot    {}",
        policy["snapshot"].as_str().unwrap_or_default()
    )?;
    writeln!(
        out,
        "Controller  {}",
        v["controller"].as_str().unwrap_or_default()
    )?;
    if let Some(worker) = v["worker"].as_str() {
        writeln!(out, "Worker      {worker}")?;
    }
    if let Some(scope) = v["conversation"].as_str() {
        writeln!(out, "{warn}Agent       {scope}{warn:#}")?;
    }
    if let Some(items) = v["targets"].as_array() {
        for t in items {
            writeln!(
                out,
                "Worker      {}  {}",
                output::field(t["alias"].as_str().unwrap_or_default()),
                t["device"].as_str().unwrap_or_default()
            )?;
        }
    }
    writeln!(
        out,
        "Runner      /bin/sh ci.sh  ·  literal arguments {}",
        output::field(&v["argv"].to_string())
    )?;
    writeln!(
        out,
        "Per worker  up to {} runs  ·  {}s each  ·  grant for {}s",
        policy["max_runs"], policy["timeout_secs"], policy["ttl_secs"]
    )?;
    if let Some(lock) = v["dependency_lock_sha256"].as_str() {
        writeln!(
            out,
            "Python      {}   ·   uv.lock {lock}",
            policy["dependencies"]
        )?;
    }
    writeln!(out, "Returns     {}", policy["outputs"])?;
    if !v["min_passed"].is_null() {
        writeln!(
            out,
            "Minimum     {} passing tests on each worker",
            v["min_passed"]
        )?;
    }
    if let Some(checks) = v["checks"].as_object().filter(|c| !c.is_empty()) {
        writeln!(
            out,
            "Checks      {}",
            output::field(&json!(checks).to_string())
        )?;
    }
    if let Some(files) = v["files"].as_array() {
        writeln!(
            out,
            "\n{label}{} files  ·  bytes and SHA-256{label:#}",
            files.len()
        )?;
        for f in files {
            writeln!(
                out,
                "  {}  {}  {}",
                f["path"].as_str().unwrap_or_default(),
                f["size"],
                f["digest"].as_str().unwrap_or_default()
            )?;
        }
    }
    if let Some(content) = v["source"]["content"].as_str() {
        writeln!(
            out,
            "\n{label}{}  ·  untrusted text{label:#}",
            v["source"]["path"]
        )?;
        for (i, line) in content.lines().enumerate() {
            writeln!(out, "{:5} | {}", i + 1, output::field(line))?;
        }
    }
    writeln!(
        out,
        "\n{warn}{}{warn:#}",
        v["warning"].as_str().unwrap_or_default()
    )?;
    writeln!(
        out,
        "Confirmation  {}",
        v["confirmation"].as_str().unwrap_or_default()
    )?;
    writeln!(out, "{}", v["next"].as_str().unwrap_or_default())?;
    Ok(())
}
