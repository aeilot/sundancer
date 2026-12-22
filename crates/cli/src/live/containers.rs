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
            ui_text!("BoxLite found", "已找到 BoxLite")
        } else {
            ui_text!("BoxLite missing", "未找到 BoxLite")
        };
        let mut lines = vec![
            label.into(),
            ui_text!(
                "Offline guest   ·   1 vCPU   ·   256 MiB",
                "离线虚拟机   ·   1 vCPU   ·   256 MiB"
            )
            .into(),
        ];
        if let Some(error) = info["host_check"].as_str() {
            lines.push(error.into());
        }
        lines.push(ui_text!("Use /microvm PATH with a trusted local Linux OCI image directory. Use /microvm off for native tasks.", "用 /microvm 路径 选择可信的本地 Linux OCI 镜像目录。用 /microvm off 切换为原生执行。").into());
        return Ok(Answer::Page(
            ui_text!("BoxLite · experimental", "BoxLite · 实验性").into(),
            lines,
        ));
    }
    if input == "off" {
        return Ok(Answer::Environment(None));
    }
    let words = shlex::split(input).unwrap_or_default();
    let [path] = words.as_slice() else {
        bail!(ui_text!("Use /microvm PATH", "用法 /microvm 路径"))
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
            "Use /docker, /docker image NAME, /docker container NAME or /docker native",
            "用 /docker、/docker image 名称、/docker container 名称 或 /docker native"
        )),
    }
    let mut menu = picker::Picker::new(ui_text!(
        "Execution for new local grants",
        "新本机授权的执行环境"
    ));
    let mark = |yes| if yes { "✓" } else { "" };
    menu.add(
        ui_text!("Native", "原生"),
        ui_text!("Host permissions", "使用主机权限"),
        mark(selected.is_none()),
        picker::Action::Docker("native".into()),
    );
    let available = docker::list()?;
    for (key, mode, kind, label) in [
        (
            "images",
            "image",
            Kind::Image,
            ui_text!("Fresh · offline", "新建 · 离线"),
        ),
        (
            "containers",
            "container",
            Kind::Container,
            ui_text!("Running · shared", "运行中 · 共享"),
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
