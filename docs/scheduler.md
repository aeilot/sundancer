# Scheduling, admission and priorities

Runtime makes two decisions. A controller chooses a target under the mission's constraints. Each worker admits work from all missions under its own resource and permission limits. A planner can propose work. Scheduling, deterministic retries, transport and verification consume no model calls.

## Personal Cluster queue

The [2.0 scheduler](../crates/runtime/src/cluster/driver.rs) owns a queue per mission. It first reconciles committed attempts. It visits pending jobs in descending priority, then least recently served order. A pass may assign one sample per job. A nonmatching sample can be skipped so another argument vector can make progress. A busy slot alone does not reorder the samples. Continual higher-priority arrivals can delay lower-priority jobs.

Each probe uses the same resource and script checks as [pool](cluster.md). The scheduler accounts for slots already assigned in this pass. Short transport backoff avoids paying for the same offline device on every job. Workers remain responsible for actual concurrency, queued launches, grants and process state across missions. Reconciliation continues during client absence. A replicated mission requires a majority for each new change and validates the job revision before applying it. See [partition tests](cluster-validation.md) for failure cases.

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

A [matrix preview](../crates/runtime/src/plan.rs) can inspect up to four targets at once. It checks the replies in declaration order so errors remain reproducible. The single-target path queries the worker directly. During a pipeline scheduling pass, up to four script descriptions on one device can overlap. Devices with analysis offers keep their serial quota checks.

### Order ready work

The controller favors constrained stages. For independent stages the initial order is the declaration order. For a dependency graph the scheduler labels stages from sinks to roots. With at most 32 stages it can store each set of direct parents as a single 32-bit mask. It resolves stage names once, translates these masks to positions in the resulting order and reuses them to simulate unit-duration rounds. If the initial order exceeds the lower bound, a bounded search examines up to 4,096 nodes, including partial choices within a round. The bound accounts for the longest dependency chain and the work that must fit after a stage finishes. Shared descendants count once. Thirty independent stages feeding a two-stage serial tail on three slots need at least twelve rounds. If ten stages must all finish before any of the next fourteen can start, the same three slots need at least four plus five rounds.

When the ready stages can fill several consecutive rounds and swapping their order cannot delay another branch, the search selects a set of stages for those rounds together. For example, when two full rounds of prerequisites must finish before a branch can start, exchanging their order cannot change the third round. A stage with no successors, or with only successors that already need every ready stage, can wait. Stop the batch before an earlier start could unlock another branch.

Each choice must leave enough capacity to start later tasks by their latest feasible round. If the remaining prerequisites cannot fit in this batch, the successor cannot start in the first round after it. Deferring a ready task imposes the same restriction on its descendants. The search drops a branch if the remaining slots cannot meet these deadlines. Only a complete schedule with fewer rounds changes the priority. Real dispatch fills free slots without waiting for a simulated round boundary.

For retries prefer an unused eligible target. An analysis stage considers known quota availability and reported usage, excluding exhausted candidates. Script placement does not consult model quota. The load estimate is `(max(one-minute load, running) + queued + tentative reservations) / parallelism`. Lower known pressure wins among comparable candidates. The original order resolves remaining ties. Inspect the recorded candidate reasons and actual target after dispatch.

A pipeline or a single MCP session can cache up to eight idle remote connections. This lets a reader alternate between workers when collecting a batch. Reuse requires the same device, membership revision and route, a live connection and less than ten seconds since return. Evicted transports close in the background to release the worker's session slots. Authorization is checked per operation. A notification wakes the controller to verify a receipt. A lost acknowledgement never permits changing the attempt ID or repeating an unresolved provider call.

## Matrix placement

In shared mode, divide the parameter grid among authorized devices. `--each-target` fixes a copy of every sample to each target. Check remaining execution uses, global concurrency and any `--per-device` cap. Replicated missions also require a committed assignment. Pause holds new submissions. It cannot withdraw acknowledged work.

### Estimate service time

Inspect the latest 512 local matrix receipts. Use verified results from other runs within 24 hours. Require compatible device grants and programs, identical digest and snapshot across workers, and at least two current parameter combinations previously measured on every device. Use each device's latest positive duration per shared combination and average over the same set. Otherwise prefer the less occupied worker. Estimation launches no calibration tasks.

Default online sharing uses the estimate only after every device has returned a valid result in this run and grants are unlimited. The controller can wait if a busy fast lane could finish all outstanding work before a slower lane completes one more job. Only a running, connected lane qualifies. Wait up to two seconds from its running transition and use a more conservative estimate if live speed falls behind the history.

### Balance cost and completion time

`matrix run` and `workflow run` accept `--roi[=MILLISECONDS]`. The MCP inputs for `start_matrix` and `start_workflow` use `roi_attempt_ms`. Compute `1000 × fixed cost per attempt / cost per worker-second` as an integer. The default for the bare flag is 10. Use `--roi=0` when only worker time costs money. Omit the option if all cost is fixed per attempt. Resume retains the approved settings.

