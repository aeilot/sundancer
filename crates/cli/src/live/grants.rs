//! Device-local permissions. A model proposal cannot use this path.
use super::{Answer, Fleet, Sheet, Work, picker};
use crate::net;
use anyhow::{Context, Result, ensure};
use clap::Parser;
use sundancer_beacon::{Device, now_ms};
use sundancer_runtime::{
    ArgRule, Grant, GrantPreview, Ledger,
    plan::{Choice, ProgramInfo},
};

fn time_left(expires: i64) -> String {
    let seconds = expires.saturating_sub(now_ms()).saturating_add(999) / 1000;
    match seconds {
        ..=0 => ui_text!("expired", "已过期").into(),
        1..60 => ui_format!("{seconds}s", "{seconds} 秒"),
        60..3600 => ui_format!("{}m", "{} 分钟", seconds / 60),
        _ => ui_format!(
            "{}h {}m",
            "{} 小时 {} 分钟",
            seconds / 3600,
            (seconds % 3600) / 60
        ),
    }
}

pub(super) fn available(choice: &Choice) -> bool {
    choice.program.expires_ms > now_ms() && choice.program.remaining_runs != Some(0)
}

pub(super) fn programs(items: Vec<Choice>, mut notes: Vec<String>) -> Answer {
    if items.is_empty() {
        notes.insert(
            0,
            ui_text!("No programs available. Use /request @device or approve a script on the worker with /grant.", "暂无可用程序。请用 /request @device 申请，或在工作节点用 /grant 授权。").into(),
        );
        return Answer::Page(ui_text!("Approved programs", "已授权程序").into(), notes);
    }
    let mut menu = picker::Picker::new(ui_text!("Approved programs", "已授权程序"));
    for c in items {
        let g = &c.program;
        let count = match (g.remaining_runs, g.max_runs) {
            (Some(0), _) => ui_text!("exhausted", "已用完").into(),
            (Some(1), Some(1)) => ui_text!("1 attempt", "剩余 1 次").into(),
            (Some(left), Some(total)) => {
                ui_format!("{left}/{total} attempts", "剩余 {left}/{total} 次")
            }
            (_, Some(total)) => ui_format!("{total} max", "最多 {total} 次"),
            _ => ui_text!("uncapped", "不限次数").into(),
        };
        menu.add(
            format!("@{}", c.alias),
            format!("{} / {}", g.mission, g.grant),
            format!("{count} · {}", time_left(g.expires_ms)),
            picker::Action::Program(Box::new(c)),
        );
    }
    if !notes.is_empty() {
        menu.add(
            ui_text!("Other devices", "其他设备"),
            ui_text!(
                "Check unavailable or unapproved devices",
                "检查无法连接或未授权的设备"
            ),
            ui_text!("Details", "详情"),
            picker::Action::Details(ui_text!("Other devices", "其他设备"), notes),
        );
    }
    Answer::Picker(menu)
}

fn arguments(rules: &[ArgRule]) -> String {
    if rules.is_empty() {
        return ui_text!("none", "无").into();
    }
    rules
        .iter()
        .map(|rule| match rule {
            ArgRule::Range(a, b) => format!("{a}..{b}"),
            ArgRule::Choice(values) => values
                .iter()
                .map(|v| format!("{v:?}"))
                .collect::<Vec<_>>()
                .join(ui_text!(" or ", " 或 ")),
        })
        .collect::<Vec<_>>()
        .join("   ·   ")
}

pub(super) fn attempt_budget(g: &ProgramInfo) -> String {
    match (g.remaining_runs, g.max_runs) {
        (Some(1), Some(1)) => ui_text!("1 attempt left", "还可尝试 1 次").into(),
        (Some(0), Some(1)) => ui_text!("No attempts left", "次数已用完").into(),
        (Some(left), Some(total)) => ui_format!(
            "{left} of {total} attempts left",
            "还可尝试 {left} 次，共 {total} 次"
        ),
        (None, Some(1)) => ui_text!("1 attempt total", "共可尝试 1 次").into(),
        (_, Some(total)) => ui_format!("{total} attempts total", "共可尝试 {total} 次"),
        _ => ui_text!("uncapped attempts", "不限制尝试次数").into(),
    }
}

