<p align="center">
  <img src="docs/brand/sundancer.svg" width="100%" alt="Sundancer">
</p>

<p align="center">
  <strong>Run experiments across your Macs and Linux machines from one terminal.</strong>
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="docs/README.md">Documentation</a> ·
  <a href="CONTRIBUTING.md">Contributing</a> ·
  <a href="LICENSE">MIT license</a> ·
  <a href="README.zh-CN.md">简体中文</a>
</p>

Sundancer is a Rust terminal application for running parameter sweeps on computers you own. Pick a script and a set of inputs, review what each machine will run, then close the terminal. When you return, Sundancer checks the output files and compares measurements from matching runs.

One binary runs on each machine. Workers communicate directly over your private network. **Scheduling, waiting, recovery and reporting make zero model calls.** You can optionally ask Codex or Claude Code to draft an experiment or interpret the results.

![Sundancer shows 56 of 56 samples complete on each of two workers, with no retries or failed jobs](docs/v1-terminal.svg)

*In this [recovery test](dev/v1/portable.py), a Mac and a Linux container finished 100 samples while the controller was stopped. On restart, the controller selected two inputs for 12 more measurements.*

## Quick start

This checkout contains the **1.0.0 release candidate**. Build from source with current stable Rust and a C toolchain on macOS or Linux. If you have a 0.1.0 workspace, [back it up before upgrading](docs/distribution.md#upgrade-a-010-workspace).

```sh
git clone https://github.com/aeilot/sundancer.git
cd sundancer
cargo build --locked -p sundancer-cli
./target/debug/sundancer
```

To explore the interface with simulated data, run `./target/debug/sundancer --demo`. To run a real experiment on one machine, enter these commands in Sundancer, one at a time.

```text
/node
/start @local
```

Read the [included shell script](examples/throughput.sh) to the end. Press **Y** to authorize it, then confirm the six-sample plan. Run `/report` when it finishes. You should see **6 / 6 verified**. Open `/usage` to check model requests.

The script measures hashing throughput for three input sizes, twice each. The default results directory is `~/.sundancer/results/RUN_ID/`. It contains the original files, `report.md` and `report.json`.

> [!IMPORTANT]
> Native scripts run with the worker account's file and network permissions. Review the exact source, arguments and output scope before approving. Pairing a device grants no execution rights. [Read the security model](SECURITY.md).

## Add a second machine

[Pair the devices](docs/quick-start.md#pair-once) over a LAN or an existing Tailscale network. On the controller, enter `/pair` and press **C** to copy the invitation. Paste it on the other device and check the owner ID. Back on the controller, press **R** to review the request and verify the other device's full ID before approving.

Once paired, run `/doctor` and `/start`. The other machine reviews the script with `/review`. Confirm the plan on the controller to run six samples per device and compare three pairs of measurements.

| To do this | In the terminal |
| --- | --- |
| Reopen a pending review | `/sent` and `/launch ID` on the sender, `/inbox` on the worker |
| Find a previous run | `/runs`, then `/watch ID` |
| Recover a stopped controller | `/resume ID` on the original machine |
| Save and repeat the experiment | `/save quick`, then `/run quick --offline` |
| Check files and compare results | `/report` |

**Wait for `All samples received` before going offline.** Each awake worker can finish its accepted queue. Collection, retries and selection of the next stage need the controller. Closing the terminal leaves background jobs running. Sleeping a machine suspends its own work.

For a larger experiment, [run a two-stage sweep](docs/experiments.md). The first target ranks ten inputs by mean throughput. Both machines then repeat the best two inputs, keeping the new measurements separate from the original results.

## Optional coding agents

With a configured local Codex or Claude Code CLI, try the following in Sundancer.

```text
/design @codex @local @mission-math Square 2 and 3 twice and write value.txt
```

Sundancer asks before calling the model. You review the proposed source and the run plan separately. After execution, use `/analyze @claude What did the measurements show?` or [hand off to an authorized agent on another machine](crates/pilot/README.md#hand-off-to-another-device). Each CLI uses its own login and quota.

## Project resources

- [User guides and reference](docs/README.md) · [Troubleshooting](docs/troubleshooting.md) · [Support](SUPPORT.md)
- [Architecture](docs/concepts.md) · [Contributing and tests](CONTRIBUTING.md) · [Code of conduct](CODE_OF_CONDUCT.md)
- [Changelog](CHANGELOG.md) · [Packaging and upgrades](docs/distribution.md) · [Security reporting](SECURITY.md)

Sundancer is distributed under the [MIT license](LICENSE).
