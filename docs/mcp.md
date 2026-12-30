# Distributed tools for an existing agent

[Quick start](../README.md#quick-start) · [Permissions](../SECURITY.md#trust-boundaries)

Use one Sundancer workspace as the controller for an MCP client, the interactive terminal and the shell. They share a device identity. On each worker, the owner approves specific programs and can separately share immutable files. An agent can start a task, disconnect and recover the result in a different session.

## Personal Cluster and session handoff

The [2.0 release](cluster.md) adds six tools. Start a node on the submitting device and use the same workspace in later sessions. Run `python3 -B examples/cluster.py ./target/debug/sundancer` for an isolated demonstration.

| Tool | Arguments | Available in read-only mode |
| --- | --- | --- |
| `inspect_pool` | Optional `check` with a [single full invocation](../examples/cluster-check.json), `offset` and `limit`. Every page probes again. | Yes |
| `submit_cluster_job` | Stable `id` and [batch spec](../examples/cluster.json). Save `ref` and check `pinned_remote_workers` before disconnecting the submitting device. | No |
| `list_cluster_jobs` | `mission` and optional original owner `by`, `offset` and `limit`. | Yes |
| `inspect_cluster_job` | `mission`, `id`, optional `by`, `offset` and `limit`. Follow `next_offset` for further samples. | Yes |
| `read_cluster_result` | `mission`, `id`, `name`, optional `by` and zero-based `sample`. Check `verified` and the attempt ID. Inline limit 128 KiB. | Yes |
| `cancel_cluster_job` | Original owner's `mission` and `id`. Recheck in-flight attempts. | No |

For an existing job, find the original reference before doing anything that can start work. For example, use these calls in a new read-only session on the original submitting workspace.

```jsonl
{"name":"list_activity","arguments":{"mission":"lab"}}
{"name":"inspect_cluster_job","arguments":{"mission":"lab","id":"nightly-42","limit":10}}
{"name":"read_cluster_result","arguments":{"mission":"lab","id":"nightly-42","sample":0,"name":"report.txt"}}
```

Recent Activity is limited to 50 items. Check `unavailable` and `cluster_available` before assuming work is absent. A `task` reference includes `device`, `mission` and `task`. A `cluster` reference includes `by`, `mission` and `id`. A local `matrix` or `pipeline` reference includes its kind and ID. A reference never conveys permission.

For older local matrices and pipelines, set `history` to true. Filter by creation time with inclusive `since_ms` and exclusive `until_ms` in Unix milliseconds. Send `next_cursor` as `cursor` with the same filters. This does not copy task history from other devices. If names overlap, compare kinds, timestamps and owners.

For a Matrix, `run_status` and `sundancer matrix status RUN --details` give the same read-only view. The counts and individual attempts come from one database snapshot. `last_update_ms` records the latest saved attempt transition or change in progress or connection detail. It can be null, and an old value alone does not prove a worker has gone offline. Check `paused`, `controller_active`, `controller_job` and `controller_job_state` before deciding whether to resume.

Pass `run` to `run_results` or use the original absolute `into` path. Compare `summary.valid` and `summary.attempts` with `verified`, `missing`, `issues` and `checked_ms`. Page through verified files with `next_offset`. An inactive controller with pending work can require an operator's explicit `sundancer matrix resume RUN`. Queries never take the lease. For a collection conflict, preserve the destination and [recover the original result](workflow.md#collection-recovery). For an offline worker, reconnect and query the original attempt.

## Try two workers without a model

From a source checkout with Rust and Python 3.9+ installed, run the following commands.

```sh
cargo build --locked -p sundancer-cli
python3 -B examples/agent.py ./target/debug/sundancer
```

The [example](../examples/agent.py) starts two real workers on loopback with disposable homes. The setup code acts as the operator to pair them and issue grants. The client uses only MCP to inspect a shared file and run a syntax check on both workers. A second, read-only client finds the tasks and verifies two outputs. The program checks that both model request counters stayed at zero.

For a persistent setup, follow [Connect your agent](../README.md#connect-your-agent) to pin a script and authorize `ci / syntax` locally. The remaining shell commands assume `sundancer` is on your PATH. You can substitute `./target/debug/sundancer` from the repository root.

## Codex and Claude Code

The Sundancer binary embeds one skill for both agents. If your installed CLI lacks `setup`, [upgrade to 1.5](distribution.md#upgrade-from-14). Keep that executable in place while the integration is active.

On the controller, preview the changes for your installed agent. The 2.0 default exposes 27 tools, including script submission and cancellation. It blocks starting and resuming graphs with agent stages. For inspection only, add `--read-only` to both preview and apply. This limits the MCP server only. The agent's own shell permissions remain unchanged.

| Agent | Preview | Install after review | Invoke in a new session |
| --- | --- | --- | --- |
| Codex | `sundancer setup codex` | `sundancer setup codex --apply` | `$sundancer` |
| Claude Code | `sundancer setup claude` | `sundancer setup claude --apply` | `/sundancer` |

Alternatively, in Sundancer's `/setup` screen select an installed agent. Press **I** for the default tools or **O** for read-only access. Check the executable, workspace and skill destination before pressing **Y**. Press **Esc** to cancel.

On confirmation, Sundancer uses the agent's CLI to register a user-level stdio server named `sundancer`, with the current executable path and `SUNDANCER_HOME` fixed in its configuration. It installs the skill in `${CODEX_HOME:-$HOME/.codex}/skills/sundancer` or `${CLAUDE_CONFIG_DIR:-$HOME/.claude}/skills/sundancer`. Other projects using the same agent configuration can also see the integration. Workers still control execution grants.

Start `/node` on the local worker. In a new agent session, invoke the skill and ask it to list the programs available on `@local`. Both modes can read permitted data. The [manual client instructions](#connect-a-client) explain which tools read-only mode disables.

The skill includes two benchmarks you can use without a checkout. `scripts/throughput.sh` measures SHA-256 command throughput. `scripts/accelerator.py` measures an FP32 feed-forward block on Metal or CUDA and requires NumPy and PyTorch on the worker. Review and grant the chosen script on each worker before asking the agent to run it. For example, ask for two measurements each at 1, 2 and 3 MiB and a report of the six verified results.

### Inspect or remove

Use `sundancer setup codex --status` or `sundancer setup claude --status` to check the registered mode, workspace and Skill. Review `sundancer setup codex --remove` and append `--apply` to disconnect it. Substitute `claude` as needed. In `/setup` select the agent and press **U** to review removal. Restart your client after changes.

Sundancer checks the installation receipt, file hashes and MCP transport before removal. Modified files, unexpected files or a changed managed server stop removal. A matching registration that predates setup is retained. This leaves the CLI, login, grants and results in place. To change modes, remove the managed installation first and then preview and apply the new mode.

To allow separately granted analysis stages, pass `--allow-agents` to both setup commands, or run `sundancer mcp --allow-agents` for manual configuration. This can spend model quota when a client starts or resumes an analysis graph. It is incompatible with `--read-only`. A worker's `agent allow --scope analysis` is still required.

To enable [agent grant requests and decisions](approvals.md#agent-tools-and-fixed-commands) on a trusted client, configure `sundancer mcp --allow-approvals` manually. This adds four tools for full remote device IDs. A request saves an inert proposal. A decision requires prior delegation by the worker. It cannot be combined with `--read-only`.

## Coding workspaces

Start a separate stdio server with `sundancer mcp --cow-project /absolute/project`. The server pins this worktree, the contents of `sundancer.json` and the configured device membership at startup. Restart it after changing the selection. This option requires a writable server. Existing servers expose no workspace tools by default.

| Tools | Authority |
| --- | --- |
| `cow_preview`, `cow_refine` | Prepare a run for explicit `on` targets. Set `git` to true for independent Git worktrees. Supply `edit` on the first round and the prior `id` on later rounds. |
| `cow_start`, `cow_resume`, `cow_status` | Accept an exact preview with its confirmation, resume that same request, or inspect it. One execution per worker. |
| `cow_diff`, `cow_resolve`, `cow_test` | Review changes, propose a resolution, or prepare the configured project tests. A test has its own workspace ID and confirmation. |
| `cow_list` | List this project's workspaces with each device's state and task. Use it after a restart. |
| `cow_tell`, `cow_finish` | With `--allow-agents`, send text to one device's running agent, or stop accepting messages and collect its result. Reuse `message_id` to retry. |
| `cow_delegate` | With `--allow-agents`, prepare a one-file conflict assignment to a selected device. |

With `--allow-agents`, replace `agent` and `goal` with `assignments` to give each device its own work. List every device in `on` exactly once.

```json
{"mode": "agents", "git": true, "on": ["@local", "@arch"], "edit": ["policy.py"],
 "assignments": [{"on": "@local", "agent": "codex", "goal": "Keep FIFO order."},
                 {"on": "@arch", "agent": "claude", "goal": "Reduce cold loads."}]}
```

After `cow_start`, call `cow_tell` with `id`, `on`, `message_id` and `text`. Read `cow_status` for delivery and replies. `cow_refine` accepts `assignments` too and resumes each device's conversation. Set `fresh` on an assignment to start over. See [message states and limits](coding-workspaces.md#direct-each-agent).

**Trust the client with native execution.** A literal `argv` can start any program permitted to the worker account, including an agent. The `--allow-agents` switch exposes the built-in agent workflow. It does not filter arbitrary commands. With `--allow-approvals`, `use_delegation` can exercise a matching existing worker delegation. See [approval tools](approvals.md#agent-tools-and-fixed-commands).

There is no MCP write-back tool or resolution by local file path. Use [the terminal or CLI](coding-workspaces.md#test-and-apply) to apply a tested candidate. Native processes and the MCP client's own shell retain their ordinary account privileges.

## Connect a client

1. On each machine that will execute programs or serve files, start `/node` in the terminal or `sundancer node serve` in a shell. Use the same build throughout the fleet.
2. On the controller, enter `/mcp` to find the executable and `SUNDANCER_HOME`. Use that same home in your MCP client. It identifies the caller, even if you switch clients.
3. Configure a **local stdio server**. The client starts `sundancer mcp` and owns its standard streams. For clients that use an `mcpServers` object, replace both absolute paths in this example.

```json
{
  "mcpServers": {
    "sundancer": {
      "command": "/absolute/path/to/sundancer",
      "args": ["mcp"],
      "env": { "SUNDANCER_HOME": "/absolute/path/to/controller-home" }
    }
  }
}
```

For 18 inspection tools use `"args": ["mcp", "--read-only"]`. Discovery and dispatch exclude `submit_cluster_job`, `cancel_cluster_job`, `start_task`, `cancel_task`, `start_matrix`, `start_workflow`, `start_pipeline`, `resume_pipeline` and `cancel_pipeline`. Even read-only access can disclose files, previous results, pipeline questions, analyst answers and fleet metadata. Check what the client sends to its provider.

The [stdio implementation](../crates/cli/src/mcp.rs) negotiates [MCP 2025-06-18](https://modelcontextprotocol.io/specification/2025-06-18/basic/lifecycle). Exchange one JSON-RPC message per line. Initialize, send `notifications/initialized`, then use `tools/list` and `tools/call`. Malformed calls and unavailable tools produce protocol errors. Execution failures return `isError: true`. Successful calls carry both `structuredContent` and a JSON text fallback.

## Use a second machine

[Pair the devices](quick-start.md#pair-once) and run `sundancer node id` on the controller. On the worker, inspect [check.sh](../examples/check.sh) and [squares.sh](../examples/squares.sh). Run these commands from the repository or extracted archive. After `read`, paste the controller's full ID on a line by itself. Verify it against the controller before issuing the grant.

```sh
read -r CONTROLLER
sundancer snapshot create --name review --file check.sh=examples/check.sh --file candidate.sh=examples/squares.sh
sundancer grant add --peer "$CONTROLLER" --mission ci --id syntax --snapshot review --run check.sh --interpreter /bin/sh --output check.txt --max-runs 3 --timeout 15 --ttl 3600
```

The grant authorizes three new executions for an hour. It gives each attempt a private working copy of the snapshot. Only `check.txt` is returned. The program runs as the worker account without a sandbox. A grant with no `--output` allows all eligible top-level outputs. Set explicit names.

To let the controller read the pinned input separately, issue a time-limited share on the worker. This shares **every copied file** in that snapshot. For a smaller scope, create a separate snapshot with just the intended files. Supplying the worker's own ID grants its local client the same kind of access.

```sh
sundancer snapshot share review --peer "$CONTROLLER" --ttl 900
```

Give the returned `sh-…` ID to the intended client. A share authorizes reads only. A program grant alone never authorizes browsing the snapshot. External bindings, arbitrary paths, edits and worker logs are outside the file tools.

## Follow one task

Assume `/name @PREFIX arch` on the controller assigned the worker the nickname `@arch`. Try this sequence in a client. Each line is the `params` object of a separate `tools/call`. Replace `SHARE_ID` with the ID from the previous step. Use the full device ID returned by `list_devices` for saved requests and retries.

```jsonl
{"name":"list_devices","arguments":{}}
{"name":"list_programs","arguments":{"device":"@arch"}}
{"name":"list_files","arguments":{"device":"@arch","share":"SHARE_ID"}}
{"name":"read_file","arguments":{"device":"@arch","share":"SHARE_ID","path":"candidate.sh"}}
{"name":"start_task","arguments":{"device":"@arch","mission":"ci","grant":"syntax","task":"smoke","args":[]}}
{"name":"list_tasks","arguments":{"device":"@arch","mission":"ci"}}
{"name":"task_status","arguments":{"device":"@arch","mission":"ci","task":"smoke"}}
{"name":"read_result","arguments":{"device":"@arch","mission":"ci","task":"smoke","name":"check.txt"}}
```

Wait for `terminal: true` and inspect `state` and `exit_code` before reading a listed artifact. A failed program can also produce useful files. Only `succeeded` means that the process succeeded. An `unknown` task ends polling and withholds files pending investigation. Verification checks file integrity. The caller still needs to assess the worker and the contents.

For the same operation in the interactive terminal, enter the commands below. Confirm the first request with **Y**. Use `/cancel @arch ci smoke` to review a stop request while the task is active.

```text
/task @arch ci syntax smoke
/tasks @arch
/tasks @arch ci smoke
```

The shell can inspect the same receipt or fetch all of its outputs to an operator-selected directory. Set `--device @local` or omit the device for local execution.

```sh
sundancer task --device @arch programs
sundancer task --device @arch start --mission ci --grant syntax --id smoke
sundancer task --device @arch list --mission ci
sundancer task --device @arch status --mission ci smoke
sundancer task --device @arch read-result --mission ci smoke check.txt
sundancer task --device @arch fetch --mission ci smoke --into ./smoke-results
```

## Tool reference

Every default direct tool except `list_devices` requires `device`. It accepts `@local`, a local nickname, an unambiguous ID prefix of at least eight characters or a full device ID. A remote request can include `via` with a private `HOST:PORT`. Only the paired identity can answer. Use `/route @arch HOST:PORT` to save a verified address.

| Tool | Additional inputs | Result |
| --- | --- | --- |
| `list_devices` | None | Local roster with IDs and aliases. This makes no network probes. |
| `list_programs` | Optional `mission` | Worker resources and active program grants. Supplying a mission also requests its available analyst grants in `analysis`. |
| `start_task` | `mission`, `grant`, `task`, optional `args` | Durable receipt. Use ordered strings matching the grant's choices or inclusive decimal ranges. No shell, interpreter or working directory field. |
| `list_tasks` | Optional `mission`, `offset` | Recent direct tasks visible to the controller, newest first. |
| `task_status` | `mission`, `task` | State, optional metrics and application progress, exit evidence and output metadata. |
| `cancel_task` | `mission`, `task` | Stop request for queued or running work. Check status again. This does not undo side effects or restore budget. |
| `read_result` | `mission`, `task`, `name` | One verified output from the recorded task manifest. |
| `list_files` | `share`, optional `offset` | Copied snapshot entries, logical paths, sizes and digests. |
| `read_file` | `share`, `path` | One verified snapshot object. Use the exact path returned by `list_files`. |

- **Identity and replay.** Task IDs allow 1–55 ASCII letters, digits, underscores and hyphens. A task is scoped to a controller, worker and mission. Repeating an accepted request with the same grant and arguments returns the existing attempt. Changing them can yield `CONFLICT`. Use a new ID only for a deliberate new execution. Direct submission is refused if the controller or worker has a replication group for this mission.
- **Paging.** Both lists with an `offset` return up to 50 entries and `next_offset`. Stop at `null`. Task listings can change between pages. Use `task_status` for a specific ID.
- **File size.** Inline reads accept at most 128 KiB before encoding. Check `encoding` for `utf-8` or `base64`. `digest` is SHA-256 over the original bytes. Use `task fetch` for larger results and [snapshot pull](components/strata.md#share-with-another-device) for larger remote inputs. Treat returned data as untrusted.
- **Existing tools.** `status`, `start_matrix`, `start_workflow`, `run_status` and `run_results` remain available. Their run IDs and result directories belong to [matrix workflows](experiments.md). Direct tasks need neither. If `run_status` lists `summary.problems[].recovery` as `collect_existing`, preserve any conflicting file and correct the local problem. The operator can use [`sundancer matrix resume RUN`](troubleshooting.md#recover-existing-results) to collect the original result. Keep the run ID. A new run would request another execution.

### Activity and pipeline tools

These tools operate on the controller. Use the [example graph](../examples/pipeline.json) as `spec`. See [placement and recovery](pipelines.md#placement-limits-and-recovery) for limits. Status and preview never start model calls. The private master transcript has no MCP read or approval tool. In 1.6 each script in a submitted plan may declare [named inputs](pipeline-inputs.md). The owners must issue compatible grants on the two workers before submission. MCP cannot approve an export or an input rule.

| Tool | Inputs | Result |
| --- | --- | --- |
| `list_activity` | Optional `mission`, `limit` from 1 to 50 | Recent cluster jobs, pipelines, matrix runs, granted direct tasks and unavailable workers. See [history filters](#personal-cluster-and-session-handoff) |
| `preview_pipeline` | `spec` | Resolved devices, candidates and maximum attempts and model calls |
| `start_pipeline` | `spec` | Background controller ID and graph state. Use the exact reviewed plan and full device IDs. |
| `pipeline_status` | `id` | Branches, placement reasons, attempts, receipts, files and analyst answers |
| `read_pipeline_result` | `id`, `stage`, `name` | One collected file, SHA-256 checked again, up to 128 KiB |
| `resume_pipeline` | `id` | Recover the same graph and attempts on the original controller |
| `cancel_pipeline` | `id` | Stop new scheduling and request native cancellation. In-flight analyst calls may finish. |

For a reproducible script, include the exact Strata ID under `requires.snapshot` as well as the script digest. `preview_pipeline` returns the whole-graph grant budget, placement candidates and incompatibilities. Check the [preflight rules](pipelines.md#whole-graph-preflight) before dispatch. A read-only client can preview and inspect the data it can already access. Tool availability depends on the selected mode. The [tool catalog](../crates/cli/src/mcp/catalog.rs) is the schema source.

## Recovery and revocation

After a dropped connection, check `list_tasks` on the original device. If there was no acknowledgement, replay the exact request with the same IDs. The worker records acceptance before launch. A lost connection never implies that work stopped.

Use `sundancer task --device @arch cancel --mission ci smoke` before revoking if the process must stop. On the worker, `sundancer grant revoke syntax` disables new requests and access to previous task results. `sundancer snapshot revoke SHARE_ID` independently ends file access. Expiry or revocation does not erase copies already received or kill a running process. See [troubleshooting](troubleshooting.md#direct-tasks-and-mcp) for missing tasks and exhausted grants.
