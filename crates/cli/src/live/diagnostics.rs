//! Recovery hints for known local failures and scheduler decisions. An opaque
//! error is still displayed verbatim and can never supply a command to run.
use super::language;

pub(super) fn agent_hint(hint: &str) -> &str {
    match hint {
        "Sign-in failed. Check claude auth status and sign in with claude auth login." => {
            ui_text!("Sign-in failed. Check claude auth status and sign in with claude auth login.")
        }
        "Sign-in failed. Check codex login status." => {
            ui_text!("Sign-in failed. Check codex login status.")
        }
        "Sign-in failed. Check the provider on its device." => {
            ui_text!("Sign-in failed. Check the provider on its device.")
        }
        "Quota exhausted. Check /usage before retrying." => {
            ui_text!("Quota exhausted. Check /usage before retrying.")
        }
        "Request timed out. Check /usage before retrying." => {
            ui_text!("Request timed out. Check /usage before retrying.")
        }
        "Cannot start the agent. Check /setup and the executable path." => {
            ui_text!("Cannot start the agent. Check /setup and the executable path.")
        }
        "Invalid structured reply. Check /model and the CLI version." => {
            ui_text!("Invalid structured reply. Check /model and the CLI version.")
        }
        "Model or effort rejected. Check /model and /effort." => {
            ui_text!("Model or effort rejected. Check /model and /effort.")
        }
        "No usable reply. Check agent sign-in, /model and /usage." => {
            ui_text!("No usable reply. Check agent sign-in, /model and /usage.")
        }
        _ => hint,
    }
}

pub(super) fn error(err: &anyhow::Error) -> String {
    if let Some(failure) = err.downcast_ref::<sundancer_runtime::analysis::AgentFailure>() {
        return format!(
            "{}   ·   {}   ·   {}",
            failure.agent,
            agent_hint(failure.hint()),
            failure.decision
        );
    }
    let code = err
        .downcast_ref::<sundancer_beacon::wire::Failure>()
        .map(|e| e.code.as_str())
        .or_else(|| {
            err.downcast_ref::<sundancer_runtime::Refusal>()
                .map(|e| e.0)
        });
    let detail = format!("{err:#}");
    if detail.starts_with("cannot reach the controller,") {
        return format!(
            "{}   ·   /ci review",
            ui_text!("use /route @device HOST:PORT")
        );
    }
    let next = match code {
        Some("EXPIRED" | "BUDGET_EXCEEDED") => ui_text!("Grant expired or spent. Check /grants or use /request to ask for another run."),
        Some("DENIED") => ui_text!("Access denied. Verify /fleet and /grants on the worker."),
        Some("CONFLICT") => ui_text!("Check the original task in /tasks before choosing a new ID."),
        Some("INTEGRITY") => ui_text!("Verification failed. Recheck the result and its receipt."),
        Some("BUSY") => ui_text!("Worker busy. Check /device and retry after active work finishes."),
        _ if language::current()!=language::Language::English => match detail.as_str() {
            "worker has queued tasks or an active agent call. Wait for them to finish before restarting" => return ui_text!("worker has queued tasks or an active agent call. Wait for them to finish before restarting").into(),
            "worker has active tasks. Wait for them to finish before restarting" => return ui_text!("worker has active tasks. Wait for them to finish before restarting").into(),
            "no pending plan" => return ui_text!("no pending plan").into(),
            "invalid mission" => return ui_text!("invalid mission").into(),
            "another local worker change is in progress" => return ui_text!("another local worker change is in progress").into(),
            "agent timed out" => return ui_text!("agent timed out").into(),
            _ if detail.is_ascii() => ui_text!("Action incomplete"),
            _ => return detail,
        },
        _ => return detail,
    };
    format!("{next}   ·   {detail}")
}

pub(super) fn reason(reason: &str) -> &str {
    match reason {
        "script grant expired, changed or spent" => ui_text!(
            "script grant expired, changed or spent. Check /grants and use /request for a new approval."
        ),
        "worker unreachable or busy" => {
            ui_text!("worker unreachable or busy. Check /device, then /node on the worker.")
        }
        "grant denied, missing or worker unsupported" => ui_text!(
            "grant denied, missing or worker unsupported. Check /device for versions and /grants for access."
        ),
        "analysis grant changed or spent" => ui_text!(
            "analysis grant changed or spent. Review sundancer agent allow on that device."
        ),
        "agent CLI unavailable" => ui_text!("agent CLI unavailable. Check /setup on that device."),
        "agent quota exhausted" => ui_text!("agent quota exhausted. Check /usage for reset times."),
        "arguments or outputs outside grant" => {
            ui_text!("arguments or outputs outside grant. Compare with /grants.")
        }
        "snapshot mismatch" => ui_text!("Snapshot mismatch. Verify the input ID on each worker."),
        "script digest mismatch" => {
            ui_text!("script digest mismatch. Review the source before requesting access.")
        }
        "awaiting the original worker, no new attempt" => {
            ui_text!("awaiting the original worker, no new attempt. Check /device.")
        }
        "platform mismatch" => ui_text!("platform mismatch"),
        "insufficient or unknown CPU count" => {
            ui_text!("insufficient or unknown CPU count")
        }
        "insufficient or unknown memory" => {
            ui_text!("insufficient or unknown memory")
        }
        "GPU not detected or vendor mismatch" => ui_text!("GPU not detected or vendor mismatch"),
        "required runtime not detected" => {
            ui_text!("required runtime not detected")
        }
        "load unknown" => ui_text!("load unknown"),
        "load above limit" => ui_text!("load above limit"),
        "budget reserved for another ready stage" | "budget reserved for another stage" => {
            ui_text!("budget reserved for another stage")
        }
        "insufficient grant budget for remaining stages" => {
            ui_text!(
                "Remaining stages need more grant uses. Check /grants before planning only unfinished work."
            )
        }
        "waiting for dependencies" => ui_text!("waiting for dependencies"),
        "cancelled before dispatch" => ui_text!("cancelled before dispatch"),
        "dependency did not succeed" => ui_text!("dependency did not succeed"),
        "waiting for an eligible worker" => ui_text!("waiting for an eligible worker"),
        "no compatible authorized target" => {
            ui_text!("no compatible authorized target")
        }
        "receipt verified" => ui_text!("receipt verified"),
        "waiting for the worker receipt" => {
            ui_text!("waiting for the worker receipt")
        }
        value => language::state(value),
    }
}
