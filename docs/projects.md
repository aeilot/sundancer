# Project CI

Sundancer can run one source revision on several workers from a project directory. Each worker gets a separate stage in the same pipeline. The controller verifies the results independently. No model account is required.

To propose changes on the same inputs, use [copy-on-write coding workspaces](coding-workspaces.md). The original CI suite and output checks run against the combined snapshot before write-back.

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

Use the same build on both machines. [Pair them](quick-start.md#pair-once), start the worker on the workstation and give it the local alias `@arch` on the controller. From the project on the controller, run the following command.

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

## Remember a checkout

In 1.7, `init` also remembers the project. For an existing `sundancer.json`, run these commands from that directory. Substitute your own paired worker for `@arch` or use `@local` alone.

```sh
sundancer project open . --on @local,@arch
sundancer project list
sundancer project status
sundancer ci --preview
```

A one-time `ci --on` override takes precedence over the private selection. Otherwise Sundancer uses the pinned device identities and membership revisions, then the config if no pin exists. Renaming a device preserves a pin. Replacing a member requires reselection. Saving `@all` pins the current set. Use `sundancer project open . --use-config` to clear the override.

The local index holds at most 64 projects. The key includes the canonical path, filesystem device and inode. Two directories with the same name have separate `--last` selections and CI histories. Changing directories with `/open PATH` starts a new conversation. The `chat` field in `sundancer project status` identifies the saved conversation available through `sundancer resume --last`. You can also select a named mission with `/chat NAME` across directories. `sundancer project forget PATH` removes the shortcut and pinned devices. It preserves the conversation, trust choice, approvals and run history. The shell stays in its current directory. In the terminal use `/open PATH` to switch and `/project` to see the active project. Opening a project does not grant the master access to files.

### Interactive review

Type `run ci`, `跑一下 CI` or `/ci @local @arch` in the terminal. The shortcut recognizes a small set of exact phrases and optional devices. Review the files, native execution warning, devices and requested budget before confirming. The worker can inspect the request through **F2 → Approvals** or `/ci pending`. Use `/ci review REQUEST project/tests/check.sh` for a file, then `/ci approve REQUEST` or `/ci decline REQUEST`. A change between preview and confirmation invalidates the original review.

On the controller, use `/ci status` to inspect decisions and `/ci resume` to continue the saved revision. `/ci renew` requests a fresh authorization. The terminal starts a detached pipeline once the request is ready. Return with **F2 → Activity** or `/ci status` to recheck the output rules and digests.

### Incremental capture and transfer

The controller hashes the current bytes on every capture, including a change that preserves size and modification time. Content already present in the verified object store needs no new copy. The preview reports `capture.stored_objects`, `stored_bytes`, `reused_objects` and `reused_bytes`. A second capture of the same files can report zero new bytes. The worker review reports object counts and `transfer.downloaded_bytes`. This counts received file payload, including only the remaining bytes of a resumed download. Metadata and protocol traffic are excluded.

Content reuse never carries authorization to a different revision. Confirm a changed snapshot and review each receiving worker again. See the [incremental transfer regression](../dev/v1/project.py) and [two-terminal review](../dev/v1/projects_ui.py).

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

## Locked Python libraries

Starting with 1.7.1, a Python project can share one uv.lock across macOS and Linux. Each worker builds a private virtual environment for the attempt and selects packages for its own platform. The source snapshot includes pyproject.toml and uv.lock. It excludes the developer's .venv.

From a project with a reviewed lockfile and unittest tests, choose an installed Python minor version or an exact patch version.

```sh
sundancer init --suite python --python 3.12 --on @local,@arch
sundancer ci --preview
sundancer ci
```

For an existing sundancer.json, add the following fields or merge them into the existing lists. Keep any other required inputs and outputs. Use the python suite or a command beginning with python or python3.

```json
{
  "dependencies": {"python": "3.12", "offline": true},
  "files": ["tests", "src", "pyproject.toml", "uv.lock"],
  "outputs": ["ci.json", "dependencies.json"]
}
```

Each worker must already have uv and a compatible interpreter. The default offline sync needs cached packages or portable local inputs. Include local wheels, workspace members and build inputs explicitly in the capture. Use `--allow-downloads` during initialization or set offline to false to permit locked package downloads. Interpreter downloads remain disabled. Native tests and build hooks have normal account access. Offline dependency resolution does not isolate these processes from the network.

The [runner](../examples/ci-python.sh) uses locked resolution, then reports the Python version, lock digest and installed distribution versions. The controller checks the captured lock, Python pin, reported versions and unconditional direct dependencies. Platform markers can select different distributions. A stale lock or unavailable wheel fails the run. A changed lock, Python pin or download policy requires a new approval. A report describes the environment observed by the worker and does not attest to native code or an untrusted host. Projects without a dependency policy keep their original runner.
