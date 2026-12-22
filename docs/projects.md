# Project CI

Sundancer 1.6 can run one source revision on several workers from a project directory. Each worker gets a separate stage in the same pipeline. The controller verifies the results independently. No model account is required.

## Start with one machine

From an existing Rust project with a committed Cargo.lock and cached dependencies, run the following commands. A Python project with unittest tests under `tests/` or a shell project with `tests/check.sh` also works.

```sh
sundancer init
sundancer ci --preview
sundancer ci
sundancer ci status
```

`init` creates [sundancer.json](../crates/cli/src/project/config.rs) once. Inspect the file list, test command, outputs and limits. Add any fixtures and source directories that detection missed. The preview creates a local snapshot without contacting workers. In a terminal, the first run asks before sharing files, approving a local stage or starting tests. Review the source first. The command starts a managed worker if necessary.

Run `sundancer ci` again for a deliberate new run on an unchanged, authorized revision. Each invocation uses one attempt per selected device. While a run is unfinished the command follows that run. `ci status` reads the last request or rechecks the saved results, even if you edited the project or removed its configuration. It never launches a task.

## Add a workstation

Use the same 1.6 build on both machines. [Pair them](quick-start.md#pair-once), start the worker on the workstation and give it the local alias `@arch` on the controller. From the project on the controller, run the following command.

```sh
sundancer ci --on @local,@arch --wait
```

Approve the listed files and recipient IDs on the controller. On the workstation, use `ci pending` to find the request ID. Substitute that ID for `REQUEST` below. The workstation needs no checkout.

```sh
sundancer ci pending
sundancer ci review REQUEST
sundancer ci review REQUEST --file ci.sh
sundancer ci approve REQUEST
```

Only the review and approval commands pull source. Inspect each build hook and test, for example with `--file project/tests/check.sh`. Review accepts a UTF-8 file up to 128 KiB. If the workstation cannot reach the controller, add `--via HOST:PORT --no-mdns` to review and approval. Use the controller's listening address. A new address never replaces the authenticated identity. Use `sundancer ci decline REQUEST` to refuse without a download.

Both approvals are necessary. A worker's approval creates a bounded grant on that worker. A waiting controller can then start the requested run. Without `--wait`, a pending request prints the required action and exits unsuccessfully. Use `sundancer ci resume` on the controller after the worker approves. Set `on` in the config or run `sundancer init --on @local,@arch` when initializing to save the selection. A command-line override applies to one request. `@all` expands to every paired device including the controller. Review the full recipient list before sending files.

## Configuration

This example requires two passing Rust tests per worker.

```json
{
  "version": 1,
  "name": "ci-parser",
  "on": ["@local", "@arch"],
  "files": ["Cargo.toml", "Cargo.lock", "src", "tests"],
  "test": "cargo",
  "outputs": ["ci.json"],
  "min_passed": 2,
  "timeout_secs": 600,
  "max_runs": 10,
  "ttl_secs": 86400,
  "parallelism": 2
}
```

| Setting | Behavior |
| --- | --- |
| `name` | Mission for this project. Use 1–64 ASCII letters, digits, underscores or hyphens. |
| `files` | Explicit relative files and directories. Each selected path must exist. No globs, path traversal, links, devices, hidden paths, or external bindings. Use portable [Strata names](vfs.md). |
| `test` | `cargo` runs offline locked workspace tests. `python` runs unittest discovery in `tests`. `shell` runs `/bin/sh -eu tests/check.sh`. A custom command uses the exact array below. |
| `outputs` | Include `ci.json`. Add up to 15 other flat names. A task writes these files under `$SUNDANCER_OUTPUT_DIR`. The controller collects up to 64 MiB per stage. |
| `min_passed` | Positive minimum per worker for Cargo and Python. Defaults to one. Empty and entirely skipped suites fail. Shell and custom commands rely on exit status and explicit result checks. |
| `timeout_secs`, `max_runs`, `ttl_secs` | Positive attempt timeout within a grant lifetime of up to one day. Allow 1–1000 attempts per worker. Failed attempts count. |
| `parallelism` | At most 1–8 stages in flight across 1–32 selected devices. |

The [snapshot builder](../crates/runtime/src/project/capture.rs) skips hidden descendants, `target`, `node_modules` and `__pycache__`. It rejects known credential filenames. It does not consult Git ignore rules or identify all secrets. Review every visible file, including untracked files. The snapshot includes the [runner](../examples/ci.sh), accepts up to 1,024 files and 64 MiB total, and needs a manifest within 192 KiB.

### Custom commands and output checks

Replace the test and outputs in the example above with these settings, remove `min_passed` and include the script and its inputs in `files`.

```json
{
  "test": {"command": ["/bin/sh", "tests/evaluate.sh", "small batch"]},
  "outputs": ["ci.json", "metrics.json"],
  "checks": {
    "metrics.json": {
      "required": ["revision"],
      "ranges": {"accuracy": [0.95, 1]},
      "samples": {"predictions": 20}
    }
  }
}
```

The program runs from the copied project directory with up to 30 literal arguments. Each argument can contain 1–256 printable bytes. The runner writes `ci.json` after success. Additional reports with checks must be UTF-8 JSON objects within 128 KiB. Rules require non-null top-level fields, finite numbers in inclusive ranges or arrays of exactly the stated length. The controller rechecks every output digest before reporting success. A verified receipt establishes which bytes came back. The worker and its tests still need to be trustworthy.

## Resume and automate

* **Review in a script.** Capture JSON with `sundancer ci --preview --json`. After independent review pass its `confirmation` to `sundancer ci --confirm SHA256` using the same selectors. The worker uses the separate digest from `ci review REQUEST --json` with `ci approve REQUEST --confirm SHA256`. Never blindly pipe a digest into approval.
* **Detach.** Use `ci --detach` for a background launch. Inspect `ci status --json` until the state is `succeeded` and all workers are verified. A launch acknowledgement alone says nothing about test success. A failed result or failed verification exits nonzero.
* **Recover.** Use `ci resume` for the saved request, even if the working tree has changed. It checks the original device identities and uses the original pipeline ID. Replaying the latest confirmation reconciles that run. A later run invalidates the earlier confirmation. To export a result use `sundancer pipeline fetch PIPELINE worker-1 ci.json --into ./verified`.
* **Renew.** Edited source, checks, membership or recipients require a fresh review. Use `ci --renew --preview` followed by `ci --renew` for a declined, exhausted, expired or revoked grant. Include any original `--on` override. Prior grants remain bounded by their original terms. On the issuing worker run `sundancer grant revoke ID` to revoke a grant immediately.
* **Choose another directory.** Use `init --project DIR`, `ci --project DIR` or `ci status --project DIR`. History lives in the private Sundancer home and is scoped to the physical working directory. Earlier runs remain in `sundancer pipeline list`.

The controller authorizes a temporary source share per remote worker for up to an hour or the grant lifetime, whichever is shorter. It closes that share when it processes a decision or supersedes the request. A worker can retain copied files. Closing a share cannot recall copies. Native tests have the account's filesystem and network privileges, including build scripts and dependencies. For a different execution boundary use the [explicit grant workflow](execution.md). See [stage inputs](pipeline-inputs.md) to pass a specific verified output to another script.
