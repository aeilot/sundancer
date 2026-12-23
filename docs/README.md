# Sundancer technical documentation

Sundancer runs approved work on one computer or across a fleet. A conversation, the CLI and an MCP client share the same controller identity and execution rules. Start with a small verified result. Add another worker, an agent or a guest environment only when the workload needs it.

## Choose a starting point

| I want to… | Guide | Evidence of success |
| --- | --- | --- |
| Install and run a local task | [Quick start](quick-start.md) | Open the original receipt and verify its output. |
| Test the same revision on macOS and Linux | [Project CI](projects.md), [manual CI](daily.md#run-the-same-tests-on-two-machines) | Two independent workers report the same pinned input. |
| Query a local embedding index on a GPU | [Retrieval](daily.md#query-an-existing-embedding-index) | The expected accelerator and top matches appear in a verified result. |
| Discuss a project or review an agent proposal | [Terminal reference](tui.md), [agents and models](pilot.md) | A proposal remains pending until reviewed. |
| Give a trusted client specific tools | [MCP](mcp.md) | The client sees only the intended catalog and can recover an existing task. |
| Chain tasks or split work | [Pipelines](pipelines.md), [stage inputs](pipeline-inputs.md), [matrix workflows](workflow.md) | Check placement, dependencies, budgets and attempts before interpreting results. |
| Compare parameters and retest the best | [End-to-end experiment](experiments.md) | Verify both stages and independent measurement groups. |
| Recover work after an interruption | [Troubleshooting](troubleshooting.md), [collection recovery](workflow.md#collection-recovery) | The original attempt supplies the result or a specific decision remains unresolved. |

## New in 1.7.4

Claude Code can run the project's configured test [inside a coding workspace](coding-workspaces.md#direct-each-agent). The review shows the exact command first.

## New in 1.7.3

[Direct a separate agent on each device](coding-workspaces.md#direct-each-agent), message one while it works and continue every conversation in the next round. Use the CLI, [MCP](mcp.md#coding-workspaces) or plain language in the terminal's [Code mode](tui.md#direct-coding-agents). [中文指南](coding-workspaces.zh-CN.md#分别指挥每台设备的-agent)

## New in 1.7.2

[Edit private project copies](coding-workspaces.md) with one controller or a coding agent on each worker. Use Git to track individual contributions, delegate a conflict and run the project tests before applying the combined diff. [中文指南](coding-workspaces.zh-CN.md)

## New in 1.7.1

[Review on a paired device](approvals.md), [pin Python dependencies](projects.md#locked-python-libraries) and [send selected results to the master](tui.md#open-a-project).

## Daily use in 1.7

Start a [fresh conversation or resume one](tui.md#start-a-conversation). Check [reasoning effort and live progress](pilot.md#reasoning-effort-and-live-progress) before sending a question.

The [operations guide](operations.md) covers returning to a [saved project](projects.md#remember-a-checkout), reading the [dashboard](tui.md#dashboard), supervising a [team](pilot.md#review-a-team-plan), [recovering interrupted controllers](operations.md#after-an-interruption), [login services](operations.md#login-service), [desktop notifications](operations.md#desktop-notifications) and [storage cleanup](operations.md#storage-and-retention). See [installing and upgrading](distribution.md#upgrade-from-16) before updating a fleet.

## Operating model

* [Concepts](concepts.md) explains the controller, workers, jobs, grants and evidence. [Missions](mission.md) covers identity, scope and resuming work.
* [Network](network.md) covers discovery, pairing and address changes. [Permissions](permissions.md) separates membership, project trust, sharing, execution and model access.
* [Execution environments](execution.md) compares native execution, Docker images, existing containers and experimental BoxLite microVMs. [Snapshots](vfs.md) explains reproducible input and worker-local data.
* [Scheduling](scheduler.md) covers grant matching and worker admission. [Persistence](state.md) explains controller loss and optional quorum. [Quota](quota.md) distinguishes allowance, requests and reported usage.
* [Distribution](distribution.md) covers installation channels, archive verification, upgrade and publishing.

## Engineering reference

| Topic | References |
| --- | --- |
| Implementation | [Architecture and crate boundaries](architecture.md), [wire protocol](protocol.md), [data model and migration](data-model.md) |
| Quality | [Acceptance and failure drills](acceptance.md), [benchmark method](benchmarks.md), [release measurements](benchmark-results.md), [scheduler study](benchmark-validation.md) |
| Direction | [Reliability strategy](roadmap.md), [daily field procedure](daily.md#field-procedure), [historical releases](v1.md) |
| Contributing | [Development guide](../CONTRIBUTING.md), [security reporting](../SECURITY.md), [support](../SUPPORT.md), [changelog](../CHANGELOG.md) |

Run `python3 -B dev/check_docs.py` from the repository root to check local links, example JSON and the first-run commands exercised by the terminal labs. The check also recalculates the 1.5 measurement tables from the saved trials.
