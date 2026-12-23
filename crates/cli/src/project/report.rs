use super::*;
use history::Run;
use sundancer_runtime::pipeline::Attempt;

fn verify(
    dev: &Device,
    db: &Pipelines,
    rec: &Record,
    run: &Run,
    index: usize,
    stage: &Stage,
    attempt: &Attempt,
) -> Result<(Value, Value)> {
    let r = attempt.receipt.as_ref().context("missing receipt")?;
    ensure!(
        r["verified"] == true
            && r["terminal"] == true
            && r["exit_code"] == 0
            && r["state"] == "succeeded"
            && r["task"] == attempt.id
            && r["attempt_id"] == format!("direct-{}-1", attempt.id)
            && r["mission"] == rec.policy.mission
            && r["device"] == stage.targets[0].device
            && r["grant"] == rec.id
            && r["args"] == json!(stage.args)
            && r["program_digest"] == json!(stage.digest)
            && r["program_snapshot"] == rec.targets[index].request.policy.snapshot,
        "receipt does not match the approved worker, inputs or command"
    );
    let mut dependencies = Value::Null;
    let mut counts = Value::Null;
    for name in &stage.expect {
        db.verify_output(&run.id, &stage.id, name)
            .with_context(|| format!("cannot verify {name}"))?;
        let rules = rec.config.checks.get(name);
        let environment = name == ci::DEPENDENCY_REPORT && rec.policy.dependencies.is_some();
        if name != "ci.json" && rules.is_none() && !environment {
            continue;
        }
        let data = db.artifact(&run.id, &stage.id, name)?;
        ensure!(data["encoding"] == "utf-8", "{name} must be UTF-8 JSON");
        let value: Value =
            wire::decode(data["content"].as_str().context("missing JSON")?.as_bytes())
                .with_context(|| format!("invalid {name}"))?;
        if name == "ci.json" {
            let (os, arch) = &run.systems[index];
            ensure!(
                value["os"] == *os
                    && value["arch"] == *arch
                    && value["suite"] == rec.policy.test.name()
                    && value["passed"] == true,
                "CI report does not match the worker and suite"
            );
            if matches!(rec.policy.test, Suite::Cargo | Suite::Python) {
                let min = rec.config.min_passed.unwrap_or(1);
                ensure!(
                    value["tests_passed"].as_u64().is_some_and(|n| n >= min),
                    "expected at least {min} passing tests"
                );
                counts = value["tests_passed"].clone();
            }
        }
        if environment {
            validate_environment(dev, &rec.policy, &value)?;
            dependencies = value.clone();
        }
        if let Some(rules) = rules {
            rules
                .check(&value)
                .with_context(|| format!("check {name}"))?;
        }
    }
    Ok((counts, dependencies))
}

pub(super) fn read(dev: &Device, rec: &Record, run: &Run) -> Result<Value> {
    let db = Pipelines::open(dev.home())?;
    let Some(p) = db.lookup(&run.id)? else {
        return Ok(
            json!({"state":"planned","pipeline":run.id,"workers":[],"next":"sundancer ci resume"}),
        );
    };
    ensure!(p.spec == rec.spec(run), "stored CI plan changed");
    let mut state = p.state;
    let mut workers = Vec::new();
    for (i, stage) in p.spec.stages.iter().enumerate() {
        let progress = p.stages.get(&stage.id).context("missing worker progress")?;
        let last = progress.attempts.last();
        let receipt = last.and_then(|a| a.receipt.as_ref());
        let mut row = json!({"alias":rec.targets[i].alias,"device":stage.targets[0].device,"stage":stage.id,
            "state":progress.state,"reason":progress.reason,"task":last.map(|a|&a.id),
            "exit_code":receipt.map(|r|&r["exit_code"]),"verified":false});
        if progress.state == Phase::Succeeded {
            match verify(
                dev,
                &db,
                rec,
                run,
                i,
                stage,
                last.context("no successful attempt")?,
            ) {
                Ok((n, environment)) => {
                    if !environment.is_null() {
                        row["dependencies"] = environment;
                    }
                    row["tests_passed"] = n;
                    row["verified"] = json!(true);
                    row["artifacts"] = receipt.context("missing receipt")?["artifacts"].clone();
                }
                Err(e) => {
                    row["state"] = json!("invalid");
                    row["reason"] = json!(format!("{e:#}"));
                    if state == Phase::Succeeded {
                        state = Phase::Failed;
                    }
                }
            }
        } else {
            ensure!(state != Phase::Succeeded, "inconsistent worker outcome");
        }
        workers.push(row);
    }
    let mut result = json!({"state":state,"terminal":state.terminal(),"pipeline":run.id,"id":rec.id,
        "snapshot":rec.policy.snapshot,"workers":workers,"controller_active":db.running(&run.id)?});
    if !state.terminal() {
        result["next"] = json!(if result["controller_active"] == true {
            "sundancer ci status"
        } else {
            "sundancer ci resume"
        });
    }
    Ok(result)
}

