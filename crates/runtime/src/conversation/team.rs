//! The controller selects a bounded, fully funded team before inference. The
//! model writes questions. It cannot add targets, dependencies or retries.
use super::{Options, Turn, catalog::Choice};
use crate::pipeline::{Analysis, Spec, Stage, Target};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use sundancer_beacon::Device;

const MAX_ANALYSTS: usize = 4;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Draft {
    brief: String,
    assignments: Vec<Assignment>,
    synthesis: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Assignment {
    choice: usize,
    question: String,
}

pub(super) fn schema() -> Value {
    json!({"anyOf":[{"type":"null"},{"type":"object","additionalProperties":false,
    "required":["brief","assignments","synthesis"],"properties":{
        "brief":{"type":"string"},"synthesis":{"type":"string"},
        "assignments":{"type":"array","items":{"type":"object","additionalProperties":false,
            "required":["choice","question"],"properties":{
                "choice":{"type":"integer"},"question":{"type":"string"}
            }}}
    }}]})
}

pub(super) struct Group {
    lead: usize,
    branches: Vec<usize>,
    remote: bool,
}

impl Group {
    pub(super) fn select(
        local: &str,
        lead: &str,
        question: &str,
        options: &Options,
        choices: &mut Vec<Choice>,
    ) -> Result<Self> {
        let devices = &options.selected;
        ensure!(
            devices.is_empty() || devices.iter().any(|d| d == local),
            "team synthesis runs here. Include @local with remote devices or select @all"
        );
        ensure!(
            devices.len() <= MAX_ANALYSTS + 1,
            "select at most four remote devices"
        );
        let mut named = BTreeSet::new();
        for (_, word) in super::selectors(question) {
            let token = &word[1..];
            let (agent, model) = sundancer_pilot::model::split(token);
            if sundancer_pilot::LOCAL_AGENTS.contains(&agent) {
                ensure!(
                    model.is_none() || agent == lead,
                    "only the planning model can be overridden. Analysts use worker settings"
                );
                if let Some(id) = model {
                    ensure!(
                        id == options.model.as_deref().unwrap_or("default"),
                        "team planning model does not match the selected model"
                    );
                }
                named.insert(agent);
            } else {
                ensure!(
                    !token.contains('/'),
                    "select agents and devices separately, e.g. @codex @claude @all"
                );
            }
        }
        let remote = devices.iter().any(|id| id != local);
        let reserve = 1 + u32::from(remote); // local synthesis and, if needed, a shared brief
        choices.retain(|c| {
            c.target.agent.is_some()
                && (c.target.device == local || devices.contains(&c.target.device))
        });
        let head = choices
            .iter()
            .position(|c| c.target.device == local && c.target.agent.as_deref() == Some(lead))
            .with_context(|| {
                format!("grant {lead} analysis on @local for this mission with /agents allow")
            })?;
        ensure!(
            choices[head].remaining.unwrap_or(0) >= reserve,
            "the local lead needs {reserve} calls for coordination. Check /agents"
        );
        // Prefer independent analysts over spending an extra use of the lead.
        // Each device offers at most one grant per agent. At most 12 candidates
        // (four local and two per remote) keep enumeration bounded.
        let mut eligible: Vec<_> = choices
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let agent = c.target.agent.as_deref()?;
                (c.remaining.unwrap_or(0) > if i == head { reserve } else { 0 }
                    && (named.len() < 2 || named.contains(agent)))
                .then_some(i)
            })
            .collect();
        ensure!(
            eligible.len()
                <= sundancer_pilot::LOCAL_AGENTS.len()
                    + MAX_ANALYSTS * sundancer_pilot::DELEGATES.len(),
            "too many analysis grants"
        );
        eligible.sort_by_key(|i| (*i == head, choices[*i].target.device == local));
        for size in 2..=MAX_ANALYSTS {
            for mask in 0..1usize << eligible.len() {
                if mask.count_ones() as usize != size {
                    continue;
                }
                let branches: Vec<_> = eligible
                    .iter()
                    .enumerate()
                    .filter_map(|(n, &i)| (mask & (1 << n) != 0).then_some(i))
                    .collect();
                if devices
                    .iter()
                    .all(|d| d == local || branches.iter().any(|&i| &choices[i].target.device == d))
                    && named.iter().all(|&name| {
                        (named.len() == 1 && name == lead)
                            || branches
                                .iter()
                                .any(|&i| choices[i].target.agent.as_deref() == Some(name))
                    })
                {
                    return Ok(Self {
                        lead: head,
                        branches,
                        remote,
                    });
                }
            }
        }
        anyhow::bail!(
            "team needs two distinct funded analysts covering all selected devices and agents, plus {reserve} local lead calls. Check /agents or select @all"
        )
    }

    pub(super) fn context(&self) -> Value {
        json!({"local_lead":self.lead, "analysts":self.branches,"shared_brief":self.remote})
    }

    pub(super) fn bind(
        &self,
        dev: &Device,
        turn: &Turn,
        choices: &[Choice],
        mut draft: Draft,
    ) -> Result<Spec> {
        ensure!(
            draft.assignments.len() == self.branches.len(),
            "wrong team size"
        );
        let lead = &choices[self.lead].target;
        let mut stages = Vec::new();
        if self.remote {
            stages.push(stage("brief", lead, draft.brief, vec![])?);
        } else {
            ensure!(draft.brief.is_empty(), "local teams do not share a brief");
        }
        let mut needs = vec![];
        let mut questions = BTreeSet::new();
        for (n, &i) in self.branches.iter().enumerate() {
            let position = draft
                .assignments
                .iter()
                .position(|a| a.choice == i)
                .context("each chosen analyst must receive exactly one assignment")?;
            let q = draft.assignments.swap_remove(position).question;
            ensure!(
                questions.insert(q.trim().to_owned()),
                "give each analyst a distinct question"
            );
            let id = format!("analyst-{}", n + 1);
            let prior = if self.remote {
                vec!["brief".into()]
            } else {
                vec![]
            };
            stages.push(stage(&id, &choices[i].target, q, prior)?);
            needs.push(id);
        }
        stages.push(stage("synthesis", lead, draft.synthesis, needs)?);
        let spec = Spec {
            id: turn.id.clone(),
            mission: turn.mission.clone(),
            stages,
            parallelism: self.branches.len(),
        };
        spec.validate(dev)?;
        Ok(spec)
    }
}

