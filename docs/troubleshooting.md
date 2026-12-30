# Troubleshooting

Start in the original controller workspace. Preserve the worker ID, mission and direct task ID, or the matrix run ID and results directory. Choosing a new ID can repeat work and spend more budget.

Enter commands starting with `/` inside Sundancer. In a shell, replace `sundancer` with `./target/debug/sundancer` in a source checkout or `./sundancer` in an extracted archive. Replace uppercase names such as `RUN_ID` with your own values.

## Return to a saved project

Start with `sundancer project status` and `sundancer ci status` in the original checkout. For a pending request, check worker decisions before `sundancer ci resume`. For a detached job, check `sundancer recovery status` before any manual start. See [controller recovery states](operations.md#after-an-interruption). A failed output rule can make project CI fail even if a lower-level pipeline says `succeeded`. Inspect each worker's report and the original output files.

Missing a desktop message? Check `sundancer notifications status` and `sundancer service status`. Run `sundancer notifications test` only when you want a real message. The terminal's `/alerts` and `/dashboard approvals` remain available. For disk pressure, preview [eligible caches](operations.md#storage-and-retention) on the worker before deleting anything.

## Find the failing step

| Symptom | First check | Next step |
| --- | --- | --- |
| Empty workspace or wrong identity | `sundancer node id` and the shell's `SUNDANCER_HOME` | Reopen the original home. The default is `~/.sundancer`. Do not copy a peer's identity. |
| Missing MCP tools, direct task or result | `/mcp`, `/grants`, `/tasks @DEVICE` | [Check the client, worker and grant](#direct-tasks-and-mcp). |
| Missing Codex or Claude Code | [`/setup`](quick-start.md#set-up-local-agents) on the device running the agent | Check the selected executable and press **R** to rescan. If the installer changed `PATH`, reopen Sundancer from a new shell. |
| Unknown `/start` or `review` | `sundancer --version` on both machines | Check which binary your shell selected. Stop old services before [upgrading](distribution.md#upgrade-a-010-workspace). |
| Local worker unavailable | `/doctor` and `/jobs` | Start `/node` in the same home. Check job logs if it exits. |
| No devices in `/pair` | Open `/pair` on both devices and check the LAN allows multicast. Local interfaces and other homes on the same host are excluded from discovery. | Press **M** for a private invitation. Verify the full IDs. Use `/join --via HOST:PORT` if discovery is blocked. |
| `Invitation only`, a full-width `sd1.` code, or `closed by peer: 0` while joining | Check `sundancer --version` on both machines and the version of each running worker. An older worker may still be serving after a UI upgrade. A connection close alone does not establish that the other person declined. | Use a [manual invitation](quick-start.md#pair-once) or [restart the old worker](#restart-a-worker-after-an-upgrade). |
| `Request declined by the owner` | The owner rejected this nearby request. | Leave the roster unchanged. Ask the owner before trying again. |
| `The owner is not accepting requests` | The pairing window may be closed, expired or busy. | Reopen `/pair` on both devices, then confirm the full IDs. If the final receipt went missing, check `/fleet` on both devices first. |
| Peer missing after a network change | `/fleet` and `/doctor` | [Verify an explicit route](#a-worker-is-unreachable). |
| Previous conversation missing on launch | `sundancer resume` or `/chats` | New launches start fresh. Select the thread on the original controller. `sundancer resume --last` uses the current directory. |
| No agent could answer or Claude sign-in failed | `/usage` and `claude auth status` on the machine running Claude | Check the selected backend, model, effort and account. If signed out, run `claude auth login` locally. Return to `/effort claude default` if the specified level is unavailable. Check the recorded turn before resending a billable request. Never paste credentials into a chat. |
| Master answer has no running work | `/chat MISSION` and `/plan` | Confirming the question requests one master call. Starting a proposal requires a second approval. Check `/grants` if the program is missing. |
| A stage is waiting or needs review | `/pipeline ID` or `sundancer pipeline status ID` | [Check the original placement](#a-pipeline-is-waiting). |
| Waiting for approval | `/sent` on the sender and `/inbox` on the recipient | [Reopen the request](#a-review-is-pending-or-denied). |
| Run stopped making progress | `/status` or `sundancer matrix status RUN_ID` | [Identify which process stopped](#a-run-stopped-making-progress). |
| Files verified but no comparison | `/report` | [Check group membership and units](#verified-files-but-no-ratio). |
| No usage reported | `/usage` or `sundancer quota show` | [Distinguish zero requests from unknown usage](#an-agent-has-unknown-usage). |

## Direct tasks and MCP

The [MCP guide](mcp.md) and `sundancer task --help` describe the same operations. Run `sundancer task --device @arch programs` in the controller's home to isolate the client from the worker. Use the real device nickname.

| Observation | What to check |
| --- | --- |
| The client lists fewer tools than expected | Check `/mcp` and `sundancer --version`. Restart the stdio server after upgrades. The [2.0 release](mcp.md#personal-cluster-and-session-handoff) exposes 27 tools or 18 with `--read-only`. Version 1.5 exposes 21 tools or 14 with `--read-only`. Version 1.3 exposes 14 or 10. |
| No programs or `DENIED` | Check the caller's full identity, mission, positional arguments, grant expiry and revocation on the worker. A replicated Mission requires committed assignments. |
| Lost connection while submitting | List tasks on the same worker. Retry with the original controller identity, worker ID, mission, grant, task ID and arguments. |
| `CONFLICT` or `BUDGET_EXCEEDED` | Inspect the original receipt before choosing another task ID. Only the worker can issue another grant. |
| A task is absent from `/runs` | Direct tasks appear in `/tasks @arch`. Revoked or expired grants hide previous tasks. The worker operator can still inspect local jobs. |
| File not found or too large | Use the exact name from `task_status` or the logical path from `list_files`. A program grant cannot open a snapshot. Inline reads stop at 128 KiB. Use `task fetch` for larger outputs. |
| Digest mismatch | Preserve the receipt and original bytes for inspection. The inline reader returns no content on verification failure. |

## Local diagnostics

Use `/diagnostics` in the terminal or run the following in a shell.

```sh
sundancer diagnostics
sundancer diagnostics --save report.json
```

The CLI inspects the local home without starting a worker, migrating stores or querying a model. A new export uses mode 0600 and refuses to overwrite an existing file. The report contains fixed labels, version, OS, architecture, counts and byte totals. There are no raw paths, identities, credentials, prompts, file names or logs. Review it before sharing because aggregate activity can still be sensitive.

Each store query considers at most 2,000 of its newest inserted rows. The counts describe recorded states. A missing store before first use is empty. An unreadable store is `null` and listed in `unavailable`. A job marked active may have finished while no supervisor could report it. Verify the original job.

`storage.bytes` is logical file size. `allocated_bytes` uses allocated blocks. The scan covers known stores and default results under the home, excludes external project directories and links, and counts each hard-linked inode once. Some data such as downloads to a custom destination is outside the scan. The traversal stops after 50,000 entries, at depth 20 or at the two-second scan deadline. Check `partial` and `skipped` before comparing totals. Nothing is deleted.

## Recover existing results

1. Run `sundancer matrix status RUN`. Check `problems` for the task, original attempt, device, reason and recovery action. The list is capped at 50 entries.
2. For `collect_existing` preserve the existing local file. If a destination collision caused the error, move the conflicting file aside without changing the original receipt or worker output.
3. Run `sundancer matrix resume RUN` in the original home. `resuming_collections` counts reopened transfers. The controller requests the same successful attempt and verifies the expected file manifest. This transfer consumes no new script use. Other pending stages in the run may resume as well.
4. Run `sundancer matrix report RUN`. Confirm the verified count, output digest and number of attempts. A changed manifest, revoked access, missing original task or unknown exit must be investigated. Never substitute a different run's output.

## Task outcome unknown

The worker lost the final supervisor record. A child process could still be writing files. The terminal flag ends status polling. Sundancer keeps the original attempt and the debited grant use. The worker withholds results and a 1.5 controller ignores files an older worker may offer for this state.

Check `sundancer job list` on the original worker. Inspect the job, its logs and any outside effects before deciding whether it is safe to repeat the work. Keep any intermediate files for diagnosis. A status check cannot prove that a missing final record means the program never ran.

## A pipeline is waiting

A preview with `insufficient` or `incompatible` will not launch. Inspect the [preflight fields](pipelines.md#whole-graph-preflight). For an existing pipeline, inspect candidates, attempt IDs and reasons in `sundancer pipeline status ID`. A stage may need a specific GPU, more capacity or an approved worker to reconnect. Check `/doctor` and the grant on that worker. For a stopped controller use `sundancer pipeline resume ID` in its original home. Recheck any model stages before supplying `--allow-agents`.

If a stage says `needs_review`, check its original worker and receipt before starting additional work. For a native attempt, use `sundancer task --device DEVICE status --mission MISSION ATTEMPT_ID`. For an analysis request use `sundancer agent result --from DEVICE_ID --id ATTEMPT_ID`. A missing acknowledgement alone cannot establish whether work ran. A new ID can spend budget again. See [recovery rules](pipelines.md).

## Restart a worker after an upgrade

A worker can outlive its terminal. Run these commands on the device that needs the restart, in the same `SUNDANCER_HOME`. Use the new 1.5 executable for both. If you unpacked an archive, use `./sundancer` in place of `sundancer`.

```sh
sundancer node status
sundancer restart
```

The first command reports the running worker's `version`, the invoking binary's `cli_version`, `nearby_pairing` and a managed `job` when recognized. The second command is also available as `sundancer node restart`. Inside the terminal UI, `/restart` shows the workspace, worker and version for confirmation. The command line applies the change immediately.

- An idle default worker started by `/node` or pairing is restarted. Connections can briefly drop. Identity, membership, grants, usage and results stay in the same workspace.
- If no worker is running, the command starts a default background worker with LAN listening and discovery. Use your original `node serve` command instead if you need custom bind addresses, queues or `--no-mdns`.
- If tasks are running or queued, or a delegated agent call is in progress, let them finish. Check `/tasks @local` and `/jobs`. A refused restart leaves the previous ledger format intact. If a command reports that an older worker is using the ledger, leave the original process running until its work finishes. Retry `sundancer restart` once it is idle.
- An unresponsive, unrecognized or externally managed worker is left alone. Check its supervisor and logs. For a foreground `node serve`, stop it with **Ctrl+C** in its own terminal and restart it with the original options.

Check the status again. For nearby pairing both workers should report `nearby_pairing: true`. This field describes software support. Discovery also needs a usable network interface and multicast. You can still exchange invitations if either worker is older.

## A worker is unreachable

A followed direct task retries status reads with a bounded delay after a transport outage. The last verified state can be stale. A refusal or changed membership stops the watch. Use `/tracking` to see what is still being polled. `/tracking off` leaves the work itself running. `/alerts` shows updates observed after reopening the terminal. Neither route recovery nor reading a notification starts a new task.

Confirm the worker is awake and serving in the expected home. Run `/doctor` on each end. The check contacts workers without launching a model or experiment. The command `sundancer doctor --no-mdns` skips discovery, so a new peer without a saved route can appear unreachable.

If multicast is unavailable, use a known private address and the worker's current UDP port. With a fixed port of 7400 and a paired device named `@arch`, enter `/route @arch HOST:7400` on the controller. It verifies the peer before updating the cache. A run with an explicit fixed `--route` still uses that original address. See [network setup](components/beacon.md#connect-without-multicast).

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

Check `requests.attempts`, `reported`, `unreported` and `unresolved` in `sundancer quota show`. A missing usage event does not mean the request was free. Check the CLI login and the grant for the requested planning or analysis scope on the device that owns the CLI. For an uncertain remote call, inspect `sundancer agent result --help` before submitting a second request. [Pilot](components/pilot.md#quota-and-accounting) explains shared pools and reset windows.

## Stop a job or revoke access

- **Pause scheduling** with `/pause`. A worker may still start work it already received in an offline queue.
- **Revoke a script grant** on the issuing worker with `/grants here` followed by `/revoke ID`. This also blocks future downloads through the grant. Collect needed results first when it is safe to do so.
- **Stop a specific running job** on the worker with `sundancer job list`, then `sundancer job cancel JOB_ID`. Check `sundancer job status JOB_ID` afterward. Stopping a node does not cancel all supervised jobs.
- **Revoke other access** using the corresponding `agent revoke`, `snapshot revoke` or owner-only `fleet remove` command. Use `--help` for the required identifiers. A disconnected node learns membership changes only when it receives an updated roster.

If a peer received data or ran a command outside its authorization, [report it privately](../SECURITY.md). For other problems, follow the [support guide](../SUPPORT.md) and share a small redacted reproduction.
