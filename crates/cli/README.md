# Sundancer CLI

The `sundancer-cli` crate builds the `sundancer` executable. It hosts the terminal UI, shell commands, job supervisor and local protocol entry points. [Runtime](../runtime/README.md) owns direct tasks, workflows and authorization.

## Choose an entry point

| Shell command | Behavior |
| --- | --- |
| `sundancer` | Opens the interactive workspace. |
| `sundancer model` | Inspects local model preferences. In the terminal, `/model` and `@` use the same list. |
| `sundancer diagnostics` | Summarizes bounded local storage and recovery information. Use `--save FILE` for a new private report. |
| `sundancer project open . --on @local` | Remembers an initialized checkout and private device selection. |
| `sundancer ci --preview` | Captures the current revision and shows the review before sharing. |
| `sundancer recovery status` | Inspects the original detached controller jobs and replacement limits. |
| `sundancer storage prune --dry-run` | Estimates space from finished worker caches without deleting files. |
| `sundancer service install --dry-run` | Previews an optional per-user launchd or systemd definition. |
| `sundancer notifications status` | Reports desktop opt-in and the last delivery outcome. |
| `sundancer update` | Shows offline guidance for the detected installation channel. |
| `sundancer --demo` | Opens a simulated session for exploring the interface. |
| `sundancer --help` | Lists shell commands. Add `--help` after any subcommand for its flags. |
| `sundancer node serve` | Starts a foreground network worker. |
| `sundancer worker` | Handles trusted local JSON Lines requests over standard input and output. |
| `sundancer mcp` | Serves tools over standard input and output to an existing trusted MCP client. |
| `sundancer mcp --read-only` | Omits and rejects starts, resumes and cancellation. Authorized data remains readable. |
| `sundancer setup codex --status` | Checks the Skill and MCP integration for Codex. Substitute `claude` for Claude Code. |
| `sundancer chat history bench` | Reads this controller's mission chat and associated stage progress. |
| `sundancer activity --mission bench` | Lists recent direct tasks, matrices and pipelines. |
| `sundancer task --device @arch programs` | Inspects a worker and its grants. Use `task --help` for start, status, cancel, download and file commands. |

The default home is `~/.sundancer`. Set `SUNDANCER_HOME` **before** starting each process that should share a workspace. Give every device its own home. A shell command in a different home may see an empty run list or a different device ID.

## Inside the terminal

