# Scheduling, admission and priorities

Runtime makes two decisions. A controller chooses a target under the mission's constraints. Each worker admits work from all missions under its own resource and permission limits. A planner can propose work. Scheduling, deterministic retries, transport and verification consume no model calls.

## Pipeline budgets and placement

A [pipeline](pipelines.md) runs in its own controller process for a mission without a replicated dispatch group. The [budget matcher](../crates/runtime/src/pipeline/schedule/budget.rs) and [driver](../crates/runtime/src/pipeline/drive.rs) share the following rules.

1. Include every reachable, unstarted stage, even if it depends on another stage. Remove descendants of failed branches. Consider a retry only after a confirmed, eligible outcome. Avoid new observations when stopped, full or without ready work.
2. Observe the candidate devices and grants, including targets used exclusively by a later stage. Check membership, scope, digest, optional snapshot ID, argument rules, permitted outputs, resources, capacity and any requested model budget. Treat temporary unavailability separately from a confirmed refusal.
3. Match one attempt per stage against remaining grant capacity. Reassign tentative choices along alternative paths to preserve a feasible full assignment. Stabilize earlier preferences without reducing the number of matches. If a swap frees a use, account for it immediately when a later stage claims it. Keep a previous feasible finite assignment on a subsequent round when possible.
4. Only stages with verified dependencies can occupy an available slot. Persist an attempt and target before submission. The worker is still authoritative. An acknowledgement can refer to a durable queue entry. It consumes a pipeline slot and never releases a successor by itself.

For example, if two serial stages share one remaining use, the preview reports `required=2`, `matched=1` and `shortfall=1`. Start refuses before creating the controller or consuming a use. A stage with multiple eligible grants can give up its first choice to preserve another stage's only usable grant. See the [CLI regressions](../crates/cli/tests/pipeline.rs).

| `budget.status` | Meaning and action |
| --- | --- |
| `sufficient` | A matching exists under the current observations. A concurrent client, revocation, expiry or load change can invalidate it. |
| `insufficient` | A finite shortfall remains even allowing for transient targets. Inspect `unassigned` and obtain sufficient uses or change the plan. |
| `incompatible` | A pinned script or input has no eligible or transient match. Inspect `incompatible`. Increasing the use count alone cannot fix it. |
| `unconfirmed` | The full assignment is unproved. Inspect each candidate. A temporary failure can recover. Unpinned independent branches can make progress. |

A preview does not reserve grants or guarantee every possible retry. A hypothetical assignment through an unreachable target cannot be dispatched. Confirmed incompatibility and grant contention have separate diagnostics. A stage with only one target cannot move to a different worker.

### Order ready work

The controller favors constrained stages. For independent stages the initial order is the declaration order. For a dependency graph the scheduler labels stages from sinks to roots. With at most 32 stages it can store each set of direct parents as a single 32-bit mask. It resolves stage names once, translates these masks to positions in the resulting order and reuses them to simulate unit-duration rounds. If the initial order exceeds the lower bound, a bounded search examines up to 4,096 nodes, including partial choices within a round. The bound accounts for the longest dependency chain and the work that must fit after a stage finishes. Shared descendants count once. Thirty independent stages feeding a two-stage serial tail on three slots need at least twelve rounds. If ten stages must all finish before any of the next fourteen can start, the same three slots need at least four plus five rounds.

When the ready stages can fill several consecutive rounds and swapping their order cannot delay another branch, the search selects a set of stages for those rounds together. For example, when two full rounds of prerequisites must finish before a branch can start, exchanging their order cannot change the third round. A stage with no successors, or with only successors that already need every ready stage, can wait. Stop the batch before an earlier start could unlock another branch.

Each choice must leave enough capacity to start later tasks by their latest feasible round. If the remaining prerequisites cannot fit in this batch, the successor cannot start in the first round after it. Deferring a ready task imposes the same restriction on its descendants. The search drops a branch if the remaining slots cannot meet these deadlines. Only a complete schedule with fewer rounds changes the priority. Real dispatch fills free slots without waiting for a simulated round boundary.

For retries prefer an unused eligible target. An analysis stage considers known quota availability and reported usage, excluding exhausted candidates. Script placement does not consult model quota. The load estimate is `(max(one-minute load, running) + queued + tentative reservations) / parallelism`. Lower known pressure wins among comparable candidates. The original order resolves remaining ties. Inspect the recorded candidate reasons and actual target after dispatch.

A pipeline can cache up to eight idle remote connections. Direct MCP work can reuse one. Require the same device, membership revision and route, a live connection and less than ten seconds since return. Authorization is checked per operation. A notification wakes the controller to verify a receipt. A lost acknowledgement never permits changing the attempt ID or repeating an unresolved provider call.

## Matrix placement

