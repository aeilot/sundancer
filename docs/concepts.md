# How the distributed agent harness works

One `sundancer` executable serves several roles. A trusted MCP client starts a local stdio server. The terminal and CLI are alternative entry points to the same controller identity. Each worker checks its own permissions, records accepted attempts and starts supervised jobs. A machine can be both controller and worker.

## Direct tasks and shared files

```mermaid
flowchart LR
    A["Existing agent"] -->|stdio| S["sundancer mcp"]
    S --> H["Controller identity"]
    T["Terminal or CLI"] --> H
    H -->|Private control socket| L["Local worker"]
    H -->|Authenticated QUIC| R["Paired worker"]
    R -->|Program grant| J["Durable task and outputs"]
    R -->|Snapshot share| F["Copied files"]
```

A [direct task](mcp.md#follow-one-task) has a user-chosen ID and a single durable attempt. The worker holds the receipt. There is no matrix controller to restart. Reconnect from the same workspace, select the original worker and look up the task by mission and ID. A fresh request with the same key and arguments recovers the existing attempt while its grant is valid.

The owner can grant a program that runs against a snapshot without making the source files readable. Reading copied inputs requires an independent share. Result reads use the task receipt and its live program grant. Both kinds of reads verify length and SHA-256 before returning data.

## Mission chat and dependent tasks

Open [`/chat MISSION`](pipelines.md) to manage several devices from one conversation. A local master CLI can answer a question or propose steps from the active grant catalog. Review the proposal before launching it. Each approved plan runs under its own controller. Reopening the conversation reads the saved turns and their stage progress without requesting another inference.

A pipeline chooses one eligible worker per step, based on the reviewed candidates, available resources, load and observed agent quotas. Dependencies wait for verified results. An explicitly granted analyst can read direct dependencies' summaries. Script steps receive their approved arguments and any snapshot bound by the owner. A `needs` edge orders work. In 1.6, script stages can also [request named upstream files](pipeline-inputs.md) with explicit permission at both ends. The controller records each assignment before dispatch and keeps a task attached to its original worker if an acknowledgement goes missing.

Use `sundancer activity --mission bench` to see recent pipelines, matrix runs and accessible worker tasks together. `sundancer pipeline fetch ID STAGE NAME --into DIR` verifies the exported file.

## Matrix workflows

For a parameter sweep, a separate run controller expands a finite plan, assigns attempts and collects results. Direct tasks and matrix attempts share worker grants, pools and budgets.

```mermaid
flowchart TB
    UI["Terminal on the initiating machine"] -->|"Confirm plan"| C["Run controller"]
    UI -.->|"Optional planning or analysis"| P["Authorized agent CLI"]
    C -->|"Local control channel"| L["Local worker"]
    C -->|"Direct QUIC"| R["Paired worker"]
    L --> J1["Supervised execution"]
    R --> J2["Supervised execution"]
    J1 --> A["Outputs and receipts"]
    J2 --> A
    A -->|"Collect and verify"| H["Report on the initiating machine"]
```

## Names used in reports

| Term | Example | Lifetime |
| --- | --- | --- |
| Workspace | `~/.sundancer` on the Mac | Private state for this device. Select a different one with `SUNDANCER_HOME`. |
| Working directory | The folder selected with `/open` | A local source of context, separate from the workspace. File reads require [trust](pilot.md). |
| Fleet | A Mac and a paired Linux workstation | Devices known to the owner. Each worker still decides what a peer may do. |
| Mission | `score` | A named scope shared by related runs and grants. |
| Workflow | `quick` | A versioned, reusable experiment definition. It holds references to grants and cannot renew them. |
| Run | The ID shown by `/runs` | A single execution of a plan, with its own results and recorded decisions. |
| Direct task | `smoke` in mission `ci` | One invocation scoped to a controller and worker. Find it with `/tasks @DEVICE`. |
| Matrix task | The second repeat of the 4 MiB input on one target | One required sample with a stable identity in a run. |
| Attempt | First launch or an allowed retry | A particular try at a task. Reconnecting to it reuses its ID. |
| Job | A supervised process on the worker | Local execution evidence, logs and exit state. |
| Artifact | `benchmark.json` from one sample | A returned file with a recorded size and digest. |

## Before a matrix starts

1. **Pair.** Beacon authenticates a device and checks the owner's membership record. A device alias is only a label.
2. **Review.** The sender proposes script bytes, arguments, outputs and limits. A recipient may decline or approve them with an interpreter, pool and [execution environment](execution.md). Local approval also matters when the controller runs its own samples.
3. **Plan.** Runtime expands the inputs and repeats, checks grants and reserves space for any retests. In the interactive flow you review the plan before launching it. An authorized CLI or MCP client can submit work directly within its grants.
4. **Dispatch.** The controller saves an attempt ID before sending the request. Each worker records accepted work locally and checks the grant again before launch. Ignition supervises the resulting process.

A worker can refuse an attempt after accepting a request. For example, a grant may expire while a job waits for a slot. The [security policy](../SECURITY.md#trust-boundaries) explains why script review matters even on a private LAN.

## What survives an interruption

| Event | What can continue | What to do next |
| --- | --- | --- |
| Close an MCP client | Direct tasks already accepted on workers | Reopen the same home, then use `list_tasks` and `task_status`. |
| Close the terminal | Background controller, workers and supervised jobs | Reopen the same workspace. Use `/tracking` for direct tasks and approval waits, `/activity` for a summary and `/watch ID` for a run. |
| Stop the controller | Active jobs and received offline queues on running workers | Use `/resume ID` on the original machine. Collection, retries and a new stage need a controller. |
| Lose a network route | A worker can finish work it already holds | Restore connectivity and check `/doctor`. For a changed private address use `/route @NAME HOST:PORT`. |
| Stop the worker service | Existing supervised processes may finish independently | Restart the worker with its original home. Queued jobs need a running worker. |
| Sleep or power off a machine | Other awake machines can make progress | Wake it and inspect the run. After a power loss check unresolved exits before retrying. |

An ordinary sweep assigns new work as capacity becomes available. With `--offline` the controller tries to deliver the current stage early. **Worker receipt** indicates what the worker has actually persisted. A plan, a successful send or a committed consensus record alone does not establish that a worker has received the attempt.

An optional [Raft group](../crates/runtime/README.md#mission-consensus) orders assignments for one mission. Two voters require both votes to commit new work. Three require two. Leader election leaves the controller, results directory and local permissions on their original machines.

## Reading the evidence

The controller collects allowed files into its results directory and checks them against receipts. `/report` rechecks the local evidence. A digest match establishes that the bytes match the recorded file. It cannot establish that a benchmark is meaningful or that a worker reported honest measurements.

Comparisons use complete groups. The [worked example](experiments.md) explains the baseline, ratios and retest selection. `/save` preserves the rule so that a new run ranks fresh observations. `/resume` preserves the decisions of the existing run.

## Optional model calls

An external agent uses Sundancer as an MCP server. That client controls its own context and provider spend. Sundancer's usage ledger covers model calls made through Pilot.

Pilot can make a planning, drafting or analysis request after approval. A remote CLI requires a separate grant for the relevant scope. Each CLI keeps its login on its own device. A follow-up may include the displayed question and summary. Read the excerpt before sharing it.

The scheduler, queue, result verifier and recovery logic run without a model. A request can consume quota even when usage is missing from a response. See [quota accounting](components/pilot.md#quota-and-accounting).
