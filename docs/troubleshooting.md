# Troubleshooting

Start in the original controller workspace. Preserve the worker ID, mission and direct task ID, or the matrix run ID and results directory. Choosing a new ID can repeat work and spend more budget.

Enter commands starting with `/` inside Sundancer. In a shell, replace `sundancer` with `./target/debug/sundancer` in a source checkout or `./sundancer` in an extracted archive. Replace uppercase names such as `RUN_ID` with your own values.

## Find the failing step

| Symptom | First check | Next step |
| --- | --- | --- |
| Empty workspace or wrong identity | `sundancer node id` and the shell's `SUNDANCER_HOME` | Reopen the original home. The default is `~/.sundancer`. Do not copy a peer's identity. |
| Missing MCP tools, direct task or result | `/mcp`, `/grants`, `/tasks @DEVICE` | [Check the client, worker and grant](#direct-tasks-and-mcp). |
| Missing Codex or Claude Code | [`/setup`](quick-start.md#set-up-local-agents) on the device running the agent | Check the selected executable and press **R** to rescan. If the installer changed `PATH`, reopen Sundancer from a new shell. |
| Unknown `/start` or `review` | `sundancer --version` on both machines | Check which binary your shell selected. Stop old services before [upgrading](distribution.md#upgrade-a-010-workspace). |
| Local worker unavailable | `/doctor` and `/jobs` | Start `/node` in the same home. Check job logs if it exits. |
| Peer missing after a network change | `/fleet` and `/doctor` | [Verify an explicit route](#a-worker-is-unreachable). |
| Waiting for approval | `/sent` on the sender and `/inbox` on the recipient | [Reopen the request](#a-review-is-pending-or-denied). |
| Run stopped making progress | `/status` or `sundancer matrix status RUN_ID` | [Identify which process stopped](#a-run-stopped-making-progress). |
| Files verified but no comparison | `/report` | [Check group membership and units](#verified-files-but-no-ratio). |
| No usage reported | `/usage` or `sundancer quota show` | [Distinguish zero requests from unknown usage](#an-agent-has-unknown-usage). |

## Direct tasks and MCP

The [MCP guide](mcp.md) and `sundancer task --help` describe the same operations. Run `sundancer task --device @arch programs` in the controller's home to isolate the client from the worker. Use the real device nickname.

| Observation | What to check |
| --- | --- |
| The client lists 5 tools | Verify its executable with `/mcp` and `sundancer --version`. Upgrade and restart the stdio server and workers. Version 1.3 exposes 14 tools or 10 with `--read-only`. |
| No programs or `DENIED` | Check the caller's full identity, mission, positional arguments, grant expiry and revocation on the worker. A replicated Mission requires committed assignments. |
| Lost connection while submitting | List tasks on the same worker. Retry with the original controller identity, worker ID, mission, grant, task ID and arguments. |
| `CONFLICT` or `BUDGET_EXCEEDED` | Inspect the original receipt before choosing another task ID. Only the worker can issue another grant. |
| A task is absent from `/runs` | Direct tasks appear in `/tasks @arch`. Revoked or expired grants hide previous tasks. The worker operator can still inspect local jobs. |
| File not found or too large | Use the exact name from `task_status` or the logical path from `list_files`. A program grant cannot open a snapshot. Inline reads stop at 128 KiB. Use `task fetch` for larger outputs. |
| Digest mismatch | Preserve the receipt and original bytes for inspection. The inline reader returns no content on verification failure. |

## A worker is unreachable

Confirm the worker is awake and serving in the expected home. Run `/doctor` on each end. The check contacts workers without launching a model or experiment. The command `sundancer doctor --no-mdns` skips discovery, so a new peer without a saved route can appear unreachable.

If multicast is unavailable, use a known private address and the worker's current UDP port. With a fixed port of 7400 and a paired device named `@arch`, enter `/route @arch HOST:7400` on the controller. It verifies the peer before updating the cache. A run with an explicit fixed `--route` still uses that original address. See [network setup](../crates/beacon/README.md#connect-without-multicast).

A failed or expired invitation should be replaced with a fresh private invitation. Check full device IDs on both sides. If the peer is already paired, repair the route first.

## A review is pending or denied

The recipient sees requests in `/inbox` and inspects one with `/review ID`. A sender who closed the terminal can use `/sent` and `/launch ID`. After approval the controller still needs to confirm the run plan. Pressing Esc on a preview closes it without approval.

A declined or expired offer needs a new request. On a headless worker, repeat `review show` if you change the pool or interpreter. The confirmation must match the exact local choices. For a spent grant, review the proposed program and budget on each worker before authorizing another run. Saving a workflow never extends its grants.

## A run stopped making progress

1. Use `/runs` and `/watch ID` on the original controller. Check received, valid, blocked and failed counts separately. A worker can finish a sample before the controller collects its output.
2. Check `sundancer job list` on the worker. If the service stopped, restart it in the same home, with the original port and pool limits. A detached supervisor may already have completed a job.
3. If the controller stopped or the run is paused, enter `/resume ID`. For a two-stage run the controller needs the complete initial results before it can select inputs.
4. If the mission uses a voting group, restore a majority for new assignments. A two-voter group requires both voters. Ordinary direct runs have no voting requirement.
5. If an attempt has an unknown outcome, inspect the original job and any external side effects before retrying. An absent acknowledgement is insufficient evidence that a command never ran.

## Verified files but no ratio

A single-device run produces no cross-device ratio. For two devices, check `report.json` for complete groups with the same stage, script digest, argument values, input identifier and unit. The baseline needs a positive mean. Verify that the hardware and backend labels stayed consistent within each group.

Recheck the original files with `sundancer matrix report RUN_ID`. Adding `--write` refreshes the report files in the results directory. Preserve the existing evidence before replacing a file or starting another run. See [report interpretation](experiments.md#read-the-report).

## An agent has unknown usage

Open `/setup` to check installation and sign-in. A CLI can be signed in before it reports any quota windows. The status check sends no prompt to a model.

Check `requests.attempts`, `reported`, `unreported` and `unresolved` in `sundancer quota show`. A missing usage event does not mean the request was free. Check the CLI login and the grant for the requested planning or analysis scope on the device that owns the CLI. For an uncertain remote call, inspect `sundancer agent result --help` before submitting a second request. [Pilot](../crates/pilot/README.md#quota-and-accounting) explains shared pools and reset windows.

## Stop a job or revoke access

- **Pause scheduling** with `/pause`. A worker may still start work it already received in an offline queue.
- **Revoke a script grant** on the issuing worker with `/grants here` followed by `/revoke ID`. This also blocks future downloads through the grant. Collect needed results first when it is safe to do so.
- **Stop a specific running job** on the worker with `sundancer job list`, then `sundancer job cancel JOB_ID`. Check `sundancer job status JOB_ID` afterward. Stopping a node does not cancel all supervised jobs.
- **Revoke other access** using the corresponding `agent revoke`, `snapshot revoke` or owner-only `fleet remove` command. Use `--help` for the required identifiers. A disconnected node learns membership changes only when it receives an updated roster.

If a peer received data or ran a command outside its authorization, [report it privately](../SECURITY.md). For other problems, follow the [support guide](../SUPPORT.md) and share a small redacted reproduction.
