# Changelog

This file records user-visible changes. Entries stay under Unreleased until a version is published. See the [upgrade guide](docs/distribution.md#upgrade-a-010-workspace) before opening an older workspace.

## Unreleased

The workspace identifies the [distributed agent harness](docs/mcp.md) as `1.1.0`. The changes below build on the [1.0 development baseline](https://github.com/aeilot/sundancer/tree/ab7fad993bac25d013034055256a628c71828562).

### Added in 1.1

- Nine MCP tools discover devices and grants, submit and recover individual tasks, request cancellation and read verified snapshot files or results. The original five workflow and status tools remain available.
- `sundancer mcp --read-only` exposes ten inspection tools. `/mcp` shows local connection details.
- `sundancer task` and the terminal's `/task`, `/tasks` and `/cancel` work with the same receipts as MCP. A task can outlive the submitting session.
- A snapshot can be shared explicitly with the local controller. File tools exclude external bindings and limit inline reads to 128 KiB. Use `task fetch` for larger outputs.
- An [agent example](examples/agent.py) uses two disposable workers. A [cross-system test](dev/v1/mcp.py) replays the documented MCP and CLI requests against Linux.

### Changed in 1.1

- The worker orders cancellation and admission together to avoid starting a queued task after reporting it cancelled.
- The server returns its supported MCP protocol version and rejects malformed requests and unavailable tools before dispatch.
- [Upgrading from 1.0](docs/distribution.md#upgrade-from-10) retains database schemas, device identity and existing grant budgets. Restart workers and MCP clients. A 1.0 worker does not implement `task.list`.

## 1.0 development baseline

Changes below are relative to the [0.1.0 development baseline](https://github.com/aeilot/sundancer/tree/5ae598af8f6e3d796dd7fa20f164dc2730aa343d).

### Added

- Press **C** in `/pair` to copy just the invitation. You can also select it manually without picking up the panel borders.
- Press **R** on a pairing request or select one in `/fleet` to check the full device ID and approve or reject it. The joining device shows the time left and can stop waiting with **Esc**.
- Edit commands in place and use **↑** on an empty line to recover a failed command. Invitations, notes and model prompts stay out of recall.
- `/doctor` checks worker reachability and interpreter availability. `/start @local` runs the built-in CPU experiment on a single device. `/start` can compare two paired devices.
- `/design` can request a script and parameter grid from a local CLI. `/send` shares a reviewed source file or draft. Recipients can approve, decline or reopen requests in the terminal or through `sundancer review`.
- Offline runs persist work on each worker. The controller reports how many samples workers have actually received. It can be restarted on the original device to collect results.
- `/history`, private notes and a remembered run make it possible to resume a conversation. `/followup` shows the excerpt before handing it to another authorized agent.
- `--top` and `--retest` add a second stage to a sweep. Selection uses verified means on the first target. Each stage has separate samples and comparisons.
- Packaging supports Apple Silicon and static Linux ARM64 and x86-64 builds, checksums, a local installer and generation of a Homebrew formula.
- The repository and distribution archives include the [MIT license](LICENSE). New [English](README.md) and [Chinese](README.zh-CN.md) guides cover first runs, recovery and repeat experiments.

### Changed

- `sundancer node serve` announces readiness only after restoring state and publishing the new local control ticket.
- A complete device name at the end of `/start` or `/doctor` can be submitted with one Enter. Tab continues to complete partial names.
- Reference suggestions follow the command and argument being edited. `/join --via` keeps the address visible while masking the invitation.

### Fixed

- Confirmation keys only work when the end of the preview is visible. Background results wait for the current draft, and the resize prompt ignores hidden actions.
- Pasting a multiline command keeps arguments separate. Pasting a wrapped invitation preserves its original value.

- On busy devices, Raft could restart a slow handshake on every heartbeat and stall after a voter came back online. The handshake can now finish even when the waiting request expires. Raft discards that request. Elections and leadership transfers reuse the replication connection, while heartbeats use a separate connection.

### Upgrade notes

Stop old workers and controllers and back up the full workspace first. This candidate migrates the runtime ledger from schema 8 to 10 and the run database from 4 to 6. Use the same revision across the fleet. To roll back, restore the matching backup and programs together.

### Verification limits

The [acceptance record](docs/v1.md#100-本地验收) distinguishes local and container tests from physical-device testing. Apple notarization, a physical Mac and Arch CUDA comparison, Tailscale roaming and successful live-provider inference still require separate verification.
