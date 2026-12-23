# Terminal reference

Run `sundancer` in a terminal. The main pane keeps your question, the agent's answer, review decisions and recent results together. Mission Control shows devices, agent state and work in progress. **Tab** toggles the panel on the main screen. Narrow terminals can hide it. **Down** or **Enter** on an empty prompt opens actions.

For the shortest route to running work, use the [quick start](quick-start.md). For routine projects see [two-machine CI and GPU retrieval](daily.md). Pairing, script execution and file checks work without a model account.

## Dashboard

In 1.7 press **F2** or enter `/dashboard`. Choose a tab with **1–4**, **←/→** or **Tab/Shift+Tab**. Navigate with **↑/↓**, **Page Up/Down** or **Home/End**. **Enter** opens the selected detail or review. **R** refreshes and **Esc** or **F2** closes. Selection follows the underlying ID through a refresh. If the row disappears, select another row before opening it.

| Direct command | Contents |
| --- | --- |
| `/dashboard devices` | Current route observations, worker capacity and reported accelerators |
| `/dashboard activity` | The current checkout's verified CI state, recent jobs, pipelines and matrix runs |
| `/dashboard approvals` | Pending plans, script offers and CI decisions |
| `/dashboard system` | Local status, storage, recovery, desktop delivery and upgrade guidance |

