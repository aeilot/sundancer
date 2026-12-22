# Agent backends and model selection

Pilot is the adapter layer for local command line agents. The controller supplies a structured request and validates the reply. A worker runs an approved program through a separate execution path. Polling a task, reading an existing answer, transferring a result and repeating a saved script require no model calls.

## Select a backend

| Agent ID | Executable | Local model selector | Permitted roles |
| --- | --- | --- | --- |
| `codex` | `codex` | `@codex:MODEL` | Master, local analysis, explicitly delegated planning and analysis |
| `claude` | `claude` | `@claude:opus` | Master, local analysis, explicitly delegated planning and analysis |
| `gemini` | `gemini` | `@gemini:MODEL` | Explicit local master or analyst |
| `opencode` | `opencode` | `@opencode:provider/model` | Explicit local master or analyst |

`MODEL` and `provider/model` stand for IDs accepted by the local CLI and account. The terminal's automatic master selection considers Claude Code and Codex. To select another provider, open `/agents` or mention it explicitly. `/setup` guides installation, sign-in and optional MCP registration for Codex and Claude Code. Prepare the other clients using their own installers and login flows. Sundancer does not distribute credentials.

Use `/model` to select a persistent local preference. Type `@` in the main composer to use the same provider and model list for one message. In either list **Enter** uses the current model, **Right** opens that provider's model list and **Left** returns. The choices come from local configuration, recorded choices and available client metadata. They are hints. A listed ID may still be unavailable to a given account.

```sh
sundancer model
sundancer model claude opus
sundancer model claude default
```

The effective order is an explicit local message override, `SUNDANCER_<AGENT>_MODEL`, the saved local preference, then the CLI default. Use uppercase agent names for environment variables. `default` delegates selection to the provider. An environment override blocks a conflicting saved preference. An ID must be 1–160 bytes, start with an ASCII letter or digit and contain only supported ID characters. OpenCode requires a provider prefix and slash. User text is never treated as extra CLI flags.

Use `SUNDANCER_<AGENT>_BIN` for a local executable path and `SUNDANCER_<AGENT>_POOL` for its accounting pool. A model switch preserves the pool and existing consumption. Remote selectors such as `@arch/claude` select an owner-authorized provider. Only that owner chooses the model on their machine.

## Reasoning effort and live progress

Open `/effort` or the effort row under `/model`. Pick a local master, select a level and check the next send review. To inspect or change the preference from a shell, run these commands.

```sh
sundancer effort
sundancer effort codex high
sundancer effort claude default
```

