# Sundancer documentation

Start with the [project README](../README.md), the [two-machine setup](../crates/runtime/README.md#two-machine-setup) or the [development lab](../crates/runtime/README.md#development-lab). The component guides are in English. The design notes and detailed acceptance procedure are in Simplified Chinese.

Run `cargo run --locked` to open the real terminal. Press Tab for Mission Control. Use `cargo run --locked -- --demo` to explore a simulated session without starting workers or calling a model.

## Guides

| Goal | Guide |
| --- | --- |
| Run a CPU comparison using a local trial archive | [Quick start](quick-start.md) |
| Pair devices, grant a script and run a matrix | [Runtime](../crates/runtime/README.md) |
| Supervise a process, publish progress or recover a job | [Ignition](../crates/ignition/README.md) |
| Pin scripts and reuse a dataset on each workstation | [Strata](../crates/strata/README.md) |
| Choose a CLI, inspect quota and authorize remote planning or analysis | [Pilot](../crates/pilot/README.md) |
| Reproduce terminal behavior | [Terminal controls](tui.md) and [PTY test](../dev/m6/terminal.py) |
| Check the current implementation against the MVP | [Roadmap](roadmap.md) and [acceptance guide](acceptance.md) |
| Inspect wire and storage contracts | [Protocol](protocol.md) and [data model](data-model.md) |

## Design notes

| Area | Documents |
| --- | --- |
| Six Rust crates and their dependencies | [Architecture](architecture.md) |
| Workspaces, missions and repeatable experiments | [Missions](mission.md) and [workflows](workflow.md) |
| Device identity, transport and trust | [Network](network.md) and [permissions](permissions.md) |
| Agent selection, token accounting and reset-aware scheduling | [Pilot decisions](pilot.md) and [quota](quota.md) |
| Execution, files and failure recovery | [Scheduling](scheduler.md), [virtual filesystem](vfs.md) and [state](state.md) |

These notes also describe longer-term designs. Use the roadmap to distinguish shipped behavior from proposed extensions.

## How work is organized

A fleet identifies trusted devices. Each local Sundancer home holds a workspace with multiple missions and runs. A Git repository is optional. Device membership, script execution, snapshot sharing and remote model calls have separate scopes.

A mission describes a unit of work. In this release, a workflow saves a version of a matrix and its inputs. The controller expands combinations and repeats into stable tasks. Each task may have several attempts, but only one verified result. The runtime can split work across workers or run the complete matrix on every target.

The terminal stays on the controller. A master agent is an on-demand decision role. An explicitly created mission can elect a Raft leader independently of the selected agent. The leader commits assignments. Each worker checks its own grants and queues jobs by local resource pool. The controller collects evidence and builds the report.

## Cost and recovery

Runtime handles waiting, progress updates, reconnection, retries, result verification and reporting without inference. A planner or analyst runs only on request. CLI credentials remain on the machine that owns them. Unknown usage stays unknown and shared subscription percentages are never summed.

A running supervisor can outlive the terminal and the worker service. Losing a majority stops new replicated assignments. Work already admitted can continue. If exit evidence is missing, the runtime preserves the uncertain outcome for review.

## Test entry points

- [Native Mac and container comparison](../dev/m6/host.py) and [long-job verification](../dev/m6/endurance.py)
- [Two-node CSV recovery](../dev/m2/demo.sh)
- [100-sample comparison](../dev/m6/demo.sh) and [independent verification](../dev/m6/verify.py)
- [Three-voter network partition](../dev/m6/partition.py)
- [Metal and CUDA measurements](../examples/accelerator.py) and [accelerator verification](../dev/m6/accelerator.py)
- [Integration tests](../crates/cli/tests) and [agent event fixtures](../crates/pilot/fixtures/README.md)