fn stage(id: &str, target: &Target, question: String, needs: Vec<String>) -> Result<Stage> {
    ensure!(
        !question.contains("sd1."),
        "invitations cannot be shared with analysts"
    );
    Ok(Stage {
        id: id.into(),
        targets: vec![target.clone()],
        needs,
        analysis: Some(Analysis {
            question,
            timeout_secs: 120,
        }),
        max_attempts: 1,
        args: vec![],
        expect: vec![],
        inputs: vec![],
        requires: Default::default(),
        digest: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grant(device: &str, agent: &str, remaining: u32) -> Choice {
        Choice {
            target: Target {
                device: device.to_owned(),
                grant: format!("g-{device}-{agent}"),
                agent: Some(agent.to_owned()),
            },
            program: None,
            remaining: Some(remaining),
        }
    }

    #[test]
    fn selected_workers_and_named_analysts_must_all_be_funded() -> Result<()> {
        let mut opts = Options {
            selected: vec!["here".into(), "left".into(), "right".into()],
            ..Default::default()
        };
        let mut offers = vec![
            grant("hidden", "claude", 20),
            grant("here", "codex", 2),
            grant("here", "gemini", 1),
            grant("here", "opencode", 1),
            grant("left", "claude", 1),
            grant("right", "codex", 1),
        ];
        let trio = Group::select(
            "here",
            "codex",
            "@codex @claude @opencode review",
            &opts,
            &mut offers,
        )?;
        assert_eq!(trio.branches.len(), 3);
        let goal = "让@codex、@claude、@opencode和@gemini一起评审";
        let group = Group::select("here", "codex", goal, &opts, &mut offers)?;
        assert!(group.remote);
        assert_eq!(group.lead, 0);
        assert_eq!(offers.len(), 5);
        assert_eq!(
            group.branches.into_iter().collect::<BTreeSet<_>>(),
            BTreeSet::from([1, 2, 3, 4])
        );
        offers[4].remaining = Some(0);
        assert!(Group::select("here", "codex", goal, &opts, &mut offers).is_err());
        opts.selected.remove(0);
        assert!(Group::select("here", "codex", "review", &opts, &mut offers).is_err());
        Ok(())
    }

    #[test]
    fn default_team_stays_local_and_counts_synthesis_separately() -> Result<()> {
        let opts = Options::default();
        let mut offers = vec![
            grant("here", "codex", 1),
            grant("here", "claude", 1),
            grant("other", "codex", 10),
        ];
        assert!(Group::select("here", "codex", "review", &opts, &mut offers).is_err());
        assert_eq!(offers.len(), 2);
        offers[0].remaining = Some(2);
        let group = Group::select("here", "codex", "@codex @claude review", &opts, &mut offers)?;
        assert!(!group.remote);
        assert_eq!(group.branches.len(), 2);
        assert!(group.branches.contains(&group.lead));
        Ok(())
    }
}
