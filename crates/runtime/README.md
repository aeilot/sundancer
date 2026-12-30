# Runtime

Runtime coordinates approved tasks and workflows across devices. [Beacon](../../docs/components/beacon.md) handles identity and QUIC. [Ignition](../../docs/components/ignition.md) keeps local processes alive. [Strata](../../docs/components/strata.md) pins input files. [Pilot](../../docs/components/pilot.md) adapts agent CLIs and records usage. The [CLI](../cli/README.md) exposes these operations in the shell, terminal UI and MCP server.

## Personal Cluster

[Resource probes](src/pool.rs) and Pipeline share script fit and load checks. The [node scheduler](src/cluster/driver.rs) uses one [state machine](src/cluster/state.rs) for the private queue and committed Raft decisions. [Workers](src/cluster/worker.rs) bind execution to the original submitter, check local grants and reconcile ambiguous attempts before any retry. See the [operating guide](../../docs/cluster.md) and [partition exercise](../../docs/cluster-validation.md).

## Mission chat and pipelines

The [conversation](src/conversation/mod.rs) stores a mission's private exchanges and resolves proposals against current grants. Only approval starts a [pipeline](src/pipeline/mod.rs). Its controller records each selected worker and attempt before sending a request. It can choose a different eligible device before dispatch and resumes an acknowledged task on the same device. [Activity](src/activity.rs) joins local pipeline and matrix history with authorized worker task lists. See the [two-device example](../../docs/pipelines.md).

In team mode the [selector](src/conversation/team.rs) checks the lead's budget, chooses distinct funded analysts on the requested devices and binds their questions to a fixed graph. The terminal and CLI still require a launch decision. See [team plans](../../docs/pilot.md#review-a-team-plan).

## Projects and storage

[Project capture](src/project/capture.rs) hashes every selected file and reuses verified objects. The worker records transfer counters separately from the capture. A repeated digest never grants permission to run a new revision. See [project CI](../../docs/projects.md).

[Retention](src/storage/mod.rs) joins finished attempts with supervisor outcomes before considering work copies, incoming caches or rotated logs. [Descriptor-based traversal](src/storage/tree.rs) checks cache entries before removal. Original results, snapshots, identities and authorization ledgers remain outside the deletion set. The [restart regression](../cli/tests/storage.rs) checks that replay after pruning never restores a spent use.

## Direct tasks

[Harness](src/harness.rs) connects to a single local or remote worker. Its direct ID `direct-TASK-1` maps to one durable attempt for the authenticated caller and mission. The worker records a new attempt and charges its grant in the same transaction. The task runs under the same admission checks and pool limits as matrix work. A replay cannot change the grant or arguments. Direct submission to a replicated mission is refused.

`task.list` returns a page of the caller's direct tasks with live permissions. `task.status` supplies a receipt and, after execution, a file manifest. The client verifies each inline read in memory using the same transfer metadata as a disk download. A snapshot share is checked separately from a program grant, even on the local device. See [the walkthrough](../../docs/mcp.md) and [integration tests](../cli/tests/harness.rs).

## Two-machine setup

For a first run without an agent, see the [v1 walkthrough](../../docs/quick-start.md). `/start` includes the reviewed CPU script. The remaining steps here show explicit setup with an accelerator program.

Use the same revision on both machines. The example uses a Mac as controller and worker, and an Arch workstation as the other worker. Use a private directory per device. Never copy an identity between machines.

### Start the workers