A stale observation is marked when refresh fails. Decisions still go through their normal review. For the next action, see [interactive CI](projects.md#interactive-review), [team planning](pilot.md#review-a-team-plan) and [daily operations](operations.md).

## Complete a command

Type `/` and highlight a command to see its arguments above the prompt. Press **Space** after the full name or **Tab** in the menu to start filling them in. The highlighted field follows the cursor. Brackets mark optional fields. Uppercase names are placeholders.

For example, type `/launch ` to see recent unexpired request IDs from `/sent` and their missions. Type part of an ID or a mission to narrow the list. **Tab** inserts the highlighted value. After **↑** or **↓**, **Enter** also inserts the selection. Press **Enter** again to check the delivery. A launch still requires the existing approval and start decisions. With an empty outbox, use `/send` or `/design` to prepare a request.

| Input | Suggestions |
| --- | --- |
| `/review `, `/decline `, `/approve `, `/reject ` | Incoming script requests or pending device IDs. Compare the full device ID in `/fleet` before approving. |
| `/run `, `/task `, `/send `, `/grant ` | Saved workflows, observed grants, eligible devices and applicable options. Type `--` to narrow the list to flags. |
| `/pipeline read `, `/results `, `/watch `, `/logs ` | Recent local records, stages or filenames for the selected pipeline, runs or jobs. |
| `/model `, `/effort `, `/agents `, `/draft `, `/language `, `/theme ` | Supported agents, locally known model IDs, reasoning levels, script languages, interface languages or theme names. |

**Esc** hides candidates without discarding the draft. Without an explicit selection, **Enter** submits the typed text. Pasting alone never submits. Suggestions use local metadata and the last device observations. They do not request permissions, scan a project, contact a model or query a worker. A stale suggestion can be refused when submitted. Paste invitations only into the masked `/join` field.

## Start a conversation

```text
/chat ci
Which of my devices can test this project? Explain what is missing first.
```

Each launch of `sundancer` opens a fresh chat. Type a question directly for an automatically named thread. Use `/chat ci` for a stable mission name when working with existing grants. The same explicit name opens the same history anywhere in this controller's Sundancer home.

| Goal | Shell | Inside Sundancer |
| --- | --- | --- |
| Start a separate conversation | `sundancer` | `/new` |
| Choose a saved conversation | `sundancer resume` | `/chats` |
| Continue in this directory | `sundancer resume --last` | Look for `--last` in `/chats` |
| Open a named mission | `sundancer resume ci` requires an existing chat | `/chat ci` opens or creates it |

An empty chat never replaces the last saved conversation. Changing directories with `/open PATH` starts fresh. [Saved projects](projects.md#remember-a-checkout), directory trust and permissions are independent. Reading history costs no model calls. A new chat clears remembered send decisions and leaves existing work, approvals and results on the original controller. Pairing a worker does not transfer the transcript or controller role.

To return to a matrix, use `/runs` or `/watch ID`. `/chat off` leaves the chat and returns to the last selected matrix if available. The terminal command `/resume [ID]` resumes a matrix run. Use the shell command `sundancer resume` for conversations.

Open [`/effort`](pilot.md#reasoning-effort-and-live-progress) to see the requested level for the local Codex or Claude Code master. The send review shows a level or the CLI default.

A master turn can send reviewed context to its provider and consume quota.

Use **Shift+Tab** to cycle through the modes available in the current context. The selected mode appears near the prompt.

| Mode | What the next message requests |
| --- | --- |
| Chat | Discuss a goal, ask for an explanation or clarify a constraint. A normal answer remains in the conversation. |
| Plan | Ask for an actionable proposal or clarification. Review any graph or source before granting access or starting work. |
| Analyze results | Ask about checked results for the selected run. |
| Follow up | Include the previous question and answer summary with the new question. |

**Y** sends and remembers the current message scope in this terminal. **O** sends once. After **Y**, press **Enter** to keep talking or switch between Chat, Plan and `/design`. A different mission, master, model, requested effort, workspace access, device roster or team mode requires a new decision. **A** remains a shortcut for remembering a plain message. Local analysis remembers the run, the exact models and whether the previous summary is included. Remote analysis still asks on every send. Use `/chat NAME` or `/watch ID` to reopen the context and clear remembered sends.

Sending a message cannot approve a grant or start a proposed program. Streaming text is provisional. You can type the next message while the answer arrives. If you press **Enter** early, the draft stays in the composer. Wait for the recorded answer and press **Enter** again to send it. `/plan [ID]` reopens a proposal, `/dismiss [ID]` declines it. A shell caller can explicitly select `chat ask --mode chat`. See [agent roles](pilot.md#conversation-lifecycle).

## Choose a model and devices

Use `/model` for a saved default. Type `@` in the prompt for a one-message override. Both open the same provider and model choices. **Enter** accepts the current model. **Right** opens its model list and **Left** returns. A provider preference does not select a worker.

```text
/model claude opus
@codex @local @arch How can these two machines split the tests?
@opencode:provider/model @local Explain the failing suite.
```

Replace example model names with IDs available to the account. Local adapters are Codex, Claude Code, Gemini CLI and OpenCode. Automatic selection considers Codex and Claude Code. `/agents` changes the default agent. `/usage` shows recorded usage. `/refresh` requests a fresh quota observation, which can run a client command. An unknown allowance is neither zero nor proof of availability.

`@local` addresses this machine. `@all` expands to this machine and the paired peers. Check recipients before sending any source. For a specific pair, use `@local @arch`. A request to divide work should produce distinct partitions. Verify which device receives which arguments. For a comparison, run the same inputs on each target. The [matrix guide](workflow.md#count-the-work) distinguishes shared and per-device execution.

For multiple analysts on one machine, review `/agents allow AGENT [CALLS]` and inspect `/agents list`. Remove unused authority with `/agents revoke AGENT`. A remote planning or analysis grant belongs to the worker owner. See [parallel analysis](pilot.md#parallel-analysis-and-delegation).

## Set up local agents

Startup performs passive executable discovery. In `/setup`, or **S** from `/agents`, review installation, account status and the proposed command for Codex or Claude Code. Installation and sign-in require individual decisions. Enter credentials only in the provider's own flow. Press **R** to rescan, then **Enter** on a signed-in provider to select it. Install and sign in to Gemini CLI or OpenCode separately.

Use **O** to review read-only MCP registration, **I** for the full tool set and **U** to remove a managed installation. Inspect the target executable, workspace and skill destination before confirming. `/mcp` shows connection settings for a separate trusted client. Refer to [MCP setup](mcp.md) for manual installation and verification.

## Open a project

Start in the desired directory or enter `/open PATH`. This changes the project context for the master. It does not move the device identity or copy a project to a worker.

| Command | Project access |
| --- | --- |
| `/trust` | Inspect the selected directory and current decision. |
| `/trust session` | Permit bounded read-only inspection for this session. |
| `/trust always` | Remember the directory identity in this workspace. |
| `/trust off` | Disable further project reads. |

The provider can receive selected excerpts without a prompt for every file. Review [project trust](permissions.md#project-trust-and-models) for bounds and exclusions. Do not trust a directory containing data you cannot send to that provider. A native script has separate permissions.

A one-turn attachment works independently of directory trust. Use `/attach run RUN NAME [TASK]` for a verified result or `/attach share @arch SHARE PATH` for text in an active read-only snapshot share. Use `/attach clear` to clear the selection. Check the paths before sending. The limit is eight files and 96 KiB in total. The shell equivalents are `chat ask --attach-run RUN:NAME[:TASK]` and `--attach-share DEVICE:SHARE:PATH`.

- On the first question after eligible results arrive in that mission, **R** includes the suggested verified files once. **Y** sends without them.
- When analyzing a failed run with local models, **L** includes the displayed excerpt of local stderr once. Check it for sensitive data first. **Y** excludes stderr. Later questions omit it. Reopen the run with `/watch ID` to review again.

## Edit private project copies

Open the project containing `sundancer.json`. Enter `/cow` for examples or `/cow run --git --on @local,@arch --edit src/main.py -- python3 fix.py` if the project includes those files. Review the recipients, command, input files and outputs. Press **Y** to approve from the first page, **End** to jump to the last page or **Esc** to cancel.

Use `/cow status ID` and `/cow diff ID` on the original controller. Resolve conflicts, run `/cow test ID` and check the separate test ID. Use `/cow apply ID` with the original edit ID to review the tested diff. This is a separate write-back decision. See the [coding workspace guide](coding-workspaces.md) for agent mode, delegated review and Git history.

## Direct coding agents

Let the master coordinate one [coding workspace](coding-workspaces.md#direct-each-agent) in plain language. Open the project and enter `/cow use new` to plan new work, or `/cow use ID` for an existing workspace. The composer switches to **Code**.

1. Say who does what and which file to change, such as `@local uses Codex to keep FIFO order, @arch uses Claude Code to reduce swaps. Both edit policy.py.` Press **Y** to send the message to your local master. The first time, the review states what it shares.
2. Check the proposed recipients, goals, files, limits and message scope. **Y** starts the agents. **Esc** starts nothing.
3. While they work, say `Only ask Arch to test ties`. The message goes to that device at once and the terminal shows its ID and state. If you name devices with `@`, the master can address only those.
4. Ask for progress, tell them to finish, or describe the next round. You can also ask to see the diff or retest. New work, tests and write-back each open their own review.

Reopen the chat with `/chats` or `sundancer resume --last`. If it has one unfinished workspace, press **Shift+Tab** to reach Code. With several, choose one from `/cow list` using `/cow use ID`. `/cow use off` leaves Code while the agents keep working. Chat and Plan never send messages to coding agents.

## Pair devices

Open `/pair` on both computers. On the joining computer select the owner, press **Enter**, compare both full IDs and press **Y** to request membership. On the owner press **R**, compare IDs and choose **Y** or **N**. The nearby window expires. Discovery hides the current host's own addresses.

For an invitation-only peer, press **M** for manual pairing, then **C** to copy just the private invitation. Enter `/join` on the other computer and paste it. **V** toggles visibility. Clipboard support uses `pbcopy`, `wl-copy`, `xclip` or `xsel` when present. Keep the invitation private. An explicit address can be supplied with `/join --via HOST:PORT`.

After enrollment press **Enter** to inspect the peer, then **N** to set a local name. Use `/device @arch` for resources, grants and tasks. **G** opens grants, **T** opens tasks and **R** refreshes. Check `/fleet` for membership and pending decisions. Use `/doctor @arch` and `/route @arch HOST:PORT` to diagnose a changed network.

## Restart a worker

Run `/restart` on the worker's own terminal and review its state. Outside the TUI use `sundancer restart`. Check for queued work and ongoing agent calls first. A restart can be refused while the worker is busy. The remote controller cannot restart another device. Upgrading the CLI alone can leave a previously started worker on the older version.

## Review and launch

For a local-only draft from the master, press **G** or **End** to jump to the end of the source. **S** grants access and starts that plan in one step when offered. **Y** grants access and lets you review the launch separately. No remote grant is implied. For a paired worker with a [delegation](approvals.md), use `/approvals @arch` or `/approvals auto @arch @claude` to review a pending request.

Once **Review plan** appears, press **Y** to start from any scroll position. **G** or **End** jumps to the bottom and **g** or **Home** returns to the top. Longer source and permission reviews can use a scrollable panel. When the hint says **Read to end**, use **Down**, **Page Down** or **End** to inspect the last lines and both identities. Check the action named beside **Y**. **Esc** backs out. A paste alone cannot submit work.

| Goal | Entry point | What to check |
| --- | --- | --- |
| Try the built-in comparison | `/start` | Selected devices, samples and outputs. No model is required. |
| Ask one worker to run a script once | `/request @arch` | Local source, approved arguments, expected result names and timeout. |
| Generate a proposal | `/design @codex @all GOAL` | Recipients, partitioning, language, complete generated source and budgets. |
| Draft without dispatch | `/draft sh @claude GOAL` and `/drafts` | Review the saved bytes before sharing. |
| Share a grid | `/send bench @local @arch n=1..3 --script bench.sh --output data.csv` | Every recipient receives the source. Check repetition and comparison mode. |
| Preview an existing graph | `/pipeline start FILE` | Dependencies, workload, first-attempt capacity, candidate identities and possible model calls. |

`/request` accepts `.py`, `.sh`, `.bash`, `.js` and `.rb` sources. Use the literal path in the path field. Give 1–16 expected filenames, optional arguments and timeout. Quote individual arguments containing spaces. **Tab** changes field. **Ctrl+U** clears a field. Review the complete source and the selected worker.

On the receiving machine use `/inbox` and `/review ID`. Inspect the authenticated caller, digest, interpreter, execution environment, arguments, outputs, timeout, expiry and maximum attempts. Approve or use `/decline ID`. A program grant enables the caller to submit matching work directly. A separate launch decision remains in the initiating terminal. Reopen an outgoing request with `/sent` and `/launch ID`. Rechecking an approval does not start its plan.

The worker owner can select `/docker image NAME`, `/docker container NAME` or experimental `/microvm PATH` for compatible new grants. Use `/docker native` or `/microvm off` to return to native execution. Native scripts run with the account's permissions and have no OS sandbox. See [execution environments](execution.md).

## Check grants and start a direct task

After the first successful refresh establishes a baseline, a new usable grant can produce a notice like this one.

```text
New grant   @arch   lab / squares   ·   3 attempts left  /grants
```

Open `/grants` or choose **View new grants** from actions. The notice clears when a list containing the grant opens. The refresh keeps the current draft and review in place. The session deduplicates notices by worker identity, mission and grant. Renaming a device or reconnecting alone cannot replay the same notice. The worker checks live capacity at admission.

Use `/grants here` for issued grants and `/revoke ID` to revoke one. In the grant list, **Enter** shows details, **T** prepares a task and **L** opens tasks. Given an approved `lab / squares` grant on `@arch` accepting `odd`, you can use the following commands.

```text
/task @arch lab squares try-odd odd
/tasks @arch lab try-odd
/results task
```

The review shows the actual arguments and target. Use `/cancel @arch lab try-odd` to request cancellation and recheck the final state. See [direct tasks](quick-start.md#run-a-direct-task) for a local example. Use a new ID only for a new execution.

## Recover progress

* `/activity [MISSION]` combines pipelines, matrix runs and authorized direct tasks. Pipeline children are grouped with their parent. Access depends on the current worker grant.
* `/alerts` shows completed work and decisions awaiting attention. Check the original receipt or review before acting on a notification.
* `/tracking` lists passive checks. Transient status failures can recover on the original identity. `/doctor` and `/activity` do not dismiss pending approval checks. Up to 16 direct tasks and eight requests can be restored in the same home. `/tracking off` stops following without cancelling work.
* `/pipeline ID` opens a graph. Use `/pipeline read ID STAGE FILE`, `/pipeline resume ID` or `/pipeline cancel ID` on that graph.
* `/runs` lists matrices. **Enter** opens one and **H** reads history. Use `/watch ID`, `/status`, `/pause`, `/resume ID` and `/report`. `/results [ID]` inspects verified files. `/save NAME` and `/run NAME` create a [new workflow run](workflow.md).
* `/history` and `/note TEXT` work with the current context. `/analyze QUESTION` requests a separate model decision. `/followup @arch/claude QUESTION` requires an appropriate remote grant.
* `/jobs` and `/logs JOB [--stderr]` inspect local job evidence. `/diagnostics` reports bounded local storage and recovery counts. Do not post raw logs without reviewing their contents.

## Language and appearance

Use `/language` to choose automatic detection, English, Simplified Chinese, Traditional Chinese, Japanese, Korean or Spanish. Accepted values are `auto`, `en`, `zh`, `zh-TW`, `ja`, `ko` and `es`. A valid `SUNDANCER_LANG` takes precedence at startup. Automatic selection checks `LC_ALL`, `LC_MESSAGES` and `LANG`. The UI leaves identifiers, file content, arguments and agent replies unchanged.

In `/theme` preview with **Up** and **Down**, use **Enter** for this session, **S** to save or **Esc** to restore the original. `/theme save nord` applies and saves a preference. `/theme reset` clears it.

| Appearance | Names |
| --- | --- |
| Defaults and monochrome | `dark`, `light`, `mono` |
| High contrast | `midnight` |
| Cool dark | `nord`, `tokyo-night`, `mocha`, `dracula` |
| Warm and green | `gruvbox`, `forest` |
| Light | `latte`, `solarized-light`, `rose-pine-dawn` |

A valid `SUNDANCER_THEME` takes precedence. Otherwise a nonempty `NO_COLOR` or `TERM=dumb` selects monochrome, followed by the saved theme, a light `COLORFGBG` hint and the dark fallback. The ordinary CLI also disables highlighting for `CLICOLOR=0` and nonterminal output. Piped results keep their machine-readable form.

## Output in a shell

With a terminal attached, commands such as `sundancer node status` highlight fields and states. Diagnostics check standard error independently of standard output. Set `NO_COLOR=1`, `CLICOLOR=0` or `TERM=dumb` to disable CLI highlighting.

```sh
sundancer node status
sundancer node status | python3 -m json.tool
```

Pipes and redirected output have no added color codes. IDs, invitation codes, raw job logs and the worker and MCP protocols keep their original formats. Treat raw logs as untrusted data. The [output tests](../dev/v1/output.py) exercise both descriptors and protocol streams.

## Editing and navigation

| Key | Action |
| --- | --- |
| `/` or **Ctrl+K** | Search commands. Use **Tab** to complete and **Esc** to close. |
| `@` | Find an agent, model or device. Check the expanded mention before sending. |
| **Left**, **Right**, **Home**, **End**, **Delete** | Edit the current line. |
| **Ctrl+U** | Clear the field or search. |
| **Up** after a recoverable error | Restore the last eligible command when prompted. Invitations, private notes and prompts are excluded. |
| **Page Up**, **Page Down** | Read longer output without losing the draft. |
| **Ctrl+C** twice within two seconds, or `/quit` | Leave the terminal. Accepted jobs can keep running. |

Use a terminal at least 40 columns wide and 14 lines high. At smaller sizes the layout hides actions and disables paste until there is room. Resize a long review and check the final confirmation hint again.