In shared mode, divide the parameter grid among authorized devices. `--each-target` fixes a copy of every sample to each target. Check remaining execution uses, global concurrency and any `--per-device` cap. Replicated missions also require a committed assignment. Pause holds new submissions. It cannot withdraw acknowledged work.

### Estimate service time

Inspect the latest 512 local matrix receipts. Use verified results from other runs within 24 hours. Require compatible device grants and programs, identical digest and snapshot across workers, and at least two current parameter combinations previously measured on every device. Use each device's latest positive duration per shared combination and average over the same set. Otherwise prefer the less occupied worker. Estimation launches no calibration tasks.

Default online sharing uses the estimate only after every device has returned a valid result in this run and grants are unlimited. The controller can wait if a busy fast lane could finish all outstanding work before a slower lane completes one more job. Only a running, connected lane qualifies. Wait up to two seconds from its running transition and use a more conservative estimate if live speed falls behind the history.

### Balance cost and completion time

`matrix run` and `workflow run` accept `--roi[=MILLISECONDS]`. The MCP inputs for `start_matrix` and `start_workflow` use `roi_attempt_ms`. Compute `1000 × fixed cost per attempt / cost per worker-second` as an integer. The default for the bare flag is 10. Use `--roi=0` when only worker time costs money. Omit the option if all cost is fixed per attempt. Resume retains the approved settings.

For a fixed count of verified outputs, maximizing the [ROI index](benchmarks.md#roi-index) minimizes the product of projected completion time and total cost. Starting at the earliest feasible finish, check each subsequent deadline at which a cheaper lane gains capacity. Fill lower-cost slots first at each deadline. Equal products favor the earlier finish.

For eight jobs and single-slot workers taking 100 and 400 ms, the offline speed objective assigns seven and one. It finishes in 700 ms at a projected cost of 1,180 equivalent ms including 10 ms per attempt. The ROI objective assigns eight to the fast worker. It finishes in 800 ms at a cost of 880 equivalent ms.

This option checks programs and capacity before launch. With insufficient timing evidence, use normal placement. Fixed comparisons stay fixed. Online ROI waits only for connected, running work in the plan, for its estimated duration plus 250 ms capped at 30 seconds. An unavailable or over-budget lane can release **undispatched** work to another eligible device. The model assumes stable service times, independent slots and successful attempts. Shared capacity, transfer time, work already in progress and input variation can change the observed result.

### Dispatch and offline queues

Online, non-replicated workers with more than one available per-device slot can acknowledge `task.enqueue` before process startup. Fall back to `task.submit` under the same ID only on an explicit `UNSUPPORTED` response. Shared multi-device ROI uses synchronous replies to distinguish real execution from a queue acknowledgement.

For one local target with asynchronous admission, persist a successful attempt as `collecting` with its manifest, fill newly available slots, then copy files in the same controller pass. Only verified copies count as valid. Single-slot, remote, replicated and resumed transfers preserve the stricter ordering. See [collection recovery](workflow.md#collection-recovery).

`--offline` preloads the current stage. Limit the full run to 1,024 samples including retests. Require global concurrency at least equal to the number of targets. Each worker receives `min(floor(global / targets), per-device limit)` slots. Unused remainder stays idle. The terminal defaults to one slot per device. Running jobs count after a worker restart.

With comparable measurements, compute the earliest feasible deadline under fixed slots, existing load and remaining grant uses, then favor faster workers within that deadline. Queue identity includes the caller, mission and run. The worker rechecks access at launch. Acknowledged attempts already consume uses. Revocation can stop a future launch or read. Cancel running work separately.

`offline.received` counts confirmed samples in progress or valid. Raft commitment alone is insufficient. `offline.ready` requires evidence for all samples. A two-stage run can finish its first accepted batch while the controller is away. The controller must return to collect it, select winners and submit the retest.

## Worker admission and priority

The local admission pass serializes pool decisions across missions. A temporarily full pool queues eligible work. Before launch the worker checks membership, the grant and slots again. Order runnable requests by descending priority, then arrival. Priority changes waiting order only. It cannot confer authority, increase concurrency or preempt a live process.

On a short job the process may exit before the worker commits the launch. The worker wakes subscribers after both events. A cancellation, denial or block before launch can signal directly after its state change. Timed checks and reconciliation by the original attempt ID cover a missed notification, a connection change or a worker restart. Each receipt still requires verification.

If a single GPU is running A, ordinary B is queued and urgent C arrives, the expected order is A, C, B. Independent CPU work can start when its own pool allows it. A queue acknowledgement is durable work on the original device. Resolve that acceptance or cancellation before considering any replacement.

See the [scheduler and system benchmarks](benchmarks.md), [queue regression](../crates/cli/tests/offline.rs) and [implementation](../crates/runtime/src/matrix/placement.rs).
