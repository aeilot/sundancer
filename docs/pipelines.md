# One conversation across your devices

[简体中文](pipelines.zh-CN.md) · [Terminal setup](quick-start.md) · [MCP tools](mcp.md#tool-reference) · [Example plan](../examples/pipeline.json)

[Install Sundancer 1.4](distribution.md) on both devices. Run the examples from the repository root or the extracted archive directory. A **mission** groups related work, a **pipeline** is one approved graph of tasks, and a **stage** is one native task or one analysis. A mission can contain many pipelines.

## Prepare two workers

1. [Pair the machines](quick-start.md#pair-once). On the controller name the other machine `arch`. On the worker name the controller `mac`. Use `/node` where needed and check `/doctor` on both machines.
2. Review [throughput.sh](../examples/throughput.sh) on each machine. The example measures SHA-256 command throughput on 1 MiB of input, including process startup and I/O. It provides a quick comparison. Several repeats are needed for a stable estimate.
3. From the repository root on the Mac, enter the first line below in Sundancer. On the Linux worker enter the second. Check each full caller ID, script hash, argument rules, timeout, file and budget before approving. Each grant permits up to six starts.

```text
/grant bench @local --id cpu --script examples/throughput.sh --interpreter /bin/sh --arg 1..3 --output benchmark.json --max-runs 6 --timeout 30
/grant bench @mac --id cpu --script examples/throughput.sh --interpreter /bin/sh --arg 1..3 --output benchmark.json --max-runs 6 --timeout 30
```

Use `/grants` on the controller to check both programs. Native scripts run with the worker account's privileges and no sandbox. Pairing and connecting a client do not authorize a program.

## Ask one master

Choose a local Codex or Claude Code CLI in `/agents`, then enter `/chat bench`. Auto selects one installed, non-exhausted CLI for the turn. Try asking the following in the terminal.

> Run cpu with argument 1 once on @local and once on @arch. Collect benchmark.json on each. Wait for both results.

Confirm the **model request** to send the question, device and grant summaries and recent context for this mission. A turn may cost money. Then review the **execution plan**. Check the exact workers, digests, arguments, dependency order, maximum attempts and any model calls. Press **Y** to start, or **Esc** to keep the proposal without running it. `/plan` reopens the latest pending proposal. `/dismiss` declines it after confirmation. Append a turn ID to pick an older proposal.

The main screen keeps the questions, replies, per-stage states, measurements, verified file names and analyst summaries together. After the tasks finish, ask “Which device was faster, and by how much?” A follow-up is another reviewed master call. Use `/status` for progress without inference, `/activity bench` for recent work, or `/pipeline ID` for placement reasons and the full analyst answer. `/chat off` returns to the previous run view. The terminal remembers your selected mission across restarts. Use `/chats` to switch, `/alerts` for recent results and pending reviews, and `/results` to inspect collected files. The picker shows turn and pending-plan counts without message text.

If the master reports a missing script grant, it can suggest one currently online device. Press **Enter** to open the request form or **Esc** to skip. You supply the script and arguments, then approve sharing the exact bytes. After the worker approves, the controller shows a single-stage plan for your separate decision. You can also start this [one-time request](quick-start.md#work-in-one-conversation) directly without calling the master. Opening a request cannot read a model-selected path.

The controller stores a private transcript per mission. The terminal shows the latest 20 turns. The master receives up to six prior question and answer excerpts and recent task, matrix and pipeline summaries in this mission. Older text can be abbreviated. Private notes, raw output files, provider session IDs and the other missions' transcripts are excluded. All selected CLIs may send their input to their provider. Each call uses a new CLI session. The transcript is independent of an existing MCP client's chat history.

![A mission conversation with two verified CPU results, a Claude analysis and a follow-up](mission-chat.png)

In this [terminal test](../dev/v1/chat.py), `@local` and `@studio` are workers in separate workspaces on one Mac. They measured the same input. The replies and token events come from a local fixture that calculates the difference from the two verified results. The analyst received a separate grant.

To test the permission and download path without a model, use `/request @studio` in the conversation. Choose `examples/squares.sh` from the unpacked kit, enter `squares-odd.csv` as the expected output and `odd` as its argument. Review the source, approve on the worker with `/review`, then confirm the plan on the controller. In `/results`, select the [verified CSV](squares-result.png), press **V** to inspect the original text or **D** to save it. The last row should be `9,81`.

### Shell equivalents

Run only the commands needed. `ask` invokes a local master once. The optional request key makes a repeated question recover the same turn. Reusing the key with different inputs fails. Use the returned `id` as `TURN_ID`. Only approve a turn with a plan.

```sh
sundancer chat ask bench "Run cpu 1 on both @local and @arch and collect benchmark.json" --agent codex --request compare-1
sundancer chat list
sundancer chat history bench
sundancer chat review bench TURN_ID
sundancer chat approve bench TURN_ID
```

Use `sundancer chat decline bench TURN_ID` instead of approval to close a proposal. If the launch acknowledgement is lost, repeat the same approval. This reuses the graph and attempt IDs. A lost master response is never automatically requested again. A master proposal can contain up to 12 steps, two at a time, one attempt each. The model selects numbered entries from the live grant catalog. It cannot create a grant, supply a command, change an interpreter or set a spending limit.

## Run the example without a model

The [example](../examples/pipeline.json) starts the two measurements in parallel. A third measurement on `@arch` waits until both earlier results are verified. The two workers need one and two attempts respectively. The pipeline ID is `bench`. Review the live script hashes and optionally pin them with a `digest` on each native stage.

```sh
sundancer pipeline preview examples/pipeline.json
sundancer pipeline start examples/pipeline.json
sundancer pipeline status bench
sundancer activity --mission bench
sundancer pipeline read bench worker benchmark.json
sundancer pipeline fetch bench worker benchmark.json --into ./verified
```

Use `/pipeline start examples/pipeline.json` for a terminal review. Confirmation uses the resolved plan shown on screen, even if the file changes. The shell reads a file or `-` for standard input on each invocation. For automation store the reviewed spec with full IDs and pinned script hashes. Repeating an ID with a different spec is rejected. Choose a new ID for a deliberate rerun. An [MCP client](mcp.md#tool-reference) passes the same object as `spec` to `preview_pipeline` and `start_pipeline`.

## Authorize a separate analyst

The master can summarize results itself. To delegate analysis to another device, the worker operator can grant a single analysis in the same mission. Replace `CONTROLLER_ID` with the full controller ID. On the controller itself use its own ID for local analysis.

```sh
sundancer agent allow --peer CONTROLLER_ID --mission bench --agent claude --scope analysis --calls 1
```

On the controller, `sundancer task --device @arch programs --mission bench` includes available analyst grants in `analysis`. With a fresh pipeline ID, append a stage such as the following and replace `ANALYSIS_GRANT_ID` with the actual grant.

```json
{
  "id": "compare",
  "needs": ["host", "worker"],
  "targets": [{"device": "@arch", "grant": "ANALYSIS_GRANT_ID", "agent": "claude"}],
  "analysis": {"question": "Compare the two measurements and state their limits.", "timeout_secs": 120}
}
```

The shell requires `--allow-agents` on `pipeline start` and `pipeline resume` for a graph with analysts. For `chat ask` that flag includes analysts in the catalog. `chat approve` requires it separately if the proposal uses one. The terminal includes granted analysts as options and requires review before execution. MCP needs `mcp --allow-agents`. The worker always checks the grant and call limit. An analyst receives the question, dependency IDs, device IDs, script hashes, timing, file metadata, validated benchmark measurements and linked analyst answers. No raw files, logs or master transcript are copied into the handoff. Analyst text is treated as data.

## Placement, limits and recovery

| Field | Meaning |
| --- | --- |
| `id`, `mission` | 1–64 ASCII letters, digits, hyphens or underscores. Use a mission without a replication group. Raft missions require committed matrix assignments. |
| `stages`, `parallelism` | 1–32 unique stages, dependency depth at most 12. Parallelism is 1–8, default 2. A JSON file is at most 256 KiB. |
| `needs`, `targets` | All dependencies must succeed. The scheduler picks **one** of 1–8 explicitly granted alternatives. Use separate stages to run on each device. Scripts do not inherit earlier files or text. |
| `args`, `digest`, `expect` | Up to 32 ordered strings, an optional required script SHA-256 and up to 16 flat result names. Collection is limited to 64 MiB per stage. Use explicit output grants with chat. |
| `requires` | Optional `os`, `arch`, `min_cpus`, `min_memory_mib`, `gpu`, `runtime` and `max_load_per_cpu`. GPU values are `any`, `apple`, `nvidia`, `amd` or `intel`. Runtime values are `sh`, `python`, `node`, `cargo` or `rustc`. Hardware hints are passive. Test a backend before relying on it. |
| `max_attempts` | 1–3 per stage, default 1, at most 64 overall. A confirmed native failure or timeout, or a confirmed model quota refusal, may consume a retry. Each attempt may consume budget. |

Workers recheck grants and admission. Ready stages with fewer eligible targets choose first. For ties the controller prioritizes stages that unlock downstream work. It can rearrange tentative choices across the whole ready set to fit more stages within grant limits, even when only one slot is free. The controller favors an untried eligible target, then known available agent quota and lower reported usage for analysis, then lower load and queue pressure per CPU. A tie preserves candidate order. Offline targets can be bypassed before dispatch. With only temporarily blocked candidates a stage waits. An acknowledged or uncertain submission stays pinned to the same worker and ID. An uncertain model call is reconciled by receipt only. Investigate `needs_review` before requesting new work.

If a ready stage has a choice of grants with limited runs, the controller also checks later stages against the same observations. It can leave a scarce grant for a dependent stage without starting that stage, committing its budget or probing more devices. A script event or an analyst notification triggers a receipt check. Only a verified result releases the next dependency.

- `sundancer pipeline list --mission bench` lists collected files. `pipeline read` rechecks SHA-256 and returns up to 128 KiB inline. `pipeline fetch` verifies the copy and refuses to replace an existing file. A matching digest authenticates the bytes against the recorded receipt. The result's scientific interpretation still needs review.
- Closing the terminal leaves a detached controller. After a controller interruption use `sundancer pipeline resume ID` in the original workspace. The controller must run to collect results and release later stages.
- `sundancer pipeline cancel ID` stops new dispatches and requests native cancellation. A running model call can still finish. Already completed work and consumed grants are retained.
- `sundancer activity --mission bench` merges pipeline and matrix history with visible direct tasks. Native stages appear under their parent pipeline, with the underlying IDs available through `task list`. Check `unavailable` for workers whose direct history could not be read. Keep the controller home private. Remote revocation cannot erase a local copy.

For a reproducible check with disposable workers, run `python3 -B dev/v1/pipeline.py` and `python3 -B dev/v1/chat.py` after building. The first uses no model. The second verifies the handoff and follow-up with fixed local replies.
