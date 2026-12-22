# Sundancer documentation

[Project home](../README.md) · [中文文档](#中文文档) · [Changes](../CHANGELOG.md) · [Get help](../SUPPORT.md)

Sundancer is a distributed agent harness for machines you own. [Try two workers on one computer](mcp.md#try-two-workers-without-a-model) without an agent account. Then [connect your client](mcp.md#connect-a-client) or run the same [direct task from the terminal](quick-start.md#run-a-direct-task).

## Guides

| Goal | Read |
| --- | --- |
| Install Sundancer | [npm and Cargo](distribution.md#npm-and-cargo) · [Homebrew](distribution.md#homebrew) · [uv](distribution.md#npm-and-python-tools) · [Linux packages](distribution.md#linux-packages) · [Build from source](distribution.md#build-from-source) · [Upgrade](distribution.md#upgrade-from-13) |
| Set up Codex or Claude Code | [Installation, sign-in and default agent](quick-start.md#set-up-local-agents) |
| Coordinate several devices from one conversation | [Master agent, dependencies, recovery and artifacts](pipelines.md) · [Three-stage example](../examples/pipeline.json) |
| Ask for access and follow a task | [Request a script run](quick-start.md#work-in-one-conversation) · [Terminal conversations](quick-start.md#read-a-conversation) · [Results and logs](quick-start.md#find-results-and-stop-a-worker) |
| Check a worker after an upgrade | [Run 1.4 alongside 1.3](distribution.md#try-14-alongside-13) · [Check status and restart](troubleshooting.md#restart-a-worker-after-an-upgrade) |
| Use a second machine from an agent session | [Check LAN discovery](quick-start.md#check-lan-discovery) · [Pair](quick-start.md#pair-once) · [Grant a program and share files](mcp.md#use-a-second-machine) |
| Recover a task after disconnecting | [Task receipts and downloads](mcp.md#follow-one-task) |
| Integrate a trusted client or restrict it to reads | [MCP tool reference](mcp.md#tool-reference) |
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
| [Runtime](../crates/runtime/README.md) | Direct tasks, grants, file access, scheduling, optional consensus and reports |
| [Beacon](../crates/beacon/README.md) | Device identities, pairing, discovery and direct connections |
| [Ignition](../crates/ignition/README.md) | Native jobs, supervision, logs and application progress |
| [Strata](../crates/strata/README.md) | File snapshots, content verification and external datasets |
| [Pilot](../crates/pilot/README.md) | Codex and Claude Code adapters, quota windows, usage and handoff |

## 中文文档

从[中文首页](../README.zh-CN.md)和 [分布式工具指南](mcp.zh-CN.md)开始。查看 [v1.0 实验工作流记录](v1.md)和 [0.1.0 历史路线图](roadmap.md)了解早期版本。设计文档中标为后续设计的部分尚未交付。

| 主题 | 文档 |
| --- | --- |
| 设置本机 Agent | [检查、安装和登录 Codex 或 Claude Code](tui.md#设置本机-agent) |
| 一个主 Agent 管理多台设备 | [主对话、任务分派与结果核验](pipelines.zh-CN.md) · [三阶段示例](../examples/pipeline.json) |
| 查看 Agent 回答 | [语言和实时回答](tui.md#语言和实时回答) · [对话与任务](tui.md#对话与任务) · [通知、文件和日志](tui.md#回到上次的工作) |
| 获得执行权限 | [申请一次脚本运行](tui.md#申请一次脚本运行) · [在工作节点审阅](tui.md#在终端批准脚本) · [授权提醒](tui.md#主动提醒新授权) |
| 升级后检查连接 | [检查版本和重启本机工作节点](tui.md#重启工作节点) |
| 连接两台设备 | [局域网发现](acceptance.md#配对前的局域网检查) · [配对和双向检查](tui.md#首次连接设备) · [跑一次 CSV](acceptance.md#两台设备跑一次-csv) |
| 操作单任务 | [客户端接入](mcp.zh-CN.md#连接客户端) · [第二台设备](mcp.zh-CN.md#使用第二台设备) · [恢复与撤销](mcp.zh-CN.md#恢复与撤销) |
| 运行实验 | [终端操作](tui.md) · [工作空间与 Mission](mission.md) · [工作流与复测](workflow.md) |
| 分工与授权 | [工程架构](architecture.md) · [网络与配对](network.md) · [权限边界](permissions.md) |
| 调度与恢复 | [队列与优先级](scheduler.md) · [调度与系统基准](benchmarks.md) · [状态与共识](state.md) · [快照与文件](vfs.md) |
| 模型调用 | [只让 Master agent 规划](tui.md#只让-master-agent-规划) · [Agent 选择](pilot.md) · [判断额度状态](quota.md#如何判断额度状态) |
| 工程参考 | [通信协议](protocol.md) · [数据模型与迁移](data-model.md) · [验收手册](acceptance.md) |

## Contribute and verify

Read the [contribution guide](../CONTRIBUTING.md) for prerequisites, focused tests and pull requests. Run `python3 -B dev/check_docs.py` from the repository root to check local links and examples.

- [Mission chat](../dev/v1/chat.py) and [pipeline acceptance](../dev/v1/pipeline.py) exercise approvals, dependent tasks, scoped analysis and recovery. [Nearby pairing](../dev/v1/nearby.py) uses two real terminals on an isolated multicast LAN.
- [Loopback benchmarks](../dev/v1/bench.py) compare verified throughput and resource use against a reference binary. See the [methodology in Chinese](benchmarks.md) for exact scheduling checks and pricing assumptions.
- [MCP demo](../examples/agent.py) runs two isolated workers. The [cross-system lab](../dev/v1/mcp.py) replays the documented requests from a native controller against a Linux container.
- [First-run lab](../dev/m6/first_run.py) reads the manual experiment commands from the guide shipped with each archive.
- [Terminal acceptance](../dev/v1/terminal.py) exercises real approvals, refusal, recovery and replay with fixed model responses.
- [Cross-system recovery](../dev/v1/portable.py) stops the controller after worker receipt, then independently verifies both measurement stages.
- [Upgrade checks](../dev/v1/upgrade.py) exercise old data, identity, grants, atomic installation and replay.
- [Network and hardware labs](../crates/runtime/README.md#development-lab) cover partitions, disconnects and optional GPU workloads. See the [1.4 verification record](acceptance.md#v14-本地验证记录), [1.3 checks](acceptance.md#v13-本地验证记录), [1.2 checks](acceptance.md#v12-本地验证记录), [1.1 checks](acceptance.md#v11-本地验证记录) and [1.0 experiment results](v1.md#100-本地验收) for the environments tested.
