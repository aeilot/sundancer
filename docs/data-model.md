# Durable records and migration

Paths are relative to the Sundancer home, independent of the project opened in the terminal. Each device owns its local databases. The schemas are implementation details. Use the CLI and [protocol](protocol.md) for operational reads and changes.

## Identity and ownership

```mermaid
erDiagram
    MISSION ||--o{ RUN : groups
    MISSION ||--o{ PIPELINE : scopes
    PIPELINE ||--|{ STAGE : contains
    STAGE ||--o{ ATTEMPT : dispatches
    WORKFLOW |o--o{ RUN : defines
    RUN ||--|{ TASK : expands
    TASK ||--o{ ATTEMPT : retries
    GRANT ||--o{ ATTEMPT : permits
    ATTEMPT ||--o| JOB : launches
    JOB ||--|{ JOB_EVENT : records
    ATTEMPT ||--o{ ARTIFACT : produces
```

* A direct task is an attempt with the stable ID `direct-TASK-1`. It needs no matrix run. The worker scopes it to the authenticated caller and mission.
* A workflow replay creates a new run that checks current grants. Resuming keeps the original run and reconciles existing attempts. A matrix sample has one task and can have several attempts, with at most one accepted result. Retesting appends tasks and preserves the first pass.
* A pipeline stage persists its selected target and attempt ID before dispatch. An agent stage has a provider receipt. An external process has a separate local job identity.
* An artifact belongs to its producing attempt. A snapshot refers to inputs. Neither a filename nor an exit code identifies verified content.

