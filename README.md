<p align="center">
  <img src="docs/brand/sundancer.svg" width="100%" alt="Sundancer">
</p>

<p align="center">
  <strong>Personal Computing Infrastructure + Distributed Harness</strong><br>
  Bring your machines, data, and agents into one conversation.
</p>

<p align="center">
  <a href="https://studio.aeilot.top/sundancer">Website</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="docs/cluster.md">2.0 Personal Cluster</a> ·
  <a href="docs/personal.md">Sundancer for Mac 1.0</a> ·
  <a href="docs/mcp.md">MCP tools</a> ·
  <a href="docs/README.md">Documentation</a> ·
  <a href="CONTRIBUTING.md">Contributing</a> ·
  <a href="README.zh-CN.md">简体中文</a>
</p>

Start with one computer or pair your Mac with a Linux workstation. On each machine, you decide which programs can run, which files to share, and which agents to authorize.

Launch a workflow in Mission chat, from the CLI, or through MCP. Sundancer schedules each step on a machine with the right resources and permissions, records each attempt, and verifies the output files. You can close the terminal and return to the same workspace later to collect the results.

**[Personal Cluster](docs/cluster.md)** Check worker capacity with `sundancer pool`, submit a batch with `sundancer cluster submit` and collect verified results from a later session. A replicated mission can continue after the submitting device goes offline if a majority of voters and eligible workers with the inputs stay available. Try the [two-worker demo](examples/cluster.py) or read the [upgrade guide](docs/distribution.md#upgrade-from-174).

**[Sundancer 2.0.0](https://github.com/aeilot/sundancer/releases/tag/v2.0.0)** Press **F2** for [devices, jobs and approvals](docs/tui.md#dashboard). Run CI in a [saved project](docs/projects.md#remember-a-checkout) or ask a [team of agents](docs/pilot.md#review-a-team-plan) to compare approaches.

Let a single agent run commands or let each worker use its own agent. [Private workspaces](docs/coding-workspaces.md) support Git worktrees, conflict assignment and a tested diff before write-back. Give Codex on one device and Claude Code on another [separate tasks](docs/coding-workspaces.md#direct-each-agent), add instructions while they work and pick up both conversations later.

Confirm once and press Enter to keep chatting. [Delegate reviews to a paired device or its AI reviewer](docs/approvals.md) and [use one Python lockfile across workers](docs/projects.md#locked-python-libraries).

`sundancer` starts a new conversation. Use `sundancer resume --last` in the same directory to continue, or `sundancer resume` to pick a [saved conversation](docs/tui.md#start-a-conversation). In the terminal, use `/new`, `/chats` and [`/effort`](docs/pilot.md#reasoning-effort-and-live-progress) to start fresh, switch threads or set the master's reasoning effort.

**[3.37× the verified throughput at 13% lower modeled cost](#performance)** than Sundancer 1.4 across seven workloads on one Apple Silicon Mac. The [scheduler benchmark](docs/benchmark-validation.md) recorded all 880 expected results for each build.

| Start with a real task | What to check |
| --- | --- |
| [Test the same revision on two systems](docs/daily.md#run-the-same-tests-on-two-machines) | Pin a source snapshot, run approved test suites in parallel and verify both CI reports. |
| [Query an existing embedding index](docs/daily.md#query-an-existing-embedding-index) | Keep the data on the workstation, require Metal or CUDA and return a small top-k result. |
| [Work with several agents](docs/pilot.md#parallel-analysis-and-delegation) | Delegate bounded analysis to local or remote agents. Review the evidence and call limits first. |
| [Leave a job running](docs/workflow.md#resume-or-run-again) | Follow the original attempt across disconnects and collect a verified file without rerunning successful code. |

## Quick start

On an Apple Silicon Mac or Linux x86-64 or ARM64 machine, [review the installer](install.sh) and run

```sh
curl -fsSL https://studio.aeilot.top/sundancer/install.sh | sh
```

The script verifies the archive against the release SHA-256 and installs `~/.local/bin/sundancer`. Add that directory to your `PATH` if needed. See [installation options](docs/distribution.md#shell-installer) to pin a version or change the directory.

If you prefer a package manager, choose one method per device.

| Install with | Command | Requirements |
| --- | --- | --- |
| [npm](https://www.npmjs.com/package/sundancer) | `npm install -g --ignore-scripts https://github.com/aeilot/sundancer/releases/download/v2.0.0/sundancer-2.0.0.tgz` | Prebuilt for Apple Silicon and Linux x86-64 or ARM64 |
| [Cargo](https://crates.io/crates/sundancer-cli) | `cargo install --locked sundancer-cli` | Builds from source with stable Rust and a C toolchain on macOS or Linux |

Prefer [Homebrew](https://github.com/aeilot/homebrew-tap) or [uv](https://pypi.org/project/sundancer/)? Use `brew install aeilot/tap/sundancer` or `uv tool install sundancer`. [GitHub Releases](https://github.com/aeilot/sundancer/releases/tag/v2.0.0) also has standalone archives and [Linux packages](docs/distribution.md#linux-packages).

Run `sundancer --version` to check the installation, then run `sundancer` to open the terminal. For a local CPU experiment, enter `/node` and then `/start @local`. To connect another device, enter `/pair`. Neither requires a model account.

Use [`/setup`](docs/quick-start.md#set-up-local-agents) to check Codex and Claude Code, review installation and sign-in separately and choose a default agent. Startup only checks executable paths.

### Try two workers on one machine

The [demo client](examples/agent.py) uses your installed binary and Python 3.9+ with no extra dependencies. The checkout supplies the example scripts.

```sh
git clone --depth 1 --branch v2.0.0 https://github.com/aeilot/sundancer.git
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

Open [`/pair`](docs/tui.md#pair-devices) on both devices. On Linux select the Mac, press **Enter**, compare both full IDs and press **Y**. On the Mac press **R** to review and **Y** to approve. For manual pairing press **M** and use **C** to copy the private invitation. Never post an invitation in a chat or issue.

Press **Enter** to inspect the worker and **N** to name it `arch`. Check `/device @arch` for hardware, load, grants and recent work. If an older worker is still running after an upgrade, run [`sundancer restart`](docs/tui.md#restart-a-worker) on that machine.

## Run work from a conversation

1. Open `/chat ci`. Discuss a goal in **Chat**. **Shift+Tab** selects **Plan** when you want a proposal. Use `@local @arch` for a specific pair or `@all` for this device and all paired peers. Verify the actual targets.
2. Select a default with `/model` or mention an agent for one turn. **Enter** uses its current model and **Right** opens the model list. [Codex, Claude Code, Gemini CLI and OpenCode](docs/pilot.md) can act as local masters. Use `/open PATH` and review [`/trust`](docs/permissions.md#project-trust-and-models) before allowing the master to inspect project text.
3. Use `/request @arch` to submit a script for review. The worker checks it in `/review`. Reopen `/plan` and confirm the precise work on the controller. A [pipeline](docs/pipelines.md#whole-graph-preflight) checks grant demand across dependent stages. `needs` orders stages without copying upstream files.
4. Check `/activity`, `/alerts` and `/results`. `/tracking` follows original tasks and outstanding approvals across restarts. If local collection failed, [recover the same attempt](docs/workflow.md#collection-recovery). `/diagnostics` summarizes local storage and recovery state.

![A terminal discussion with results and device status](docs/mission-1.5.svg)

*The [terminal test](dev/v1/chat.py) runs real checks with a fixed provider response. Use `/language` for six interface languages and `/theme` for 13 themes.*

The worker owner can choose [native execution, a fresh Docker container, a trusted running container or an experimental BoxLite microVM](docs/execution.md) for compatible programs. Native code has the worker account's permissions. An unavailable guest environment stops the attempt. Scheduling, waiting and verification require no model calls. External clients control their own model use.

## Project CI

With [Sundancer 2.0](docs/distribution.md) on both machines and a paired worker named `@arch`, run these commands from a project directory. Inspect `sundancer.json` before sharing any files.

```sh
sundancer init --on @local,@arch
sundancer ci --wait
sundancer ci status
```

On the workstation, use `sundancer ci pending`, then `sundancer ci review ID` and `sundancer ci approve ID`. Run `sundancer ci` again to retest the same revision within its approved budget. [Project CI](docs/projects.md) covers Cargo, Python, shell and custom commands. [Stage inputs](docs/pipeline-inputs.md) can also pass a verified file to a different worker.

Use `sundancer project open . --on @local,@arch` to save your device choices privately. Enter `run ci` in the terminal to review the current revision. Repeated reviews reuse verified file contents. Follow [project setup](docs/projects.md#remember-a-checkout) and [controller recovery](docs/operations.md#after-an-interruption) for the next run.

## Repeat and verify

The built-in `/start @local` exercise produces **6 / 6 verified** in `/report` after source review, authorization and a separate start decision. [Parameter sweeps](docs/experiments.md) add offline queues, retests and saved workflows.

In the [controller recovery drill](docs/acceptance.md#cross-system-laboratory), a Mac and a Linux container completed 100 samples with the controller stopped. On restart the controller selected two inputs for 12 more measurements. Check the [test boundaries](docs/acceptance.md#15-development-verification) and [benchmark method](docs/benchmarks.md) before extrapolating to your own hardware.

To evaluate [daily reliability](docs/roadmap.md), keep a [field journal](docs/daily.md#field-procedure) of verified results and the times you had to reconnect, reauthorize or run work again.

## Performance

Across 140 timed trials per build, the same 880 verified results took **83.6 seconds** on the scheduler candidate (SHA-256 prefix `e6ccbbefcecb`) and **281.8 seconds** on 1.4. The seven workloads cover MCP, conversation, two pipeline orders and three matrix runs. Workers ran locally or over loopback. The conversation used fixed model replies. Costs use example rates for attempts, worker time and tokens.

Against 1.5, the default seven-workload ROI index was nearly flat at **100.33** (baseline 100). Sharing three execution slots across four workers showed a clearer gain. With timing history and `--roi=10`, the scheduler started a short job alongside two long ones. Median time fell **24%**, from 1,228 to 931 ms, at essentially the same cost. Both builds verified all seven outputs in each of 20 trials. Including calibration, the ROI index was 103.24.

[Measurements and raw trials](docs/benchmark-validation.md) · [Run the benchmarks](docs/benchmarks.md) · [How scheduling works](docs/scheduler.md)

## Project resources

The CLI and runtime use four independent Rust libraries. Each repository includes a runnable example and its own macOS and Linux checks.

| Library | Use it for |
| --- | --- |
| [Beacon](https://github.com/aeilot/sundancer-beacon) | Device identities, approved pairing and direct QUIC sessions |
| [Strata](https://github.com/aeilot/sundancer-strata) | Content-addressed files and verified working copies |
| [Pilot](https://github.com/aeilot/sundancer-pilot) | Coding agent CLI adapters, event parsing and usage records |
| [Ignition](https://github.com/aeilot/sundancer-ignition) | Persistent local jobs, process supervision and bounded logs |

- [Guides and reference](docs/README.md) · [Architecture](docs/architecture.md) · [Troubleshooting](docs/troubleshooting.md)
- [Install and upgrade](docs/distribution.md) · [Changelog](CHANGELOG.md) · [Support](SUPPORT.md)
- [Contributing and tests](CONTRIBUTING.md) · [Code of conduct](CODE_OF_CONDUCT.md) · [Private vulnerability reports](SECURITY.md)

Sundancer is distributed under the [MIT license](LICENSE).
