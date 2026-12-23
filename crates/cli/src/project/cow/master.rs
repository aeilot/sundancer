//! The built-in Master names devices and text. Every operation below is the
//! same one the command line uses, with the same checks and reviews.
use super::*;
use sundancer_runtime::conversation::{Turn, coding::Scope};

pub(crate) enum Outcome {
    /// Already done inside an approved scope, or read only.
    Report(Value),
    /// New execution or a write-back. The operator decides.
    Review(Box<Command>, Value),
}

fn clip(value: &Value) -> Value {
    let Some(text) = value.as_str() else {
        return Value::Null;
    };
    let mut out: String = text.chars().take(1000).collect();
    if out.len() < text.len() {
        out.push('…');
    }
    json!(out)
}

/// Names only, so a first round can propose exact paths.
fn files(root: &Path, config: &Config) -> Vec<String> {
    let mut pending: Vec<PathBuf> = config.files.iter().rev().map(PathBuf::from).collect();
    let mut found = Vec::new();
    while let Some(path) = pending.pop() {
        if found.len() == 200 {
            break;
        }
        let Ok(meta) = root.join(&path).symlink_metadata() else {
            continue;
        };
        if meta.is_file() {
            found.extend(path.to_str().map(str::to_owned));
        } else if meta.is_dir() {
            let mut children: Vec<_> = fs::read_dir(root.join(&path))
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| !e.file_name().as_encoded_bytes().starts_with(b"."))
                .map(|e| path.join(e.file_name()))
                .collect();
            children.sort();
            pending.extend(children.into_iter().rev());
        }
    }
    found
}

fn open(dev: &Device, root: &Path, id: &str) -> Result<Saved> {
    let saved = Saved::open(dev, id, false)?;
    let origin = &saved.session.origin;
    ensure!(origin.root == root, "open the originating project first");
    ensure!(
        matches!(origin.role, Role::Edit) && !origin.assignments.is_empty(),
        "choose a workspace whose devices have their own assignments"
    );
    Ok(saved)
}

/// An explicit selection by the operator.
pub(crate) fn select(dev: &Device, root: &Path, id: Option<&str>) -> Result<()> {
    match id {
        Some(id) => open(dev, root, id).map(drop),
        None => Config::load(root).map(drop),
    }
}

/// The unfinished end of each chain of rounds that this chat worked on.
pub(crate) fn unfinished(dev: &Device, root: &Path, linked: &[String]) -> Vec<String> {
    let saved: Vec<_> = linked
        .iter()
        .filter_map(|id| open(dev, root, id).ok())
        .collect();
    let continued: BTreeSet<_> = saved
        .iter()
        .filter_map(|s| s.session.origin.previous.as_ref())
        .map(|p| p.workspace.clone())
        .collect();
    saved
        .iter()
        .filter(|s| s.session.applied.is_none() && !continued.contains(&s.session.id))
        .map(|s| s.session.id.clone())
        .collect()
}

/// Everything the Master may know about the selected workspace. Replies are
/// bounded, and provider session IDs were never available here.
pub(crate) async fn context(dev: &Device, root: &Path, id: Option<&str>) -> Result<Scope> {
    let Some(id) = id else {
        let config = Config::load(root)?;
        return Ok(Scope {
            context: json!({"workspace":null,"can_assign":true,"project":config.name,
                "project_files":files(root, &config),"default_devices":config.on}),
            devices: BTreeSet::new(),
        });
    };
    let mut saved = open(dev, root, id)?;
    let body = Box::pin(saved.status(dev)).await?;
    let origin = &saved.session.origin;
    let fleet = Fleet::read(dev)?;
    let mut agents: BTreeMap<_, _> = origin
        .conversations
        .iter()
        .map(|(device, thread)| (device, &thread.agent))
        .collect();
    agents.extend(origin.assignments.iter().map(|a| (&a.device, &a.agent)));
    let mut devices = Vec::new();
    for task in &origin.assignments {
        let empty = Value::Null;
        let row = body["workers"]
            .as_array()
            .and_then(|rows| rows.iter().find(|w| w["device"] == task.device))
            .unwrap_or(&empty);
        let session = &row["session"];
        let text = |id: &Value| {
            row["sent"]
                .as_array()
                .and_then(|sent| sent.iter().find(|m| &m["id"] == id))
                .map_or(Value::Null, |m| clip(&m["text"]))
        };
        devices.push(json!({
            "name":fleet.label(&task.device),"agent":task.agent,"goal":clip(&json!(task.goal)),
            "continued":task.from.is_some(),"state":row["state"],"reason":clip(&row["reason"]),
            "stage":session["stage"],"accepting":session["accepting"] == true,
            "observed":session["observed"],"error":clip(&session["error"]),
            "last_reply":clip(&session["reply"]),
            "messages":session["messages"].as_array().into_iter().flatten().map(|m| json!({
                "id":m["id"],"state":m["state"],"text":text(&m["id"])})).collect::<Vec<_>>(),
        }));
    }
    let test = match &saved.session.test {
        Some(test) => Box::pin(Saved::open(dev, test, false)?.status(dev)).await?["state"].clone(),
        None => Value::Null,
    };
    Ok(Scope {
        context: json!({"workspace":id,"state":body["state"],"edit_paths":origin.edit,
            "can_assign":body["state"] == "succeeded","devices":devices,
            "previous_agents":agents.iter().map(|(device, agent)|
                (fleet.label(device).to_owned(), json!(agent))).collect::<serde_json::Map<_, _>>(),
            "retest":test,"applied":!body["applied"].is_null()}),
        devices: origin
            .assignments
            .iter()
            .map(|a| a.device.clone())
            .collect(),
    })
}

