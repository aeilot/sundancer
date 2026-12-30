# Sundancer node protocol

The Beacon protocol major version remains 1. Use the same release on both devices when possible. The [MCP server](mcp.md) and the [local JSON Lines worker](components/ignition.md#local-worker) expose different interfaces to trusted local callers. A remote execution request must reference a registered grant. See the [network guide](network.md) and [stored records](data-model.md).

## Establish a connection

`sundancer node serve` reconciles previous processes, restores consensus groups, binds the local control port and atomically replaces `runtime/control.json`. It then prints one JSON line with `endpoint`, `addresses` and `mdns`. Wait for that line before issuing local commands. The control ticket contains a secret. Never send it to a peer or copy it into a report.

1. Locate a candidate over a private network. The QUIC handshake establishes the persistent endpoint identity. Addresses, aliases and status text are untrusted hints.
2. ALPN `sundancer/pair/1` handles one pairing method per connection. Incoming request JSON is limited to 1 KiB. `pair.request` presents the same private invitation credential while awaiting approval. A targeted invitation binds an identity in advance. `pair.nearby` uses the authenticated peer and a time-limited owner window. An unavailable request returns `NOT_READY` and an explicit refusal returns `DENIED`. After approval the joiner must send `pair.finish` on the same connection. The owner checks the local request and roster revision before signing the new roster.
3. ALPN `sundancer/node/1` starts with `node.hello`. Exchange `version`, `max_frame`, `features` and `roster`. Negotiate the feature intersection and the smaller frame limit. Check the owner's signature, roster revision and authenticated peer. Reject removed members.
4. Recheck membership and operation-specific permission on each request, including requests on reused connections. Rejoining requires new grants. A disconnected worker may have an older roster until it receives the update.

## Wire format

Each request uses a new bidirectional QUIC stream. The first byte selects the stream type. A frame starts with a four-byte unsigned big-endian length followed by that many bytes of UTF-8 JSON. The default maximum is 256 KiB. Reject zero length, excessive length, duplicate object keys, malformed encoding and truncated frames. The caller finishes its write side after one request frame. The responder ends its side with FIN. Timestamps ending in `_ms` are Unix milliseconds unless documented as durations.

| Byte | Request | Response |
| --- | --- | --- |
| `0x01` | Control method | One result or error frame |
| `0x02` | `event.subscribe` | Acknowledgement, then one frame per event, heartbeat or error |
| `0x03` | `artifact.fetch`, `snapshot.fetch` or `input.fetch` | One metadata frame followed by exactly the declared raw bytes, or an error frame |

A request has `id`, `method` and `params`. A response echoes `id` and contains exactly one of `result` and `error`. The envelope ID correlates a transport exchange. Retain separate durable IDs for execution attempts and provider calls.

## Admission and replay

```json
{"id":"r7","method":"task.submit","params":{"mission_id":"bench","task_id":"c000-r1","attempt_id":"trial-c000-r1-a1","grant_id":"gpu","args":["1"],"priority":0}}
```

The worker checks argument positions against the reviewed grant. It passes arguments as separate values. Acceptance and budget consumption commit together, keyed by `(peer, mission_id, attempt_id)`. Replaying the same request reads the existing attempt. Changing the task, grant or arguments produces `CONFLICT`. A new attempt requires an eligible failure and a remaining authorized use.

`queued` confirms durable admission. Later responses can indicate start, execution or a terminal state. `task.enqueue` can return before launch. When a worker explicitly replies `UNSUPPORTED`, the controller can retry `task.submit` with the identical ID. A timeout requires reconciliation. A queue acknowledgement occupies a pipeline slot until the task progresses. A worker on 1.5 includes the authorized program in its acknowledgement. A legacy queued response can omit this metadata. A pipeline with a pinned snapshot can continue polling that ID, but cannot accept a successful result until the snapshot and expected script digest match.

Direct submission and enqueue are refused for missions using a voter group. Submit `mission.assign` over the private local interface. The leader coordinates majority commit. The target still checks its own grant and reports admission or rejection separately from commitment.

An optional `queue` such as `{"run":"first","slots":1}` binds the offline queue to the sender, mission and run. A replay cannot change queue or slot limit. `task.status` echoes the binding. Verify the job, attempt, arguments, grant and limit before counting a preloaded task as accepted.

## Personal Cluster extensions

The 2.0 source build adds `cluster_protocol: 1` to `node.capabilities`. Optional `resources.slot_usage` exposes launched and queued counts for configured pools only. A missing entry leaves usage unknown. Local callers use the private ticket for submission, inspection, collection bookkeeping and reader grants.

| Node method | Required evidence |
| --- | --- |
| `cluster.protocol`, `cluster.forward` | Matching voter group. A forwarded submit or cancel speaks only for the authenticated original owner. Scheduler updates cannot enter via this method or `mission.propose`. |
| `cluster.pin`, `cluster.pinned` | Original submitter and membership generation. The worker checks the private spec against its grant and immutable digest. |
| `cluster.probe` | Authorized scheduler, matching pin and sample index. Returns a placement assessment without reserving capacity. |
| `cluster.confirm`, `cluster.step` | A worker checks the assignment against local applied state on a voter, or against a majority of independent voter replies. The scheduler sends a sample and attempt number. Arguments come from the private pin. |
| `cluster.bytes` | A successful original attempt, an exact output receipt, current membership, a live producer grant and any delegated read permission. Transfer uses chunks up to 64 KiB. The receiver checks length and digest. |
| `raft.snapshot.part` | Authenticated voter, sequential offsets, one partial image per group, 96 KiB chunks and SHA-256 over the full image. The receiver caps a chunked image at 64 MiB. Small or compatible assignment-only snapshots can still use `raft.snapshot`. |

See [state and upgrade rules](state.md#personal-cluster-state) before enabling a replicated queue.

## Methods and authorization

| Method | Input | Authority and response |
| --- | --- | --- |
| `worker.status` | Empty object | Private loopback ticket only. Local endpoint, PID, version and nearby capability. Restart remains a local operation. |
| `node.capabilities` | Empty object | Member-visible platform, version, parallelism, pools, interpreters, capability flags and resource hints. Unknown resource values remain absent. No test job or provider call. |
| `personal.run` | `task, script, directory?, outputs, timeout_secs, epoch` | [Personal controller](personal.md#connect-once) only. Pin a one-use command and admit the original direct attempt. The caller-specific `node.capabilities.personal` value ties the proposal to the current trust relationship. Missing or null means restricted. |
| `personal.logs` | `mission, task` | Personally trusted controller and valid grant. Up to 16 KiB of stdout and stderr each for that caller's own direct attempt. |
| `review.offer` | `id, mission, recipe, max_runs, timeout_secs, expires_ms` | Save an inert proposal. Return `id, state, digest`. Same ID with different contents fails. |
| `ci.offer` | [Project offer](../crates/runtime/src/project/inbox.rs) | Authenticate both membership revisions and persist a bounded request. The owner or an authorized reviewer can request a snapshot review and grant. |
| `ci.status` | `id` | Only the original controller can query the decision. Recheck revocation, expiry, remaining uses and the exact program. |
| `approvals.review` | `action` and action-specific ID, file, confirmation or agent | [Delegated review](approvals.md) of eligible pending requests. Membership revisions, mission, timeout, expiry and remaining budget are checked on the worker. Delegations are issued locally. |
| `review.status` | `id` | Original sender and membership revision only. Recheck an approved grant. |
| `grant.list`, `grant.describe` | Empty object or `mission_id, grant_id` | Only the caller's valid programs, argument rules, digests, outputs, capacity and expiry. Host paths are private. |
| `task.submit`, `task.enqueue` | See above | Direct assignment to an existing grant. The same admission, replay and accounting rules apply. |
| `task.with-inputs` | `task, inputs` | Bind a direct task to verified [stage inputs](pipeline-inputs.md). Require the caller's exact import rights before downloading. The consumer checks the entire request again at admission. |
| `input.cancel` | `task, inputs` | Stop pending admission for the exact request, including late arrivals. If admission won the race, use normal task cancellation. |
| `input.authorize` | `controller, mission, binding` | Check the authenticated receiver, named producer grant, current membership, successful attempt and original artifact metadata. Required even for a cache hit. |
| `input.fetch` | `claim, offset` | Repeat the authorization check, then stream the original named bytes. The receiver verifies the complete file including any saved prefix. |
| `task.list` | Optional `mission, offset` | Newest visible direct tasks first. Up to 50 per page with nullable `next_offset`. |
| `task.status`, `task.cancel` | `mission_id, attempt_id` | Current authorization and ownership of the named attempt. |
| `event.subscribe` | `mission_id, source_id, after_seq` | Authorized attempt ID as the source, cursor zero for a new reader. |
| `artifact.fetch` | `mission_id, artifact_id, offset` | Registered output of the caller's authorized attempt. |
| `snapshot.manifest` | `share_id` | Scoped read of portable names, digests and binding requirements. |
| `snapshot.fetch` | `share_id, digest, offset` | Only copied regular-file objects in that share. External data stays local. |
| `pilot.offer` | `mission_id, agent, scope?` | Remaining calls, window and optional executable hint under a separate model grant. |
| `pilot.submit` | `id, grant_id, mission_id, agent, question, brief, handoff, timeout_secs, scope?` | One authorized call. Record the budget first. |
| `pilot.result` | `id` | Read an authorized `pending`, `finished` or `unknown` receipt without starting inference. |
| `pilot.wait` | `id` | Check membership and access, wait up to four seconds and return `id, ready`. Always read `pilot.result` for the outcome, including after notification loss. |

The Raft transport uses `raft.append`, `raft.vote`, `raft.prevote`, `raft.snapshot` and `raft.transfer` with a mission and OpenRaft's serialized messages. `mission.propose` carries `mission` and `command`. Its `by` field must match the authenticated immediate sender. `mission.status` is restricted to participants. See [quorum](state.md#quorum).

## Script and provider requests

A recipe accepts `language, source, params, repeats, outputs` and optional `retest`. Source text is UTF-8 with limits of 64 KiB and 2,048 lines. Reject terminal controls and hidden direction changes. A serialized offer is limited to 128 KiB. The default lifetime is 24 hours. Limit each sender to 64 unexpired incoming requests including processed ones. Interpreter paths, execution environment, pool and approval remain on the receiving device.

`scope` defaults to `analysis`. An analysis brief is limited to 48 KiB. An explicitly requested continuation can include `previous_decision` for the same run with the previous question and answer summary. The group `stage` distinguishes initial measurements and retests. A `plan` request uses a separately authorized program catalog for one mission, limited to 32 KiB. Revalidate returned indices and matrix fields locally before user review. Limit questions to 4,096 bytes and timeouts to 600 seconds.

Persist `params.id` before a delegated decision. Reusing an ID with different contents is an error. After a lost response, read the original receipt. Preserve `unknown` when no durable outcome arrives by the deadline. A missing reply gives no authority for another paid call.

## Direct tasks

The terminal flag tells a client when to stop polling. Only a recorded job outcome (`succeeded`, `failed`, `cancelled` or `timed_out`) can supply results. If a supervisor disappears without a final record, `state` becomes `unknown`. A 1.5 controller ignores any files an older worker lists for that state. A 1.5 worker checks the original job again before opening a file, even if a previous version already indexed it.

`start_task` maps `task` to `task_id` with `attempt_id = direct-TASK-1`. A task ID uses 1–55 ASCII letters, digits, underscores or hyphens. The complete attempt ID fits in 64 bytes. The agent cannot choose a different attempt ID.

`task.list` filters caller, membership revision, expiry, revocation and ID shape before applying its limit. Listing reads process status without walking result directories. Matrix IDs end in `-aN` and are queried through `run_status`. Controllers group pipeline children in Activity and can request additional pages to recover older independent tasks. Use `task.status` and `artifact.fetch` for result verification.

## Event cursors

The acknowledgement has `subscription_id, mission_id, source_id`. Events contain `seq, state, revision, progress, at_ms, snapshot`. A heartbeat has `result: null` and leaves the cursor unchanged. Evidence checks start at 250 ms after a change and back off to four seconds. Idle heartbeats occur about every five seconds. The I/O timeout is eleven seconds.

Keep 32 changes per authorized attempt. A cursor behind that window receives the latest state with `snapshot: true`. A cursor ahead receives `CURSOR_EXPIRED`. The controller advances the projection and cursor in one transaction and ignores duplicates. Resume at the committed cursor after interruption. Confirm terminal identity, grant and manifest with `task.status`. There is no independent `mission.snapshot` endpoint for this stream.

## File transfer and recovery

Transfer metadata includes `artifact_id, name, size, digest, offset, length` with `length = size - offset`. Reject out-of-range offsets. Resume into a locked sibling `.part` file, verify total length and SHA-256, then publish atomically. Preserve an existing file with different bytes. Long transfers recheck authority as bytes are sent.

```json
{"id":"r8","error":{"code":"CONFLICT","message":"request not completed","retryable":false}}
```

| Code | Client action |
| --- | --- |
| `INVALID_ARGUMENT`, `UNSUPPORTED` | Check methods, fields and protocol compatibility. |
| `DENIED`, `EXPIRED` | Check the current roster and worker-local grant. |
| `NOT_FOUND`, `CONFLICT`, `INTEGRITY` | Reconcile durable IDs and evidence before any new execution. |
| `BUSY`, `NOT_READY`, `NO_QUORUM` | Wait and inspect the original request. An outstanding proposal can still commit. |
| `BUDGET_EXCEEDED`, `QUOTA_EXHAUSTED` | Review remaining uses and windows. Never expand the scope automatically. |
| `CURSOR_EXPIRED` | Reconcile current state and cursor before resuming. |

[Harness tests](../crates/cli/tests/harness.rs) cover read-only calls, permissions and verification. The [cross-system test](../dev/v1/mcp.py) reopens a task in a new read-only session, then replays the CLI request and checks that only one job ran.
