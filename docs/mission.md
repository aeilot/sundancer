# Workspaces, missions and identifiers

A mission is a named scope for related work. One controller can discuss several possible plans, execute independent direct tasks and review pipeline or matrix results under the same mission. Reopening a mission does not repeat its work.

| Identifier | Owner and lifetime | How to use it |
| --- | --- | --- |
| Sundancer home | A private local installation, default `~/.sundancer` | Set `SUNDANCER_HOME` before starting all processes for that installation |
| Project directory | The operator's current or opened directory | `/open PATH` selects a project. Its read permissions are separate from the state directory |
| Endpoint ID | The device's persistent identity | Compare the full ID at pairing. A local nickname can change |
| Membership revision | The join of a given identity | A leave and rejoin invalidates grants and watches tied to the old revision |
| Mission | An application scope such as `ci` | Open `/chat ci` to continue the local discussion. A name alone does not create a replicated group |
| Turn and request key | The controller's local conversation store | Find a response or proposal. A request key can recover a turn when the original client disconnected |
| Grant | The worker's approval ledger | Names the reviewed program or agent permission. Program and agent budgets are independent |
| Task | The submitting controller and selected worker | Keep the same mission, task ID, grant and arguments to reconcile a lost acknowledgement |
| Pipeline | An immutable graph on its originating controller | A new graph needs a new ID. Resume the original graph by its original ID |
| Matrix run | A fixed experiment and result destination | Use the original run to resume or a new ID to repeat a saved experiment |
| Attempt | One accepted execution or analysis call | A deliberate retry creates a new attempt. Polling and result collection reuse the original |
| Job | A worker-local supervisor record | Inspect exit status, process metrics and logs on that worker |

Use portable identifiers of 1–64 ASCII letters, digits, underscores or hyphens for mission, grant and run names. Device labels and artifact paths have their own limits. The controller uses full endpoint IDs after resolving labels.

## Choose the operation

| Goal | Terminal command | Expected effect |
| --- | --- | --- |
| Continue the main discussion | `/chats`, then select the mission | Reopen local history |
| Review the latest proposal | `/plan` | Inspect the exact proposal and current placement |
| Revisit a direct task | `/tasks @arch ci smoke` | Read the original worker's current status |
| Inspect a pipeline | `/pipeline ID` | Show stage dependencies and receipts |
| Resume a stopped controller | `/pipeline resume ID` or `/resume RUN` | Reconcile original attempts before possible new authorized work |
| Repeat an experiment | `/save nightly`, then `/run nightly` | Use the recipe for a fresh execution and new grant uses |
| Annotate a result | `/note TEXT`, then `/history ID` | Preserve local context without inference |
| Review across missions | `/alerts` and `/activity` | Read notifications and recent authorized work |

The foreground terminal can exit while workers and detached controllers continue. The initiating controller retains its graph, experiment settings, result directory and private conversation. A [leadership change](state.md) does not transport those files or turn a second device into the original controller.

## Handoff to another operator

Share a reviewed snapshot or selected exported artifacts with their digests, the expected input versions, environment description and a minimal explanation of the result. Keep personal project paths, home directories, raw logs, provider sessions, invitations and credentials private. A collaborator uses their own identity and separately approved grants. For support, start with [local diagnostics](troubleshooting.md#local-diagnostics).
