# Reliability strategy through 1.7

The target is one month of ordinary development from a laptop with an intermittently available workstation. A user should be able to close the terminal, return on another network and identify the work that finished, the work still in progress and the decisions that need attention. The [field procedure](daily.md) measures that outcome. A passing CI run cannot establish a month of availability.

## Reliability decisions in 1.5

| Priority | Failure the user sees | Engineering decision | Acceptance condition |
| --- | --- | --- | --- |
| P0 | One remaining use appears available to both halves of a chain | Match first attempts over the entire graph before launch | One use for two stages reports a shortfall of one. Neither a controller nor an attempt starts |
| P0 | Preview chooses a feasible allocation, then dispatch strands a grant | Use the same matching logic for preview and dispatch. Keep feasible finite assignments when advancing the graph | The four-stage regression consumes the four expected grants. In the five-stage swap, five grants are used once and a spare remains untouched |
| P0 | A successful process is repeated to recover a missing file | Persist the output manifest and attempt before collection. Reopen only confirmed collection failures | A conflicting local file survives. After the user moves it, the original attempt supplies the output even if no uses remain |
| P0 | A worker offers a file after losing the supervisor outcome | Require a recorded outcome before exposing the file. Recheck older indexes before a download | A partial file remains private on the worker. The attempt stays unknown and its use remains spent |
| P0 | Identical test scripts run on different source revisions | Pin the input snapshot in the plan and verify the returned identifier | A confirmed mismatch prevents launch. Independent, unpinned branches retain their existing scheduling rules |
| P0 | A refused restart upgrades an active worker's ledger | Check activity under the current schema. Let the replacement worker migrate after it owns the listener | The first restart is refused, the previous worker finishes the task and the new worker returns the same file with zero uses remaining |
| P1 | A brief outage ends a watch or a navigation command cancels the approval wait | Keep status checks outside the active command. Save bounded bookmarks tied to membership revisions | A worker can restart at another address, a draft survives and a pending review returns without executing its plan |
| P1 | Pipeline children hide unrelated tasks | Page through authorized history while filtering children | A direct task older than a full page of child tasks still appears |
| P1 | Investigating a failure requires sharing the workspace | Count local records and file metadata with fixed limits | An exported report contains no file names, device identities, source, prompts or raw logs |
| P2 | A speedup reduces the number of correct results | Gate scheduling changes on correctness, then measure verified work, elapsed time and costs separately | Every benchmark reports attempts, verification, model calls and the environment used |

A preview observes current resources. It cannot reserve remote grants against another controller. A grant, membership, route or load change can invalidate a placement. Each worker decides whether to admit the exact request when it arrives. A retry requires a confirmed retryable outcome and another permitted use.

## Daily acceptance

