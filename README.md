# Sundancer

**Run one experiment across your own machines, from one terminal.**

Split a parameter sweep between a laptop and a workstation, or run the same inputs on both to compare hardware. Close the terminal while the scripts run. Come back to a verified report, the original samples, and a record of any model usage.

Sundancer is a Rust binary for macOS and Linux. It connects over a LAN or an existing Tailscale network. You can run the entire experiment without SSH, a hosted controller, an API key, or a model call.

[Quick start](#quick-start) · [First CPU experiment](docs/quick-start.md) · [Two-machine setup](crates/runtime/README.md) · [Agent handoff](crates/pilot/README.md) · [Design and validation](docs/README.md)

![Mission Control showing two workers with three completed samples apiece](docs/live.png)

*Captured from two local workers in the [terminal test](dev/m6/terminal.py). The analysis question is still a draft.*

## Quick start

Build with a current stable Rust toolchain and a C compiler. Run from the repository root.

```sh
cargo build --locked -p sundancer-cli
export PATH="$PWD/target/debug:$PATH"
sundancer
```

The default terminal uses real state. Run `sundancer --demo` for an interactive preview with simulated data. Press `/` for commands, `@` for devices, agents and missions, or Tab for Mission Control. Press Ctrl+C twice to leave.

For a first run without a GPU, follow the [two-device CPU example](docs/quick-start.md). To prepare a local trial archive with the optimized binary, examples and a guide, run `python3 dev/package.py`. It writes to a new `target/packages` directory. See [cross-compilation](crates/runtime/README.md#trial-archives) for Linux targets.

### Run a two-machine comparison

Start `sundancer` on both machines. Type `/pair` on the controller and paste the private invitation into the other terminal. Check the device ID in `/fleet` before using `/approve`. On each machine, `/grant` shows who may run the reviewed script, for how long and with which arguments.

[Pair the devices and approve a script](crates/runtime/README.md#two-machine-setup) on each. In this example, `ffn` is the mission, `arch` is the workstation's nickname, and both devices have approved the same [feed-forward benchmark](examples/accelerator.py).

```text
/run ffn batch=1..10 x5 @local @arch --each --expect benchmark.json --id trial
```

Review the devices, script digests, allowed files, execution limits and destination. Press **Y** to start. The two workers will each run ten batch sizes with five measurements per batch. Omit `--each` to split 50 samples across the devices instead.

| In the terminal | What happens |
| --- | --- |
| `/watch trial` | Reopen a run and see progress from both workers |
| `/pause` and `/resume` | Hold or resume new samples while existing work continues |
| `/report` | Recheck files and compare matched measurements |
| `/save quick` and `/run quick x2` | Reuse the experiment with two repeats, without writing YAML |
| `/usage` | Check requests, missing usage reports, tokens and quota windows |

If a grant has reached its execution limit, approve a new one on each worker. Run `/run quick x2 --grant gpu-v2` to use it for a single replay. The saved workflow keeps its original grant.

Each run keeps its raw files, a machine-readable `report.json` and a readable `report.md`. Comparisons require matching script, inputs, parameters and units, with all repeats present. Missing or changed files are reported separately.

### Use an agent only when a decision needs one

Type a goal to ask Codex or Claude Code for a plan. The default is a locally logged-in CLI. With a separate [planning grant](crates/pilot/README.md#hand-off-to-another-device), type `@arch/claude @mission-ffn Compare batches 1 and 2 on both devices and collect benchmark.json` to plan on another computer. Sundancer asks before calling the planner and again before starting jobs. The planner can choose from approved programs. Monitoring, recovery, retries, reporting and script-only workflow replays use **zero model calls**.

To let Claude Code on the workstation help with analysis, grant the controller one call on that machine. Then ask from the same terminal.

```text
/analyze @codex @arch/claude Which batch size had the highest throughput?
```

Pilot ranks eligible CLIs by known quota and reset time. A handoff leaves running jobs alone. Remote analysis receives the question and aggregate measurements. Raw result files and CLI credentials stay on their respective machines. Read the [agent setup and cost controls](crates/pilot/README.md).

### Draft a script once

If you need a new experiment, ask a local CLI to write it. This step can spend tokens. You can also use your own script and skip drafting.

```text
/draft sh @claude Read one positive integer n and write its square to value.txt
```

Review the saved source. A draft has no execution permission. Use `/drafts` to list recent files or `/drafts DRAFT_ID` to reopen an unchanged draft without spending tokens. If it matches the request, replace `DRAFT_ID` below with its `d-…` identifier. This example allows ten executions, enough for five inputs and a replay. Start the local worker with `/node` if it is offline.

```text
/grant squares @local --draft DRAFT_ID --interpreter /bin/sh --arg 1..5 --output value.txt --max-runs 10 --timeout 30
/run squares n=1..5 @local --expect value.txt
/save five
/run five
```

For another device, [share a snapshot](crates/strata/README.md#share-with-another-device) of the reviewed file. That device approves its own copy. Learn how [drafts and model calls](crates/pilot/README.md#draft-a-script) are handled.

## Try the real workflow on one computer

```sh
python3 dev/m6/terminal.py
sh dev/m6/demo.sh
python3 dev/m6/first_run.py
python3 dev/m6/partition.py
python3 dev/m6/host.py --into target/host-comparison
```

The terminal test drives two real sessions with replayed CLI events. The isolated Compose tests run 100 CPU samples, disconnect a worker and test leader loss in a three-voter mission. The [host comparison](dev/m6/host.py) pairs your native macOS or Linux process with a container on a loopback UDP port. It transfers a snapshot, runs 50 samples per device and saves a verified report in a fresh directory. The scripts default to an ARM64 Linux target and require Docker Compose, the Rust target and a musl cross-compiler. See [test prerequisites](crates/runtime/README.md#development-lab).

For a quick local check without Docker, run a five-second job.

```sh
export SUNDANCER_HOME="$(mktemp -d)"
sundancer job start --id sample -- /bin/sh examples/squares.sh odd
sundancer job wait sample
sundancer job logs sample
```

## How it works

| Component | Responsibility |
| --- | --- |
| [Beacon](crates/beacon/src/lib.rs) | Device identity, invitations, discovery and authenticated direct QUIC |
| [Ignition](crates/ignition/README.md) | Local supervision, progress, logs, cancellation and exit evidence |
| [Strata](crates/strata/README.md) | Content-addressed snapshots and per-attempt work directories |
| [Pilot](crates/pilot/README.md) | CLI adapters, quota observations and token accounting |
| [Runtime](crates/runtime/README.md) | Matrices, grants, queues, result collection and optional per-mission Raft groups |

**Trust boundary.** Native scripts run with the worker user's permissions. Only approve code you trust. Pairing grants no execution rights. Script execution, snapshot sharing and remote agent calls have separate permissions.

**Current scope.** The MVP supports fixed experiment matrices. A Raft group can change leaders. The matrix controller and results remain on the initiating machine. A two-voter mission needs both votes for new assignments. Already admitted jobs can finish locally.

## Verification

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

The local validation covers Apple M4 Metal, a native Mac working with a Linux container, isolated multi-node Linux networking, real terminal sessions and deterministic model-event replay. The [installed CLI test](crates/pilot/README.md#check-the-installed-clis-without-a-subscription) runs both Codex and Claude Code against a local server with fixed replies. A physical Mac–Arch CUDA comparison, live Tailscale roaming and successful inference on both subscriptions still require the corresponding hardware and accounts. See the [acceptance guide in Chinese](docs/acceptance.md) for the full procedure.