pub(super) fn details(c: &Choice) -> Vec<String> {
    let g = &c.program;
    let budget = attempt_budget(g);
    vec![
        format!("@{}   ·   {} / {}", c.alias, g.mission, g.grant),
        format!(
            "{budget}   ·   {}",
            if g.expires_ms <= now_ms() {
                ui_text!("expired", "已过期").into()
            } else {
                ui_format!("expires in {}", "{} 后过期", time_left(g.expires_ms))
            }
        ),
        String::new(),
        ui_format!("Arguments   {}", "参数   {}", arguments(&g.args)),
        ui_format!(
            "Outputs   {}",
            "输出   {}",
            if g.outputs.is_empty() {
                ui_text!("all eligible files", "所有符合条件的文件").into()
            } else {
                g.outputs.join(", ")
            }
        ),
        ui_format!(
            "Timeout   {}",
            "超时   {}",
            g.timeout_secs
                .map_or(ui_text!("none", "无限制").into(), |n| ui_format!(
                    "{n}s", "{n} 秒"
                ))
        ),
        ui_format!(
            "Worker   {} {}   ·   {}",
            "工作节点   {} {}   ·   {}",
            g.os,
            g.arch,
            g.pool
        ),
        if g.backend.starts_with("docker-") || g.backend.starts_with("boxlite/") {
            crate::containers::execution(&g.backend)
        } else if g.sandbox {
            ui_format!(
                "Execution   {}   ·   sandbox enabled",
                "执行   {}   ·   已启用沙箱",
                g.backend
            )
        } else {
            ui_format!(
                "Execution   {}   ·   no sandbox",
                "执行   {}   ·   无沙箱",
                g.backend
            )
        },
        format!("SHA-256   {}", g.digest),
        ui_format!("Device   {}", "设备   {}", c.device),
        String::new(),
        if !available(c) {
            ui_text!(
                "No new attempts. Press A to request a new grant or L to inspect previous tasks.",
                "没有剩余尝试次数。按 A 重新申请授权，或按 L 查看历史任务。"
            )
            .into()
        } else {
            ui_text!(
                "T fills an editable command. Review it separately before starting.",
                "T 填入可编辑的命令。启动前需另行审阅。"
            )
            .into()
        },
    ]
}

pub(super) fn task_draft(fleet: &Fleet, choice: &Choice) -> Result<(String, String)> {
    let g = &choice.program;
    ensure!(
        fleet.resolve(&choice.alias)? == choice.device,
        ui_text!(
            "device name changed, reopen /grants",
            "设备名称已变更，请重新打开 /grants"
        )
    );
    ensure!(
        available(choice),
        ui_text!(
            "No new attempts available. Check /grants.",
            "没有剩余尝试次数。请查看 /grants。"
        )
    );
    ensure!(
        sundancer_runtime::valid_id(&g.mission) && sundancer_runtime::valid_id(&g.grant),
        ui_text!("invalid program identifier", "程序标识无效")
    );
    let mut draft = format!(
        "/task @{} {} {} t-{}",
        choice.alias,
        g.mission,
        g.grant,
        now_ms()
    );
    for (i, rule) in g.args.iter().enumerate() {
        let fixed = match rule {
            ArgRule::Choice(v) if v.len() == 1 => v[0].clone(),
            ArgRule::Range(a, b) if a == b => a.to_string(),
            _ => {
                return Ok((
                    format!("{draft} "),
                    ui_format!(
                        "Append arguments in order   ·   {}",
                        "按顺序补充参数   ·   {}",
                        arguments(&g.args[i..])
                    ),
                ));
            }
        };
        ensure!(
            fixed.chars().all(sundancer_runtime::review::printable) && !fixed.contains("sd1."),
            ui_text!("argument cannot be displayed safely", "无法安全显示此参数")
        );
        draft.push(' ');
        draft.push_str(&shlex::try_quote(&fixed)?);
    }
    Ok((
        draft,
        ui_text!(
            "Enter to review the task. Nothing has started.",
            "按 Enter 审阅任务。尚未启动。"
        )
        .into(),
    ))
}

