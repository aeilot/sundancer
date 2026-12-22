//! Only this module can dispatch a pipeline step. The driver has already
//! persisted the exact target, attempt ID and immutable parameters.
use super::*;
use crate::{
    analysis, client,
    delegation::{Call, MAX_BRIEF, Scope},
    harness::Harness,
    report::Measurement,
};
use anyhow::Context;
use serde_json::json;
use std::sync::Arc;
use sundancer_beacon::wire::Failure;
use sundancer_pilot::{Outcome, Status, quota::Quota};

const FETCH_LIMIT: u64 = 64 * 1024 * 1024;

/// Older workers omit program metadata while waiting for a slot. We can
/// poll that ID, but cannot accept any result without verifying the pin.
fn matches_snapshot(receipt: &serde_json::Value, expected: &str) -> bool {
    receipt["program_snapshot"] == expected
        || (receipt["terminal"] == false
            && receipt["state"] == "queued"
            && receipt["program_digest"].is_null()
            && receipt["program_snapshot"].is_null())
}

pub(super) enum Next {
    Poll(Option<crate::events::Watch>),
    Offline,
    WaitingForInput,
    Unsent,
    Success,
    Cancelled,
    Failed(&'static str),
    Retry(&'static str),
    Review(&'static str),
}

pub(super) struct Dispatch<'a> {
    pub dev: &'a Device,
    pub connections: &'a crate::harness::Connections<'a>,
    pub db: &'a Pipelines,
    pub pipeline: &'a Pipeline,
    pub stage: &'a Stage,
    pub fresh: bool,
    pub wake: &'a Arc<tokio::sync::Notify>,
}

impl Dispatch<'_> {
    pub async fn step(&self, a: &mut Attempt) -> Next {
        let connection = self.connections.open(&a.target.device, None).await;
        let Ok(h) = connection else {
            return if self.fresh {
                Next::Unsent
            } else {
                Next::Offline
            };
        };
        let stop = self.db.cancelling(&self.pipeline.spec.id).unwrap_or(true);
        let result = if stop && self.fresh {
            Ok(Next::Cancelled)
        } else if let Some(q) = &self.stage.analysis {
            self.agent(&h, a, q).await
        } else {
            self.task(&h, a, stop).await
        };
        // Subscribe once on the acknowledged connection. A lost stream,
        // older worker or controller restart goes back to status by ID.
        if self.fresh && matches!(result, Ok(Next::Poll(None))) {
            if let Some(q) = &self.stage.analysis {
                return Next::Poll(Some(crate::events::Watch::analyst(
                    h.worker,
                    a.id.clone(),
                    q.timeout_secs,
                    self.wake.clone(),
                )));
            }
            let Ok(id) = crate::harness::attempt(&a.id) else {
                return Next::Review("invalid direct task id");
            };
            // Event streams run independently of control requests. A pilot
            // long poll above keeps its own connection until it completes.
            let watch = crate::events::Watch::start(
                h.worker.clone(),
                &self.pipeline.spec.mission,
                &id,
                0,
                self.wake.clone(),
            );
            h.release();
            return Next::Poll(Some(watch));
        }
        if result.is_ok() {
            h.release();
        }
        match result {
            Ok(next) => next,
            Err(e)
                if !a.bound_inputs.is_empty() && client::failure_code(&e) == Some("NOT_READY") =>
            {
                Next::WaitingForInput
            }
            Err(e)
                if !a.bound_inputs.is_empty()
                    && matches!(
                        client::failure_code(&e),
                        Some(
                            "DENIED"
                                | "EXPIRED"
                                | "INTEGRITY"
                                | "UNSUPPORTED"
                                | "CONFLICT"
                                | "BUDGET_EXCEEDED"
                        )
                    ) =>
            {
                Next::Review(match client::failure_code(&e) {
                    Some("EXPIRED") => "input transfer or execution grant expired",
                    Some("INTEGRITY") => {
                        if a.state == "dispatching" && a.receipt.is_none() && !stop {
                            a.state = "input_blocked".into();
                            "input receipt or file changed, restore the original bytes and resume"
                        } else {
                            "input receipt or file changed, check the original attempt"
                        }
                    }
                    Some("CONFLICT") => "this task ID already has a different input binding",
                    Some("UNSUPPORTED") => "upgrade both workers for pipeline inputs",
                    Some("BUDGET_EXCEEDED") => "consumer execution budget exhausted",
                    _ => {
                        "input refused, check export recipient, source grant, file name and byte limit"
                    }
                })
            }
            Err(e) if e.downcast_ref::<Failure>().is_some_and(|f| !f.retryable) => {
                Next::Review("worker refused recovery, check the pinned attempt and grant")
            }
            Err(_) => Next::Offline,
        }
    }

    async fn task(&self, h: &Harness<'_>, a: &mut Attempt, stop: bool) -> Result<Next> {
        let mission = &self.pipeline.spec.mission;
        // A durable queue acknowledgement still occupies a pipeline slot.
        // Successors require the verified terminal receipt below.
        let defer_launch = self.fresh && self.pipeline.spec.parallelism > 1;
        let start = || async {
            if !self.stage.inputs.is_empty() || !a.bound_inputs.is_empty() {
                bindings::verify(self.db, self.pipeline, self.stage, &a.bound_inputs)
                    .map_err(|_| crate::Refusal("INTEGRITY"))?;
            }
            h.start_with_admission(
                mission,
                &a.id,
                &a.target.grant,
                self.stage.args.clone(),
                defer_launch,
                &a.bound_inputs,
            )
            .await
        };
        let mut receipt = if self.fresh {
            start().await?
        } else if stop {
            if a.state == "dispatching" && !a.bound_inputs.is_empty() {
                // A missing task is inconclusive while a receiver can still
                // be downloading. Stop admission before reporting cancellation.
                let request = crate::inputs::Delivery {
                    task: crate::Submit {
                        mission_id: mission.clone(),
                        task_id: a.id.clone(),
                        attempt_id: crate::harness::attempt(&a.id)?,
                        grant_id: a.target.grant.clone(),
                        args: self.stage.args.clone(),
                        priority: 0,
                        queue: None,
                    },
                    inputs: a.bound_inputs.clone(),
                };
                let ack = h.worker.call("input.cancel", json!(request)).await?;
                if ack == json!({"cancelled":true}) {
                    a.state = "cancelled".into();
                    return Ok(Next::Cancelled);
                }
                if ack != json!({"cancelled":false}) {
                    return Ok(Next::Review("input cancellation unconfirmed"));
                }
            }
            h.cancel(mission, &a.id).await?
        } else {
            match h.status(mission, &a.id).await {
                Err(e)
                    if a.state == "dispatching"
                        && e.downcast_ref::<Failure>()
                            .is_some_and(|f| f.code == "NOT_FOUND") =>
                {
                    // The idempotent task.submit uses exactly the same key.
                    // Acknowledged tasks never enter this branch.
                    start().await?
                }
                other => other?,
            }
        };
        if (!a.bound_inputs.is_empty() || !receipt["bound_inputs"].is_null())
            && receipt["bound_inputs"] != json!(a.bound_inputs)
        {
            return Ok(Next::Review("unexpected pipeline inputs on task receipt"));
        }
        if receipt["grant"] != a.target.grant || receipt["args"] != json!(self.stage.args) {
            return Ok(Next::Review(
                "unexpected arguments or grant on task receipt",
            ));
        }
        if let Some(expected) = &self.stage.requires.snapshot
            && !matches_snapshot(&receipt, expected)
        {
            return Ok(Next::Review("unexpected input snapshot on task receipt"));
        }
        let state = receipt["state"].as_str().unwrap_or("unknown").to_owned();
        a.state = state.clone();
        if receipt["terminal"] != true {
            return Ok(Next::Poll(None));
        }
        if let Some(prior) = &a.receipt
            && (prior["state"] != receipt["state"] || prior["artifacts"] != receipt["artifacts"])
        {
            return Ok(Next::Review("worker returned a different terminal receipt"));
        }
        a.receipt = Some(receipt.clone());
        match state.as_str() {
            "failed" | "timed_out" => return Ok(Next::Retry("task failed or timed out")),
            "cancelled" => return Ok(Next::Cancelled),
            "denied" | "blocked" => return Ok(Next::Failed("worker blocked execution")),
            "succeeded" if receipt["exit_code"] == 0 => {}
            _ => return Ok(Next::Review("task outcome unknown")),
        }
        if receipt["program_digest"] != json!(a.program_digest) {
            return Ok(Next::Review("unexpected script digest"));
        }
        let Ok(items) = client::artifacts(&receipt) else {
            return Ok(Next::Review("invalid artifact receipt"));
        };
        let mut outputs = Vec::new();
        let mut remaining = FETCH_LIMIT;
        for name in &self.stage.expect {
            let Some(item) = items.iter().find(|item| &item.name == name) else {
                return Ok(Next::Failed("required output missing"));
            };
            let Some(left) = remaining.checked_sub(item.size) else {
                return Ok(Next::Failed(
                    "expected results exceed the 64 MiB collection limit",
                ));
            };
            remaining = left;
            let dir = self.db.output_dir(&a.id)?;
            if let Err(error) = h.worker.fetch(mission, item, &dir).await {
                if error
                    .downcast_ref::<Failure>()
                    .is_some_and(|f| !f.retryable)
                {
                    return Ok(Next::Review(
                        "worker no longer permits this artifact transfer",
                    ));
                }
                if error.is::<client::Interrupted>() || error.is::<tokio::time::error::Elapsed>() {
                    return Ok(Next::Offline);
                }
                return Ok(Next::Review(
                    "artifact verification failed, dependent stages stopped",
                ));
            }
            if item.name == "benchmark.json" {
                let measurement = self.db.read(&a.id, item).and_then(|bytes| {
                    Measurement::check(
                        &bytes,
                        &a.id,
                        receipt["attempt_id"].as_str().unwrap_or_default(),
                        &self.stage.args,
                    )
                });
                let Ok(benchmark) = measurement else {
                    return Ok(Next::Failed("invalid benchmark receipt or measurement"));
                };
                receipt["benchmark"] = json!(benchmark);
            }
            outputs.push(item);
        }
        // Record only outputs that the operator requested and we verified.
        receipt["artifacts"] = json!(outputs);
        receipt["verified"] = json!(true);
        a.receipt = Some(receipt);
        Ok(Next::Success)
    }

    /// Only structured evidence and explicitly linked, validated answers
    /// cross this boundary. Raw logs, arbitrary files, paths and sessions do not.
    fn brief(&self) -> Result<Value> {
        let mut inputs = Vec::new();
        for dep in &self.stage.needs {
            let prior = self.pipeline.stages[dep]
                .attempts
                .last()
                .context("missing prior attempt")?;
            let r = prior.receipt.as_ref().context("missing prior result")?;
            let files: Vec<_> = r["artifacts"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|f| json!({"name":f["name"],"size":f["size"],"digest":f["digest"]}))
                .collect();
            inputs.push(
                json!({"stage":dep,"device":prior.target.device,"agent":prior.target.agent,
                "script":prior.program_digest,"elapsed_ms":r["metrics"]["elapsed_ms"].as_u64(),
                "cpu_ms":r["metrics"]["cpu_ms"].as_u64(),"verified_files":files,
                "benchmark":r["benchmark"],"answer":r["answer"]}),
            );
        }
        let brief = json!({"pipeline":self.pipeline.spec.id,"inputs":inputs});
        ensure!(brief.to_string().len() <= MAX_BRIEF, "handoff too large");
        Ok(brief)
    }

    async fn agent(&self, h: &Harness<'_>, a: &mut Attempt, q: &Analysis) -> Result<Next> {
        let agent = a.target.agent.as_ref().context("missing agent")?;
        let remote = a.target.device != self.dev.id().to_string();
        let result = if self.fresh {
            let Ok(brief) = self.brief() else {
                return Ok(Next::Failed("handoff unavailable or larger than 48 KiB"));
            };
            let call = Call {
                id: a.id.clone(),
                grant_id: a.target.grant.clone(),
                mission_id: self.pipeline.spec.mission.clone(),
                agent: agent.clone(),
                question: q.question.clone(),
                brief,
                timeout_secs: q.timeout_secs,
                handoff: (self.pipeline.stages[&self.stage.id].attempts.len() > 1)
                    .then_some(Status::Exhausted),
                scope: Scope::Analysis,
            };
            // The local worker already records incoming calls in our own
            // ledger. Only a remote submission needs a second local receipt.
            if remote {
                let pool = self.pipeline.stages[&self.stage.id]
                    .candidates
                    .iter()
                    .find(|candidate| candidate.target == a.target)
                    .and_then(|candidate| candidate.pool.as_deref())
                    .context("missing agent pool on fresh dispatch")?;
                Quota::open(self.dev.home())?.begin_request(
                    &a.id,
                    &self.pipeline.spec.id,
                    &format!("{agent}@{}", a.target.device),
                    pool,
                )?;
            }
            match h.worker.call("pilot.submit", json!(call)).await {
                Err(e) if e.downcast_ref::<Failure>().is_some_and(|f| !f.retryable) => {
                    let exhausted = e.downcast_ref::<Failure>().is_some_and(|f| {
                        matches!(f.code.as_str(), "QUOTA_EXHAUSTED" | "BUDGET_EXCEEDED")
                    });
                    if remote {
                        Quota::open(self.dev.home())?.refuse_request(&a.id, exhausted)?;
                    }
                    if exhausted {
                        a.state = "exhausted".into();
                        return Ok(Next::Retry("agent quota exhausted"));
                    }
                    return Err(e);
                }
                other => other?,
            }
        } else {
            // Even after a crash between checkpoint and submit, never issue
            // a second inference. An unknown call needs a human decision.
            h.worker.call("pilot.result", json!({"id":a.id})).await?
        };
        if result["id"] != a.id {
            return Ok(Next::Review("wrong delegated receipt"));
        }
        a.state = result["state"].as_str().unwrap_or("unknown").to_owned();
        match a.state.as_str() {
            "pending" => return Ok(Next::Poll(None)),
            "finished" => {}
            _ => return Ok(Next::Review("unconfirmed agent outcome")),
        }
        let Ok(outcome) = serde_json::from_value::<Outcome>(result["outcome"].clone()) else {
            return Ok(Next::Review("malformed agent response"));
        };
        if &outcome.agent != agent {
            return Ok(Next::Review("unexpected agent identity"));
        }
        if remote {
            analysis::reconcile_receipt(self.dev.home(), &a.target.device, &a.id, &result)?;
        }
        a.receipt = Some(json!({"status":outcome.status,"usage":outcome.usage}));
        match outcome.status {
            Status::Exhausted => Ok(Next::Retry("agent quota exhausted")),
            Status::Failed => Ok(Next::Failed("agent failed")),
            Status::Completed => {
                let Some(answer) = outcome.output.filter(analysis::valid_summary) else {
                    return Ok(Next::Failed("invalid answer schema"));
                };
                if answer.to_string().len() > MAX_BRIEF {
                    return Ok(Next::Failed("answer exceeds 48 KiB"));
                }
                a.receipt.as_mut().unwrap()["answer"] = answer;
                Ok(Next::Success)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_pending_legacy_queue_ack_can_omit_the_snapshot() {
        let mut receipt = json!({"state":"queued","terminal":false});
        assert!(matches_snapshot(&receipt, "expected"));
        receipt["program_snapshot"] = json!("different");
        assert!(!matches_snapshot(&receipt, "expected"));
        receipt["program_snapshot"] = json!(null);
        receipt["program_digest"] = json!("same-script");
        assert!(!matches_snapshot(&receipt, "expected"));
        for (state, terminal) in [("running", false), ("queued", true), ("succeeded", true)] {
            let mut receipt = json!({"state":state,"terminal":terminal});
            assert!(!matches_snapshot(&receipt, "expected"));
            receipt["program_snapshot"] = json!("expected");
            assert!(matches_snapshot(&receipt, "expected"));
        }
    }
}
