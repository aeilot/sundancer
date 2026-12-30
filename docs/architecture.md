# Architecture

Sundancer is a distributed agent harness for computers you control. One executable implements a terminal client, a local MCP server, controllers, network workers and job supervisors. Any computer can host more than one role. A local-only setup uses the same grants, attempt IDs and receipts as a remote deployment.

## Crates and dependencies

The workspace publishes `sundancer-cli` and `sundancer-runtime` together. The other four libraries have independent repositories, CI and release schedules. [Cargo.toml](../Cargo.toml) pins their published versions. A normal build needs only this checkout and the Cargo registry. Arrows show direct Rust dependencies.

```mermaid
flowchart TD
    CLI --> Runtime
    CLI --> Beacon
    CLI --> Ignition
    Runtime --> Beacon
    Runtime --> Strata
    Runtime --> Pilot
    Runtime --> Ignition
```

| Crate | Responsibility | Entry points for contributors |
| --- | --- | --- |
| [CLI](../crates/cli/README.md) | Terminal, commands, trusted local MCP process and role selection | [Live session](../crates/cli/src/live/mod.rs), [review](../crates/cli/src/live/share.rs), [MCP catalog](../crates/cli/src/mcp/catalog.rs) |
| [Runtime](../crates/runtime/README.md) | Task admission, grants, job reconciliation, replication, planning and collection | [Harness](../crates/runtime/src/harness.rs), [ledger](../crates/runtime/src/ledger.rs), [matrix](../crates/runtime/src/matrix.rs), [pipeline](../crates/runtime/src/pipeline/drive.rs) |
| [Beacon](https://github.com/aeilot/sundancer-beacon) | Persistent identity, membership, pairing, discovery and QUIC | [Fleet](https://github.com/aeilot/sundancer-beacon/blob/main/src/fleet.rs), [transport](https://github.com/aeilot/sundancer-beacon/blob/main/src/transport.rs) |
| [Ignition](https://github.com/aeilot/sundancer-ignition) | Supervision, logs, timeouts, cancellation and local recovery | [Supervisor](https://github.com/aeilot/sundancer-ignition/blob/main/src/supervisor.rs) |
| [Strata](https://github.com/aeilot/sundancer-strata) | Content-addressed inputs, manifests, local bindings and materialization | [File operations](https://github.com/aeilot/sundancer-strata/blob/main/src/lib.rs) |
| [Pilot](https://github.com/aeilot/sundancer-pilot) | Provider invocation, typed responses, usage and quota windows | [Adapters](https://github.com/aeilot/sundancer-pilot/blob/main/src/lib.rs), [quota](https://github.com/aeilot/sundancer-pilot/blob/main/src/quota.rs) |

Runtime owns decisions that span modules. For example, Strata can identify missing objects. Runtime verifies the share and membership before asking Beacon to transfer them. The supervisor records a process exit. Runtime decides whether the expected artifacts are present and the controller verifies the downloaded bytes.

## From a conversation to verified work

1. The [mission conversation](../crates/runtime/src/conversation/mod.rs) records questions, answers and proposed plans on the controller. In Chat, the user can refine a goal without launching work. A planning request gives the provider a bounded set of authorized choices.
2. The controller resolves aliases and checks the proposed graph, argument rules, script identity, optional snapshot pins, output names and first-attempt capacity. The user reviews a new plan. Approval of new program permissions is a separate operation.
3. The [pipeline driver](../crates/runtime/src/pipeline/drive.rs) persists the exact attempt ID and target before dispatch. The worker checks local policy again. An acknowledgement can mean that work is queued. A successor waits for verified completion. If the reply is lost, the controller reconciles with the original worker.
4. A script stage produces a receipt and requested files. An analysis stage can receive the reviewed question and bounded evidence from immediate predecessors. For [explicit script inputs](pipeline-inputs.md), the controller persists a [binding](../crates/runtime/src/pipeline/bindings.rs) to the original receipt. The [receiver](../crates/runtime/src/inputs/transfer.rs) downloads directly from the producer before task admission. A `needs` edge alone transfers no files. The conversation shows results with the originating question. [Activity](../crates/runtime/src/activity.rs) combines pipeline, matrix and authorized direct-task records without presenting child tasks as separate work.

A [matrix](experiments.md) expands a grid into samples and attempts. A [pipeline](pipelines.md) schedules a dependency graph. Both use durable controller state. Either can run authorized script work without a model after planning. See [placement and queues](scheduler.md).

## From a batch to a worker

1. The CLI and MCP share a [resource probe](../crates/runtime/src/pool.rs) for live capabilities and a single approved script invocation. A preview spends no grant uses. On submission, the original device pins a fixed worker set and provisions the complete arguments directly to eligible workers.
2. The running node persists a [cluster job](cluster.md) and returns its mission, owner and ID. Local SQLite transactions and committed Raft commands use the same [state transitions](../crates/runtime/src/cluster/state.rs). Only scheduling metadata and result receipts enter the replicated queue.
3. The [scheduler](../crates/runtime/src/cluster/driver.rs) reconciles outstanding attempts before assigning more work. In a replicated mission the leader checks for a majority. A [worker](../crates/runtime/src/cluster/worker.rs) checks the committed decision, pinned request, membership, grant and local admission limits before execution.
4. A new client can find the original job in Activity. Each [fetch](../crates/runtime/src/cluster/result.rs) checks access at the source and verifies the byte count and digest against the original receipt. The local record of a saved file belongs to the receiving device.

## From an MCP client to one task

A trusted client starts `sundancer mcp` over stdio. The catalog constrains tool discovery and invocation. In read-only mode the server refuses execution, cancellation and workflow launches.

`list_devices` reads local membership. `list_programs` connects to a worker for the caller's current permissions. A local alias resolves to a full device ID before submission. Local traffic uses the private control channel. Remote traffic uses authenticated Beacon connections.

`start_task` uses the worker's admission ledger. The worker scopes a task to the caller, mission and task identity. Replaying the identical request recovers the existing attempt. A conflict cannot replace it. Reopen the same workspace and use `list_tasks`, `task_status` and `read_result` after disconnecting. `read_file` independently checks a snapshot share. Both file paths verify size and digest. See the [MCP contract](mcp.md).

## Process lifetimes

| Owner | Durable responsibility | If it stops |
| --- | --- | --- |
| Matrix or Pipeline controller | Dispatch, retries, retests, verification and reports | Resume the original run from the same home. Accepted work remains on its workers. |
| Local cluster scheduler in the node | Reconcile attempts and schedule independent samples across jobs | Restart the node with the same home. A replicated job can continue on a majority with authorized, provisioned workers. |
| Worker service | Policy, queue and pool admission | Restart to reconcile local jobs and launch pending work. |
| Supervisor | One job's process, logs and exit evidence | Treat a missing final outcome as unknown. Never infer permission to execute again. |
| Optional mission voters | Commit assignments and replicated cluster state | New decisions wait for a majority. A new leader reconciles the same attempts. Output files remain at their sources. |

The terminal is a client of these processes. Closing it does not request cancellation. See [state and recovery](state.md) and [durable records](data-model.md).

## Trust boundaries

`sundancer worker` is a trusted local process interface. Keep it off the network. `sundancer node serve` accepts pairing and authorized remote operations. Only the owner chooses [native, Docker or experimental microVM execution](execution.md). Native code has the worker account's permissions. A private run directory and a pinned snapshot provide no operating-system isolation. Review [access controls](permissions.md) before pairing another computer.
