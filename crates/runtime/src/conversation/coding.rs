//! What the master may ask of one selected coding workspace. It names
//! devices and text only. The operator's terminal resolves everything else
//! from the approved workspace and reviews any new execution.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Selected by the operator before inference. The context is untrusted data.
#[derive(Clone, Debug, Default)]
pub struct Scope {
    pub context: Value,
    /// Devices whose approved conversation can receive a message.
    pub devices: BTreeSet<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Message {
    pub on: String,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Assignment {
    pub on: String,
    pub agent: String,
    pub goal: String,
    pub new_session: bool,
}

/// Each `on` is a full device ID once bound to the current roster.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Coding {
    pub messages: Vec<Message>,
    pub finish: Vec<String>,
    pub assignments: Vec<Assignment>,
    pub edit: Vec<String>,
    /// Open the diff, prepare a retest or review the write-back.
    pub open: String,
}

impl Coding {
    pub(super) fn valid(&self) -> bool {
        let steps = [
            !self.messages.is_empty() || !self.finish.is_empty(),
            !self.assignments.is_empty(),
            !self.open.is_empty(),
        ];
        steps.into_iter().filter(|s| *s).count() <= 1
            && (self.edit.is_empty() || !self.assignments.is_empty())
            && self.messages.len() <= 16
            && self.finish.len() <= 16
            && self.assignments.len() <= 16
            && self.edit.len() <= 64
            && ["", "diff", "test", "apply"].contains(&self.open.as_str())
            && self.messages.iter().all(|m| {
                crate::session::valid_text(&m.text, crate::session::MAX_MESSAGE_BYTES as usize)
            })
            && self.assignments.iter().all(|a| {
                crate::session::AGENTS.contains(&a.agent.as_str())
                    && crate::session::valid_text(&a.goal, 16 * 1024)
            })
    }

    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
            && self.finish.is_empty()
            && self.assignments.is_empty()
            && self.open.is_empty()
    }

    /// Replace names with the devices they meant when the user asked. An
    /// explicit @device in the request limits who can be instructed.
    pub(super) fn bind(
        mut self,
        labels: &BTreeMap<String, String>,
        selected: &[String],
        scope: &Scope,
    ) -> Result<Self> {
        let resolve = |name: &mut String| -> Result<()> {
            let plain = name.strip_prefix('@').unwrap_or(name);
            let mut found = labels.iter().filter(|(_, label)| *label == plain);
            let id = found.next().context("unknown coding device")?.0;
            ensure!(found.next().is_none(), "ambiguous coding device");
            ensure!(
                selected.is_empty() || selected.contains(id),
                "the master chose a device outside the request"
            );
            *name = id.clone();
            Ok(())
        };
        for on in self
            .messages
            .iter_mut()
            .map(|m| &mut m.on)
            .chain(&mut self.finish)
        {
            resolve(on)?;
            ensure!(
                scope.devices.contains(on),
                "this device has no work in the selected workspace"
            );
        }
        let mut seen = BTreeSet::new();
        for a in &mut self.assignments {
            resolve(&mut a.on)?;
            ensure!(seen.insert(a.on.clone()), "duplicate assignment");
        }
        Ok(self)
    }

    /// A short record for later turns, with current names.
    pub(super) fn brief(&self, labels: &BTreeMap<String, String>) -> Value {
        json!({
            "requested_messages":self.messages.iter().map(|m| json!({
                "on":labels.get(&m.on),"text":super::store::short(&m.text)})).collect::<Vec<_>>(),
            "requested_finish":self.finish.iter().map(|id| labels.get(id)).collect::<Vec<_>>(),
            "proposed_assignments":self.assignments.iter().map(|a| json!({
                "on":labels.get(&a.on),"agent":a.agent,"goal":super::store::short(&a.goal)}))
                .collect::<Vec<_>>(),
            "opened":self.open
        })
    }
}

pub(super) fn schema() -> Value {
    let strings = json!({"type":"array","items":{"type":"string"}});
    let object = |properties: Value| {
        let required: Vec<_> = properties.as_object().unwrap().keys().cloned().collect();
        json!({"type":"object","additionalProperties":false,"required":required,"properties":properties})
    };
    let text = json!({"type":"string"});
    json!({"anyOf":[object(json!({
        "messages":{"type":"array","items":object(json!({"on":text,"text":text}))},
        "finish":strings,
        "assignments":{"type":"array","items":object(json!({
            "on":text,"agent":{"type":"string","enum":crate::session::AGENTS},
            "goal":text,"new_session":{"type":"boolean"}}))},
        "edit":strings,
        "open":{"type":"string","enum":["","diff","test","apply"]}
    })),{"type":"null"}]})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels() -> BTreeMap<String, String> {
        [("a", "local"), ("b", "arch"), ("c", "studio")]
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .into()
    }

    fn tell(on: &str) -> Coding {
        Coding {
            messages: vec![Message {
                on: on.into(),
                text: "处理平分".into(),
            }],
            ..Default::default()
        }
    }

    #[test]
    fn a_message_reaches_only_requested_devices_of_the_selected_workspace() {
        let scope = Scope {
            devices: ["a", "b"].map(String::from).into(),
            ..Default::default()
        };
        let bind = |c: Coding, selected: &[&str]| {
            let selected: Vec<_> = selected.iter().map(|s| (*s).to_owned()).collect();
            c.bind(&labels(), &selected, &scope)
        };
        assert_eq!(bind(tell("arch"), &[]).unwrap().messages[0].on, "b");
        assert_eq!(bind(tell("@arch"), &["b"]).unwrap().messages[0].on, "b");
        assert!(bind(tell("local"), &["b"]).is_err());
        assert!(bind(tell("studio"), &[]).is_err());
        assert!(bind(tell("missing"), &[]).is_err());
    }

    #[test]
    fn one_answer_cannot_mix_messages_with_new_work() {
        let mut both = tell("arch");
        assert!(both.valid());
        both.assignments.push(Assignment {
            on: "local".into(),
            agent: "codex".into(),
            goal: "x".into(),
            new_session: false,
        });
        assert!(!both.valid());
        both.messages.clear();
        assert!(both.valid());
        both.assignments[0].agent = "sh".into();
        assert!(!both.valid());
        let files = Coding {
            edit: vec!["a".into()],
            ..Default::default()
        };
        assert!(!files.valid());
        let open = Coding {
            open: "rm".into(),
            ..Default::default()
        };
        assert!(!open.valid());
    }
}
