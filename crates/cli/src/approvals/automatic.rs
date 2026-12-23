use super::{Scope, Target, ai};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};
use sundancer_beacon::Device;
use sundancer_runtime::{
    approvals::Action,
    project,
    strata::{Entry, Manifest},
};

pub(super) struct Policy {
    pub target: Target,
    pub scope: Scope,
    pub agent: String,
    pub id: Option<String>,
    pub snapshot: Option<String>,
}

impl Policy {
    fn matches(&self, r: &Value, remaining: u32) -> bool {
        let Some(id) = r["id"].as_str() else {
            return false;
        };
        self.id.as_ref().is_none_or(|s| s == id)
            && (self.snapshot.is_none() || r["kind"] == "ci")
            && r["mission"] == self.scope.mission
            && r["controller"] == self.scope.controller
            && r["max_runs"]
                .as_u64()
                .is_some_and(|n| n > 0 && n <= remaining as u64)
            && r["timeout_secs"]
                .as_u64()
                .is_some_and(|n| n > 0 && n <= self.scope.timeout)
    }

    // Never trust an abbreviated inbox row for the actual review. Validate
    // the retrieved scope and each file, then bind the reply to its token.
    async fn evidence(&self, dev: &Device, r: &Value) -> Result<Value> {
        let id = r["id"].as_str().context("missing request ID")?;
        let show = |file| {
            self.target.request(
                dev,
                Action::Show {
                    id: id.into(),
                    file,
                },
            )
        };
        let mut review = show(None).await?;
        let stamp = review["confirmation"]
            .as_str()
            .context("missing confirmation")?
            .to_owned();
        for field in ["id", "kind", "mission", "controller", "expires_ms"] {
            ensure!(review[field] == r[field], "request changed");
        }
        let ci = review["kind"] == "ci";
        let offer = &review["offer"];
        let policy = if ci { &offer["policy"] } else { offer };
        ensure!(
            offer["id"] == id
                && policy["timeout_secs"] == r["timeout_secs"]
                && policy["max_runs"] == r["max_runs"]
                && policy["mission"] == self.scope.mission,
            "offer changed"
        );
        if ci {
            let manifest: Manifest = serde_json::from_value(review["manifest"].clone())?;
            let plan: project::Policy = serde_json::from_value(policy.clone())?;
            plan.check_manifest(&manifest)?;
            ensure!(
                self.snapshot.as_ref().is_none_or(|s| s == &manifest.id),
                "snapshot does not match"
            );
            ensure!(
                plan.dependencies.as_ref().is_none_or(|d| d.offline),
                "package downloads need manual review"
            );
            let mut source = serde_json::Map::new();
            let mut total = serde_json::to_vec(&review)?.len();
            for item in manifest.entries {
                let Entry::File {
                    path,
                    size,
                    digest,
                    executable,
                } = item
                else {
                    anyhow::bail!("external input")
                };
                // The operator must explicitly pin the full manifest before
                // large binary trace inputs may be represented by digest.
                if self.snapshot.is_some() && !executable && path.ends_with(".npy") {
                    continue;
                }
                total += size as usize;
                ensure!(
                    total <= ai::MAX_EVIDENCE && source.len() < 64,
                    "project needs manual review"
                );
                let file = show(Some(path.clone())).await?;
                let content = file["source"]["content"]
                    .as_str()
                    .context("missing source")?;
                ensure!(
                    file["confirmation"] == stamp
                        && file["source"]["path"] == path
                        && content.len() as u64 == size
                        && project::digest(content.as_bytes()) == digest,
                    "worker returned different source"
                );
                source.insert(path, Value::String(content.into()));
            }
            review["operator_pinned_snapshot"] = json!(self.snapshot);
            review["files"] = Value::Object(source);
        } else {
            ensure!(
                review["kind"] == "script"
                    && review["offer"]["recipe"]["source"]
                        .as_str()
                        .is_some_and(|s| !s.is_empty()),
                "missing script source"
            );
        }
        ensure!(
            serde_json::to_vec(&review)?.len() <= ai::MAX_EVIDENCE,
            "request needs manual review"
        );
        Ok(review)
    }

    pub async fn review(&self, dev: &Device, limit: u32, watch: u64) -> Result<Value> {
        let start = Instant::now();
        let window = Duration::from_secs(watch);
        let mut seen = BTreeSet::new();
        let mut results = vec![];
        let mut remaining = self.scope.max_runs;
        let mut calls = 0;
        let controller_rev = dev.member(&self.scope.controller)?;
        let worker_rev = dev.member(&self.target.worker)?;
        let membership = || -> Result<()> {
            ensure!(
                dev.member(&self.scope.controller)? == controller_rev
                    && dev.member(&self.target.worker)? == worker_rev,
                "membership changed"
            );
            Ok(())
        };
        let expired = || watch > 0 && start.elapsed() >= window;
        'poll: loop {
            membership()?;
            let inbox = self.target.request(dev, Action::Pending).await?;
            for r in inbox["requests"].as_array().context("invalid inbox")? {
                if calls >= limit || remaining == 0 || expired() || seen.len() >= 256 {
                    break 'poll;
                }
                if !self.matches(r, remaining) {
                    continue;
                }
                let id = r["id"].as_str().context("missing request ID")?.to_owned();
                if !seen.insert(id.clone()) {
                    continue;
                }
                let Ok(evidence) = self.evidence(dev, r).await else {
                    results.push(json!({"id":id,"state":"needs_human","reason":"incomplete, changed or unsupported evidence"}));
                    continue;
                };
                if expired() {
                    break 'poll;
                }
                membership()?;
                calls += 1;
                let verdict = ai::judge(dev, &self.agent, &evidence).await;
                if !matches!(verdict, Ok(ai::Verdict::Approve)) || expired() {
                    results
                        .push(json!({"id":id,"state":"needs_human","reason":"no valid approval"}));
                    continue;
                }
                membership()?;
                let confirmation = evidence["confirmation"]
                    .as_str()
                    .context("missing confirmation")?
                    .to_owned();
                let decision = self
                    .target
                    .request(
                        dev,
                        Action::Auto {
                            id: id.clone(),
                            confirmation: confirmation.clone(),
                            agent: self.agent.clone(),
                        },
                    )
                    .await?;
                ensure!(
                    decision["state"] == "approved"
                        && decision["id"] == id
                        && decision["confirmation"] == confirmation,
                    "unknown outcome, check the worker audit"
                );
                remaining -= r["max_runs"].as_u64().context("missing run limit")? as u32;
                results.push(decision);
            }
            if watch == 0
                || expired()
                || calls >= limit
                || remaining == 0
                || seen.len() >= 256
                || self.id.is_some() && !seen.is_empty()
            {
                break;
            }
            tokio::time::sleep(Duration::from_secs(2).min(window.saturating_sub(start.elapsed())))
                .await;
            if expired() {
                break;
            }
        }
        Ok(
            json!({"worker":self.target.worker,"agent":self.agent,"decisions":results,
            "review_attempts":calls,"approved_runs":self.scope.max_runs-remaining}),
        )
    }
}
