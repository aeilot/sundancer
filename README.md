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

Give an agent on your Mac a way to run an approved check on your Linux workstation. Close the agent session, come back later and ask for the result. Sundancer keeps the task on the worker and checks the returned file against its recorded SHA-256 digest.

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

Prefer [Homebrew](https://github.com/aeilot/homebrew-tap) or [uv](https://pypi.org/project/sundancer/)? Use `brew install aeilot/tap/sundancer` or `uv tool install sundancer`. [GitHub Releases](https://github.com/aeilot/sundancer/releases/tag/v1.3.0) also has standalone archives and [Linux packages](docs/distribution.md#linux-packages).

Run `sundancer --version` to check the installation, then run `sundancer` to open the terminal. For a local CPU experiment, enter `/node` and then `/start @local`. To connect another device, enter `/pair`. Neither requires a model account.

**New in v1.3** · Enter [`/setup`](docs/quick-start.md#set-up-local-agents) to check whether Codex and Claude Code are installed and signed in. Review each installation or sign-in separately, then choose a default agent. Startup only looks for executables on your machine.

### Try two workers on one machine

The [demo client](examples/agent.py) uses your installed binary and Python 3.9+ with no extra dependencies. The checkout supplies the example scripts.

```sh
git clone --depth 1 --branch v1.3.0 https://github.com/aeilot/sundancer.git
cd sundancer
python3 -B examples/agent.py "$(command -v sundancer)"
```

The demo pairs two temporary workers on loopback, reads a shared script and runs a [shell syntax check](examples/check.sh) on both. It closes the MCP session and uses a new read-only session to recover the results. Look for **`2 verified results, 0 model calls.`** Both workers use the host OS. The demo leaves your regular workspace alone.

## Connect your agent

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

Use the executable and workspace shown by `/mcp` to [configure a trusted stdio client](docs/mcp.md#connect-a-client). Start the server with `mcp` for full access or `mcp --read-only` to inspect existing work. Try this request in your client.

> Check which programs I can run on @local. Use the syntax grant in mission ci to start task smoke. When it finishes, read check.txt and tell me the exit code.

You can follow the same task without a model. In the terminal UI, enter `/task @local ci syntax smoke`, confirm, then use `/tasks @local ci smoke`. Reusing the same request does not spend another run.

> [!IMPORTANT]
> Pairing grants no execution rights. Native programs run with the worker account's file and network permissions. Review source, arguments and output scope before approving. Even a read-only client can receive private data. [Security model](SECURITY.md#trust-boundaries)

## Add a second machine

[Pair the devices](docs/quick-start.md#pair-once) on a LAN or an existing Tailscale network. Press **C** in `/pair` to copy the invitation. On the other device, verify the owner before joining. Back on the controller, press **R** and check the full device ID before accepting.

Give the worker a nickname with `/name @PREFIX arch`. Run `/doctor @arch` and `/grants`. The worker can [approve a program and share selected files](docs/mcp.md#use-a-second-machine) independently. Use `/tasks @arch` to see direct tasks submitted from this controller.

## Experiments and optional model calls

For a built-in CPU experiment, enter `/node` and `/start @local`. Read the script, approve it and confirm the six-sample plan. Use `/report` to check for **6 / 6 verified**. [Compare two devices](docs/quick-start.md#try-the-built-in-experiment) or [repeat the best inputs](docs/experiments.md) when you need more samples.

![Two workers finish 56 samples each, including the retest stage](docs/v1-terminal.svg)

*In this [recovery test](dev/v1/portable.py), a Mac and a Linux container completed 100 samples while the controller was stopped. On restart the controller selected two inputs for 12 more measurements.*

Sundancer makes no model calls to schedule, wait for or verify work. Your MCP client controls its own model usage. Separately, [Pilot](crates/pilot/README.md) can ask an installed Codex or Claude Code CLI to draft a script, plan an experiment or analyze results with your approval.

[Read an answer alongside device and task status](docs/quick-start.md#read-a-conversation). Use `/runs` to reopen a conversation and `/theme` to choose [dark](docs/chat.png), [light](docs/chat-light.png) or monochrome.

## Project resources

- [Guides and reference](docs/README.md) · [Architecture](docs/concepts.md) · [Troubleshooting](docs/troubleshooting.md)
- [Install and upgrade](docs/distribution.md) · [Changelog](CHANGELOG.md) · [Support](SUPPORT.md)
- [Contributing and tests](CONTRIBUTING.md) · [Code of conduct](CODE_OF_CONDUCT.md) · [Private vulnerability reports](SECURITY.md)

Sundancer is distributed under the [MIT license](LICENSE).