#[derive(Parser)]
#[command(name = "/grant", disable_version_flag = true)]
struct GrantLine {
    #[command(subcommand)]
    command: net::GrantCmd,
}

const USAGE: &str =
    "Use /grant MISSION @controller --script PATH --arg 1..10 --output FILE --max-runs 10";

#[cfg(test)]
pub(super) fn preview(dev: &Device, fleet: &Fleet, args: &str) -> Result<GrantPreview> {
    preview_in(dev, fleet, args, &std::env::current_dir()?, None)
}

pub(super) fn preview_in(
    dev: &Device,
    fleet: &Fleet,
    args: &str,
    root: &std::path::Path,
    execution: Option<sundancer_runtime::execution::Target>,
) -> Result<GrantPreview> {
    let words = shlex::split(args).context(ui_text!(
        "unclosed quote in /grant",
        "/grant 中的引号未闭合"
    ))?;
    let [mission, peer, options @ ..] = words.as_slice() else {
        anyhow::bail!(USAGE)
    };
    ensure!(peer.starts_with('@'), USAGE);
    let peer = fleet.resolve(peer)?;
    let prefix = ["/grant", "add", "--mission", mission, "--peer", &peer];
    let mut parsed =
        GrantLine::try_parse_from(prefix.into_iter().chain(options.iter().map(String::as_str)))?;
    if let net::GrantCmd::Add {
        script, execution, ..
    } = &mut parsed.command
    {
        for path in [script, &mut execution.microvm].into_iter().flatten() {
            *path = root.join(&*path);
        }
    }
    net::grant_request(dev, parsed.command, execution)
}

pub(super) fn lines(g: &Grant, fleet: &Fleet) -> Vec<String> {
    let mut lines = vec![
        ui_format!(
            "Mission {}   ·   grant {}   ·   pool {}",
            "项目 {}   ·   授权 {}   ·   资源池 {}",
            g.mission,
            g.id,
            g.pool
        ),
        ui_format!(
            "Caller @{}   {}",
            "调用方 @{}   {}",
            fleet.label(&g.peer),
            g.peer
        ),
        ui_format!("Script   {}", "脚本   {}", g.script),
        format!("SHA-256   {}", g.digest),
        ui_format!(
            "Interpreter   {}",
            "解释器   {}",
            g.interpreter
                .as_deref()
                .unwrap_or(ui_text!("direct execution", "直接执行"))
        ),
        ui_format!(
            "Attempts   {}   ·   timeout   {}   ·   {}s remaining",
            "尝试次数   {}   ·   超时   {}   ·   剩余 {} 秒",
            g.max_runs.map_or_else(
                || ui_text!("unlimited", "不限次数").into(),
                |n| n.to_string()
            ),
            g.timeout_secs.map_or_else(
                || ui_text!("none", "无限制").into(),
                |n| ui_format!("{n}s", "{n} 秒")
            ),
            (g.expires_ms - now_ms()).max(0) / 1000
        ),
        ui_format!(
            "Share   {}",
            "共享   {}",
            if g.outputs.is_empty() {
                ui_text!(
                    "all eligible top-level output files",
                    "所有符合条件的顶层输出文件"
                )
                .into()
            } else {
                g.outputs.join(", ")
            }
        ),
    ];
    if g.args.is_empty() {
        lines.push(ui_text!("Arguments   none", "参数   无").into());
    }
    for (idx, rule) in g.args.iter().enumerate() {
        let range = match rule {
            ArgRule::Range(lo, hi) => format!("{lo}..{hi}"),
            ArgRule::Choice(choices) => serde_json::to_string(choices).expect("argument strings"),
        };
        lines.push(ui_format!(
            "Argument {}   {range}",
            "参数 {}   {range}",
            idx + 1
        ));
    }
    if let Some(target) = &g.execution {
        lines.insert(
            0,
            format!("{}   {}   {}", target.label(), target.name(), target.id()),
        );
    }
    lines
}