Sundancer accepts `low`, `medium`, `high`, `xhigh` and `max` for Codex and Claude Code. The model, account and installed CLI determine which requests are available. See the [Codex configuration reference](https://developers.openai.com/codex/config-reference/) and [Claude Code model configuration](https://code.claude.com/docs/en/model-config). Use `default` to remove the saved override. Sundancer leaves the provider's configuration files alone.

For one billable turn, run `sundancer chat ask review "Compare the options" --mode chat --agent codex --effort medium`. An explicit `--effort default` skips a saved preference for that turn. The setting applies to local master conversations, including a team planner. Analysts, remote workers, Gemini and OpenCode keep their own settings. The requested effort is part of the reviewed decision and request identity. A change requires a fresh review and a new request key.

During generation the terminal shows progress. If Codex emits an explicitly labeled public reasoning summary, the preview updates as those events arrive. Many clients emit only a phase such as **Thinking**. Pilot ignores raw reasoning text and Claude thinking blocks. The live summary stays out of conversation history. Answer drafts are provisional until the final turn is recorded. An error never triggers an automatic resend.

## Conversation lifecycle

The [master instructions](../crates/runtime/src/conversation/instructions.txt) define the role, mode and allowed form of a response. They ask for replies in the user's language. The runtime validates choices, targets, budgets, dependencies, argument rules and allowed output names independently of what the agent says.

| Mode | User action | Maximum effect of a successful response |
| --- | --- | --- |
| Chat | Type into a new or resumed conversation | Answer, explanation or clarification |
| Plan | Select **Plan** with **Shift+Tab** | An answer, proposed graph using current grants or a script proposal |
| Design | `/design @codex @all GOAL` | A draft experiment or clarification |
| Analyze results | `/analyze QUESTION` | A saved assessment of checked results |
| Follow up | `/followup QUESTION` | A reply using the reviewed prior exchange |

Shell callers select the mode explicitly. `chat ask` retains its planning default for compatibility. Only run the following command when you intend to send context to the selected provider.

```sh
sundancer chat ask ci "How should we divide the checks?" --mode chat --agent codex --request question-1
sundancer chat history ci
```

Reusing the same request key for the same turn reads its recorded state. A conflicting request cannot replace it. Use `chat review MISSION TURN` to inspect a saved graph, then `chat approve MISSION TURN` or `chat decline MISSION TURN`. New script proposals go through the [terminal source review](tui.md#review-and-launch). Answers stream into the main conversation as provisional text. Wait for the recorded final turn before acting on it.

## What the provider can see

| Input | Scope |
| --- | --- |
| Master discussion and planning | Current question, selected backend context, recent mission history and a bounded catalog of eligible work and device capabilities |
| Trusted workspace | Selected relative directory entries and text excerpts returned by the read broker. Each follow-up round can trigger an additional model call |
| Script design | Requested device count, selected device information, available runtimes, output contract and relevant conversation context |
| Analysis | Question, structured results and selected measurements. Check the review before including a prior question and summary |
| Delegated pipeline analyst | Its question and structured evidence from direct dependencies. The runtime limits this brief to 48 KiB and excludes raw scripts, arbitrary files, logs and the master's transcript |

Project reads are disabled unless the operator trusts the directory or explicitly supplies `chat ask --workspace PATH`. The broker allows at most two rounds with four requests each. A turn may therefore involve three model calls. A read is limited to 8 KiB of UTF-8 text from a file of at most 1 MiB. See [project trust](permissions.md#project-trust-and-models). A provider may retain material it received according to its own settings.

## Parallel analysis and delegation

One master owns a conversation. A pipeline can fan out independent analysis stages, including several on the same machine. In `/agents allow AGENT [CALLS]` review the mission, provider and budget before granting local analysis. Inspect and revoke with `/agents list` and `/agents revoke AGENT`. An independent local analyst can receive a self-contained question. Remote analysis requires a preceding stage and its own scoped grant.

On the worker, the following example authorizes one analysis call for a specific controller and mission.

```sh
sundancer agent allow --peer "$CONTROLLER" --mission ci --agent claude --scope analysis --calls 1 --ttl 900
sundancer agent list
```

Planning and analysis grants are distinct. An authorization is limited to 24 hours and the declared call count. A failed launch can consume a call. Replacing a grant changes the approved record. Preserve original receipt IDs when a network call is unresolved. `sundancer agent result --from WORKER_ID --id CALL_ID` reads a recorded decision. See [limits and accounting](quota.md).

## Review a team plan

In 1.7, `/team` asks one local master to divide a goal into independent questions. It creates a proposal in the current conversation. Model planning, worker permission and launch are separate decisions. Each provider call can consume quota. Use a dedicated mission to control which earlier turns the master sees.

For a local team with configured Codex and Claude Code CLIs, enter these lines one at a time. Inspect each grant before accepting.

```text
/chat design-review
/agents allow codex 2
/agents allow claude 1
/team @codex @claude Compare the reliability and cost of two cache eviction policies
/plan
```

The first named agent in the terminal plans locally. With both names specified, Codex and Claude answer one question each. Codex then combines the answers. This example costs **one planning call plus three approved analysis calls**. Check the stage questions and recipients in `/plan` before starting. Use `/dismiss ID` to decline. The master can also ask for clarification without generating a plan.

- With no devices named, selection stays local. To add a worker use `@local @arch` or `@all`. The local device must participate. Each selected remote device needs a funded analyst. Remote delegation supports Codex and Claude Code. Gemini CLI and OpenCode can participate locally.
- The controller selects the smallest eligible team of two to four distinct device and agent pairs. When naming multiple agents, include all the agents you want as analysts. Unavailable grants or insufficient budgets block planning. A preflight cannot reserve calls against concurrent work.
- Remote teams add a local shared brief before the parallel branches. If Codex writes the brief, answers one branch and synthesizes, allow **three** local Codex calls plus the remote branch budget. Grant the remote analyst on its own worker for the exact controller and mission, as in the example above. An inline model choice applies to the planner. Each worker uses its own settings.
- The master receives the question and bounded mission context. Team mode disables workspace reads. The master can put sensitive text into questions or the shared brief. Review the text before sending. Analysts receive their question and relevant upstream evidence. The final local stage consumes their answers. No branch receives an unrestricted history or a shell through this workflow.

For the CLI, prepare the same grants, then use a unique request key. Replace `TURN_ID` with the returned identifier. Only run the approval line after reviewing the proposal.

```sh
sundancer chat ask design-review '@codex @claude Compare two eviction policies' --agent codex --mode team --allow-agents --request compare-1
sundancer chat review design-review TURN_ID
sundancer chat approve design-review TURN_ID --allow-agents
sundancer chat history design-review
```

Repeating the same planning request key retrieves the stored turn. After a successful run, the terminal displays the conclusion and the history entry includes `conclusion`. If the controller is interrupted, inspect `sundancer pipeline status TURN_ID`. Automatic recovery leaves analysis waiting for review. An explicit `sundancer pipeline resume TURN_ID --allow-agents` can continue an accepted plan using the existing attempt IDs. Check usage and the worker's recorded outcome before authorizing any additional calls. The [team regression](../dev/v1/team.py) exercises these steps with deterministic local providers.

## Adapter behavior

Pilot starts an external CLI and parses structured events. New Codex decisions use read-only execution and a response schema. Claude Code uses structured output with tools disabled. Gemini CLI runs headlessly with a generated policy and extensions disabled. OpenCode runs in pure mode with project configuration disabled and a tool-denial policy. These are client controls. They do not sandbox the provider executable or its account.

For a deterministic test use [backends.py](../dev/v1/backends.py). [cli.py](../dev/m6/cli.py) and [providers.py](../dev/v1/providers.py) exercise installed CLIs against local test services. They check adapter compatibility without measuring production model quality or subscription availability.
