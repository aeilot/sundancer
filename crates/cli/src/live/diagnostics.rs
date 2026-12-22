//! Recovery hints for known local failures and scheduler decisions. An opaque
//! error is still displayed verbatim and can never supply a command to run.
use super::language;

pub(super) fn error(err: &anyhow::Error) -> String {
    let code = err
        .downcast_ref::<sundancer_beacon::wire::Failure>()
        .map(|e| e.code.as_str())
        .or_else(|| {
            err.downcast_ref::<sundancer_runtime::Refusal>()
                .map(|e| e.0)
        });
    let detail = format!("{err:#}");
    let next = match code {
        Some("EXPIRED" | "BUDGET_EXCEEDED") => ui_text!(
            "Grant expired or spent. Check /grants or use /request to ask for another run.",
            "授权已过期或次数已用完。请检查 /grants 或用 /request 重新申请。"
        ),
        Some("DENIED") => ui_text!(
            "Access denied. Verify /fleet and /grants on the worker.",
            "未获授权。请在工作节点检查 /fleet 和 /grants。"
        ),
        Some("CONFLICT") => ui_text!(
            "Check the original task in /tasks before choosing a new ID.",
            "请先在 /tasks 核对原任务，再选择新的 ID。"
        ),
        Some("INTEGRITY") => ui_text!(
            "Verification failed. Recheck the result and its receipt.",
            "校验失败。请重新核对结果和回执。"
        ),
        Some("BUSY") => ui_text!(
            "Worker busy. Check /device and retry after active work finishes.",
            "工作节点忙。用 /device 查看，等当前工作完成后重试。"
        ),
        _ if language::chinese() => match detail.as_str() {
            "worker has queued tasks or an active agent call. Wait for them to finish before restarting" =>
            {
                return "工作节点有排队任务或正在调用 Agent，请等待完成后再重启。".into();
            }
            "worker has active tasks. Wait for them to finish before restarting" => {
                return "工作节点有运行中的任务。用 /tasks @local 查看，等任务结束后再重启。"
                    .into();
            }
            "no pending plan" => return "当前项目没有待审计划。用 /chats 查看其他项目。".into(),
            "invalid mission" => {
                return "项目名称无效。请使用英文字母、数字、短横线或下划线。".into();
            }
            "another local worker change is in progress" => {
                return "已有工作节点变更正在进行，请稍后重试。".into();
            }
            "agent timed out" => return "Agent 已超时。请用 /usage 核对调用状态。".into(),
            _ if detail.is_ascii() => "操作未完成",
            _ => return detail,
        },
        _ => return detail,
    };
    format!("{next}   ·   {detail}")
}

pub(super) fn reason(reason: &str) -> &str {
    match reason {
        "script grant expired, changed or spent" => ui_text!(
            "script grant expired, changed or spent. Check /grants and use /request for a new approval.",
            "脚本授权已过期、变更或用完。请检查 /grants，用 /request 重新申请。"
        ),
        "worker unreachable or busy" => ui_text!(
            "worker unreachable or busy. Check /device, then /node on the worker.",
            "工作节点无法连接或正忙。请先用 /device 检查，再在工作节点查看 /node。"
        ),
        "grant denied, missing or worker unsupported" => ui_text!(
            "grant denied, missing or worker unsupported. Check /device for versions and /grants for access.",
            "缺少授权、授权被拒或工作节点不支持。用 /device 核对版本，/grants 核对权限。"
        ),
        "analysis grant changed or spent" => ui_text!(
            "analysis grant changed or spent. Review sundancer agent allow on that device.",
            "分析授权已变更或用完。在对方设备上检查 sundancer agent allow。"
        ),
        "agent CLI unavailable" => ui_text!(
            "agent CLI unavailable. Check /setup on that device.",
            "Agent CLI 不可用。请在对方设备上检查 /setup。"
        ),
        "agent quota exhausted" => ui_text!(
            "agent quota exhausted. Check /usage for reset times.",
            "Agent 额度已用完。用 /usage 查看重置时间。"
        ),
        "arguments or outputs outside grant" => ui_text!(
            "arguments or outputs outside grant. Compare with /grants.",
            "参数或输出超出授权范围。请与 /grants 核对。"
        ),
        "script digest mismatch" => ui_text!(
            "script digest mismatch. Review the source before requesting access.",
            "脚本摘要不一致。重新申请前请审阅源码。"
        ),
        "awaiting the original worker, no new attempt" => ui_text!(
            "awaiting the original worker, no new attempt. Check /device.",
            "等待原工作节点恢复，不会重复提交。请检查 /device。"
        ),
        "platform mismatch" => ui_text!("platform mismatch", "操作系统或架构不匹配"),
        "insufficient or unknown CPU count" => {
            ui_text!("insufficient or unknown CPU count", "CPU 数量不足或未知")
        }
        "insufficient or unknown memory" => {
            ui_text!("insufficient or unknown memory", "内存不足或未知")
        }
        "GPU not detected or vendor mismatch" => ui_text!(
            "GPU not detected or vendor mismatch",
            "未检测到 GPU 或厂商不匹配"
        ),
        "required runtime not detected" => {
            ui_text!("required runtime not detected", "未检测到所需的运行环境")
        }
        "load unknown" => ui_text!("load unknown", "负载未知"),
        "load above limit" => ui_text!("load above limit", "负载超出限制"),
        "budget reserved for another ready stage" => ui_text!(
            "budget reserved for another ready stage",
            "预算已为其他就绪阶段预留"
        ),
        "waiting for dependencies" => ui_text!("waiting for dependencies", "正在等待依赖阶段"),
        "cancelled before dispatch" => ui_text!("cancelled before dispatch", "提交前已取消"),
        "dependency did not succeed" => ui_text!("dependency did not succeed", "依赖阶段未成功"),
        "waiting for an eligible worker" => ui_text!(
            "waiting for an eligible worker",
            "正在等待满足条件的工作节点"
        ),
        "no compatible authorized target" => {
            ui_text!("no compatible authorized target", "无符合条件的已授权设备")
        }
        "receipt verified" => ui_text!("receipt verified", "回执已校验"),
        "waiting for the worker receipt" => {
            ui_text!("waiting for the worker receipt", "正在等待工作节点回执")
        }
        value => language::state(value),
    }
}