For a fixed count of verified outputs, maximizing the [ROI index](benchmarks.md#roi-index) minimizes the product of projected completion time and total cost. Starting at the earliest feasible finish, check each subsequent deadline at which a cheaper lane gains capacity. Fill lower-cost slots first at each deadline. Equal products favor the earlier finish.

For eight jobs and single-slot workers taking 100 and 400 ms, the offline speed objective assigns seven and one. It finishes in 700 ms at a projected cost of 1,180 equivalent ms including 10 ms per attempt. The ROI objective assigns eight to the fast worker. It finishes in 800 ms at a cost of 880 equivalent ms.

With at least three single-slot workers sharing two global slots, the [planner](../crates/runtime/src/matrix/placement/slots.rs) checks whether whole jobs fit on the two slots. Suppose jobs take 4, 4 and 8 time units on the three workers and the first has only one use left. Splitting four jobs as 1 / 2 / 1 gives 20 units of work. Two slots cannot finish those jobs in 10 units. The earliest finish is 12. Assigning 1 / 3 / 0 also finishes in 12 and saves 4 worker units.

On a fresh run, the planner skips deadlines where even the cheapest mix exceeds the total time available across the slots. With two slots it places longer tasks first on the less loaded slot, grouping equal durations on each device. At least one slot must take half the tasks rounded up. The shortest such half sometimes proves an optimum immediately. Otherwise the planner tries to improve the split with at most 4,096 search steps across all deadlines.

If the search runs out of steps, the planner can still find an exact split for up to 511 jobs with a time lower bound of at most 131,072 ms. For larger cases it rounds only the long jobs and places the short ones afterward. Under the [two-slot model assumptions](benchmark-validation.md#two-slot-bound) the plan gets at least 99.90% of optimal ROI. Live timing and other slot counts have no such guarantee.

The planner also ranks eligible workers by their projected start order. For example, three workers taking 2, 2 and 4 seconds with one use each can finish in 4 seconds by starting the longest job alongside a shorter one. Starting both short jobs first takes 6 seconds. These priorities never delay a launch until its projected timestamp. They are disabled when prior attempts or active work exist.

With more than two global slots and more single-slot workers than slots, the [scheduler](../crates/runtime/src/matrix/placement/multi.rs) simulates a queue of up to 64 jobs. It starts with the largest remaining load and tests alternative launch orders. When the cheapest assignment misses its time bound, moving one job to a slower worker can help. For example, 9 jobs on workers taking 2, 3, 3 and 3 seconds can finish in 8 seconds with counts 3 / 2 / 2 / 2. The cheaper 4 / 2 / 2 / 1 needs 9 seconds with three slots. The faster split is worth its extra worker-second at high attempt prices.

Each additional search step examines the workers, so this search divides its 4,096-step budget by the number of workers. It discards a launch order if the remaining tasks cannot fit in the free time on the slots. It can also force an immediate start if waiting for the next completion would eliminate any improvement.

Above 64 jobs on single-slot workers the scheduler uses the load bound for pricing on three or more shared slots. The initial order favors the worker with the largest remaining load. On fresh shared queues of this size, the planner first checks eight deadlines directly. To skip an interval of later deadlines it multiplies the earliest time by the lowest cost available at the end. If even that optimistic product cannot win, the planner skips the interval.

For fresh ROI queues with up to 256 jobs, at least three shared slots and more single-slot workers than slots, the [controller](../crates/runtime/src/matrix/placement/refine.rs) replays different start orders. It uses total work, the longest worker queue and the number of whole jobs per slot to bound the finish time. It can start a short job first to keep a serial queue moving. If the remaining gap exceeds 1/128 of the bound it also groups jobs by slot. Beyond 1/64 it tries another packing halfway between the bound and the current finish time. Only an earlier simulated finish changes the order at fixed counts.

The controller can then test two more assignments. It tries giving another job to a cheaper worker and moving work off the longest serial queue. Neither may finish later. Only the second can raise the estimated charge, by at most 2% and only for an estimated ROI gain of at least 1%. The comparison includes all per-attempt fees. These limits govern this final adjustment to the chosen plan. A live run may cost more if timings, retries or available workers change. No extra worker requests are needed. For single-slot workers above 256 jobs, the initial priority stands.

When a device can accept several jobs but all devices compete for a smaller number of global slots, the [parallel-worker planner](../crates/runtime/src/matrix/placement/parallel.rs) keeps one grant count per device. Suppose two devices each have one 200 ms job and a third has two 400 ms jobs. With three slots overall and two per device, starting one job per device takes 600 ms. Starting both 400 ms jobs together lets the shorter jobs share the last slot and finishes in 400 ms.

For up to 256 jobs, the controller can divide a device into serial queues to propose a start order. It checks that order after merging the queues, respecting the physical device limit. It also considers giving priority to the longest remaining series of jobs on a device slot. When replay exposes spare capacity before the projected finish, a cheaper device can take more work. These adjustments require no increase in forecast cost or completion time. They apply only to fresh shared ROI runs.

For longer queues, the controller works from counts and time bounds. When the current plan is within 1/128 of the optimistic time at the same price, it skips the extra cost search. Beyond 8,192 jobs it also skips per-task replay in that case. It can still change the order when the [time bounds](benchmark-validation.md#several-slots-per-worker) prove a strict improvement.

The ROI option checks programs and capacity before launch. With insufficient timing evidence, use normal placement. Fixed comparisons stay fixed. Online ROI waits only for connected, running work in the plan, for its estimated duration plus 250 ms capped at 30 seconds. An unavailable or over-budget lane can release **undispatched** work to another eligible device. The model assumes stable service times, independent slots and successful attempts. Shared capacity, transfer time, work already in progress and input variation can change the observed result.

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
