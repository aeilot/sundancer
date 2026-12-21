# Sundancer documentation

[Project home](../README.md) · [中文文档](#中文文档) · [Changes](../CHANGELOG.md) · [Get help](../SUPPORT.md)

New to Sundancer? [Run six measurements on one computer](quick-start.md#run-on-one-computer). The built-in example uses a shell script and works without an agent account. When you can see `6 / 6 verified`, [pair a second device](quick-start.md#pair-once) to compare the same inputs.

## Guides

| Goal | Read |
| --- | --- |
| Build from source or choose an archive | [Install and upgrade](distribution.md) |
| Approve a script and compare two workers | [First experiment](quick-start.md#try-the-built-in-experiment) |
| Run a sweep, select the best inputs and repeat | [Worked example with 112 measurements](experiments.md) |
| Run a foreground worker or connect without multicast | [Two-machine setup](../crates/runtime/README.md#two-machine-setup) |
| Approve a request on a headless machine | [Command-line review](../crates/runtime/README.md#review-a-script-on-a-headless-worker) |
| Pin an input directory and reuse local data | [Snapshots](../crates/strata/README.md#create-a-snapshot) |
| Add a planning or analysis call | [Agent decisions](../crates/pilot/README.md) |
| Recover an interrupted run without starting over | [Troubleshooting](troubleshooting.md) |

## Reference

The [system overview](concepts.md) explains which machine stores each record, when you can disconnect and what `verified` means. [Security](../SECURITY.md) describes trust boundaries and private reporting.

| Component | Responsibilities |
| --- | --- |
| [CLI](../crates/cli/README.md) | Terminal commands, shell interface, workspace selection and MCP |
| [Runtime](../crates/runtime/README.md) | Grants, scheduling, optional consensus, workflows and reports |
| [Beacon](../crates/beacon/README.md) | Device identities, pairing, discovery and direct connections |
| [Ignition](../crates/ignition/README.md) | Native jobs, supervision, logs and application progress |
| [Strata](../crates/strata/README.md) | File snapshots, content verification and external datasets |
| [Pilot](../crates/pilot/README.md) | Codex and Claude Code adapters, quota windows, usage and handoff |

## 中文文档

从[中文首页](../README.zh-CN.md)开始。查看 [v1 范围和实测记录](v1.md)了解当前可以使用的功能。[历史路线图](roadmap.md)记录 0.1.0 阶段的工作。设计文档里标注为后续设计的部分尚未交付。

| 主题 | 文档 |
| --- | --- |
| 运行实验 | [终端操作](tui.md) · [工作空间与 Mission](mission.md) · [工作流与复测](workflow.md) |
| 分工与授权 | [工程架构](architecture.md) · [网络与配对](network.md) · [权限边界](permissions.md) |
| 调度与恢复 | [队列与优先级](scheduler.md) · [状态与共识](state.md) · [快照与文件](vfs.md) |
| 模型调用 | [Agent 选择](pilot.md) · [额度与记账](quota.md) |
| 工程参考 | [通信协议](protocol.md) · [数据模型与迁移](data-model.md) · [验收手册](acceptance.md) |

## Contribute and verify

Read the [contribution guide](../CONTRIBUTING.md) for prerequisites, focused tests and pull requests. Run `python3 -B dev/check_docs.py` from the repository root to check local links and examples.

- [First-run lab](../dev/m6/first_run.py) reads the manual setup commands from the guide shipped with each archive.
- [Terminal acceptance](../dev/v1/terminal.py) exercises real approvals, refusal, recovery and replay with fixed model responses.
- [Cross-system recovery](../dev/v1/portable.py) stops the controller after worker receipt, then independently verifies both measurement stages.
- [Upgrade checks](../dev/v1/upgrade.py) exercise old data, identity, grants, atomic installation and replay.
- [Network and hardware labs](../crates/runtime/README.md#development-lab) cover partitions, disconnects, and optional GPU workloads. See the [evidence and remaining checks](v1.md#100-本地验收) before drawing hardware conclusions.
