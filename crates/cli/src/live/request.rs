//! One-shot permission request. A model can suggest a paired endpoint only.
//! Paths and literal argument values come exclusively from the keyboard.
use super::{Answer, Fleet, Live, Sheet, Work, picker, share};
use anyhow::{Context, Result, ensure};
use crossterm::event::KeyCode::{self, *};
use std::{fs::File, io::Read};
use sundancer_beacon::Device;
use sundancer_runtime::review::{Dispatch, Limits, Recipe, printable};

fn fields() -> [&'static str; 4] {
    [
        ui_text!(
            "Script (.py .sh .bash .js .rb)",
            "脚本 (.py .sh .bash .js .rb)"
        ),
        ui_text!("Output names", "输出文件名"),
        ui_text!("Arguments (optional)", "参数（可选）"),
        ui_text!("Timeout in seconds", "超时秒数"),
    ]
}
pub(super) struct Form {
    peer: String,
    mission: String,
    fields: [String; 4],
    selected: usize,
    error: Option<String>,
}

impl Form {
    pub(super) fn lines(&self, fleet: &Fleet, width: usize) -> (String, Vec<String>, &'static str) {
        use unicode_width::UnicodeWidthStr;
        let mut lines = vec![super::render::preview(
            &ui_format!(
                "@{}   ·   {}   ·   1 run",
                "@{}   ·   {}   ·   运行 1 次",
                fleet.label(&self.peer),
                self.mission
            ),
            width,
        )];
        for (i, (field, text)) in fields().iter().zip(&self.fields).enumerate() {
            let prefix = if self.selected == i { "›" } else { " " };
            let tail = if self.selected == i { "▏" } else { "" };
            let label = format!("{prefix} {field}   ");
            let available = width.saturating_sub(label.width() + tail.width());
            let value = if text.width() > available {
                let mut used = 1;
                let mut start = text.len();
                for (i, ch) in
                    unicode_segmentation::UnicodeSegmentation::grapheme_indices(text.as_str(), true)
                        .rev()
                {
                    used += ch.width();
                    if used > available {
                        break;
                    }
                    start = i;
                }
                format!("…{}", &text[start..])
            } else {
                text.to_string()
            };
            lines.push(format!("{label}{value}{tail}"));
        }
        if let Some(err) = &self.error {
            lines.push(ui_format!("Check   {err}", "请检查   {err}"));
        }
        lines.extend([ui_text!("Use a local file path. Separate names and literal arguments with spaces. Quote values containing spaces.", "请输入本地文件路径。文件名和参数用空格分隔，含空格的值请加引号。").into(),
            ui_text!("Review the exact source and permissions before sending. No model calls.", "发送前请核对完整源码和权限。本操作不调用模型。").into(), self.peer.clone()]);
        (
            ui_text!("Request access", "申请授权").into(),
            lines,
            if width < 49 {
                ui_text!(
                    "Tab Next   Enter Review   Esc",
                    "Tab 下一项   Enter 审阅   Esc"
                )
            } else {
                ui_text!(
                    "↑↓ Field   Ctrl+U Clear   Enter Review   Esc",
                    "↑↓ 选择   Ctrl+U 清空   Enter 审阅   Esc"
                )
            },
        )
    }
    pub(super) fn input(&mut self, s: &str) {
        let field = &mut self.fields[self.selected];
        if s.contains("sd1.") || field.len() + s.len() > 2048 || !s.chars().all(printable) {
            self.error = Some(
                ui_text!(
                    "Use one line without invitations or control characters.",
                    "请输入单行内容，不含邀请或控制字符。"
                )
                .into(),
            );
        } else {
            field.push_str(s);
            self.error = None;
        }
    }
    pub(super) fn key(
        mut self: Box<Self>,
        app: &mut Live,
        key: KeyCode,
        pressed: bool,
        clear: bool,
    ) -> Result<()> {
        ensure!(
            app.fleet.members.contains_key(&self.peer),
            ui_text!("device is no longer paired", "设备已解除配对")
        );
        if clear {
            self.fields[self.selected].clear();
            self.error = None;
        } else {
            match key {
                Esc => return Ok(()),
                Up | BackTab => self.selected = (self.selected + 3) % 4,
                Down | Tab => self.selected = (self.selected + 1) % 4,
                Backspace => {
                    self.fields[self.selected].pop();
                    self.error = None;
                }
                Char(c) if pressed => self.input(&c.to_string()),
                Enter if pressed => match self.prepare(app) {
                    Ok(dispatch) => {
                        return app
                            .dispatch(Work::Share(share::Action::Request(Box::new(dispatch))));
                    }
                    Err(error) => self.error = Some(error.to_string()),
                },
                _ => {
                    app.scroll_page(key);
                    app.sheet = Some(Sheet::Request(self));
                    return Ok(());
                }
            }
        }
        app.scroll = 0;
        app.sheet = Some(Sheet::Request(self));
        Ok(())
    }
    fn prepare(&self, app: &Live) -> Result<Dispatch> {
        let [script, output, args, seconds] = &self.fields;
        ensure!(
            !self.fields.iter().any(|s| s.contains("sd1.")),
            ui_text!("remove private invitations", "请移除私密邀请")
        );
        let path = app.workspace.path().join(script);
        let language = sundancer_runtime::review::Script::from_path(&path)
            .context(ui_text!(
                "choose a .py, .sh, .bash, .js or .rb file",
                "请选择 .py、.sh、.bash、.js 或 .rb 文件"
            ))?
            .name;
        let outputs = shlex::split(output).context(ui_text!(
            "unclosed quote in outputs",
            "输出文件名中的引号未闭合"
        ))?;
        ensure!(
            (1..=16).contains(&outputs.len()),
            ui_text!(
                "name 1 to 16 expected output files",
                "请填写 1 至 16 个预期输出文件名"
            )
        );
        let values = shlex::split(args).context(ui_text!(
            "unclosed quote in arguments",
            "参数中的引号未闭合"
        ))?;
        let timeout = seconds
            .parse::<u64>()
            .context(ui_text!("choose a timeout in seconds", "请填写超时秒数"))?;
        ensure!(
            (1..=86400).contains(&timeout),
            ui_text!(
                "timeout must be 1–86400 seconds",
                "超时应在 1 至 86400 秒之间"
            )
        );
        ensure!(
            path.is_file(),
            ui_text!("choose a regular source file", "请选择普通脚本文件")
        );
        let mut source = String::new();
        File::open(path)?.take(65537).read_to_string(&mut source)?;
        let recipe = Recipe {
            language: language.into(),
            source,
            params: values
                .into_iter()
                .enumerate()
                .map(|(i, v)| (format!("arg{}", i + 1), vec![v]))
                .collect(),
            repeats: 1,
            outputs,
            retest: None,
        };
        let mut dispatch = Dispatch::prepare(
            &app.dev,
            recipe,
            self.mission.clone(),
            vec![self.peer.clone()],
            Limits {
                local_execution: app.execution.clone(),
                ..Limits::new(timeout, 1)
            },
        )?;
        dispatch.delivery.mission_chat = true;
        Ok(dispatch)
    }
}

