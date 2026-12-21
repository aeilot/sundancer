# Sundancer CLI

The `sundancer-cli` crate builds the `sundancer` executable. It hosts the terminal UI, shell commands, job supervisor and local protocol entry points. [Runtime](../runtime/README.md) owns direct tasks, workflows and authorization.

## Choose an entry point

| Shell command | Behavior |
| --- | --- |
| `sundancer` | Opens the interactive workspace. |
| `sundancer --demo` | Opens a simulated session for exploring the interface. |
| `sundancer --help` | Lists shell commands. Add `--help` after any subcommand for its flags. |
| `sundancer node serve` | Starts a foreground network worker. |
| `sundancer worker` | Handles trusted local JSON Lines requests over standard input and output. |
| `sundancer mcp` | Serves tools over standard input and output to an existing trusted MCP client. |
| `sundancer mcp --read-only` | Omits and rejects task starts, cancellation and workflow launches. Authorized data remains readable. |
| `sundancer task --device @arch programs` | Inspects a worker and its grants. Use `task --help` for start, status, cancel, download and file commands. |

The default home is `~/.sundancer`. Set `SUNDANCER_HOME` **before** starting each process that should share a workspace. Give every device its own home. A shell command in a different home may see an empty run list or a different device ID.

## Inside the terminal

Press **/** for commands, **@** for devices, agents and missions, or **Tab** to toggle Mission Control. While completing text, Tab selects the highlighted suggestion. **Esc** closes a preview. Use `/help` for examples and `/quit` or Ctrl+C twice to leave.

Sundancer 1.2 keeps answers in the [current conversation](../../docs/quick-start.md#read-a-conversation). Press **↓** on an empty prompt for actions. With a run selected, **Shift+Tab** changes the prompt between planning, analysis and a follow-up with a reviewed excerpt.

| Task | Commands |
| --- | --- |
| Connect an agent | `/mcp` displays the executable and controller home. See [client configuration](../../docs/mcp.md#connect-a-client). |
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

Plain-language goals can request planning. To run without a model, use the [built-in experiment](../../docs/quick-start.md) or [send a script](../../docs/experiments.md).

## Inspect a run from the shell

Use the actual run ID on the controller. The following commands read existing state and recheck collected results.

```sh
sundancer matrix status RUN_ID
sundancer matrix report RUN_ID
sundancer history RUN_ID
sundancer history RUN_ID --full
sundancer quota show
```

Use `sundancer matrix resume RUN_ID` to resume work. A job ID belongs to a local worker and may differ from the run ID. Use `sundancer job list` and `sundancer job status JOB_ID` on that worker. See [troubleshooting](../../docs/troubleshooting.md) for stalled runs and unknown exits.

## Programmatic access

The [MCP server](src/mcp.rs) shares its [direct task operations](src/tasks.rs) with the CLI. Its [catalog](src/mcp/catalog.rs) governs both discovery and dispatch. [Nine direct tools](../../docs/mcp.md#tool-reference) complement `status`, `run_status`, `run_results`, `start_matrix` and `start_workflow`. Starting work can consume grant budget and create persistent background jobs. Reading results can return file contents. Connect only a trusted client. Serving tools does not invoke Pilot.

The [local worker protocol](../ignition/README.md#local-worker) can launch native commands directly. Keep its standard streams private. It is distinct from the [network worker](../beacon/README.md), which checks remote callers through the runtime.

## Development

The [editor](src/live/editor.rs), [rendering](src/live/render.rs) and [review flow](src/live/share.rs) are separate from [shell command parsing](src/net.rs). Exercise both the [Rust integration tests](tests) and [pseudo-terminal tests](../../dev/v1/terminal.py) when changing a shared flow. See [Contributing](../../CONTRIBUTING.md#verify-your-change).
