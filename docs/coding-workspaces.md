# Distributed coding workspaces

[中文](coding-workspaces.zh-CN.md) · [Project setup](projects.md) · [Approvals](approvals.md) · [MCP](mcp.md#coding-workspaces)

A workspace starts with the files you select in `sundancer.json`. Each worker gets a private copy. The controller combines the returned changes with your current files and runs the project's tests on the combined version. You choose when to write it back.

## Try one edit

Use a disposable directory, Python 3.9+ and Git 2.29+. Start a local worker if needed. The example uses no model or remote device.

```sh
mkdir sundancer-cow-demo
cd sundancer-cow-demo
mkdir tests
printf 'base\n' > tests/text
printf 'test "$(cat tests/text)" = edited\n' > tests/check.sh
sundancer init --file tests
sundancer cow run --git --on @local --edit tests/text -- python3 -c 'from pathlib import Path; Path("tests/text").write_text("edited\n")'
```

Review the source, command and target before pressing **Y**. Replace `EDIT_ID` below with the returned `cw-…` ID. Follow the `next` instruction while work is pending. The source file should still contain `base`.

```sh
sundancer cow status EDIT_ID
sundancer cow diff EDIT_ID
sundancer cow test EDIT_ID
sundancer cow status TEST_ID
sundancer cow apply EDIT_ID
cat tests/text
```

Wait for the separate test workspace `TEST_ID` to succeed. The last review uses `EDIT_ID` again. Approve it to write `edited` into the original file. In the terminal UI, enter `/cow` for help and use `/cow` in place of `sundancer cow`.

## Choose who runs the tools

| Mode | What each device runs | When to use it |
| --- | --- | --- |
| `central` (default) | The exact program and arguments after `--`. With no program, use the configured `test.command` if one exists. | A master agent controls the loop. Workers need no model client. |
| `agents` | A named agent and goal, or an explicit client command after `--`. | Each device can inspect, edit, run tools and iterate using its own client. |

In an existing project run `sundancer init` once, then inspect `files`, `test`, `outputs` and limits in `sundancer.json`. Pair and name the second device before selecting `@arch`. These examples assume the project includes `src/cache.py`, `tools/fix.py` and its tests.

```sh
sundancer cow run --on @local,@arch --git --edit src/cache.py -- python3 tools/fix.py
sundancer cow run --on @local,@arch --git --mode agents --agent codex --goal 'Fix the cache eviction test. Run the focused suite.' --edit src/cache.py
```

These are alternative requests. Each worker receives the same command or goal. For different goals, [direct each agent](#direct-each-agent). A command can branch by reading `SUNDANCER_COW_DEVICE`, `SUNDANCER_COW_MODE` and `SUNDANCER_COW_EDIT` (a JSON array). The latter lists the only paths whose changes can come back. For a separate result, use `--output metrics.json` and write the file in `SUNDANCER_OUTPUT_DIR`. Arguments are literal, with no shell expansion. In a named agent run the goal goes to stdin. Install and sign in to `codex` or `claude` on the selected workers first. Each client can use model quota and share inputs with its provider.

## Direct each agent

Give every selected device its own client and goal. Update Sundancer on all of them first, and sign in to each client on its own device.

```sh
sundancer cow run --git --mode agents --on @local,@arch --edit policy.py \
  --assign '@local=codex:Keep FIFO order. Run the fixed replay.' \
  --assign '@arch=claude:Prefer requests that load the fewest cold experts. Run the same replay.'
```

The text after the first `=` and `:` is passed on unchanged. For long goals, use `--assignments FILE`, or `--assignments -` for standard input, with a JSON array.

```json
[{"on": "@local", "agent": "codex", "goal": "Keep FIFO order."},
 {"on": "@arch", "agent": "claude", "goal": "Reduce cold loads."}]
```

The review lists each recipient, goal, conversation and message limit. A worker's snapshot holds its own goal and no other. Set `parallelism` in `sundancer.json` to at least the number of devices to run them together.

Claude Code may run one command without asking, the `test` from `sundancer.json`, and the review shows it in full. Commands outside that follow the Claude Code settings on its device. A test command with spaces inside an argument, quotes or wildcards is not allowed in advance, so put it in a script such as `tests/check.sh`. Codex runs commands in its own workspace sandbox. An agent can edit the files its test runs, so treat this as a convenience and not a security boundary.

While an agent works, add an instruction for that device only.

```sh
sundancer cow tell EDIT_ID @arch 'Keep the original order on ties.' --message-id arch-tie-1
sundancer cow status EDIT_ID
sundancer cow finish EDIT_ID @arch
```

| Message state | Meaning |
| --- | --- |
| `queued` | Stored on the worker. Codex adds it to the active turn if it can. Claude Code takes it at its next step or next turn. |
| `sent`, `acknowledged` | Given to the client, then confirmed by it. |
| `completed` | The turn that included it ended successfully. |
| `failed`, `needs_review` | Not carried out, or the client stopped before the outcome was known. Sundancer never resends it by itself. |

If `tell` reports `unconfirmed`, repeat it with the same message ID. The worker keeps one copy, and refuses the same ID with different text. Each device accepts up to 16 messages of 8 KiB. It returns its result after 10 quiet seconds, or when you use `finish`. Messages never extend the original time limit, change the files or start another device.

To continue, resolve any conflict and start the next round from the finished one. Each device resumes its own conversation in a fresh copy of the merged files.

```sh
sundancer cow run --from EDIT_ID --mode agents --on @arch \
  --assign '@arch=claude:Use the tie case from before. Check duplicate experts too.'
```

A device left out of a round keeps its conversation for a later one. Keep the same client on each device, or start over with `--new-session @arch`. You also need `--new-session` if the worker lost its history, was paired again, or already moved on in another round. That includes a device that succeeded in a round where another one failed. `sundancer cow list` shows the workspaces of the current project.

In the terminal, [Code mode](tui.md#direct-coding-agents) lets the master do this from plain language.

## Share one baseline

The controller captures current files, including selected uncommitted changes, into an immutable snapshot. Workers reuse objects by digest. The local working copy uses APFS clonefile or Linux FICLONE where available. Other filesystems get a separate copy with a distinct inode. Each edit runs in a fresh directory. Use [locked Python libraries](projects.md#locked-python-libraries) to create the environment independently on each device.

Pass `--git` for Git coordination. Sundancer creates a private repository containing only captured files. Each worker reconstructs the same root commit, verifies its ID and starts a linked Git worktree on the private `worker` branch. `SUNDANCER_COW_GIT_BASE` contains that root ID. The agent can inspect `git status` and `git diff`. It should leave the changes in that working tree.

Sundancer records one commit per worker from declared paths, regardless of what its agent staged. The controller rebuilds each Git tree and commit from the checked edits and compares the IDs before publishing private refs. There is no exchange of Git object packs, developer history, remotes, hooks or account configuration. The private root is a snapshot commit, distinct from the project's HEAD. The common author and timestamp come from the workspace protocol. The receipts identify the devices.

After `cow diff`, use the history directory shown in the review (`git_workspace.directory` in JSON). For example, replace `HISTORY_DIR` with that path.

```sh
git --git-dir=HISTORY_DIR log --graph --oneline --all
git --git-dir=HISTORY_DIR diff base worker-1
git --git-dir=HISTORY_DIR show CANDIDATE_ID:src/cache.py
```

The `base` and `worker-N` branches describe each contribution. A clean merge records `candidates/PIN` with all worker commits as parents. If the live files changed, `live/PIN` records their contribution as another parent. `git_history.candidate.commit` is the exact candidate ID. A conflict leaves the worker refs available without producing a candidate for that conflict. Each round keeps a separate private repository under the controller's Sundancer home. For large data, budget for Git object storage or omit `--git`.

## Keep approvals predictable

An interactive run asks once before sharing the snapshot and approving its local stage. In JSON mode, with `--preview` or with stdout redirected, the request stops at a preview. Check the exact files, goal, recipients, program, outputs, limits and confirmation. Then use `sundancer cow start ID --confirm HASH`. Reusing that confirmation continues the same request. A new edit, assignment or test receives a new ID.

For a remote request, the usual [CI review](projects.md) applies. When the worker has already delegated the matching mission to this controller, add `--use-delegation` to `run`, `delegate` or `test` to exercise that grant for this request. A mismatch leaves the request pending for review. Check `cow status ID`. Use `cow resume ID` after approval or to continue a stopped controller. Never submit a duplicate to check progress.

## Resolve one conflict

`cow diff` merges disjoint edits, including local changes, with a three-way merge. If two changes overlap, inspect the base, current file and worker versions. To take a complete worker version use `sundancer cow resolve EDIT_ID src/cache.py --from @arch`. Other choices are `--keep`, `--delete`, `--file PATH` and `--text TEXT`.

To assign the conflict to a single device, use an agent or an exact program.

```sh
sundancer cow delegate EDIT_ID src/cache.py --on @arch --agent claude --goal 'Follow conflict.json. Preserve both fixes and write the full file to resolution.txt.'
sundancer cow status RESOLVER_ID
sundancer cow resolve EDIT_ID src/cache.py --delegate RESOLVER_ID
```

The assignment includes the runner and a `conflict.json` with this file's versions, including local edits. The resolver must write `resolution.txt`. Its receipt is bound to this conflict. Resolution only updates the candidate. To iterate before applying it, use `sundancer cow run --from EDIT_ID --on @local -- python3 tools/fix.py` from the same project. The next round inherits the selected paths and Git mode. Use the new edit ID going forward.

## Test and apply

```sh
sundancer cow test EDIT_ID --on @local,@arch
sundancer cow status TEST_ID
sundancer cow apply EDIT_ID
```

Tests default to `@local`. Select all devices whose checks you require. Every selected worker must succeed and return verified results for the same candidate. Tests use the original suite, outputs and checks. The edit command does not run again. In JSON mode, review the diff and use `sundancer cow apply EDIT_ID --confirm HASH`. A changed candidate, live file, relevant index entry or HEAD invalidates the prior decision. Run `cow diff` again and retest. If a non-edit input changed, start a fresh capture.

Apply only updates the reviewed files in the original worktree. It leaves your index, branches and remotes alone. Write-back stages files beside their destinations and tries to restore originals if an operation fails. A multi-file write is interruptible. If interrupted, check the reported `write-back.json` recovery record and preserved backups before editing again.

## Limits and trust

- Select 1–32 exact UTF-8 paths, with up to 96 KiB of baseline text in total. Each returned text file is limited to 96 KiB and each serialized edit response to 128 KiB. New files need an existing captured parent. Hidden paths, links, excluded names and binary edits are rejected. The CI snapshot limits include the runner and plan.
- The project copy isolates changes to files inside that copy. A native command retains the worker account's file, network and process permissions. It can access other paths. Use dedicated accounts for untrusted work. Review commands and conflict contents before sharing. Git object checks establish consistency of returned edits without proving that a worker ran a particular computation.
- An assigned agent's session ID, credentials and raw tool output stay on its worker. The controller receives message states, a reply of up to 2 KiB and the checked files. Treat a reply as untrusted text. Each client saves its history in its own directory, under its own retention rules.
- [Opt-in MCP tools](mcp.md#coding-workspaces) can prepare, start, inspect, refine, resolve and test. Final write-back uses the CLI or terminal. Keep the controller home private. It contains file versions, approvals and, with `--git`, a separate repository of the shared inputs.