fn command(action: Action) -> Command {
    Command {
        json: false,
        preview: false,
        action,
    }
}

/// Carry out one validated answer. Message IDs come from the saved turn, so
/// repeating it can never create a second instruction.
pub(crate) async fn act(
    dev: &Device,
    root: &Path,
    workspace: Option<&str>,
    turn: &Turn,
) -> Result<Option<Outcome>> {
    let Some(request) = &turn.coding else {
        return Ok(None);
    };
    // "-" means standard input to the shared command.
    ensure!(
        request.messages.iter().all(|m| m.text != "-"),
        "empty message"
    );
    let selected = || {
        workspace
            .map(str::to_owned)
            .context("no coding workspace is selected")
    };
    if !request.assignments.is_empty() {
        let requests: Vec<_> = request
            .assignments
            .iter()
            .map(|a| Assign {
                on: format!("@{}", a.on),
                agent: a.agent.clone(),
                goal: a.goal.clone(),
                fresh: a.new_session,
            })
            .collect();
        ensure!(
            workspace.is_none() || request.edit.is_empty(),
            "a later round keeps the approved paths. Use /cow use new to change them"
        );
        ensure!(
            workspace.is_some() || !request.edit.is_empty(),
            "name the files these agents may change"
        );
        let run = command(Action::Run(Edit {
            project: root.to_owned(),
            on: requests.iter().map(|r| r.on.clone()).collect(),
            use_delegation: true,
            git: root.join(".git").exists(),
            edit: request.edit.clone(),
            from: workspace.map(str::to_owned),
            output: Vec::new(),
            mode: Mode::Agents,
            assign: Vec::new(),
            assignments: None,
            new_session: Vec::new(),
            tool: Tool {
                agent: None,
                goal: None,
                argv: Vec::new(),
            },
            requests,
        }));
        return review(dev, root, run).await.map(Some);
    }
    if !request.open.is_empty() {
        let id = selected()?;
        let action = match request.open.as_str() {
            "diff" => Action::Diff { id },
            "apply" => Action::Apply { id, confirm: None },
            "test" => Action::Test {
                on: open(dev, root, &id)?
                    .session
                    .origin
                    .assignments
                    .iter()
                    .map(|a| format!("@{}", a.device))
                    .collect(),
                id,
                use_delegation: true,
            },
            _ => bail!("unknown workspace view"),
        };
        return review(dev, root, command(action)).await.map(Some);
    }
    let id = selected()?;
    let mut steps: Vec<(&str, Action)> = Vec::new();
    for (i, message) in request.messages.iter().enumerate() {
        steps.push((
            &message.on,
            Action::Tell {
                id: id.clone(),
                on: format!("@{}", message.on),
                text: message.text.clone(),
                message_id: Some(format!("{}-{}", turn.id, i + 1)),
            },
        ));
    }
    for on in &request.finish {
        steps.push((
            on,
            Action::Finish {
                id: id.clone(),
                on: format!("@{on}"),
            },
        ));
    }
    let fleet = Fleet::read(dev)?;
    let mut results = Vec::new();
    for (device, action) in steps {
        let step = command(action);
        let mut result = Box::pin(step.dispatch(dev, Some(root))).await;
        // A lost reply is settled by asking about the same message ID.
        if matches!(&result, Ok(body) if body["state"] == "unconfirmed") {
            result = Box::pin(step.dispatch(dev, Some(root))).await;
        }
        // One device's problem does not hold back another's message.
        results.push(result.unwrap_or_else(|error| {
            json!({"state":"refused","on":format!("@{}", fleet.label(device)),
                "reason":format!("{error:#}")})
        }));
    }
    Ok(Some(Outcome::Report(
        json!({"state":"messages","workspace":id,
        "results":results,"next":format!("/cow status {id}")}),
    )))
}

async fn review(dev: &Device, root: &Path, command: Command) -> Result<Outcome> {
    let body = Box::pin(command.dispatch(dev, Some(root))).await?;
    Ok(match command.followup(&body) {
        Some(next) => Outcome::Review(Box::new(next), body),
        None => Outcome::Report(body),
    })
}