See [mission operations](mission.md#choose-the-operation) and [workflow recovery](workflow.md).

## Local jobs

Ignition maintains `state.db`. `jobs` indexes creation time and unfinished work. `job_events` uses `(job_id, revision)` and references its job. Initial registration and each state change update the row and append the corresponding event atomically.

IDs use 1–64 ASCII letters, digits, underscores and hyphens. Replaying an ID and the same fingerprint returns its job. The fingerprint covers arguments, working directory, timeout and log segmentation policy. This table stores a fingerprint instead of the argument vector or environment. Changes in environment or script bytes require independent checks. An intentional rerun requires another ID.

| Current state | Possible next states | Evidence |
| --- | --- | --- |
| `starting` | `running`, `failed`, `unknown` | Supervisor holds the job lock. Child startup is unconfirmed. |
| `running` | `succeeded`, `failed`, `cancelled`, `timed_out`, `unknown` | Supervisor waits on the child. |
| `succeeded`, `failed` | Terminal | Exit status, signal or launch failure. |
| `cancelled`, `timed_out` | Terminal | The supervisor terminated and reaped the main process. A cancel request alone is insufficient. |
| `unknown` | Review | The exclusive lock is available without a final record. A process could still exist. |

A supervisor keeps `jobs/<key>/supervisor.lock`. Uppercase letters in a directory key have a `~` prefix for case-insensitive volumes. The `cancel` file stores intent. `wake.fifo` wakes the supervisor. Recheck state under the lock before acting. A stale PID is insufficient evidence. After exit, a busy SQLite writer makes the supervisor keep the lock, timestamp and exit evidence while retrying the final write. `job wait` waits for release. Losing the supervisor before that transaction can leave an unknown outcome.

Each output stream normally retains its current 8 MiB segment and the previous `.log.1`. `logs.lock` coordinates rotation and readers. The terminal record reports dropped bytes and write failures. Store required outputs separately. Live metrics read CPU time, RSS and optional `progress.json` without appending heartbeat events. The final update can include `elapsed_ms`, `cpu_ms`, `peak_rss_bytes` and `progress_json`. [Script progress](components/ignition.md#reporting-progress) does not authorize retries.

## Membership, grants and execution

`beacon.db` stores the local identity, signed roster, invitations and route hints. Manual invitations store a digest of the credential. Consumption and roster update commit together. The optional `pair_window` and `nearby` tables coordinate a short-lived approval tied to a live connection, window and roster revision. A route cannot authorize an operation.

The [worker ledger](../crates/runtime/src/ledger.rs) is `runtime/runtime.db`. A grant binds the peer, its join revision, mission, approved program, argument policy, resources, timeout and expiry. Revocation records a timestamp. The `attempts` key is `(peer, mission, attempt_id)`. It binds the task, grant, arguments and derived job. When the supervisor records an outcome, the worker can commit the artifact names, lengths, digests, collection flag and the transition from `launched` to `finished` together. A failed transaction leaves the artifact index and admission record unchanged. The admission phase tracks slot accounting. Always inspect the original job state for the actual outcome. A job in `unknown` can have a live child and cannot supply a confirmed file.

| Schema | Additions and migration rules |
| --- | --- |
| 2–3 | Snapshot entry point, pool, priority, admission phase, input evidence and voting permission. Pre-queue attempts remain launched. |
| 4–5 | `attempt_events` retains 32 changes per job. Output policy and optional `max_runs` apply to new attempts. Admission and budget consumption share a transaction. |
| 6–8 | `agent_grants` and `agent_calls` persist delegated authority, request digests, deadlines and outcomes. `snapshot_shares` binds an immutable snapshot to a peer revision. Earlier agent grants retain analysis scope. |
| 9–10 | Queue run and slot limits are nullable for older attempts. `review_inbox` and `review_outbox` retain offers, membership revisions, decisions and expiry separately from execution history. |
| [11](../crates/runtime/src/ledger_v11.sql) | `grants.execution` records the owner's execution choice. Existing grants remain native. Rebuild model tables transactionally with an optional model, keeping previous grants, revocations, scopes and spent calls. |
| [12](../crates/runtime/src/ledger_v12.sql) | `grants.file_policy` records per-file recipients and permitted input sources. `attempts.bound_inputs` stores the original producing receipt identities and file metadata. Old rows receive no file permissions or bindings. `project_reviews` stores CI requests, membership, expiry and the local decision. |

The controller stores the current [project CI](projects.md) request and latest pipeline identity in `runtime/projects/<worktree-key>/current.json`. A single writer persists the reviewed recipients and share IDs before delivery, then the run ID before launch. The ordinary pipeline store retains earlier graphs and receipts.

A receiver writes its pending request to `runtime/attempts/<job>/incoming/.binding.json` before fetching any bytes. It can resume a partial transfer for the same request. The ledger charges the attempt after verification. The task receives a fresh copy of each verified file. See [file transfer and recovery](pipeline-inputs.md#recover-the-original-transfer).

The active agent-grant index permits one non-revoked grant per peer, mission, provider and scope. An unconfirmed submitted call still consumes a call. A local CLI's model selection cannot override a remote owner's policy.

Approved source copies live under `runtime/scripts/<sha256>`. The worker uses `runtime/attempts/<job>/work` and `out` for local materialization and results. [Strata](vfs.md) keeps `strata/objects/<sha256>`, `snapshots/<id>.json` and `labels/<name>`. The portable manifest omits external locations. A receiver binds those inputs locally.

## Matrix controller

`runtime/runs.db` contains `runs`, `run_tasks` and `run_attempts`. The key `(run, task, ordinal)` identifies a new attempt. Persist `submitting` before sending. Comparative task IDs include a device prefix such as `d1-`. The controller lease prevents two drivers from advancing one run. The replication mode cannot change during recovery.

Matrix and pipeline controllers keep their original lifetime locks. A [short-lived lock](../crates/runtime/src/controller_lease.rs) serializes each status check with acquisition of the same lease. A reader releases its probe before the next reader or a new controller can enter. Neither a probe nor an idle lock file grants permission to dispatch work.

When a controller creates a new writable history on APFS, Linux ext filesystems, Btrfs or tmpfs, it requests [SQLite write-ahead logging](https://sqlite.org/wal.html) with `synchronous=FULL`. A concurrent opener can keep the rollback journal. Display-only initialization and unrecognized filesystems use the SQLite default. Opening an existing history leaves its journal mode unchanged, including during schema upgrades.

Keep a WAL history on one host. While active, `runs.db-wal` can contain committed changes absent from `runs.db`. For a file backup, stop the clients and copy the entire workspace including any sidecars. Use a [SQLite backup](https://sqlite.org/backup.html) for a consistent copy of an individual live database.

| Schema | Durable state |
| --- | --- |
| 3 | `run_context`, `run_observations` and `run_receipts` bind the result directory, settings, approvals, pause flag, controller job and verified evidence. |
| 4 | `run_cursors` commits the last sequence and observed progress together per run and attempt. |
| 5 | `workspace_focus` and `notes` track local choices. `analyses` associates questions and decisions with a run. |
| 6 | `run_tasks.stage`, `selections` and `retest_references` preserve the first pass and add the selected retest work in one transaction. Workflows keep the rule. |
| [7](../crates/runtime/src/runs_v7.sql) | `run_collections` binds one manifest fingerprint to a successful attempt. Reopen a legacy refusal only with exit code zero, a blocked task and the recorded collection error. Other refusals remain closed. |

A collection error can leave `collection_failed` with recovery `collect_existing`. A resumed download checks the original worker, attempt and manifest. A different manifest requires review. `summary.json` retains history. `report.json` and `report.md` distinguish completed samples from bytes that verify now. Losing a file prevents its inclusion in current statistics without rewriting history.

## Pipelines, conversations and tracking

| Location | Contents |
| --- | --- |
| [`runtime/pipelines/index.db`](../crates/runtime/src/pipeline/store.rs) | Immutable specs, checkpoints, stage candidates, attempts, receipts, controller job and cancellation. A checkpoint cannot clear cancellation. Verified files live in per-attempt directories and are checked again on export. |
| [`runtime/conversations/index.db`](../crates/runtime/src/conversation/store.rs) | Mission turns, request keys, proposed plans, usage references, decisions, requested effort, `workspace_chats` and persistent workspace trust identities. Each physical working directory can remember a conversation for explicit resume. Startup ignores legacy `terminal_focus`. Process locking serializes answers. Reopening an interrupted key cannot repeat inference. |
| [`runtime/following.db`](../crates/runtime/src/activity/follow.rs) | Bounded local tracking of 16 direct tasks and eight approval requests. Restore the original device and membership revision. This database confers no authority. |
| `runtime/missions/<mission>.db` | Per-group votes, log, assignments, snapshots and applied positions. Old queue fields default to absent. Only explicit voter groups require majority dispatch. |
| `pilot/pilot.db` | Provider requests, status, usage and quota refresh records. A missing report is unknown. Deduplicate delegated IDs and coalesce explicit refreshes for the same pool. |

`runtime/names.json` stores local aliases. `terminal-agent`, `terminal-theme` and `terminal-language` store user preferences. `terminal-alerts.json` tracks acknowledgements. The first session treats older completed pipelines and experiments as read. A single-script proposal can carry `mission_chat` in its local delivery record. The original request ID identifies the proposed plan. Checking again cannot launch it.

In 1.7 the following files are private to a single Sundancer home. A missing preference file selects the default. A malformed record must be inspected before it can be changed.

| State | Meaning |
| --- | --- |
| `projects.json` | Physical checkout identities, paths and optional device pins. Trust remains separate. |
| `chat-effort.json` | Local master effort preferences by provider. A missing entry leaves the provider default in effect. |
| `controller-tracking.json` | Detached controller job IDs, run identities, membership and settings digests, restart counters and registration times. Authoritative run state stays in the original databases. |
| `notifications.json` | Opt-in preference, recent event digests and last delivery outcome. |
| `login-service.json` and `login-service.lock` | Digest binding the installed definition to this workspace and the foreground service lease. |
| `storage-retention.json` | Optional minimum age, last pass timestamp, removed counts and skipped entries. |

The [operations guide](operations.md) explains recovery limits and data retained after cleanup.

`node-lifecycle.lock` serializes startup and restart. The listener holds `listener.lock`. The mere presence of either file does not establish liveness. `runtime/control.json` contains a local secret. Do not distribute it.

## Upgrade invariants

Apply schema changes transactionally. Reject unknown newer schemas. Never discard an existing database to complete an upgrade. A worker that cannot interpret the guest execution field must refuse the schema. Preserve consumed grant uses, revoked grants, accepted attempts, replay keys, pending transfers and replicated recovery state. Revoking access cannot retract files the controller already holds.

During a managed upgrade, a restart checks queued and launched work and pending model calls under a database writer lock. It can inspect ledger versions 10 through 12 without migrating them. On refusal, a 1.3 or 1.4 worker can continue using its version 10 ledger. The replacement process holds the listener lease while applying migrations before it reports readiness. Other writers cannot migrate an earlier ledger while its listener is active.

The terminal reads an older request inbox and version 6 run history in query-only mode for background display. A passive refresh and a cancelled restart leave these versions intact. Finish controllers, close older clients and take a consistent backup before any upgrade. See the [live restart drill](../dev/v1/restart.py).

The [upgrade test](../dev/v1/upgrade.py) checks installed archives against existing data and [daily CI](../dev/v1/daily.py) exercises a current controller with a previous-release worker in separate homes. For a bounded read-only summary use [diagnostics](troubleshooting.md). Back up the entire stopped workspace before any manual repair.
