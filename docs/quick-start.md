# Your first Sundancer experiment

Run the same experiment on a Mac and a Linux workstation. One terminal controls the work. The first run needs no GPU, SSH login or model subscription.

## Start on each device

Choose the archive for the operating system and CPU shown by `uname -sm`. Use `macos-arm64` for Apple Silicon, `linux-x86_64` for Intel or AMD Linux and `linux-arm64` for 64-bit Arm Linux. Check the archive against a trusted copy of `SHA256SUMS` before extraction. These local builds are intended for testing. They are not notarized.

Open a terminal in the extracted directory on each computer. When running from a source checkout, first use `cargo build --locked -p sundancer-cli` and substitute `./target/debug/sundancer` for `./sundancer` below.

```sh
./sundancer --version
./sundancer node id
./sundancer
```

Keep each device's ID handy. Use a separate home directory per device. The default is `~/.sundancer`. You can set `SUNDANCER_HOME` before startup to choose another workspace.

## Pair once

1. On the Mac, type `/pair`. Send the invitation privately to the other device. It expires in five minutes.
2. On Linux, paste the invitation into Sundancer. Check the owner ID against the Mac, then press **Y**.
3. Open `/fleet` on the Mac and compare the pending identity with the Linux ID. Use `/approve PREFIX` with the first eight characters of that ID. Wait for both devices to show as paired.
4. On the Mac, type `/name @PREFIX arch` with the Linux ID prefix. On Linux, type `/name @PREFIX mac` with the Mac ID prefix.

Pairing starts the workers on demand. If they are stopped later, use `/node`. A running worker outlives its terminal. To use an existing Tailscale network, start the workers in separate terminals with `./sundancer node serve --bind 0.0.0.0:7400 --no-mdns` before pairing. Join with `/join --via HOST:7400 INVITATION` using the Mac's private address. On the Mac, use `/route @arch HOST:7400` with the workstation's address.

## Approve one reviewed program

Read `examples/throughput.sh` on both machines. It hashes a fixed number of MiB of zeros for roughly one second. It uses `shasum` and Perl on macOS and `sha256sum` and `/proc/uptime` on Linux. Timings include the hash utility, process startup and I/O. They do not isolate CPU performance.

**Native scripts have the worker account's permissions.** Approve only code you trust. Check that the caller ID belongs to the Mac and both copies have the same script digest. The following limits allow six samples on each machine plus one replay.

On the Mac, enter this line in Sundancer.

```text
/grant compare @local --id cpu --script examples/throughput.sh --interpreter /bin/sh --arg 1..3 --output benchmark.json --max-runs 12 --timeout 30
```

On Linux, grant access to the Mac.

```text
/grant compare @mac --id cpu --script examples/throughput.sh --interpreter /bin/sh --arg 1..3 --output benchmark.json --max-runs 12 --timeout 30
```

## Run from the Mac

```text
/run compare mib=1..3 x2 @local @arch --each --expect benchmark.json --id first
```

Expect 12 samples with two repeats per input on each device. Press **Y** to begin. Tab opens Mission Control. Press Ctrl+C twice to leave while the background controller continues. Keep the computer awake to schedule new work.

- Reopen Sundancer and enter `/watch first`. Once complete, `/report` should show 12 verified samples and three comparisons.
- Find the original files and `report.md` in `~/.sundancer/results/first`, or under `$SUNDANCER_HOME/results/first` when using a custom home.
- Use `/save quick` followed by `/run quick` to repeat the same experiment. Check `/usage` before and after. No agent requests are needed.
- Use `/revoke cpu` on both workers once finished. This stops new submissions and downloads under this grant. Files already collected remain available.

For another run after the budget is spent, review a new grant with a fresh ID on each device. Use `/run quick --grant NEW_ID` to select it for one run.

## Optional GPU check

Use a Python environment with NumPy and PyTorch that supports MPS on macOS or CUDA on Linux. Run this from the extracted directory with a fresh destination.

```sh
SUNDANCER_BIN="$PWD/sundancer" python3 dev/m6/accelerator.py --into ./gpu-check
python3 dev/m6/accelerator.py --verify ./gpu-check/report.json
```

This checks 50 local measurements. For a paired comparison, review `examples/accelerator.py` on both devices. Find the active interpreter path with `python3 -c 'import sys; print(sys.executable)'`. In Sundancer replace `/path/to/python` with that absolute path on each device. Use `@local` on the Mac and change it to `@mac` on Linux.

```text
/grant ffn @local --id gpu --script examples/accelerator.py --interpreter /path/to/python --arg 1..10 --timeout 120 --output benchmark.json --max-runs 50
```

On the Mac, start the 100-sample comparison.

```text
/run ffn batch=1..10 x5 @local @arch --each --expect benchmark.json --id gpu
```

After completion, check the report in a shell on the Mac. Use the actual results directory if you set a custom home. The paired check requires both Metal and CUDA.

```sh
python3 dev/m6/accelerator.py --paired --verify "$HOME/.sundancer/results/gpu/report.json"
```

## Optional agents

With a logged-in Codex or Claude Code CLI, `/draft sh @claude GOAL` can save a script for review. A plain-language goal proposes a matrix of approved programs. `/analyze @codex QUESTION` requests an analysis of the current run. These steps can consume subscription quota. The terminal asks before a model request. A remote CLI requires its own `agent allow` grant. Keep login credentials on their original machine.
