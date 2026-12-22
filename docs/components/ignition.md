# Ignition in Sundancer

For the standalone library, Rust example and issue tracker, see [sundancer-ignition](https://github.com/aeilot/sundancer-ignition).

Ignition runs trusted foreground programs on one machine. A separate supervisor owns each job, drains its output, rotates logs and records exit evidence in SQLite. The execution library has no model, network or scheduler dependency.

## Command line

Run these commands at the repository root. Use the same `SUNDANCER_HOME` when reopening a terminal. The default is `~/.sundancer`.

```sh
cargo build --locked
export SUNDANCER_HOME="$(mktemp -d)"
target/debug/sundancer job start --id sample --timeout 60 -- /bin/sh examples/squares.sh odd
target/debug/sundancer job list
target/debug/sundancer job status sample --json
target/debug/sundancer job wait sample
target/debug/sundancer job events sample
target/debug/sundancer job logs sample
target/debug/sundancer job logs sample --stderr --tail-bytes 256
```

The [sample](../../examples/squares.sh) takes about five seconds. Expect `starting → running → succeeded`, exit code 0 and five data rows. Use `even` and a different ID to run the second half in parallel.

- Separate the executable and arguments from `start` with `--`. Shell syntax applies only when you launch a shell. Standard input is closed. The program inherits the caller's environment, permissions and working directory unless a directory is set with `--cwd`. **There is no operating system sandbox.** Keep secrets out of command lines, progress and logs.
- If you omit `--id`, the CLI generates a UUID. Reusing an ID with the same directory, arguments, timeout and log segment size returns the existing record, including failed and unknown jobs. A conflicting spec is rejected. Environment variables and file contents are outside this comparison. Use a new ID for a deliberate rerun.
- A successful `start` registers the job. An executable that fails to launch can produce a registered `failed` job. Inspect `state`, `exit_code`, `signal` and `detail`, and verify artifacts separately. The management command's exit code describes the management operation.
- `wait` blocks on the supervisor lock without polling SQLite. Interrupting the waiter leaves the program running. `status` samples a live main process. `list` returns recorded states. Commands other than raw log reads support `--json`.

## Reporting progress

Every child receives `SUNDANCER_JOB_ID` and `SUNDANCER_PROGRESS_FILE`. The progress file is an absolute path unique to the job. Atomically replace it with a UTF-8 JSON object of at most 16 KiB. The required `progress` number ranges from 0 to 1. Additional fields are application-specific.

```sh
printf '%s\n' '{"progress":0.42,"epoch":42,"total_epochs":100,"loss":0.031}' > "$SUNDANCER_PROGRESS_FILE.tmp"
mv "$SUNDANCER_PROGRESS_FILE.tmp" "$SUNDANCER_PROGRESS_FILE"
```

`status --json` returns the object under `progress`. Missing, invalid, oversized, non-regular or symlinked files yield `null`. The supervisor samples once more at exit and stores the final value with the outcome. A progress value of 1 can accompany a failed exit.

Live sampling reports main-process CPU milliseconds and resident bytes. At exit, child resource accounting supplies CPU milliseconds and peak resident memory. Elapsed time uses a monotonic clock. Unsupported counters remain `null`. Live and final accounting can cover different processes if a script launches children. Ignition does not collect GPU counters.

## Logs and cancellation

Each stream keeps two segments of up to 8 MiB by default, for 32 MiB across stdout and stderr. Set `--log-bytes` between 4096 and 1073741824. Rotation operates on bytes and can split a character or line. CLI reads return retained bytes in order. `--tail-bytes` can span segments. Inspect `stdout_dropped_bytes` and `stderr_dropped_bytes` after exit. Save complete experimental data as separate files.

```sh
target/debug/sundancer job start --id slow -- /bin/sleep 60
target/debug/sundancer job cancel slow
target/debug/sundancer job wait slow
```

Cancellation writes a local marker and wakes the supervisor through a private FIFO. An idle supervisor also checks every 30 seconds. The fallback without a FIFO checks every 250 ms. Cancellation and timeout send TERM to the job's process group, continue draining logs and try KILL after 500 ms. The supervisor records a terminal state only after reaping the main process. Check `detail` if descendants may still be alive.

## Local worker

`sundancer worker` reads JSON Lines from stdin and returns one JSON object per request. It reconciles unfinished jobs on startup, listens on no network socket and exits at EOF. Independent supervisors keep existing jobs alive.

```sh
target/debug/sundancer worker <<'REQUESTS'
{"op":"start","id":"offline","argv":["/bin/sh","examples/squares.sh","even"],"timeout":60}
{"op":"status","id":"offline"}
REQUESTS
target/debug/sundancer job wait offline
target/debug/sundancer worker <<'REQUESTS'
{"op":"events","id":"offline"}
{"op":"logs","id":"offline"}
{"op":"logs","id":"offline","stderr":true,"tail_bytes":256}
REQUESTS
```

| Request | Inputs | Success fields |
| --- | --- | --- |
| `start` | `id` and a non-empty string array `argv`, optional `timeout` in seconds and `log_bytes` | `job` |
| `list` | None | `jobs` |
| `status`, `cancel` | `id` | `job` |
| `events` | `id` | `events` in revision order |
| `logs` | `id`, optional `stderr` and `tail_bytes` | `text` and `skipped_bytes` from the retained range |

Responses use `ok` and include `error` on failure. The request limit is 64 KiB including the newline. Each log request reads at most the last 64 KiB and replaces invalid UTF-8. Use the CLI to read all retained bytes. Automated callers should use stable IDs and replay the same request after a lost acknowledgment. This interface accepts local commands. Never forward it to network clients.

## Recovery and tests

Closing the CLI or restarting the worker leaves supervisors in charge. Jobs can finish while the worker is offline. Their exit codes, signals, logs and events remain available. Under SQLite contention the supervisor retains exit evidence until it can write the final state. Readers may temporarily see older state.

If a supervisor is killed before committing an outcome, reconciliation records `unknown`. A child may still run or may have exited after losing its log pipe. Ignition never signals a historical PID or restarts the job automatically. Check the process and artifacts before a deliberate rerun.

Use foreground programs. Recovery across logout, power loss, host restart or detached daemons is outside the guarantee. Logs drain for at most 250 ms after main-process exit. Background descendants that inherit pipes and filesystem failures can leave incomplete logs.

Run `cargo test --workspace --locked` on macOS or Linux. See [worker recovery](../../crates/cli/tests/worker.rs), [CLI behavior](../../crates/cli/tests/jobs.rs), [store migrations](https://github.com/aeilot/sundancer-ignition/blob/main/tests/store.rs) and the [data model](../data-model.md).