pub(super) async fn show(dev: &Device, rec: &Record, machine: bool, wait: bool) -> Result<()> {
    let run = rec.run.as_ref().context("missing CI run")?;
    let db = Pipelines::open(dev.home())?;
    if wait {
        let mut stopped = 0;
        loop {
            if db.get(&run.id)?.state.terminal() {
                break;
            }
            if db.running(&run.id)? {
                stopped = 0;
            } else {
                stopped += 1;
            }
            if stopped >= 10 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }
    let v = read(dev, rec, run)?;
    view::print(machine, &v)?;
    ensure!(
        v["terminal"] != true || v["state"] == "succeeded",
        "CI did not pass, inspect the worker results"
    );
    ensure!(
        !wait || v["terminal"] == true,
        "controller stopped, run sundancer ci resume"
    );
    Ok(())
}

// Validate against the controller's captured lock, even if the checkout has
// moved on. Markers can select different packages on different workers.
fn validate_environment(dev: &Device, policy: &Policy, report: &Value) -> Result<()> {
    use std::io::Read;
    use sundancer_runtime::strata::Strata;
    let store = Strata::open(dev.home())?;
    let snapshot = store.get(&policy.snapshot)?;
    let digest = ci::lock_digest(&snapshot)?;
    let mut bytes = Vec::new();
    store
        .open_object(digest)?
        .take(ci::MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        ci::digest(&bytes) == digest && report["lock_sha256"] == digest,
        "worker uv.lock digest does not match the approved snapshot"
    );
    let deps = policy
        .dependencies
        .as_ref()
        .context("missing dependency policy")?;
    ensure!(
        report["python"]
            .as_str()
            .is_some_and(|s| deps.matches_python(s)),
        "unexpected worker Python version"
    );
    check_packages(std::str::from_utf8(&bytes)?, &report["packages"])
}

fn check_packages(text: &str, packages: &Value) -> Result<()> {
    let doc = toml_edit::Document::parse(text).context("invalid uv.lock")?;
    let locked = doc
        .get("package")
        .and_then(|v| v.as_array_of_tables())
        .context("missing packages in uv.lock")?;
    let allowed = locked
        .iter()
        .filter_map(|p| Some((p.get("name")?.as_str()?, p.get("version")?.as_str()?)))
        .collect::<std::collections::BTreeSet<_>>();
    let packages = packages
        .as_object()
        .context("expected Python package receipt")?;
    // Marker-selected transitive dependencies can legitimately differ. A
    // direct, unconditional library of the root package must be present.
    for package in locked.iter() {
        let Some(source) = package.get("source").and_then(|s| s.as_inline_table()) else {
            continue;
        };
        if !["virtual", "editable"]
            .iter()
            .any(|k| source.get(k).and_then(|s| s.as_str()) == Some("."))
        {
            continue;
        }
        if let Some(deps) = package.get("dependencies").and_then(|s| s.as_array()) {
            for d in deps.iter().filter_map(|d| d.as_inline_table()) {
                if d.contains_key("marker") {
                    continue;
                }
                let name = d
                    .get("name")
                    .and_then(|s| s.as_str())
                    .context("invalid locked dependency")?;
                ensure!(
                    packages.contains_key(name),
                    "missing required Python dependency {name}"
                );
            }
        }
    }
    for (name, version) in packages {
        ensure!(
            version
                .as_str()
                .is_some_and(|v| allowed.contains(&(name.as_str(), v))),
            "unlocked Python dependency {name} {version}"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dependencies_must_match_locked_versions() {
        let lock = "[[package]]\nname = 'sample'\nversion = '1.2'\n";
        assert!(check_packages(lock, &json!({"sample":"1.2"})).is_ok());
        assert!(check_packages(lock, &json!({"sample":"1.3"})).is_err());
        assert!(check_packages(lock, &json!({"unexpected":"1.2"})).is_err());
        assert!(check_packages(lock, &json!(null)).is_err());
        let application = format!(
            "{lock}[[package]]\nname='app'\nversion='0.1'\nsource={{virtual='.'}}\ndependencies=[{{name='sample'}},{{name='other',marker='os_name == \"nt\"'}}]\n"
        );
        assert!(check_packages(&application, &json!({})).is_err());
        assert!(check_packages(&application, &json!({"sample":"1.2"})).is_ok());
    }
}
