# Sundancer 1.4 · A distributed agent harness for machines you own

Use an existing MCP client, the terminal or the shell to run approved programs across macOS and Linux. Each worker keeps its own grants and task history. Start with a disposable demo, a direct task or a repeatable experiment.

**Installed with a package manager?** Run `sundancer`, then enter `/setup` to configure a local agent or `/node` and `/start @local` to try a CPU experiment without a model account. Use `sundancer` wherever this guide shows `./sundancer`. The [two-worker demo](https://github.com/aeilot/sundancer/tree/v1.4.0#try-two-workers-on-one-machine) also needs the example scripts from the repository.

## Try the harness

In a verified, extracted archive, use Python 3.9+ to try both workers on loopback. From a source build, substitute `./target/debug/sundancer` for `./sundancer`.

```sh
python3 -B examples/agent.py ./sundancer
```

The client reads a shared snapshot and asks each worker to check a script. It reconnects in read-only mode to retrieve both outputs. Expect `2 verified results, 0 model calls.` All identities and permissions for this demo are temporary.

| Goal | First command in the terminal UI | Expected result |
| --- | --- | --- |
| Set up Codex or Claude Code | `/setup` | Check the CLI, choose a default agent or preview the MCP server and skill |
| Connect an MCP client | `/mcp` | Server command and workspace for your client |
| Inspect a worker | `/node`, then `/grants` and `/tasks @local` | Programs and direct tasks visible to this device |
| One computer | `/node`, then `/start @local` | 6 verified samples |
| Mac and Linux | `/pair` on both devices, then follow the pairing steps | 12 verified samples and 3 comparisons |
| One conversation for many devices | `/chat bench` | Reviewed tasks and results in a single mission |
| Inspect background work | `/activity` | Recent tasks, matrices and pipelines |

Each device keeps a separate identity and results directory. Before upgrading, stop old workers and controllers and back up the complete home, including SQLite companion files. To try 1.4 in a separate workspace, set `export SUNDANCER_HOME="$HOME/.sundancer-quickstart"` before starting on each device.

## Start on each device

**From source**, build with `cargo build --locked -p sundancer-cli`. Stay in the repository root and use `./target/debug/sundancer` wherever this guide shows `./sundancer`.

**From an archive**, check `uname -sm`. Use `macos-arm64` for Apple Silicon, `linux-x86_64` for Intel or AMD Linux and `linux-arm64` for 64-bit Arm Linux. Verify the archive against a trusted copy of `SHA256SUMS` before extraction. Local Mac builds are unnotarized unless the distributor explicitly signed and notarized them. Open a terminal in the extracted directory.

Use the same version on both devices. Run these commands in a shell, then enter the slash commands in the Sundancer interface.

```sh
./sundancer --version
./sundancer node id
./sundancer
```

Keep each device's ID handy. The default workspace is `~/.sundancer`. Press **Tab** to toggle the device panel, **/** for commands and **Esc** to close a preview.

When a preview says `Read to end`, use **↓**, **Page Down** or **End** to reach the last line before confirming. Edit commands with **←**, **→**, **Home**, **End** and **Delete**. On an empty line, **↑** restores the last failed command when the footer offers it. Invitations, notes and model prompts are excluded. Paste one command at a time. Line breaks separate arguments without submitting the command.

**Native scripts run with the worker account's file and network permissions.** Check the caller, code and allowed arguments on each device before granting access.

## Set up local agents

Codex and Claude Code are optional. You can pair machines, run approved programs and read results without either CLI. Startup looks for executables on your local `PATH`. It makes no model requests.

1. Enter `/setup`, or press **S** in `/agents`, to check versions and sign-in status. Choose a row with **↑↓**.
2. If a tool is missing, press **Enter** to review the installation command and executable path. Sundancer uses a Homebrew cask on macOS when available, otherwise global npm. If neither is available, install the CLI yourself and reopen Sundancer from a shell that can find it.
3. Press **Y** to approve the displayed action or **Esc** to go back. Sign-in requires a separate review. Enter credentials only in the agent's own login flow.
4. Press **R** to rescan. On a signed-in row, press **Enter** to save the default agent. Select **Auto** in `/agents` to undo that choice.

To use Sundancer from your agent, select an installed CLI in `/setup`. Press **I** to preview all MCP tools or **O** for read-only access. Review the executable, workspace and skill destination. Press **Y** to register the user-level MCP server and install the bundled skill, or **Esc** to cancel. In a new session invoke `$sundancer` in Codex or `/sundancer` in Claude Code. Use **U** to review disconnection. See [setup and removal](https://github.com/aeilot/sundancer/blob/main/docs/mcp.md#codex-and-claude-code) for commands and paths.

Custom commands set with `SUNDANCER_CODEX_BIN` or `SUNDANCER_CLAUDE_BIN` are left for you to manage. A signed-in CLI may still show `no quota data`. Check `/usage` for limits the CLI has reported.

## Work in one conversation

Use `/language` to choose English, 简体中文 or Auto. Save a choice with `/language zh`, `/language en` or `/language auto`. The startup override `SUNDANCER_LANG` uses the same values. Auto checks `LC_ALL`, `LC_MESSAGES`, then `LANG`. Commands, program arguments, file contents and agent replies keep their original text.

Open `/chat bench` and ask a question. Review the context and agent before sending. Watch elapsed time and any draft answer the local CLI sends. The final answer and proposed plan appear after validation. Some CLIs only send the complete answer at the end. The mission stays selected across restarts. Use `/chat off` to return to runs.

1. If you need permission, use `/request @arch` or press **Enter** when the master offers that action. Choose a local Python or shell script, expected output names, optional literal arguments and a timeout. Separate values with spaces and quote any value containing a space. A path goes in its own field without quotes.
2. Read the source and limits through the end. **Y** sends the reviewed bytes for a single run. For a remote worker, the operator opens `/review`, checks the full source and permissions, then approves or declines. A native process can access the worker account's files and network. Approve only trusted code.
3. Wait on the controller or return later with `/sent` and `/launch ID`. Review the proposed plan and press **Y** to start. **Esc** keeps the proposal for `/plan`. This workflow does not need a model.

Open `/alerts` for recent results and pending approvals across missions. Opening the list marks the displayed notifications read. Select one to inspect the work. Reading a notification never starts a task.

## Read a conversation

Open Sundancer with the same controller home to read saved answers, including analyses from 1.1. Reopening a conversation makes no model calls.

For a [mission conversation](https://github.com/aeilot/sundancer/blob/main/docs/pipelines.md), enter `/chat bench` and describe work for the approved devices. Review the request to the local master, then review the plan separately. `/chats` lists saved conversations and pending plan counts. `/plan` reopens a proposal. `/activity` shows progress. `/chat off` returns to the experiment view. Use `/pipeline start examples/pipeline.json` for a model-free example once both workers have the documented CPU grants. `/pipeline ID` shows the branches and their results.

Open `/theme` and press **↑↓** to preview colors on a sample conversation, a grant warning and task status. **Enter** applies the highlighted theme for this session, **S** saves it for this workspace and **Esc** cancels. Previewing a theme starts no work.

| Style | Theme names for `/theme NAME` |
| --- | --- |
| Original | `dark`, `light`, `mono` |
| High contrast on black | `midnight` |
| Cool and dark | `nord`, `tokyo-night`, `mocha`, `dracula` |
| Warm or green | `gruvbox`, `forest` |
| Light | `latte`, `solarized-light`, `rose-pine-dawn` |

For example, `/theme mocha` applies Catppuccin Mocha. Use `/theme save` to remember the current theme or `/theme save nord` to choose and save Nord. `/theme reset` clears the preference and repeats startup detection.

At startup a valid `SUNDANCER_THEME` wins. Otherwise a nonempty `NO_COLOR` or `TERM=dumb` selects monochrome, followed by the saved choice in `SUNDANCER_HOME/terminal-theme`, then a light background hint from `COLORFGBG`. The fallback is dark. Color themes have separate truecolor and xterm 256-color palettes.

| Goal | Action |
| --- | --- |
| Find an answer | Open `/runs`, choose a row with an analysis, then press **Enter** to switch runs or **H** to read its history without switching. |
| Read a long answer | **PgUp** and **PgDn** scroll the conversation. **Home** and **End** jump to the beginning or end when the prompt is empty. |
| See what you can do | Press **↓** or **Enter** on an empty prompt. Use **↑↓** to choose an action. |
| Change what a message does | **Shift+Tab** cycles through **New plan**, **Analyze results** and, after an analysis or design, **Follow up**. The arrow marks the active mode. You can still use slash commands directly. |
| Check a worker or task | At 100 columns or wider the panel opens alongside the conversation. **Tab** toggles it. In narrower windows **Tab** switches between the two views. |

After an analysis, the answer stays on the main screen. If the prompt is idle it switches to **Analyze results**. **Follow up** also includes the previous question and summary for review. Confirm the recipients and the excerpt before sending. Starting the terminal or switching runs restores **New plan**. Navigation and reading history make no model requests.

`/history ID` includes local notes. In the shell, `./sundancer history ID --full` includes findings and suggested next steps. Omit `--full` for the original summary format. Replace `ID` with a run ID.

The terminal checks saved routes to paired workers in the background. It shows new grants after the first successful check. Open `/grants`, select a program and press **Enter**. **T** prepares a draft if attempts remain. **L** lists visible tasks for that mission. Starting a task still requires review. The panel follows the latest direct task you open in this session. If it shows `last known`, reopen the task to refresh it.

## Run a direct task

Read `examples/check.sh` and `examples/squares.sh`. In a shell in the extracted directory, pin both files. The first script runs a syntax check on the second.

```sh
./sundancer snapshot create --name review --file check.sh=examples/check.sh --file candidate.sh=examples/squares.sh
./sundancer
```

In the UI, enter each command and confirm the grant and task separately.

```text
/node
/grant ci @local --id syntax --snapshot review --run check.sh --interpreter /bin/sh --output check.txt --timeout 15 --max-runs 3
/task @local ci syntax smoke
/tasks @local ci smoke
```

Wait for `succeeded`. Run `./sundancer task read-result --mission ci smoke check.txt` from a shell in the same workspace. Repeating the same task recovers the receipt. To make a new attempt, choose another task ID.

If you have already connected your agent, ask it to call `list_devices`, `list_programs` and `list_tasks`, then read the result of `smoke`. For manual setup, open `/mcp` and configure a trusted client with the displayed executable, argument `mcp` and the same workspace. Add `--read-only` to prevent task starts and cancellation. Both modes can read shared content. See the [MCP tool reference](https://github.com/aeilot/sundancer/blob/main/docs/mcp.md) for remote grants and snapshot shares.

## Run on one computer

1. Enter `/node` and wait for the worker to start. A previously started worker can be reused.
2. Enter `/start @local`. Read the script to the end using Page Down or the arrow keys. Press **Y** to approve it. Check that the plan lists only the local device and six samples. Press **Y** again to start.
3. When the run completes, enter `/report`. Look for `6 / 6 verified`. Use `/usage` to check for zero new model requests.
4. For one more run within the grant, use `/save quick` and then `/run quick --offline`. If you only want a single device, skip to **Find results and stop a worker** below.

## Check LAN discovery

This optional check works before or after pairing. Enter `/node` on the Mac and find its full ID under `this device` in `/fleet`. On Linux, run the following command in a shell. If the terminal UI is open, use `/quit` to return to the shell. The worker keeps running.

```sh
./sundancer node discover --seconds 5
```

Look for the Mac's ID in `endpoint` and at least one address in `addresses`. An empty array (`[]`) means the scan found no other advertising devices in that interval. Check that the Mac worker has mDNS enabled and the LAN allows multicast. Pairing can still work using an address in the invitation.

Discovery finds candidate addresses. Reopen the terminal with `./sundancer` and compare the two full device IDs before approving.

## Pair once

1. Run matching 1.4 or newer workers on both devices. Open `/pair` on both and keep the windows open. On Linux select the Mac with **↑↓** and press **Enter**. Discovery skips the local identity and addresses assigned to this machine.
2. Check both full IDs and press **Y** on Linux. On the Mac press **R**, check both IDs and press **Y** to approve or **N** to reject. Wait for both devices to show the pairing.
3. If discovery is unavailable or a peer says `Invitation only`, press **M** on the Mac to open a five-minute invitation or **C** to create and copy one. Send it privately. On Linux paste it at an empty prompt, press **Enter**, check the owner ID and press **Y**. On the Mac review with **R** or `/fleet` and approve only the expected identity.
4. On the Mac, type `/name @PREFIX arch` with the Linux ID prefix. On Linux, type `/name @PREFIX mac` with the Mac ID prefix.
5. Run `/doctor @arch` on the Mac and `/doctor @mac` on Linux. Each side should show the other worker's platform, version and available interpreters. These checks run no scripts and make no model calls.

Copy uses `pbcopy` on macOS, `wl-copy` on Wayland, or `xclip` or `xsel` on X11. Invitations stay hidden by default. Press **V** in the invitation panel to show or hide the selectable text starting with `sd1.`. A successful copy hides it again. **Ctrl+C** keeps its usual exit behavior.

Once paired, press **Enter** to inspect the device and **N** to give it a local name. You can reopen the panel with `/device @arch`. Use **G** for grants, **A** to request access, **T** for tasks and **R** to refresh. The panel shows observed CPU, GPU vendor, memory, load, runtimes and authorized analysts. It cannot confirm GPU drivers or reveal an unshared agent account.

If one device immediately shows `sd1.` across the terminal, it is using the older manual invitation screen. Copy the invitation there, then paste it into the other device's empty prompt. After upgrading, check `./sundancer node status` and run `./sundancer restart` in the original workspace on each device. The terminal equivalent is `/restart` with confirmation. Closing the interface leaves the worker running. Restart replaces an idle background worker started by Sundancer, or starts a default worker if none is running. It refuses a busy or externally managed worker. Keep custom `node serve` flags by restarting that process yourself.

For a manual invitation, **Esc** stops polling on the joining device. The owner may still see the request until it expires. The owner can also use `/approve PREFIX` or `/reject PREFIX` with at least eight unique leading characters of the device ID.

Pairing starts the workers on demand. If they are stopped later, use `/node`. A running worker outlives its terminal. To use an existing Tailscale network, start the workers in separate terminals with `./sundancer node serve --bind 0.0.0.0:7400 --no-mdns` before pairing. Enter `/join --via HOST:7400` using the Mac's private address, then paste the invitation. You can check and edit the address while the invitation stays hidden. On the Mac, use `/route @arch HOST:7400` with the workstation's address.

## Try the built-in experiment

1. On the Mac, enter `/doctor`. Check that both workers are reachable and have `sh`. This check never launches an agent or a script.
2. Enter `/start`. With more than two paired devices, specify `/start @local @arch`. Read the source, recipients and limits. Scroll to the end with Page Down or the arrow keys. Press **Y** to grant local execution and share a review request. Esc backs out.
3. On Linux, enter `/review`. Check the caller ID, script, arguments and output, then approve at the end of the source. If several requests are waiting, use `/inbox` followed by `/review ID`. Use `/decline ID` to refuse.
4. On the Mac, check the plan for 12 samples. Press **Y** to start. If you closed the terminal before this step, use `/sent` and `/launch ID` to reopen the same proposal.
5. Wait for `All samples received` before disconnecting the Mac. Workers continue one sample at a time while awake. The Mac needs to be awake for its own work. The terminal can be closed with Ctrl+C twice. The controller collects results on reconnect. Use `/resume` if the controller itself stopped.
6. Reopen Sundancer, check `/report` and look for 12 verified samples and three comparisons. `/save quick` and `/run quick --offline` allow one replay within the original 24-hour grant. `/usage` should show no new model requests.

The script hashes zeros for roughly one second per sample. It uses `shasum` and Perl on macOS and `sha256sum` and `/proc/uptime` on Linux. Timings include the hash utility, process startup and I/O.

## Find results and stop a worker

Open `/results` in a chat, `/results ID` for a pipeline, `/results run ID` for a matrix or `/results task` for the selected direct task. **V** opens results from a task or pipeline. In a file, use **←→** for CSV columns and **V** for raw or formatted text. UTF-8 text previews are limited to 128 KiB. Larger files are verified during download. Press **D**, check the destination and confirm to save a copy. The default is `sundancer-<first 12 digest characters>/FILENAME` in the current directory. Set `SUNDANCER_DOWNLOADS` to an absolute directory to change it. Existing files are preserved.

Use `/jobs` and `/logs JOB` or `/logs JOB --stderr` to read the last 32 KiB of local output. Logs are separate from shared results.

`/runs` lists run IDs. Use `/watch ID` to switch to one, then `/report` to recheck the collected files. With the default home, find `report.md`, `report.json` and per-sample files under `~/.sundancer/results/RUN_ID/`. For a custom home, use `$SUNDANCER_HOME/results/RUN_ID/`.

On each worker, `/grants here` lists grants. `/revoke ID` prevents new launches and downloads under a grant, leaving running processes alone. Collect the results you need before revoking.

`/quit` closes the terminal. The worker stays available for more work. To stop a worker that `/node` or pairing started, wait for your runs to finish, use `./sundancer job list` in a shell with the same home, then `./sundancer job cancel JOB_ID` with the matching `node-` job ID. A foreground `node serve` process can be stopped with Ctrl+C in its own terminal.

## Share your own experiment

To measure ten input sizes five times per device and retest the two best inputs, run this on the Mac from the extracted directory.

```text
/send score @local @arch mib=1..10 x5 --script examples/throughput.sh --output benchmark.json --timeout 30 --top 2 --retest 3
```

Follow the same review steps as above. The first device ranks inputs by mean throughput. After all 100 initial samples verify, each device repeats the two winners three times, for 112 samples in all. Keep the controller available between stages. Reports separate both rounds. `/send` defaults to one full run. Use `--copies 2` to budget for one additional run.

## Optional manual setup

Use these steps when you want to grant an existing file on each machine yourself. Start with freshly paired workspaces, or revoke old grants for `compare` first. Choose unused run and workflow names if you already ran the examples above.

Read `examples/throughput.sh` on both machines. Check that the caller ID belongs to the Mac and both copies have the same script digest. The following limits allow six samples on each machine plus one replay.

On the Mac, enter this line in Sundancer.

```text
/grant compare @local --id cpu --script examples/throughput.sh --interpreter /bin/sh --arg 1..3 --output benchmark.json --max-runs 12 --timeout 30
```

On Linux, grant access to the Mac.

```text
/grant compare @mac --id cpu --script examples/throughput.sh --interpreter /bin/sh --arg 1..3 --output benchmark.json --max-runs 12 --timeout 30
```

### Run from the Mac

```text
/run compare mib=1..3 x2 @local @arch --each --expect benchmark.json --id first
```

Expect 12 samples with two repeats per input on each device. Press **Y** to begin. Watch progress in Mission Control. If the panel is hidden, press **Tab**. Press Ctrl+C twice to leave while the background controller continues. Keep the computer awake to schedule new work.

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

Use `/agents` to choose a default planner or add `@codex` to one goal to use only the local Codex CLI. On the controller, `/refresh` reads Codex quota without making a model request. Check `/usage` afterward. An agent marked `unknown` has no current quota data in this workspace. Claude Code reports limits through normal CLI events or its status line.

For a goal using an existing grant, **Y** at `Ask Pilot for a plan?` sends the goal and program details to the selected planner. That request can consume subscription quota. To preview only, press **Esc** at `Review plan`. Pressing **Y** there starts the work.

With a logged-in local Codex or Claude Code CLI, try `/design @codex @local @arch @mission-math Square 2 and 3 twice and write value.txt`. Review the script and proposed matrix before sharing. For a draft alone, use `/draft sh @claude GOAL`. A plain-language goal can also plan from existing grants.

`/analyze @codex QUESTION` requests an analysis of the current run. `/history` reads saved exchanges. `/note TEXT` is local. To share the last question and summary, use `/followup @arch/claude QUESTION` and check the excerpt before confirming. These CLI calls can consume subscription quota. A remote CLI requires its own `agent allow` grant. Keep login credentials on their original machine.

## More information

See the [project documentation](https://github.com/aeilot/sundancer/tree/main/docs) for operating guides and the [security page](https://github.com/aeilot/sundancer/security) for private reports. The project is distributed under the MIT license. The full notice is in `LICENSE` at the root of the source tree and in each v1 archive.