Use [snapshot-based CI](daily.md#run-the-same-tests-on-two-machines) for a routine change. Use [embedding retrieval](daily.md#query-an-existing-embedding-index) for a workstation workload. Repeat the same operation after a disconnection and distinguish a status read from a new execution.

Track three families of observations.

1. **Correctness**. Count duplicate executions, mismatched or missing verified results, attempts outside an approved scope and unexpected model calls. Any occurrence blocks release or requires incident review.
2. **Recovery**. Record each manual route change, restart, approval, grant renewal, resume, file repair and repeated execution. Count affected runs separately. A deliberate approval is a decision to preserve. An approval forced by lost local state is a recovery defect.
3. **Cost**. Compare completion latency, resource usage, disk growth and accepted attempts per verified result on equivalent inputs. Keep failed and interrupted runs in the record. Report a recovery delay only when both the incident and the first verified status after recovery were observed.

Use the same journal for a full field period. Compare changes against the first week on the same laptop, workstation and network types. Keep the count behind each rate.

| Signal | Calculation | How it guides the next change |
| --- | --- | --- |
| File verification | Count verified runs by workload. Report failed, cancelled, pending and unverified successes alongside them. | Investigate any successful status with unreadable results. |
| Manual recovery | Count affected runs and actions by reason. Separate initial approvals from repeat decisions and report notes with no run ID. | Fix the most frequent avoidable intervention first. Count a repeated intervention on the same run once for reach and twice for effort. |
| Unexpected attempts | Compare each attempt ID and grant debit with the reviewed plan and its explicit retries. | Stop on an unexplained attempt, preserve the receipt and reconcile with the owner. |
| Time to recover | Record the observed disruption and first verified status using the same clock. Record gaps if either observation is missing. | Separate time spent offline from time spent waiting after connectivity returns. |
| Cost per result | Divide observed attempts, worker seconds and model usage separately by verified outputs on equivalent inputs. | Investigate slower or more expensive cases independently of an aggregate score. |

The journal records checkpoints, verification and intervention counts. The receipt comparison, network timing and cost calculations use separate observations. If a denominator is zero, report the counts and omit the rate.

Review the journal weekly. First investigate lost work or expanded permissions, then repeated manual recovery, then measured latency. Keep Mac to Linux loopback, Docker, two physical devices and actual GPU results separate. Report days with observations, gaps and failures. Do not infer continuous uptime from a count of successful runs.

## One month on two machines

Use one physical laptop and one physical workstation for the whole period. Keep both homes and their membership revisions stable. Record the exact build on each side. Rotate the journal when a build changes and keep the previous summary for comparison. Do not combine a container trial with the physical results.

| Period | Ordinary workload and disruption | Evidence to keep |
| --- | --- | --- |
| Week 1 | Run the same revision through both approved CI stages on ordinary development days. Include an intentional test failure. | Snapshot ID, two original receipts, verified outputs or the failing exit code, and baseline disk usage. |
| Week 2 | After a remote job is acknowledged, close the terminal or sleep the laptop. Repeat while waiting for approval. | Original attempt ID, last confirmed progress, first status after wake, and any repeated prompt. The approval must still require a launch decision. |
| Week 3 | Move between the original network and a private overlay. Interrupt collection with a conflicting file. | Worker identity, route change, original attempt ID, preserved local file, verified recovered bytes and grant balance. |
| Week 4 and remaining days | Repeat the most disruptive case and run a workstation workload with an independently checked answer. | Intervention counts, status gaps and disk growth. Record the actual accelerator, or mark that check untested. |

At review, select the most frequent avoidable intervention by affected runs. Keep the count of actions as a second measure. For example, fixing one route five times on one run affects one run. Reauthorizing four unrelated runs affects four. Separate deliberate, correctly requested decisions from repeated prompts. If an attempt cannot be reconciled, suspend that run and preserve its original evidence before continuing.

Keep raw IDs and file names in private incident notes. Share only the [diagnostic counts](troubleshooting.md#local-diagnostics) and reviewed aggregates. See [acceptance and failure drills](acceptance.md) for the exact test boundaries.

## Development in 1.6

### Project CI

[Project configuration](projects.md) records the exact source paths, suite, workers, outputs and verification rules. The first run asks before sharing and each worker approves its own grant. A repeat reuses the reviewed scope. The [local CI drill](../dev/v1/project.py) counts attempts while replaying confirmations, refusing changed inputs and checking reports.

### Explicit pipeline inputs

In 1.6, [explicit pipeline inputs](pipeline-inputs.md) pass verified files between workers. The [example](../examples/file-flow.json) runs a three-stage round trip with two separate owner approvals. A plain `needs` dependency continues to order work without moving files.

This fragment adds a single approved input to a script stage. Sundancer 1.5 does not accept `inputs`.

```json
{
  "id": "analyze",
  "needs": ["inference"],
  "inputs": [
    { "from": "inference", "artifact": "results.json", "as": "input.json" }
  ]
}
```

The [flow tests](../crates/cli/tests/pipeline/inputs.rs) exercise these requirements on isolated local workers. Repeat the round trip on separate computers during field testing.

1. Require a direct dependency and an output listed by the producing grant. Authorize export to the exact receiving identity and authorize the consumer to read the named file with a byte ceiling. A script grant, snapshot share or pairing alone cannot imply that consent.
2. Bind the original producing attempt, file digest and size to the consuming attempt. Check the file before dispatch and again on the receiver. Reject changed bytes, alias collisions, traversal and links. Install a complete file atomically into a fresh input directory.
3. Preserve the binding across controller restarts. Reuse already verified bytes when recovering a transfer. A new producer attempt must never silently change the input of a reviewed or running consumer.
4. Exercise a laptop → workstation → laptop flow with a lost connection during transfer, an expired grant, a failed digest check and a retried producer. In every refusal case, check which transfer finished and that the consumer did not launch with a substituted input.

## Daily use in 1.7

Sundancer 1.7.0 combines worker restart and recovery fixes with project shortcuts, a dashboard and team planning. Use the [operations guide](operations.md) to exercise these paths.

| Priority | Delivery | Acceptance evidence |
| --- | --- | --- |
| P0 | Recognize a managed worker across npm prefixes and refuse a restart during active work | [Busy upgrade](../dev/v1/restart.py) |
| P0 | Recover interrupted controllers while preserving the original worker attempts | [Concurrent recovery and service lifecycle](../dev/v1/continuity.py) |
| P0 | Bound worker cache growth without restoring spent permissions | [Prune, restart, replay](../crates/cli/tests/storage.rs) |
| P1 | Return to a project with saved device choices and transfer only missing content | [Review and pinning](../dev/v1/projects_ui.py), [transfer counters](../dev/v1/project.py) |
| P1 | Show verified project results and decisions in the terminal and offer opt-in desktop delivery | [Dashboard](../crates/cli/src/live/dashboard.rs), [notifications](../crates/cli/src/notifications.rs) |
| P1 | Divide a reviewed question among funded agents and gather a local answer | [Parallel analysis and explicit resume](../dev/v1/team.py) |

The next field test is the [four-week Mac and Linux exercise](#one-month-on-two-machines). Record controller replacement separately from repeated work. Compare new and reused bytes on a second run, service lifecycle across sleep and login, skipped cleanup entries and every decision that unexpectedly needs to be repeated.

## Later client work

Evaluate Windows, browser and mobile clients against the same identity, approval, cancellation and recovery rules after the desktop path has field evidence.

## Implementation history

| Foundation | Current reference | Representative verification |
| --- | --- | --- |
| M1. Supervised local processes | [Ignition](components/ignition.md) | [Worker restart](../crates/cli/tests/worker.rs), [job identity](../crates/cli/tests/jobs.rs) |
| M2. Pairing and scoped access | [Network](network.md) | [Membership](../crates/cli/tests/fleet.rs), [isolated network](../dev/m2/demo.sh) |
| M3. Snapshots and matrix placement | [Inputs](vfs.md), [scheduling](scheduler.md) | [Matrix recovery](../crates/cli/tests/matrix.rs), [snapshot transfer](../crates/cli/tests/snapshots.rs) |
| M4. Replicated mission decisions | [State](state.md) | [Partition](../dev/m6/partition.py), [authorization](../crates/cli/tests/mission.rs) |
| M5. On-demand agents | [Pilot](pilot.md) | [Remote grants](../crates/cli/tests/agent.rs), [provider transcripts](../crates/cli/tests/pilot.rs) |
| M6. End-to-end terminal workflows | [Terminal](tui.md) | [First run](../dev/m6/first_run.py), [terminal recovery](../dev/v1/recovery.py) |

Use the [acceptance guide](acceptance.md) for the test matrix and its limits. The [v1 release record](v1.md) preserves the historical baseline.