If you started a default background worker from the terminal, run `sundancer node status` on that device to compare versions. Use `sundancer restart` or confirm `/restart` in the terminal to replace it after active work finishes. The foreground workers below use custom options. Stop each with **Ctrl+C** in its own terminal and reuse its original command. [Restart details](../../docs/troubleshooting.md#restart-a-worker-after-an-upgrade)

Build once on each device. Set the same environment variables in its management terminal and worker terminal. Omitting `SUNDANCER_HOME` uses `~/.sundancer`.

```sh
cargo build --locked -p sundancer-cli
export PATH="$PWD/target/debug:$PATH"
export SUNDANCER_HOME="$HOME/.sundancer-ffn"
sundancer node id
sundancer node serve --bind 0.0.0.0:7400 --slots gpu=1
```

Keep the workers running. In the management terminals, set `MAC` and `ARCH` to the full IDs printed above. Set `MAC_ADDR` and `ARCH_ADDR` to the respective private `IP:7400` endpoints. For Tailscale, use existing reachable tailnet addresses and start each worker with `--no-mdns`.

### Pair once

On the Mac, create an invitation bound to the workstation's identity.

```sh
sundancer fleet invite --for "$ARCH"
```

Send the invitation privately. On Arch, paste it at the hidden prompt.

```sh
sundancer fleet join --via "$MAC_ADDR" --no-mdns
```

On the Mac, check the returned endpoint. A successful connection saves the route. On a multicast-capable LAN, try `sundancer node discover` and omit both `--via` and `--no-mdns` for discovery.

```sh
sundancer remote --to "$ARCH" --via "$ARCH_ADDR" --no-mdns ping
sundancer remote --to "$ARCH" --no-mdns ping
```

For nearby pairing, open `/pair` on both devices, select the owner from the joining device and verify both identities. Press **R** on the owner to review the request. For a manual invitation use **M**, then `/join --via HOST:PORT ` on the joining device and paste the invitation. Use `/route @arch HOST:PORT` on the controller to authenticate and remember a new address after a network change. A run started without a fixed `--route` reads this cache on reconnect. A fixed route continues to use the original address.

An untargeted invitation requires manual approval. Invitations are single-use and expire within ten minutes. Only the fleet owner signs membership changes. Peers learn about removals when they receive the updated roster. Rejoining invalidates earlier grants.

### Approve one program on each machine

Review [accelerator.py](../../examples/accelerator.py) on both machines. Choose a Python environment with NumPy and a compatible PyTorch build. The script requires MPS on macOS or CUDA on Linux. The standalone check should report the expected backend and `checked_against_cpu: true`.

```sh
export PYTHON="$(python3 -c 'import sys; print(sys.executable)')"
"$PYTHON" examples/accelerator.py 1
sundancer grant add --id gpu --peer "$MAC" --mission ffn \
  --script "$PWD/examples/accelerator.py" --interpreter "$PYTHON" \
  --arg 1..10 --pool gpu --timeout 120 --ttl 86400 \
  --output benchmark.json --max-runs 50
```

To approve the same script inside the terminal, use `/grant` **instead of** the shell command. Enter the Mac's nickname on Arch and `@local` on the Mac. Replace the example interpreter with the absolute path from your Python environment. Paths containing spaces can be quoted. The terminal never expands environment variables.

```text
/grant ffn @mac --id gpu --script examples/accelerator.py --interpreter /path/to/python --arg 1..10 --pool gpu --timeout 120 --output benchmark.json --max-runs 50
```

Check the full caller ID, script hash, parameters and files before pressing Y. If the script changes after preview, review it again. Use `/grants here` to list grants issued on this machine and `/revoke gpu` to stop future requests. Use `/grants` to see programs this controller may run.

Both grants name the Mac as the caller. Native execution uses the worker user's permissions and has no OS sandbox. Never approve untrusted code. The grants allow one positional integer, one output file and at most 50 attempts on each device. New retries consume budget. Replaying the same attempt consumes no additional budget.

### Start the comparison on the Mac

For majority-controlled dispatch, create one Raft group before starting this mission. Skip this command for direct dispatch.

```sh
sundancer mission create --id ffn --member "$ARCH" --route "$ARCH=$ARCH_ADDR"
sundancer mission status ffn
```

Open `sundancer`. In `/fleet`, locate the workstation and use `/name @PREFIX arch` with the first eight characters of its ID. Then enter the command below, review the 100-sample plan and press **Y**.

```text
/run ffn batch=1..10 x5 @local @arch --each --expect benchmark.json --id trial
```

Alternatively, preview the plan from the shell. To start it in the background, replace `--plan` with `--detach`. Choose one launch method. The command below uses the cached route and disables discovery for the controller.

```sh
sundancer matrix run --id trial --mission ffn --param batch=1..10 --repeats 5 \
  --target "$MAC:gpu" --target "$ARCH:gpu" --each-target \
  --expect benchmark.json --max-attempts 1 --concurrency 2 --per-device 1 \
  --no-mdns --into "$SUNDANCER_HOME/results/trial" --plan
```

Check progress at any time. Once all results have arrived, verify the complete grid. The paired check requires both Metal and CUDA, with 50 measurements from each device.

```sh
sundancer matrix status trial
sundancer matrix report trial --write
python3 dev/m6/accelerator.py --paired --verify "$SUNDANCER_HOME/results/trial/report.json"
sundancer quota show
```

Throughput is measured in feed-forward positions per second. It includes synchronized GPU computation, with separate warm-up and reference checks. The script measures a small FP32 block. Its numbers do not predict end-to-end language model generation speed.

## Review a script on a headless worker

Run `sundancer doctor` to check both workers, or add `--device ID --no-mdns` for one known identity. This reports interpreter discovery and coarse hardware hints. Use the accelerator example to test an actual driver and Python environment.

The controller can use `/send`, `/design` or `/start`. On the worker, inspect the request before granting the caller any execution rights.

```sh
sundancer review list
sundancer review show "$ID" --interpreter /bin/sh --pool cpu
sundancer review approve "$ID" --interpreter /bin/sh --pool cpu --confirmation "$CONFIRMATION"
```

Set `ID` from the list. Check the entire source, caller, arguments, budget and interpreter in `review show`. Only then use the displayed `confirmation` value. It binds the offer, identities, membership revision and local choices. A changed pool or interpreter requires a fresh review. `sundancer review decline "$ID"` refuses it. Approval alone launches no program. The authorized caller can submit matching tasks within the approved budget.

## Grants and direct tasks

Each grant binds one caller, membership revision and mission to a pinned script or snapshot, positional argument rules, expiry, optional pool, timeout, output allowlist and attempt cap. The default lifetime is one day, with a maximum of 30 days. Use `--arg odd,even` for an exact choice or `--arg 1..5` for a canonical decimal integer. Signed or padded aliases such as `+3` and `05` are rejected.

For a CPU-only example, approve the included shell script on Arch.

```sh
sundancer grant add --id squares --peer "$MAC" --mission arithmetic \
  --script examples/squares.sh --interpreter /bin/sh --arg odd,even --timeout 60
```

Submit from the Mac and download the result.

```sh
sundancer remote --to "$ARCH" submit --mission arithmetic --task odd --attempt a1 --grant squares -- odd
sundancer remote --to "$ARCH" wait --mission arithmetic --attempt a1
sundancer remote --to "$ARCH" fetch --mission arithmetic --attempt a1 --into results
cat results/squares-odd.csv
```

`submit` returns after durable admission. A replay of the same attempt returns its current state, even after a lost reply or node restart. Changing its task, grant or arguments yields `CONFLICT`. Interrupting `wait` leaves the job running. Refresh a stale address with `remote --to ID --via HOST:PORT ping`. Revoking a grant denies later requests, including downloads. Already running processes continue until they exit or the worker user cancels them with `job cancel`.

## Matrices and queues

`--offline` submits the entire current stage, up to 1024 samples per run including retests. Each worker enforces the smaller of `--per-device` and the global limit divided by target count, rounded down. Allow at least one slot per worker. Wait for `offline.ready` in `matrix status` before leaving a single-stage run. Pausing stops new submissions. Already received work keeps running, subject to local grants and pool slots.

For shared runs the controller can estimate service times from recent receipts for matching grants, programs and inputs. Offline queues minimize predicted completion time, then worker time within that limit. Online runs with uncapped grants can wait briefly for a faster worker near the end once every worker has returned a verified sample. Without two common inputs across all workers the controller favors shorter queues. Fixed `--each-target` samples stay on their assigned devices. See the [placement code](src/matrix/placement.rs) and [loopback benchmarks](../../dev/v1/bench.py).

With `--expect benchmark.json --top 2 --retest 3`, a single worker or an `--each-target` comparison adds one stage. The first device ranks complete inputs by descending mean throughput, preserving matrix order on ties. All devices repeat those winners three times. Missing, inconsistent or altered initial evidence blocks selection. Reconnect the original controller between stages. A saved workflow keeps the rule. Replays recompute the winners and require fresh capacity. Set `--offline` on each run where you want it.

- **Inputs.** Use `--snapshot baseline --run bench.sh` in place of `--script` for a private input view. Snapshots can be [shared without external data](../../docs/components/strata.md). Missing inputs or a mismatched pinned external checksum block launch.
- **Expansion.** The first parameter varies slowest. A shared sweep assigns each task once across eligible devices. `--each-target` creates a complete lane per worker. The first target is the comparison baseline. `--concurrency` limits active attempts for the run, `--per-device` limits each worker.
- **Queues.** A worker with `node serve --slots gpu=1` admits one job at a time from that pool. Unlisted pools have no configured limit. Priority and then arrival order determine the next job. A higher-priority replay can promote queued direct work. Running jobs are never preempted. Grants are rechecked at launch.
- **Recovery.** Run IDs pin the matrix and result directory. Each attempt gets a stable ID before transmission. A disconnected controller resumes the same attempt. Only a confirmed failure, timeout or missing expected output can trigger a new attempt within `--max-attempts`. Unknown outcomes, cancellations and authorization refusals require review.
- **Lifecycle.** `matrix pause trial` holds new samples, `matrix resume trial` resumes or restarts the detached controller. Exiting the default terminal leaves the controller running. Foreground `matrix run` can be resumed with the original spec. Reconnect settings can change. Dispatch mode cannot change mid-run.

## Mission consensus

Each explicitly created mission has its own [openraft](https://github.com/databendlabs/openraft) group. The creator is a voter, as are the peers passed via `--member`. Each peer grants a program for that mission or explicitly agrees to vote with `mission allow --mission NAME --peer ID`. The controller can hand off leadership with `mission handoff NAME --to ID`. Leadership conveys no script or agent permissions.

Two voters require both votes for new assignments. Three require two. A timed-out proposal may still commit. Retry the same attempt ID. Identical replays return `fresh: false` and changed proposals fail. A proposal forwarded to a leader must name its authenticated sender. Workers reject direct submissions for replicated missions and run only committed assignments addressed to them.

The group replicates assignments. The active matrix controller, results and usage ledger stay on their original device. Election alone does not move a running matrix. Membership changes and read-only replicas are outside this release.

## Workflows and model decisions

```sh
sundancer workflow save quick --from trial
sundancer workflow show quick
sundancer workflow run quick --id next --repeats 2 --into results-next
```

This example requires enough remaining grant budget. When the original grant is spent, approve a replacement such as `gpu-v2` for the same mission on each saved device. Run `/run quick x2 --grant gpu-v2` to review it interactively or add `--grant gpu-v2` to `sundancer workflow run`. Selecting a grant never creates one. Workflows store versioned matrix specifications, including targets and grant references. They carry no process state, authorization, session or completion markers. Overrides affect only the current run unless saved with `--keep`.

See [Pilot](../../docs/components/pilot.md) for agent selection, quota reads and handoff. For a trusted agent session, see the [MCP catalog](../../docs/mcp.md#tool-reference). Jobs outlive the calling session. The tools themselves never start a model.

## Results and protocol

The worker provides `SUNDANCER_OUTPUT_DIR`, `SUNDANCER_MISSION_ID`, `SUNDANCER_TASK_ID` and `SUNDANCER_ATTEMPT_ID`. Snapshot jobs also receive `SUNDANCER_INPUT_DIR`. Only eligible regular files in the top-level output directory are registered, up to 64. Symlinks, hard-linked files and subdirectories are excluded. Repeat `--output` on the grant to restrict files. `--expect` restricts what the matrix collects and requires.

A failed local download following confirmed success can report `collect_existing`. Resolve the local conflict and run `sundancer matrix resume ID` on the original controller to fetch that same attempt. See [collection recovery](../../docs/workflow.md#collection-recovery).

Results arrive in locked partial files. Downloads can resume at the saved offset. The controller verifies length and SHA-256 before publishing. Conflicting existing files are never silently replaced. `summary.json` retains attempt history. `report.json` and `report.md` recheck raw evidence, distinguish missing samples and compare complete matching groups. The controller records remote progress and cursors together, then confirms terminal evidence with the worker.

The node's local control socket uses a private token in `runtime/control.json`. All remote operations use authenticated Beacon connections. See the [protocol](../../docs/protocol.md) and [storage model](../../docs/data-model.md) for exact fields.

## Trial archives

Run `python3 dev/package.py` to build for the current machine. To prepare macOS and Linux binaries on Apple Silicon, install the Rust targets and the matching `x86_64-linux-musl-gcc` and `aarch64-linux-musl-gcc` cross-compilers. Run from the project root and choose a new destination.

```sh
rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl
python3 dev/package.py --target native --target x86_64-unknown-linux-musl \
  --target aarch64-unknown-linux-musl --out target/trial
(cd target/trial && shasum -a 256 -c SHA256SUMS)
```

Each archive contains the release binary, the [MIT license](../../LICENSE), an [English guide](../../docs/quick-start.md), the [MCP demo](../../examples/agent.py), sample programs and a GPU verifier. Python dependencies for the GPU example are separate. The script uses an explicit file list and remaps Rust source locations under the build user's home and checkout. It excludes state, credentials, experiment results and build logs. Signing and notarization require explicit options. See [distribution](../../docs/distribution.md) for installation, upgrades and preparing a release.

## Development lab

Run from the repository root. The terminal test requires the host binary and Python 3. The Docker labs require Compose and a Linux binary for the container architecture. On Apple Silicon the defaults are `aarch64-unknown-linux-musl` and `aarch64-linux-musl-gcc`. Install the Rust target and matching C cross-compiler before building. Alternatively, set `SUNDANCER_BIN` to an absolute path to a compatible static Linux binary and set `SKIP_BUILD=1`.

```sh
cargo build --locked -p sundancer-cli
python3 dev/m6/terminal.py
sh dev/m2/demo.sh
sh dev/m6/demo.sh
python3 dev/m6/first_run.py
python3 dev/m6/partition.py
python3 dev/m6/host.py --into target/host-comparison
```

The [native host comparison](../../dev/m6/host.py) uses a temporary host identity and a Linux container. This test alone publishes a UDP port on `127.0.0.1`. It pulls a [portable script](../../examples/throughput.sh) over QUIC, checks cache reuse and revokes the share before execution. Both workers pin the approved snapshot. Results include ten input sizes, five repeats per device and independent checks of file digests, rates, ranges and ratios. The measurements include command startup and I/O. macOS uses `shasum` and Linux uses `sha256sum`. This test measures the two commands in their respective environments. Use `--repeats 1` for a shorter run. Supply a new destination for each run.

The [first-run test](../../dev/m6/first_run.py) drives two clean terminals through pairing, on-demand worker startup, approval, results and revocation. The [two-machine demo](../../dev/m6/demo.sh) runs CPU measurements on two private Linux containers and disconnects one during execution. The [three-voter test](../../dev/m6/partition.py) disables multicast, isolates the leader and verifies that only the majority commits. The labs use temporary state and remove their containers by default. For local hardware validation, run `python3 dev/m6/accelerator.py --into target/ffn-local` with a compatible Python environment and a fresh destination.

Run `python3 dev/m6/endurance.py start --dir target/long-check` for a **60-second** job on an isolated network. Progress updates every five seconds. Add `--seconds 72000` to `start` for a 20-hour test with five-minute updates.

Use `check`, `offline` and `online` with the same directory to inspect progress or interrupt the connection. Run `python3 dev/m6/endurance.py collect --dir target/long-check` to wait for completion, reconnect if needed, verify the result and write `passed.json` after cleanup. For manual cleanup, use `finish` once the result arrives or `down` to stop early. See the [long-running work procedure](../../docs/acceptance.md#long-running-work).

The [integration suite](../cli/tests) covers process recovery, authorization, event cursors, corrupted evidence, model-event replay, workflows and real QUIC connections on loopback.
