# Changelog

This file records user-visible changes. Entries stay under Unreleased until a version is published. See the [upgrade guide](docs/distribution.md#upgrade-from-174) before opening an older workspace.

## Unreleased

## [2.0.0](https://github.com/aeilot/sundancer/releases/tag/v2.0.0)

- [Personal Cluster in 2.0](docs/cluster.md) adds `pool` and `pool check` for live capacity and grant checks. Submit independent samples with `cluster submit`. The running node shares worker slots across jobs and continues after the client exits.
- Configure a voting group before submission for majority failover. The leader reconciles original attempts. Authorized readers can fetch and verify results from another voter. Read the [upgrade notes](docs/distribution.md#upgrade-from-174) before enabling a replicated job.
- Raft keeps an authenticated connection open when a voter replies `NOT_READY`. This lets a returning voter catch up without repeated handshakes while the majority continues to dispatch work.
- Workers can act on a majority without abandoning pending confirmation handshakes. Each worker limits these reads to one per voter so a slower replica retains capacity for log and snapshot transfers.
- Follow stable references across sessions, page local Matrix and Pipeline history, and verify a Matrix by run ID. The [MCP catalog](docs/mcp.md#personal-cluster-and-session-handoff) adds six tools, four available in read-only sessions.
- On macOS, `restart` recognizes an idle managed worker launched through a Homebrew or uv link, `/tmp` or `/var` when the new CLI runs from another prefix. Busy workers, custom launch options and unmanaged processes remain protected.
- [Sundancer for Mac 1.0](docs/personal.md) supports Codex, Claude Code, direct commands and approved programs. Review an action in place or enable auto-run for a particular agent and device. Follow progress, reopen verified results and continue a discussion with its original agent.
- Choose a device icon, inspect connection health, browse shared snapshots and open recent terminal activity from the Mac. Model and reasoning preferences are shared with the terminal.
- Use `personal connect --trust` on a worker you own to allow one controller to run native commands until revoked. Old pairings retain their existing limits. Use 2.0 at both ends for remote personal commands.

## [1.7.4](https://github.com/aeilot/sundancer/releases/tag/v1.7.4)

- Let Claude Code run the project's configured test in a [coding workspace](docs/coding-workspaces.md#direct-each-agent). Before, it could edit files but its own permission check refused every test. The review shows the one command it may run. Only the controller needs this update.

## [1.7.3](https://github.com/aeilot/sundancer/releases/tag/v1.7.3)

- Give each device [its own client, goal and conversation](docs/coding-workspaces.md#direct-each-agent) with `--assign`, `--assignments` or MCP `assignments`. A worker receives only its own instructions.
- Send an instruction to one agent while it works with `cow tell`, and close it with `cow finish`. A message ID makes a retry safe. `cow status` shows delivery, the last reply and whether the device still accepts messages.
- Continue with `--from` to resume each device's own Codex or Claude Code conversation in a new private copy, including a device that skipped a round. Session IDs stay on the worker.
- Choose a workspace with `/cow use` and direct both agents in plain language from the terminal's [Code mode](docs/tui.md#direct-coding-agents). Messages inside the approved scope go out at once. New work, tests and write-back still open a review.
- Every participating device needs this version for assigned work. An older worker is named before anything starts. Workspaces prepared by 1.7.2 keep their confirmation and still run.

## [1.7.2](https://github.com/aeilot/sundancer/releases/tag/v1.7.2)

- Run [copy-on-write coding workspaces](docs/coding-workspaces.md) with `sundancer cow` or `/cow`. A controller can issue literal commands or start one coding agent per device. Reuse a merged candidate across rounds with `--from`.
- Add `--git` to give each worker a private worktree from the approved files. The controller reconstructs and verifies individual commits and records the combined tree in a separate Git repository. No original Git history or remote configuration is transferred.
- Merge independent edits, send one conflict to a selected device and test the resulting snapshot on one or more workers. Review the tested diff before writing it back. The original branch and staging area stay in place.
- Opt into [workspace MCP tools](docs/mcp.md#coding-workspaces) for one project. The client can request edits and tests, with separate options for agents and delegated approvals. Final write-back stays in the CLI or terminal.

## [1.7.1](https://github.com/aeilot/sundancer/releases/tag/v1.7.1)

- In the [terminal](docs/tui.md#start-a-conversation), confirm a message scope once with **Y** or send just one message with **O**. Move between Chat and Plan without repeating the same decision. Start an authorized plan from its first page, or grant and launch an eligible local draft with **S** after reviewing the source.
- [Delegate script and CI decisions](docs/approvals.md) to a paired reviewer with a mission, caller, deadline and attempt budget. A bounded local AI reviewer can approve matching requests. Owners can audit and revoke delegations.
- Use a [locked Python environment](docs/projects.md#locked-python-libraries) on each worker with a shared uv.lock, a requested Python version and a per-run package report. Offline installation is the default.
- [Attach verified results or shared snapshot files](docs/tui.md#open-a-project) to a single turn. Optionally include a local error excerpt when analyzing a failed run.
- Propose a fixed command in Plan mode. Give a trusted MCP client [four optional approval tools](docs/approvals.md#agent-tools-and-fixed-commands) with `--allow-approvals`. Native execution uses the worker account's privileges.

## [1.7.0](https://github.com/aeilot/sundancer/releases/tag/v1.7.0)

- Start a [new conversation](docs/tui.md#start-a-conversation) at launch or with `/new`. Use `sundancer resume --last` in the original directory or choose an existing chat with `sundancer resume`. Earlier turns and running work stay on their original controller.
- Set [reasoning effort](docs/pilot.md#reasoning-effort-and-live-progress) for Codex and Claude Code master turns with `/effort`. Pilot 1.5.1 streams explicitly public Codex summaries when available, shows progress for other events and reports actionable provider failures without printing raw errors.
- Open the [dashboard](docs/tui.md#dashboard) with F2 to check device capacity, project results, recent activity, decisions and local settings. A failed CI output check remains visible even when the underlying pipeline succeeded.
- [Remember a checkout](docs/projects.md#remember-a-checkout), with optional pinned devices. Start an interactive CI review with `run ci`. Inspect individual files before approving the full request on the worker. Repeated captures and transfers reuse verified objects and report byte counts.
- Review a [team plan](docs/pilot.md#review-a-team-plan) with two to four independent analysts and a local conclusion. The controller checks the call budget before planning and requires explicit approval to resume interrupted agent work.
- [Recover interrupted controllers](docs/operations.md#after-an-interruption) from saved receipts. Concurrent status checks can no longer block a new controller by appearing to own its lease. The login service and desktop notifications are opt-in.
- Preview and remove eligible worker caches with [storage commands](docs/operations.md#storage-and-retention). Optional daily retention leaves results and grant history intact.
- Inspect installation guidance offline with `sundancer update`. Recover managed macOS workers launched by 1.6.0 npm shims across installation prefixes.

## [1.6.0](https://github.com/aeilot/sundancer/releases/tag/v1.6.0)

- Initialize [project CI](docs/projects.md) with `sundancer init`. Review files and grant limits once per revision, run on selected devices and recheck the results with `sundancer ci status`.
- Pass [named, verified files](docs/pipeline-inputs.md) between script stages under explicit export and input permissions. Resume interrupted transfers with the original producing attempt and digest. [Back up the worker ledger](docs/distribution.md#upgrade-from-15) before migration to schema 12.
- Move Beacon, Ignition, Strata and Pilot to [independent repositories](docs/architecture.md#crates-and-dependencies). Existing library names and 1.5.0 APIs stay intact. Build the CLI and runtime against exact registry versions.
- Improve placement across shared slots and overlap read-only grant checks. Beacon 1.5.1 avoids rewriting unchanged routes.

### Command guidance and result checks

- Show slash-command arguments, relevant saved IDs and compatible options while editing. See [keyboard behavior](docs/tui.md#complete-a-command).
- Require actual passing tests in Cargo and Python reports. Count all passing targets while preserving suite failures. Apply [per-worker result rules](docs/daily.md#check-the-meaning-of-an-output) after verifying receipts and bytes.
- Track measured recovery times, reported incidents and changes in local storage in the optional [field journal](docs/daily.md#field-procedure).

## [1.5.0](https://github.com/aeilot/sundancer/releases/tag/v1.5.0)

See the [upgrade guide](docs/distribution.md#upgrade-from-14) before opening a 1.4 workspace. The task ledger migrates to schema 11 and the run store to schema 7. Back up the whole home on each device and stop active writers first. Existing grants keep their original native execution settings.

### Reliability and recovery

- Check first-attempt budgets across an entire pipeline before starting. Preview and dispatch use the same allocation rules. A known shortfall or incompatible pinned input stops the plan before work starts. A preview never reserves a worker's remaining uses.
- Recover [collection failures](docs/troubleshooting.md#recover-existing-results) with `matrix resume`. After moving a conflicting file, fetch the original successful attempt's output again without consuming another use.
- Withhold files when a job loses its final supervisor record. A 1.5 controller also ignores an older worker’s unconfirmed files. Keep the original attempt and its spent use for [investigation](docs/troubleshooting.md#task-outcome-unknown).
- Follow direct tasks and approvals across disconnects, navigation and terminal restarts. Inspect `/tracking`, `/alerts` and `/activity`. Independent tasks remain discoverable below full pages of pipeline children.
- Pin a source revision with `requires.snapshot`, check the receipt and compare [Mac and Linux CI results](docs/daily.md). Try [GPU retrieval](docs/daily.md#query-an-existing-embedding-index) and keep a local journal of verification failures and manual interventions.
- Query an active 1.3 or 1.4 worker without migrating its live task history. A refused restart leaves the old worker running. An idle replacement migrates the ledger after taking ownership of the listener.
- Inspect local usage and recovery counts with `/diagnostics`. Export a bounded report without source, device IDs, file names or raw logs.

### Conversation and execution

- Discuss a goal before creating a proposal. Use **Shift+Tab** to change modes. Read answers and review steps on the main screen. Keep permission and execution decisions separate.
- Use `/model` to select a default and `@` for this turn. Press **Enter** to use the selected agent's current model or **Right** to open its model list. Add Gemini CLI and OpenCode as explicit local choices alongside Codex and Claude Code. Review parallel analysis and remote delegation separately.
- Use `@all` to include local and paired devices. Review distinct partitions for split work and repeated samples for comparisons. Set `/open PATH` for local context. Only `/trust` allows the master to inspect bounded file excerpts.
- Choose among six interface languages. CLI status, structured fields and diagnostics gain terminal highlighting. Protocol output and pipes stay plain.
- Run approved sh, Python, Bash, JavaScript or Ruby scripts. Workers can bind new grants to a local Docker image, a running container or an experimental BoxLite microVM. See [execution settings and limits](docs/execution.md).
- The [English technical manual](docs/README.md) includes CLI and TUI procedures, the MCP interface, on-disk formats, failure drills and a field acceptance protocol.

### Scheduling and measurement

- Pipeline planning checks which dependencies can finish soon enough to keep the next slots busy. A bounded search skips placements that would leave too little capacity for dependent stages.
- Short tasks now wake subscribers after the worker records both launch and exit. Pipelines also account for the slots needed after a group of prerequisites finishes.
- [Replay a paired benchmark](docs/benchmarks.md#recalculate-from-recorded-trials) to change prices, check per-workload limits and inspect how each block affects the comparison.
- Local matrices can fill a released slot while collecting outputs. Snapshot pulls overlap up to four distinct object transfers and publish the snapshot only after all checks pass.
- Pipelines can rearrange tentative choices to fit more stages within grant budgets, including preserving the only usable grant for a later dependency. They prioritize downstream dependencies on a tie and verify completed tasks as soon as the worker signals an exit.
- Matrix and workflow runs can opt into [ROI scheduling](docs/scheduler.md) with `--roi`. MCP accepts the corresponding `roi_attempt_ms` price. Multi-slot workers can acknowledge queued work while starting earlier tasks.
- Pipelines and MCP direct tasks reuse recently authenticated connections. Workers still check membership and grants for every operation. Analysis stages can request a completion notification before fetching the original receipt.
- Shared matrices use recent matching receipts to estimate how much work each device can finish. Fixed per-device comparisons keep their original allocation. Run the [local benchmarks](dev/v1/bench.py) to compare verified output, completion time and resource use.

## [1.4.0](https://github.com/aeilot/sundancer/releases/tag/v1.4.0)

See the [upgrade guide for 1.3](docs/distribution.md#upgrade-from-13) and [one conversation across your devices](docs/pipelines.md).

- Keep one [master conversation](docs/pipelines.md) per mission with reviewed, recoverable plans, live branch progress, verified measurements and optional analyst handoffs. Switch conversations and find pending plans with `/chats` or `sundancer chat list`. Remote usage is recorded once per controller receipt.
- Resume the selected mission on startup. Open `/alerts` for recent completions, failures and pending approvals. Local agent requests show elapsed time and draft text when the client emits it. Choose English, Simplified Chinese or automatic locale detection with `/language`.
- Inspect and name devices in `/device`, request one script run with `/request` and review the plan separately after approval. Use `sundancer node status` and `sundancer restart` or `/restart` to manage the local background worker.
- Inspect CSV, TSV, JSON and text with `/results`, save verified files without overwriting existing copies and inspect local logs with `/logs`.
- Preview 13 terminal themes with `/theme`, including a high-contrast Midnight palette. Apply one for a session or save it per workspace. Colored themes support truecolor and xterm 256 colors.
- Open `/pair` on both devices to find nearby peers and confirm both identities. Discovery filters local interfaces and merges incoming requests with the corresponding peer. Older workers use the invitation path. The centered invitation dialog hides the code until you press **V**. Check worker resources and connection or grant changes in the terminal.
- Schedule granted tasks and scoped agent calls with `sundancer pipeline`. Inspect placement, recover by attempt ID, cancel future work and export verified files. Browse recent work with `/activity` or `sundancer activity`.
- Preview, install, inspect and remove a bundled Skill and MCP registration for Codex or Claude Code. Includes CPU and GPU examples. The [MCP catalog](docs/mcp.md#tool-reference) now includes seven activity and pipeline tools. Analysis calls require an explicit opt-in and worker grants.
- New local conversation and pipeline stores are separate from matrix history. Nearby pairing uses optional tables and additional pairing messages. Use matching versions on the controller and workers.

## [1.3.0](https://github.com/aeilot/sundancer/releases/tag/v1.3.0)

- The welcome screen shows whether Sundancer found Codex and Claude Code on the local machine. Startup checks executable paths without running the tools.
- Open [`/setup`](docs/quick-start.md#set-up-local-agents) or press **S** in `/agents` to check versions and sign-in status. Review installation and login separately, rescan with **R** and choose a default agent. Custom CLI overrides stay under your control.
- [Upgrade from 1.2](docs/distribution.md#upgrade-from-12) with your existing package manager. No database or network protocol changes are required.

## [1.2.0](https://github.com/aeilot/sundancer/releases/tag/v1.2.0)

See the [terminal guide](docs/quick-start.md#read-a-conversation) and [upgrade steps for 1.1](docs/distribution.md#upgrade-from-11). The workspace database schemas are unchanged.

### Terminal

- Keep analysis summaries, findings and next steps in the current conversation. Reopen an answer with `/runs` or `/history`. Use `sundancer history RUN_ID --full` for the details in JSON.
- Distinguish sent questions, the active prompt, selected rows and the status panel with separate backgrounds. Use `/theme` to switch between dark, light and monochrome, or set `SUNDANCER_THEME` at startup. The default respects `NO_COLOR`.
- Press **↓** on an empty prompt for actions and **Shift+Tab** to change the message mode. The status panel opens alongside the conversation on wide terminals and follows the most recently opened direct task.
- Browse grants and tasks with the keyboard. The terminal checks paired workers for new grants using saved routes. An eligible program can fill a task draft for separate review.

### Distribution

- Install with `brew install aeilot/tap/sundancer` or choose [Linux packages](docs/distribution.md#linux-packages) for pacman, APT and DNF. The release also includes a checked Arch recipe and [direct downloads for npm and uv](docs/distribution.md#npm-and-python-tools).

## [1.1.0](https://github.com/aeilot/sundancer/releases/tag/v1.1.0)

The workspace identifies the [distributed agent harness](docs/mcp.md) as `1.1.0`. The changes below build on the [1.0 development baseline](https://github.com/aeilot/sundancer/tree/ab7fad993bac25d013034055256a628c71828562).

### Added in 1.1

- Nine MCP tools discover devices and grants, submit and recover individual tasks, request cancellation and read verified snapshot files or results. The original five workflow and status tools remain available.
- `sundancer mcp --read-only` exposes ten inspection tools. `/mcp` shows local connection details.
- `sundancer task` and the terminal's `/task`, `/tasks` and `/cancel` work with the same receipts as MCP. A task can outlive the submitting session.
- A snapshot can be shared explicitly with the local controller. File tools exclude external bindings and limit inline reads to 128 KiB. Use `task fetch` for larger outputs.
- An [agent example](examples/agent.py) uses two disposable workers. A [cross-system test](dev/v1/mcp.py) replays the documented MCP and CLI requests against Linux.

### Changed in 1.1

- The worker orders cancellation and admission together to avoid starting a queued task after reporting it cancelled.
- The server returns its supported MCP protocol version and rejects malformed requests and unavailable tools before dispatch.
- [Upgrading from 1.0](docs/distribution.md#upgrade-from-10) retains database schemas, device identity and existing grant budgets. Restart workers and MCP clients. A 1.0 worker does not implement `task.list`.

## 1.0 development baseline

Changes below are relative to the [0.1.0 development baseline](https://github.com/aeilot/sundancer/tree/5ae598af8f6e3d796dd7fa20f164dc2730aa343d).

### Added

- Press **C** in `/pair` to copy just the invitation. You can also select it manually without picking up the panel borders.
- Press **R** on a pairing request or select one in `/fleet` to check the full device ID and approve or reject it. The joining device shows the time left and can stop waiting with **Esc**.
- Edit commands in place and use **↑** on an empty line to recover a failed command. Invitations, notes and model prompts stay out of recall.
- `/doctor` checks worker reachability and interpreter availability. `/start @local` runs the built-in CPU experiment on a single device. `/start` can compare two paired devices.
- `/design` can request a script and parameter grid from a local CLI. `/send` shares a reviewed source file or draft. Recipients can approve, decline or reopen requests in the terminal or through `sundancer review`.
- Offline runs persist work on each worker. The controller reports how many samples workers have actually received. It can be restarted on the original device to collect results.
- `/history`, private notes and a remembered run make it possible to resume a conversation. `/followup` shows the excerpt before handing it to another authorized agent.
- `--top` and `--retest` add a second stage to a sweep. Selection uses verified means on the first target. Each stage has separate samples and comparisons.
- Packaging supports Apple Silicon and static Linux ARM64 and x86-64 builds, checksums, a local installer and generation of a Homebrew formula.
- The repository and distribution archives include the [MIT license](LICENSE). New [English](README.md) and [Chinese](README.zh-CN.md) guides cover first runs, recovery and repeat experiments.

### Changed

- `sundancer node serve` announces readiness only after restoring state and publishing the new local control ticket.
- A complete device name at the end of `/start` or `/doctor` can be submitted with one Enter. Tab continues to complete partial names.
- Reference suggestions follow the command and argument being edited. `/join --via` keeps the address visible while masking the invitation.

### Fixed

- Confirmation keys only work when the end of the preview is visible. Background results wait for the current draft, and the resize prompt ignores hidden actions.
- Pasting a multiline command keeps arguments separate. Pasting a wrapped invitation preserves its original value.

- On busy devices, Raft could restart a slow handshake on every heartbeat and stall after a voter came back online. The handshake can now finish even when the waiting request expires. Raft discards that request. Elections and leadership transfers reuse the replication connection, while heartbeats use a separate connection.

### Upgrade notes

Stop old workers and controllers and back up the full workspace first. This candidate migrates the runtime ledger from schema 8 to 10 and the run database from 4 to 6. Use the same revision across the fleet. To roll back, restore the matching backup and programs together.

### Verification limits

The [acceptance record](docs/v1.md#original-experiment-baseline) distinguishes local and container tests from physical-device testing. Apple notarization, a physical Mac and Arch CUDA comparison, Tailscale roaming and successful live-provider inference still require separate verification.
