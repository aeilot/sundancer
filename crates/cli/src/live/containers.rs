//! Pick an execution environment for future local script approvals only.
use super::{Answer, picker};
use anyhow::{Result, bail};
use sundancer_runtime::execution::{
    Target,
    docker::{self, Kind},
    microvm,
};

pub(super) fn microvm(root: &std::path::Path, input: &str) -> Result<Answer> {
    if input.is_empty() {
        let info = microvm::status();
        let label = if info["installed"] == true {
            ui_text!("BoxLite found")
        } else {
            ui_text!("BoxLite missing")
        };
        let mut lines = vec![
            label.into(),
            ui_text!("Offline guest   ·   1 vCPU   ·   256 MiB").into(),
        ];
        if let Some(error) = info["host_check"].as_str() {
            lines.push(error.into());
        }
        lines.push(ui_text!("Use /microvm PATH with a trusted local Linux OCI image directory. Use /microvm off for native tasks.").into());
        return Ok(Answer::Page(
            ui_text!("BoxLite · experimental").into(),
            lines,
        ));
    }
    if input == "off" {
        return Ok(Answer::Environment(None));
    }
    let words = shlex::split(input).unwrap_or_default();
    let [path] = words.as_slice() else {
        bail!(ui_text!("Use /microvm PATH"))
    };
    Ok(Answer::Environment(Some(Target::Microvm(
        microvm::Target::resolve(&root.join(path))?,
    ))))
}

pub(super) fn perform(input: &str, selected: Option<Target>) -> Result<Answer> {
    let words: Vec<_> = input.split_whitespace().collect();
    match words.as_slice() {
        ["native"] => return Ok(Answer::Environment(None)),
        ["image", name] => {
            return Ok(Answer::Environment(Some(Target::Docker(
                docker::Target::resolve(Kind::Image, name)?,
            ))));
        }
        ["container", name] => {
            return Ok(Answer::Environment(Some(Target::Docker(
                docker::Target::resolve(Kind::Container, name)?,
            ))));
        }
        [] => {}
        _ => bail!(ui_text!(
            "Use /docker, /docker image NAME, /docker container NAME or /docker native"
        )),
    }
    let mut menu = picker::Picker::new(ui_text!("Execution for new local grants"));
    let mark = |yes| if yes { "✓" } else { "" };
    menu.add(
        ui_text!("Native"),
        ui_text!("Host permissions"),
        mark(selected.is_none()),
        picker::Action::Docker("native".into()),
    );
    let available = docker::list()?;
    for (key, mode, kind, label) in [
        ("images", "image", Kind::Image, ui_text!("Fresh · offline")),
        (
            "containers",
            "container",
            Kind::Container,
            ui_text!("Running · shared"),
        ),
    ] {
        for name in available[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str())
        {
            let active = selected.as_ref().is_some_and(
                |t| matches!(t, Target::Docker(d) if d.kind == kind && d.name == name),
            );
            menu.add(
                label,
                name,
                mark(active),
                picker::Action::Docker(format!("{mode} {name}")),
            );
        }
    }
    Ok(Answer::Picker(menu))
}