Each launch starts a fresh thread. Use `sundancer resume --last` in the same directory to continue, or `sundancer resume` to [choose a conversation](../../docs/tui.md#start-a-conversation). Inside the terminal, use `/new` and `/chats`. Open [`/effort`](../../docs/pilot.md#reasoning-effort-and-live-progress) to set the requested reasoning level for a local Codex or Claude Code master.

Press **/** for commands, **@** for devices, agents and missions, or **Tab** to toggle Mission Control. While completing text, Tab selects the highlighted suggestion. **Esc** closes a preview. Use `/help` for examples and `/quit` or Ctrl+C twice to leave.

Sundancer keeps answers in the [current conversation](../../docs/quick-start.md#read-a-conversation). Press **↓** on an empty prompt for actions. Start in **Chat** and switch to **Plan** with **Shift+Tab**. A selected run adds analysis and follow-up modes. Use `/model` to save a model or `@` for one message. **Enter** uses the current model and **Right** opens the model list.

Press **F2** to open the [dashboard](../../docs/tui.md#dashboard). Type `run ci` for a model-free project review, or `/team @codex @claude GOAL` for a [reviewed team plan](../../docs/pilot.md#review-a-team-plan). Use `/recovery` for detached controllers and `/tracking` for saved read-only checks. See [daily operations](../../docs/operations.md) for cleanup and service behavior.

### Set up local agents

On startup the terminal looks for `codex` and `claude` in absolute directories on `PATH`. The welcome screen shows what it found. Install and sign in to Gemini CLI or OpenCode separately to use either as an explicit local provider. You can pair devices, run approved tasks and inspect results without installing an agent.

1. Enter `/setup` or press **S** inside `/agents`. Sundancer runs version and login-status checks for the standard CLIs. It discards account details and does not send a prompt.
2. Select a tool with **↑↓**. For a missing tool, press **Enter** to inspect the executable and installation command. Sundancer uses a Homebrew cask on macOS when available, otherwise global npm. If neither is available, install [Codex](https://developers.openai.com/codex/cli/) or [Claude Code](https://code.claude.com/docs/en/setup) yourself.
3. Read the preview. Press **Y** to continue or **Esc** to go back. Installation and login have separate confirmations. Complete sign-in in the official terminal or browser flow.
4. Press **R** to check again. On a signed-in row, **Enter** saves that tool as the default. Use `/agents` to return to Auto. Sign-in does not indicate remaining quota. See `/usage` for observed limits.

If a new shell changes `PATH`, restart Sundancer from that shell. Custom paths set via `SUNDANCER_CODEX_BIN` or `SUNDANCER_CLAUDE_BIN` are left for you to verify and manage.

### Common actions

| Task | Commands |
| --- | --- |
| Connect an agent | `/setup` previews full (**I**) or read-only (**O**) registration and managed removal (**U**). `/mcp` shows the executable and controller home. See [client configuration](../../docs/mcp.md#connect-a-client). |
| Manage work in one conversation | `/chat bench` opens a mission. Ask a question, review proposals with `/plan` or decline with `/dismiss`. `/chats` reopens conversations and `/chat off` returns to runs. |
| Inspect local context | `/open PATH` selects a directory. `/trust` controls read access for the master. |
| Choose an execution environment | `/docker` and `/microvm` select [local execution settings](../../docs/execution.md) for new approvals. |
| Recover and diagnose | `/tracking` lists status checks. `/alerts` lists recent events. `/diagnostics` inspects local storage and state. |
| Start a reviewed graph | `/pipeline start FILE` previews a [pipeline](../../docs/pipelines.md). Check progress with `/pipeline ID` or `/activity`. |
| Run one approved program | `/task @arch MISSION GRANT ID [ARG ...]` previews a direct submission. Confirm with **Y**. |
| Monitor or cancel one task | `/tasks @arch`, `/tasks @arch MISSION ID` and `/cancel @arch MISSION ID`. Cancellation also requires confirmation. |
| Check a worker | `/node` starts the local worker. `/doctor` checks the fleet. `/doctor @local` checks one device. |
| Pair and name | `/pair`, `/join`, `/fleet`, `/approve PREFIX`, `/name @PREFIX arch`, `/route @arch HOST:PORT` |
| Try a real script | `/start @local` or `/start @local @arch` |
| Propose or review | `/send` shares a file or saved draft. `/inbox`, `/review ID`, `/decline ID` and `/sent` show the two sides of a request. `/launch ID` resumes delivery. |
| Inspect authority | `/grants` shows programs available to the controller. `/grants here` and `/revoke ID` operate on this worker. |
| Monitor or recover | `/runs`, `/watch ID`, `/status`, `/jobs`, `/pause`, `/resume ID` and `/report` |
| Repeat a run | `/save NAME`, `/workflows` and `/run NAME --offline` |
| Keep context locally | `/history`, `/history @mission-NAME` and `/note TEXT` |
| Request model work | `/design`, `/draft`, `/analyze` and `/followup` ask for confirmation before inference. `/usage` displays observed costs and limits. |

Discuss a goal in Chat. Select Plan when you want a proposal. To run without a model, use the [built-in experiment](../../docs/quick-start.md) or [send a script](../../docs/experiments.md).

## Inspect a run from the shell

[CLI highlighting](../../docs/tui.md#output-in-a-shell) is automatic on supported terminals. Piped output stays plain.

Use the actual run ID on the controller. The following commands read existing state and recheck collected results.

```sh
sundancer matrix status RUN_ID
sundancer matrix report RUN_ID
sundancer history RUN_ID
sundancer history RUN_ID --full
sundancer quota show
```

Use `sundancer matrix resume RUN_ID` to resume work. A job ID belongs to a local worker and may differ from the run ID. Use `sundancer job list` and `sundancer job status JOB_ID` on that worker. See [troubleshooting](../../docs/troubleshooting.md) for stalled runs and unknown exits.

## Personal Cluster

Use `sundancer pool` to check worker capacity and `sundancer pool check --file examples/cluster-check.json` to preview a pinned script. With the node serving, submit, inspect, cancel and fetch using `sundancer cluster`. See [the 2.0 guide](../../docs/cluster.md) for required grants, source-only setup, cross-device handoff and the first replicated submission.

## Programmatic access

The [MCP server](src/mcp.rs) shares its [direct task](src/tasks.rs) and [pipeline](src/pipeline.rs) operations with the CLI. Its [catalog](src/mcp/catalog.rs) governs discovery and dispatch. The [tool reference](../../docs/mcp.md#tool-reference) covers 27 tools, 18 of them available in read-only mode. Starting work can consume grant budget and create persistent background jobs. Analysis stages require `mcp --allow-agents` and a matching worker grant. Reading results can return file contents. Connect only a trusted client.

The [local worker protocol](../../docs/components/ignition.md#local-worker) can launch native commands directly. Keep its standard streams private. It is distinct from the [network worker](../../docs/components/beacon.md), which checks remote callers through the runtime.

## Development

The [editor](src/live/editor.rs), [rendering](src/live/render.rs) and [review flow](src/live/share.rs) are separate from [shell command parsing](src/net.rs). Exercise both the [Rust integration tests](tests) and [pseudo-terminal tests](../../dev/v1/terminal.py) when changing a shared flow. See [Contributing](../../CONTRIBUTING.md#verify-your-change).