pub(super) fn review(fleet: &Fleet, preview: Box<GrantPreview>) -> Sheet {
    let mut details = lines(preview.details(), fleet);
    details.splice(
        0..0,
        [
            crate::containers::warning(preview.details().execution.as_ref()).into(),
            ui_text!("Trust the script and its interpreter before approving. This grants no model calls.", "仅在信任脚本及解释器时批准。此授权不包含模型调用。")
                .into(),
            String::new(),
        ],
    );
    Sheet::Confirm(
        ui_text!(
            "Allow a script on this device?",
            "允许在此设备上运行脚本吗？"
        )
        .into(),
        details,
        Work::ApproveGrant(preview),
    )
}

pub(super) fn issued(dev: &Device, fleet: &Fleet) -> Result<Sheet> {
    let ledger = Ledger::open(dev.home())?;
    let grants = ledger.grants()?;
    let title = ui_text!("Grants on this device", "本机授出的权限");
    if grants.is_empty() {
        return Ok(Sheet::Page(
            title.into(),
            vec![
                ui_text!(
                    "No grants issued yet. Review a script with /grant.",
                    "尚未授出权限。用 /grant 审阅脚本。"
                )
                .into(),
            ],
        ));
    }
    let mut menu = picker::Picker::new(title);
    for g in grants.into_iter().rev() {
        let budget = ProgramInfo::read(&ledger, &g)?.remaining_runs;
        let state = if g.revoked_ms.is_some() {
            "revoked"
        } else if g.expires_ms <= now_ms() {
            "expired"
        } else if dev.member(&g.peer).ok() != Some(g.member_rev) {
            ui_text!("left fleet", "已离开设备组")
        } else if budget == Some(0) {
            "exhausted"
        } else {
            "issued"
        };
        let tag = if state == "issued" {
            let count = budget.map_or_else(
                || ui_text!("uncapped", "不限次数").into(),
                |n| ui_format!("{n} left", "剩余 {n} 次"),
            );
            ui_format!("issued · {count}", "已授权 · {count}")
        } else {
            super::language::state(state).to_owned()
        };
        let mut detail = vec![tag.clone(), String::new()];
        detail.extend(lines(&g, fleet));
        if g.revoked_ms.is_none() {
            detail.extend([
                String::new(),
                ui_format!(
                    "Use /revoke {} to review revocation.",
                    "用 /revoke {} 审阅撤销请求。",
                    g.id
                ),
            ]);
        }
        menu.add(
            format!("@{}", fleet.label(&g.peer)),
            format!("{} / {}   ·   {}", g.mission, g.id, time_left(g.expires_ms)),
            tag,
            picker::Action::Details(ui_text!("Local grant", "本机授权"), detail),
        );
    }
    Ok(Sheet::Picker(menu))
}

pub(super) fn revoke(dev: &Device, fleet: &Fleet, id: &str) -> Result<Sheet> {
    let g = Ledger::open(dev.home())?.grant_by_id(id).context(ui_text!(
        "use /grants here to find the grant id",
        "用 /grants here 查找授权 ID"
    ))?;
    ensure!(
        g.revoked_ms.is_none(),
        ui_text!("grant already revoked", "该授权已撤销")
    );
    let mut details = lines(&g, fleet);
    details.insert(
        0,
        ui_text!(
            "Further submissions and downloads stop. Running processes continue.",
            "撤销后不再接受新提交或下载。已启动的进程会继续运行。"
        )
        .into(),
    );
    Ok(Sheet::Confirm(
        ui_text!("Revoke this script grant?", "撤销此脚本授权吗？").into(),
        details,
        Work::RevokeGrant(id.to_owned()),
    ))
}
