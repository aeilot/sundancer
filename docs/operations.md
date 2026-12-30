# Operating Sundancer day to day

These commands apply to [Sundancer 2.0.0](distribution.md). Check `sundancer --version` on each host. A device's identity, permissions, history and local preferences belong to its Sundancer home. Keep that directory private.

## A daily session

1. Open a checkout with [project CI](projects.md). Remember the devices once with `sundancer project open . --on @local,@arch`. Use `@local` alone for a single computer.
2. Start `sundancer` in the checkout. Type `run ci` or `/ci` and review the exact files, target identities and execution budget. The shortcut makes no model call. On a receiving worker, use `/ci pending`, inspect `/ci review ID` and open individual files with `/ci review ID FILE`. The owner decides whether to grant access.
3. If the controller shows pending decisions, check `/ci status`. After approval, use `/ci resume` to continue the saved request. A new `/ci` can create another run. A resume keeps the original revision.
4. Use **F2** or `/dashboard` to see devices, recent work, decisions and system settings. The project row uses the project's own output checks. Open it for details if a script exited successfully but its report failed validation.
5. Run `sundancer resume --last` in the original directory to continue a conversation. `sundancer` opens a [fresh chat](tui.md#start-a-conversation). Use `/tracking` for saved task and approval checks, `/recovery` for detached controllers, and `/alerts` for results. A [team](pilot.md#review-a-team-plan) can compare approaches under a separate model budget.

## After an interruption

A running worker can continue while the controller is asleep. No process makes progress on a sleeping host. Restore power and a route to the original device before interpreting a missing result. Opening the terminal resumes saved reads. These reads do not authorize work. If a worker's address changed, see [network recovery](troubleshooting.md#a-worker-is-unreachable).

```sh
sundancer recovery status
sundancer recovery run
sundancer ci status
```

`status` inspects local records. `run` performs one recovery pass. By default a detached pipeline, detached project CI or detached matrix launch records its controller job. Tracking is best effort and bounded to 128 entries. The terminal and optional login service check this index. Neither needs a model for recovery. A replacement controller can continue dispatching **previously approved** stages and spending their remaining grants. It uses the original checkpoints and attempt IDs.

| Observed state | Action |
| --- | --- |
| `active` | Leave the controller running. Check its job and the run status. |
| `interrupted`, `restarted` | A lost controller outcome or a signal can qualify for a restart. A lock and a second job check guard competing recovery processes. |
| `paused`, `stopped` | Inspect the run. A pause, cancellation, completed run or ordinary controller exit does not authorize a restart. |
| `agent_review` | Inspect the accepted plan and remaining model calls. Only an explicit `sundancer pipeline resume ID --allow-agents` may resume this analysis through the pipeline CLI. |
| `changed`, `unavailable`, `needs_review` | Check the original membership, output directory, workspace, job and outcome. Restore the original state or review a new plan. |
| `backoff`, `retry_limit`, `expired` | Automatic replacement is limited to three restarts within seven days of registration. The second and third retries wait at least 30 and 60 seconds. Inspect the job before a manual resume. |

A missing controller receipt does not mean the worker failed. Use `sundancer pipeline status ID`, `sundancer matrix status ID` or `sundancer ci status`. An unknown *worker* outcome still requires [manual review](troubleshooting.md#task-outcome-unknown). A local conflict while collecting files may allow [collection from the original attempt](workflow.md#collection-recovery).

Use `sundancer recovery forget pipeline ID` or `sundancer recovery forget matrix ID` to remove one entry. `sundancer recovery disable` clears the controller index and turns off future registration. `sundancer recovery enable` covers subsequent launches. Removing tracking leaves the original jobs running. Keep the workspace intact to preserve receipts and spent authorizations.

## Login service

The service is optional. It keeps a default worker available, checks controller recovery and polls notifications if enabled. Starting a worker makes its listener available under the usual pairing and permission rules. Run `sundancer service run` in a foreground terminal to try it first. Use Ctrl+C to stop maintenance.

```sh
sundancer service status
sundancer service install --dry-run
sundancer service install
sundancer service status
```

Run these commands as the login user. Before installation, examine the proposed executable, working directory, `SUNDANCER_HOME` and absolute `PATH` entries. Use an installed executable in a stable location. The service does not source your shell profile. Registration starts the service now and at subsequent logins.

| Host | Per-user definition |
| --- | --- |
| macOS | `~/Library/LaunchAgents/io.github.aeilot.sundancer.plist` via launchd |
| Linux | `$XDG_CONFIG_HOME/systemd/user/sundancer.service` or `~/.config/systemd/user/sundancer.service` via systemd |

One service definition is available per login account. Status distinguishes ownership of the definition from the lock held by a running service. Dry runs leave the service manager untouched. Installation and removal refuse unrecognized or edited definitions. Each workspace permits one active maintenance process. An existing custom listener remains under the owner's control.

Use `sundancer service uninstall --dry-run` to inspect ownership and `sundancer service uninstall` to unregister. Stopping the service can shut down its own idle worker. A busy worker or an existing worker can remain running. Check `sundancer node status`. Before upgrading, finish active work, unregister the old service and follow the [upgrade procedure](distribution.md#upgrade-from-174). Install the definition again from the new executable if desired.

## Desktop notifications

Desktop delivery is off by default. The terminal's `/alerts` works independently. `sundancer notifications test` sends one generic message without changing the preference. Run it in your graphical session. macOS uses `/usr/bin/osascript` and Linux uses `/usr/bin/notify-send`. Check system notification permissions and the desktop session if the helper fails.

```sh
sundancer notifications status
sundancer notifications enable
sundancer notifications disable
```

The terminal and service poll for pending decisions and terminal outcomes. The service can also check saved remote bookmarks. Enabling marks current local items as seen. Each poll can combine multiple changes into one message. Only fixed text reaches the desktop helper. Open Sundancer to see peer names, paths or results.

The processes claim recent event digests under a lock before delivery. The shared history holds 1,024 digests and prioritizes visible decisions during eviction. Delivery is best effort. A process exit or helper failure can suppress a message. `last_success` reports helper exit status and cannot confirm that the desktop displayed it. Use `/alerts` and the underlying receipt to confirm outcomes. Disabling clears the notification history.

## Storage and retention

Use the commands on the **worker that holds the files**. The home-wide total also includes data that cleanup must preserve. A project row groups attempts by mission. Jobs sharing a mission contribute to the same row.

```sh
sundancer storage inspect --json
sundancer storage prune --dry-run --older-than 30d --mission demo
sundancer storage prune --older-than 30d --mission demo
```

Review `eligible`, `skipped` and the mission before the third command. A deletion requires an explicit age. `0d` includes eligible recent attempts and is available only for a manual pass. Add `--include-logs` to both preview and deletion if rotated `stdout.log.1` and `stderr.log.1` segments may be removed. The current logs remain. The terminal's `/storage 30d` always previews.

| Candidate | Treatment |
| --- | --- |
| Worker `work` and `incoming` copies | Eligible only for a finished, collected attempt with a recorded outcome. The outcome and files must satisfy the age cutoff. |
| Unfinished or unknown work, unsafe paths, files that change during a pass | Protected or skipped. Inspect the original job and retry the preview. |
| Original results, snapshots, external result directories, task identities, grant usage, replay and approval records | Outside the deletion set. A spent use stays spent. |

The scan checks the worker ledger and job store before considering a directory. It walks through directory handles and refuses symlinks and ambiguous entries. Linux requires `openat2` for this traversal. If the host blocks the operation, investigate the error and keep the ledger intact. A deletion pass rechecks candidates independently of the preview. Freed disk blocks can differ from the logical bytes removed.

```sh
sundancer storage retention
sundancer storage retention --older-than 30d
sundancer storage retention --off
```

The first command reads the policy. The second opts the worker into periodic cleanup across missions, with a minimum of one day and no rotated logs. The running worker checks for a due pass. A successful pass records its time, removed bytes and skipped count. The next one is due at least 24 hours later. Turning it off stops future passes.

## Check for an upgrade

`sundancer update` identifies the likely installation channel from the executable path and shows local guidance. Verify the channel with `type -a sundancer` if several installations are present. `sundancer update --check --json` explicitly queries GitHub's public latest release endpoint over HTTPS. The request identifies the CLI version. The response is size limited and redirects are refused. A stable version tag is the only remote value used for comparison.

The reported states are `unchecked`, `current`, `update_available` and `ahead`. A network failure returns an error. The command never downloads an installer, executes release text, replaces a binary or restarts a worker. Follow [distribution and upgrades](distribution.md) for the chosen channel.