pub(super) async fn preview(dev: &Device, fleet: &Fleet, request: Dispatch) -> Result<Answer> {
    let id = &request.delivery.targets[0].0;
    let info = sundancer_runtime::review::inspect(dev, id, &super::actions::settings(dev, "check"))
        .await
        .with_context(|| {
            ui_format!(
                "Worker unavailable. Use /device @{} to check the connection.",
                "工作节点不可用。用 /device @{} 检查连接。",
                fleet.label(id)
            )
        })?;
    let offer = &request.delivery.offer;
    ensure!(
        info["script_review"] == true
            && (info["single_script"] == true || !offer.recipe.params.is_empty()),
        ui_text!(
            "update the worker to support this script request",
            "请更新工作节点以支持此脚本申请"
        )
    );
    ensure!(
        request
            .local
            .as_ref()
            .is_some_and(|grant| grant.details().execution.is_some())
            || info[&offer.recipe.language] == true
            || sundancer_runtime::review::Script::named(&offer.recipe.language).is_some_and(|s| {
                info["resources"]["runtimes"]
                    .as_array()
                    .is_some_and(|list| list.iter().any(|v| v == s.runtime))
            })
            || (request.local.is_none() && info["guest_review"] == true),
        ui_text!(
            "interpreter unavailable on this device",
            "此设备上没有可用的解释器"
        )
    );
    let notes = vec![
        ui_text!(
            "Continue in mission chat after approval. Starting still requires confirmation.",
            "获批后回到项目对话，仍需单独确认才能启动。"
        )
        .into(),
    ];
    share::dispatch_page(fleet, request, notes)
}

impl Live {
    pub(super) fn request_script(&mut self, peer: &str, mission: &str) -> Result<()> {
        ensure!(
            self.task.is_none(),
            ui_text!("finish the current request first", "请先等待当前请求完成")
        );
        self.dev.member(peer)?;
        self.scroll = 0;
        self.access_hint = None;
        self.sheet = Some(Sheet::Request(Box::new(Form {
            peer: peer.into(),
            mission: mission.into(),
            fields: [String::new(), String::new(), String::new(), "120".into()],
            selected: 0,
            error: None,
        })));
        Ok(())
    }
    pub(super) fn request_access(&mut self, args: &str) -> Result<()> {
        let mission = self.mission_name();
        if !args.is_empty() {
            return self.request_script(&self.fleet.resolve(args)?, &mission);
        }
        if let Some((m, peer)) = self.access_hint.clone()
            && m == mission
        {
            return self.request_script(&peer, &mission);
        }
        let mut menu = picker::Picker::new(ui_text!(
            "Request access   /   choose a device",
            "申请授权   /   选择设备"
        ));
        for (id, name) in &self.fleet.members {
            menu.add(
                format!("@{name}"),
                id,
                &mission,
                picker::Action::Request(id.clone(), mission.clone()),
            );
        }
        self.sheet = Some(Sheet::Picker(menu));
        Ok(())
    }
}
