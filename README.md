<p align="center">
  <img src="docs/brand/sundancer.svg" width="100%" alt="Sundancer">
</p>

<p align="center">
  <strong>Run experiments across your machines. Spend zero tokens waiting.</strong>
</p>

<p align="center">
  <a href="#try-it">Demo</a> &nbsp;·&nbsp;
  <a href="docs/quick-start.md">Pair devices</a> &nbsp;·&nbsp;
  <a href="#bring-in-an-agent">Agents</a> &nbsp;·&nbsp;
  <a href="docs/README.md">Docs</a>
</p>

**Sundancer** brings your Mac, Linux workstation and coding agents into one terminal. Ask Codex on the Mac to plan a parameter sweep. Run it on both machines, then ask Claude Code on Linux to explain the results.

You can close the terminal between those two requests. Sundancer tracks every sample and verifies the files as they arrive. You can also run the whole experiment without an agent.

![Sundancer Mission Control showing six completed samples on each worker and a question ready for analysis](docs/live.png)

*Mission Control after a [run on two Linux containers](dev/m6/first_run.py). Sundancer verified 12 samples with zero model calls. The question is ready to send.*

## Try it

With stable Rust and a C compiler installed, open the interactive demo on one machine.

```sh
git clone https://github.com/aeilot/sundancer.git
cd sundancer
cargo run --locked -- --demo
```

The demo uses simulated data. Press <kbd>Tab</kbd> for Mission Control, <kbd>/</kbd> for commands and <kbd>@</kbd> to pick a device, agent or mission. Press <kbd>Ctrl</kbd>+<kbd>C</kbd> twice to exit.

Run `cargo run --locked` to open your real workspace. For a first live run, try a [five-second local job](crates/ignition/README.md#command-line) or the [two-machine walkthrough](docs/quick-start.md).

## One experiment, two machines

How does input size affect hashing throughput on each device? [Pair the machines and approve the benchmark](docs/quick-start.md) on both. Sundancer connects over a LAN or an existing Tailscale network without SSH or a hosted controller.

Enter this in Sundancer on the Mac.

```text
/run compare mib=1..3 x2 @local @arch --each --expect benchmark.json --id first
```

- **Compare machines.** With `--each`, both machines run all three input sizes twice. You get 12 samples and three comparisons.
- **Split the work.** Omit `--each` to distribute six samples across the two machines.

Review the plan and press **Y** to start. If the connection drops, workers can finish the jobs they already have. Keep the controller awake to dispatch new work.

| Command | What it does |
| --- | --- |
| `/watch first` | Reopen the run |
| `/report` | Verify files and compare measurements |
| `/save quick` | Save the workflow |
| `/run quick` | Repeat it without a model call |
| `/usage` | Check requests, tokens and quota windows |

Look in `~/.sundancer/results/first/` for the approved outputs, `report.md` and `report.json`. Sundancer checks file digests and compares only complete groups with matching scripts, inputs, parameters and units.

## Bring in an agent

Use an existing Codex or Claude Code login on each machine. Ask for a [script draft](crates/pilot/README.md#draft-a-script), describe a goal to plan a run, or ask about the results. The terminal asks before calling a model. You review the script or plan separately before it can run.

For example, [allow one analysis call](crates/pilot/README.md#hand-off-to-another-device) on `@arch` for the `compare` mission, then ask from the Mac.

```text
/analyze @codex @arch/claude Which input had the largest gap?
```

Both agents are eligible. Sundancer checks known quota windows and reset times. If one CLI hits its limit, the other can take over without repeating the experiment. The remote agent receives the question and aggregate results. Each CLI keeps its own credentials.

**What costs tokens?** Drafting, planning and analysis can use your subscription. Scheduling, monitoring, recovery and reports make **zero model calls**. [See how Sundancer records usage and handles missing counts.](crates/pilot/README.md#quota-and-accounting)

## Under the hood

Sundancer ships as a single Rust binary. Pairing establishes device identity. Each worker separately approves the scripts it will run, the files it will share and the agents it will expose. **Native scripts run with the worker user's permissions.** Only approve code you trust.

The MVP supports fixed experiment matrices. Optional [Raft groups](crates/runtime/README.md#mission-consensus) can elect a new leader. The run controller and result files stay on the initiating machine.

<details>
<summary>Explore the Rust workspace</summary>

- [Runtime](crates/runtime/README.md) schedules parameter sweeps and collects results. [Ignition](crates/ignition/README.md) keeps jobs alive after the terminal closes.
- [Beacon](crates/beacon/src/lib.rs) connects peers over QUIC. [Strata](crates/strata/README.md) transfers missing snapshot objects and lets large datasets stay in place.
- [Pilot](crates/pilot/README.md) calls an agent for a single decision and records the usage it reports.

</details>

## Build and verify

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

The [development lab](crates/runtime/README.md#development-lab) covers terminal sessions, network interruptions and a 100-sample CPU run. The [installed CLI test](crates/pilot/README.md#check-the-installed-clis-without-a-subscription) uses fixed local replies. A physical Mac–Arch GPU comparison, Tailscale roaming and successful inference on both subscriptions remain to be verified.

[Build trial archives](crates/runtime/README.md#trial-archives) · [Run the GPU benchmark](crates/runtime/README.md#approve-one-program-on-each-machine) · [Acceptance guide in Chinese](docs/acceptance.md)
