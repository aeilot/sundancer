# Persistence, replication and recovery

Each device owns its SQLite databases. A matrix normally runs under a controller on the machine that started it. A mission created with an explicit voter group uses Raft for dispatch. Voting, executing a script, reading a result and using a model each require separate authority.

## Personal Cluster state

In 2.0, `runtime/cluster.sqlite3` holds local cluster jobs, private requests, reader grants, cancellation fences and successful save receipts. Only the job state for a replicated mission lives in that mission's Raft store. Applied jobs and original assignments travel together in snapshots. Private arguments, file bytes, local destinations, worker grants and admission ledgers remain on their original devices.

The key is `mission`, original device `by` and job `id`. A committed assignment fixes the worker and attempt ID. Only a confirmed execution failure can consume another attempt within the specified budget. A lost response, unavailable source or uncertain exit leaves the original identity intact. Local cancellation fences prevent late launches after a worker has acknowledged cancellation. See the [operator guide](cluster.md) and [migration notes](distribution.md#upgrade-from-174).

## Ownership of a decision

| Change | Durable authority | During a partition |
| --- | --- | --- |
| Voter configuration and assignment of an attempt in a replicated mission | Mission log and applied state on the voters | A new assignment requires a majority. A direct submit cannot bypass the group. |
| Program, share, model grant and consumption | Local worker ledger | The worker still checks its local policy. A committed assignment alone cannot start a process. |
| Admission, process identity, progress, exit and output references | Local worker and supervisor | Accepted work can progress locally. Authorized controllers reconcile events later. |
| Matrix and Pipeline inputs, run state, collection and reports | Originating controller | The controller must return to complete collection or issue retries. |
| Cluster job, attempts, cancellation and output receipts | Submitting node or the mission's replicated queue | The majority can schedule samples on workers with pinned requests and available inputs. Recovering a file still requires the source. |
| Large logs, datasets, model files and managed objects | The device holding the bytes | A reference in a replicated record does not replicate the file. |

Business state and its corresponding events are committed in the same transaction. Applying a committed command also advances the applied position. The event cursor serves incremental readers. The Raft log, votes and applied state survive independently. A runtime state snapshot and a [file snapshot](vfs.md) have different contents and retention requirements.

## Restoring work

* **Direct tasks.** The worker retains admission, supervision and outputs after an MCP client or controller disconnects. Reopen the task on the original worker with `task_status` or `/tasks @arch MISSION ID`. If admission was ambiguous, reconcile using the original identity, grant, ID and arguments. A different ID can start a second job. See [MCP](mcp.md).
* **Matrix runs.** Reopen the TUI or issue `sundancer matrix resume RUN`. A live controller retains its lease. If it stopped, the replacement uses the persisted attempts and reconciles with each worker. A known successful attempt with a recoverable local collection error can supply its original outputs again. Leave unknown outcomes for review. See [collection recovery](workflow.md).
* **Preloaded work.** For an offline run, wait for worker acknowledgement before leaving. A worker can run its accepted queue while the controller is stopped. Stopping the worker prevents further launches until it restarts and reconciles its records. A sleeping machine makes no local compute progress.
* **Cluster jobs.** Look up the original `mission`, `by` and `id`. Restart the submitting node for a local queue. For a replicated queue, restore a majority and check worker reachability, inputs and grant validity. An authorized voter can inspect the job and retrieve available results from workers that separately permit it.
* **Leadership changes.** A new leader can reconcile replicated cluster jobs. Existing Matrix and Pipeline runs still require the originating controller. Inputs, local result directories and worker grants stay on their original machines.

Status reads and progress synchronization require no model calls. Cursors are tracked per run and attempt. Duplicate events are ignored and a gap requires an authorized current state. Check the matching attempt and supervisor record before opening a new attempt. An external program can perform irreversible side effects even when its final acknowledgement is lost.

## Quorum

[Mission consensus](../crates/runtime/README.md#mission-consensus) uses OpenRaft 0.10 with one SQLite database per mission. The creating device and explicit `--member` entries form the fixed voter set. Dispatches are committed individually. This release has no dynamic reconfiguration or read-only voter replicas.

| Configuration | Votes to commit | Consequence |
| --- | ---: | --- |
| Mac and Arch | 2 | A leader handoff before disconnect does not let the remaining node commit alone. |
| Mac, Arch and a third voter | 2 | A connected pair can elect a leader and continue. Authorize the third machine to receive the control data. |
| Extra worker outside the group | 0 contributed | It provides execution capacity without changing the majority. |

Eligibility follows the committed configuration, independent of how many peers are currently reachable. A worker checks the committed assignment, local target and local policy. A term number or missing heartbeat is insufficient evidence.

Within a mission, replication, elections and leadership transfer can reuse an authenticated connection to the same voter. Heartbeats and snapshot transfers have separate connections. A handshake can outlive one request's deadline. The sender rechecks membership and drops expired requests before sending. An assignment already present in the leader log can commit when quorum returns. Reconcile the original attempt ID.

## Partition checks

1. In a two-voter mission, commit an offline queue, wait for acknowledgement, transfer leadership and disconnect one voter. Accepted jobs can continue. Additional dispatch, retries and retests wait for quorum. On return, resume the original controller to verify the files.
2. Partition three voters into groups of one and two. Check that only the majority progresses and replay does not duplicate an accepted job.
3. Interrupt an acknowledgement after process start. Restart the worker and reconcile events. Check the single job identity or an explicit unresolved outcome.
4. Check that a paired device outside the mission cannot retrieve restricted events, state or results. Account for delayed revocation while a peer is unreachable.

See the [data model](data-model.md), [protocol](protocol.md), [network behavior](network.md) and [acceptance procedure](acceptance.md).
