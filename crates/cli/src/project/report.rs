use super::*;
use history::Run;
use sundancer_runtime::pipeline::Attempt;

fn verify(
    db: &Pipelines,
    rec: &Record,
    run: &Run,
    index: usize,
    stage: &Stage,
    attempt: &Attempt,
) -> Result<Value> {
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
            && r["program_snapshot"] == rec.policy.snapshot,
        "receipt does not match the approved worker, inputs or command"
    );
    let mut counts = Value::Null;
    for name in &stage.expect {
        db.verify_output(&run.id, &stage.id, name)
            .with_context(|| format!("cannot verify {name}"))?;
        let rules = rec.config.checks.get(name);
        if name != "ci.json" && rules.is_none() {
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
        if let Some(rules) = rules {
            rules
                .check(&value)
                .with_context(|| format!("check {name}"))?;
        }
    }
    Ok(counts)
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
                &db,
                rec,
                run,
                i,
                stage,
                last.context("no successful attempt")?,
            ) {
                Ok(n) => {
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
