<p align="center">
  <img src="docs/brand/sundancer.svg" width="100%" alt="Sundancer">
</p>

<p align="center">
  <strong>A distributed agent harness for machines you own.</strong>
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="docs/mcp.md">MCP tools</a> ·
  <a href="docs/README.md">Documentation</a> ·
  <a href="CONTRIBUTING.md">Contributing</a> ·
  <a href="README.zh-CN.md">简体中文</a>
</p>

Ask one agent to run an approved check on your Mac and Linux workstation. Sundancer dispatches the tasks, verifies returned files against the workers' SHA-256 receipts and keeps each result available after you close the terminal.

**[New in 1.4](https://github.com/aeilot/sundancer/releases/tag/v1.4.0)** · Open [one mission conversation](docs/pipelines.md) with `/chat bench`. Ask for work across multiple devices, review the plan and come back to the same conversation for results. Use [the example pipeline](examples/pipeline.json) for a repeatable three-stage check without a model.

Sundancer connects an existing Model Context Protocol (MCP) client to the same tasks you can inspect from the terminal or CLI. Each machine runs one Rust binary. Workers communicate directly over a private network and decide which programs, arguments and files to share.

| What you need | How Sundancer handles it |
| --- | --- |
| Find a machine for a job | `list_devices` shows paired identities. `list_programs` checks a worker's platform, approved programs and remaining budget. |
| Run a background task | `start_task` accepts a grant and positional arguments. A replay with the same task ID and inputs returns the original attempt. |
| Reconnect after closing the client | `list_tasks` and `task_status` recover progress, exit state and outputs. `cancel_task` requests a stop. |
| Inspect a file | `list_files` and `read_file` use an explicit snapshot share. `read_result` retrieves a verified task output. |
| Compare many inputs | [Parameter sweeps and saved workflows](docs/experiments.md) handle repetition, retries, offline queues and reports. |

## Quick start

Install Sundancer on each machine. Choose one method per device.

| Install with | Command | Requirements |
| --- | --- | --- |
| [npm](https://www.npmjs.com/package/sundancer) | `npm install -g sundancer` | Prebuilt for Apple Silicon and Linux x86-64 or ARM64 |
| [Cargo](https://crates.io/crates/sundancer-cli) | `cargo install --locked sundancer-cli` | Builds from source with stable Rust and a C toolchain on macOS or Linux |

Prefer [Homebrew](https://github.com/aeilot/homebrew-tap) or [uv](https://pypi.org/project/sundancer/)? Use `brew install aeilot/tap/sundancer` or `uv tool install sundancer`. [GitHub Releases](https://github.com/aeilot/sundancer/releases/tag/v1.4.0) also has standalone archives and [Linux packages](docs/distribution.md#linux-packages).

Run `sundancer --version` to check the installation, then run `sundancer` to open the terminal. For a local CPU experiment, enter `/node` and then `/start @local`. To connect another device, enter `/pair`. Neither requires a model account.

Use [`/setup`](docs/quick-start.md#set-up-local-agents) to check Codex and Claude Code, review installation and sign-in separately and choose a default agent. Startup only checks executable paths.

### Try two workers on one machine

The [demo client](examples/agent.py) uses your installed binary and Python 3.9+ with no extra dependencies. The checkout supplies the example scripts.

```sh
git clone --depth 1 --branch v1.4.0 https://github.com/aeilot/sundancer.git
cd sundancer
python3 -B examples/agent.py "$(command -v sundancer)"
```

The demo pairs two temporary workers on loopback, reads a shared script and runs a [shell syntax check](examples/check.sh) on both. It closes the MCP session and uses a new read-only session to recover the results. Look for **`2 verified results, 0 model calls.`** Both workers use the host OS. The demo leaves your regular workspace alone.

## Connect your agent

Sundancer includes a [skill and MCP setup for Codex and Claude Code](docs/mcp.md#codex-and-claude-code). The skill comes with CPU and GPU benchmarks. Run `sundancer setup codex` or `sundancer setup claude` to preview the user-level changes. Repeat with `--apply` to install. Alternatively, in the terminal's `/setup` screen, select an installed agent, press **I** for all tools or **O** for read-only access, then review and press **Y**.

For a persistent local example, inspect [check.sh](examples/check.sh) and [squares.sh](examples/squares.sh). Pin both files and open the terminal from the repository root.

```sh
sundancer snapshot create --name review --file check.sh=examples/check.sh --file candidate.sh=examples/squares.sh
sundancer
```

Enter these commands one at a time. Review the grant before pressing **Y**.

```text
/node
/grant ci @local --id syntax --snapshot review --run check.sh --interpreter /bin/sh --output check.txt --timeout 15 --max-runs 3
/mcp
```

In a new session, invoke `$sundancer` in Codex or `/sundancer` in Claude Code. For [manual setup](docs/mcp.md#connect-a-client), use the executable and workspace shown by `/mcp`. The request below needs full tools.

> Check which programs I can run on @local. Use the syntax grant in mission ci to start task smoke. When it finishes, read check.txt and tell me the exit code.

You can follow the same task without a model. In the terminal UI, enter `/task @local ci syntax smoke`, confirm, then use `/tasks @local ci smoke`. Reusing the same request does not spend another run.

> [!IMPORTANT]
> Pairing grants no execution rights. Native programs run with the worker account's file and network permissions. Review source, arguments and output scope before approving. Even a read-only client can receive private data. [Security model](SECURITY.md#trust-boundaries)

## Add a second machine

Open [`/pair`](docs/quick-start.md#pair-once) on both devices. On Linux, select the Mac, press **Enter**, compare both full IDs and press **Y**. On the Mac press **R** to review and **Y** to approve. For a private invitation press **C** on the Mac. This also works on 1.3 and on networks without multicast.

After pairing, press **Enter** to check the worker and **N** to name it `arch`. Open `/device @arch` for hardware, load, available programs and recent tasks. If the old worker is still running after an upgrade, [restart it](docs/troubleshooting.md#restart-a-worker-after-an-upgrade) with `sundancer restart` on that machine. The worker can [approve a program and share selected files](docs/mcp.md#use-a-second-machine) independently. Use `/tasks @arch` to see direct tasks submitted from this controller.

## Coordinate tasks

Use `/request @arch` to share one script for review. The worker approves it in `/review`, then you confirm the exact plan on the controller. With grants in place, try [the two-worker walkthrough](docs/pipelines.md#ask-one-master). Each proposed plan shows its devices, budgets and dependencies before you start it. See `/activity` for pipelines, direct tasks and matrix runs, or `/pipeline ID` for individual branches. Workers can also provide a [separately authorized analysis](docs/pipelines.md#authorize-a-separate-analyst). A model's reply cannot create new grants.

The terminal reopens your last mission. Use `/alerts` for pending decisions and results across missions, `/results` to inspect verified files, and `/language` to switch between English and 简体中文. See [terminal controls](docs/quick-start.md#work-in-one-conversation).

## Experiments and optional model calls

For a built-in CPU experiment, enter `/node` and `/start @local`. Read the script, approve it and confirm the six-sample plan. Use `/report` to check for **6 / 6 verified**. [Compare two devices](docs/quick-start.md#try-the-built-in-experiment) or [repeat the best inputs](docs/experiments.md) when you need more samples.

![Two workers finish 56 samples each, including the retest stage](docs/v1-terminal.svg)

*In this [recovery test](dev/v1/portable.py), a Mac and a Linux container completed 100 samples while the controller was stopped. On restart the controller selected two inputs for 12 more measurements.*

Sundancer makes no model calls to schedule, wait for or verify work. Your MCP client controls its own model usage. Separately, [Pilot](crates/pilot/README.md) can ask an installed Codex or Claude Code CLI to draft a script, plan an experiment or analyze results with your approval.

[Read an answer alongside device and task status](docs/quick-start.md#read-a-conversation). Use `/chats` to switch mission conversations in 1.4 and `/runs` for experiment history. Preview [13 terminal themes](docs/themes.png) with `/theme`. Press **Enter** for this session or **S** to remember your choice.

## Project resources

- [Guides and reference](docs/README.md) · [Architecture](docs/concepts.md) · [Troubleshooting](docs/troubleshooting.md)
- [Install and upgrade](docs/distribution.md) · [Changelog](CHANGELOG.md) · [Support](SUPPORT.md)
- [Contributing and tests](CONTRIBUTING.md) · [Code of conduct](CODE_OF_CONDUCT.md) · [Private vulnerability reports](SECURITY.md)

Sundancer is distributed under the [MIT license](LICENSE).
