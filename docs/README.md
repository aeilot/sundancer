# Sundancer 设计记录

[交互式终端原型](tui.md)已可用。在仓库根目录运行 `cargo run -- --demo`，按 Tab 展开 Mission Control。所有数据均为模拟。

Sundancer 用 Rust 构建轻量的分布式 Agent 执行系统。用户在一个对话中提出目标，自己的设备分工执行，结果回到同一处。首个验证场景是 Mac 与 Arch 协作跑长时间实验。

## 阅读指南

M1 已支持本机持久执行，M2 已支持两台设备配对、授权和远程执行，M3 已支持输入快照、本机优先级队列和实验矩阵，M4 已支持按 Mission 的 Raft 分派，M5 已支持按需分析、额度交接、Workflow 复跑和 MCP 入口。无参数或 `--demo` 进入模拟 TUI。`cargo run -- job --help` 查看真实本机作业命令，`cargo run -- worker` 启动仅使用标准输入输出的本地 Worker，`cargo run -- grant --help` 与 `cargo run -- remote --help` 查看双机命令。这些入口只适用于可信程序。Agent 与跨设备调度仍是设计方案。

| 想了解什么 | 从这里开始 |
| --- | --- |
| 如何试用原型、查看截图和快捷键 | [终端交互](tui.md) |
| 如何运行真实脚本、上报进度和重启 Worker | [Ignition 使用说明](../crates/ignition/README.md) · [五秒实验](../examples/squares.sh) |
| 如何配对两台设备、批准脚本并取回结果 | [Runtime 使用说明](../crates/runtime/README.md) · [Docker 双节点演示](../dev/m2/demo.sh) |
| 如何固定输入、排队和跑参数矩阵 | [Strata 说明](../crates/strata/README.md) · [矩阵与队列](../crates/runtime/README.md#快照排队与实验矩阵m3) |
| 消息和数据库怎样对应 | [协议规范草案](protocol.md) · [数据模型](data-model.md) |
| 下一步做什么、如何验收首版 | [MVP 路线图草案](roadmap.md) |
| 七个 crate 怎么分工 | [工程架构](architecture.md) |
| 如何组织、执行和复用工作 | [Workspace 与 Mission](mission.md) · [Workflow 与实验矩阵](workflow.md) |
| 哪些设备可以参与、能做什么 | [网络与 Fleet](network.md) · [安全与权限](permissions.md) |
| 如何选择 Agent、统计用量、切换 Agent | [Pilot](pilot.md) · [额度与自动切换](quota.md) |
| 如何分配机器、复用数据、处理断线 | [调度](scheduler.md) · [虚拟文件系统](vfs.md) · [状态与恢复](state.md) |

## 工作如何组织

Fleet 管理设备身份，Workspace 组织工作。设备加入 Fleet 一次即可被其他成员识别，无需两两配对。用户随 Mission 计划确认操作范围，之后仅对新增权限确认。用户可主动保存[受限的 Workspace 授权](permissions.md)。

一个 Workspace 可以长期组织多个 Mission，无需绑定 Git 仓库。每个 Mission 用一个根 Task 表达目标，所有工作统一通过任务图执行。Mission 集中管理验收条件、调度权、预算和授权。用户在同一个对话里操作这些工作，无需分别打开 Agent 会话。

用户可以在对话中把一套步骤保存为 [Workflow](workflow.md)，下次直接复用或调整参数，无需编写 YAML。Agent 按阶段规划，Runtime 独立执行已确定的步骤，只在需要判断时再次调用 Agent。

首版[虚拟文件系统与快照](vfs.md)支持从同一份输入并行探索。Master 通过 MCP 浏览授权文件，Worker 按需将文件放入任务目录。创建快照或派生任务时优先共享已有版本，避免复制整棵目录。

## 角色与状态

- **统一对话**展示多个 Mission 的进度与结果。查询明确的状态直接读运行时记录。推理时按需加载相关目标、决策和产物，避免反复传入完整历史。
- **Mission Leader** 是负责某个 Mission 的调度程序。不同 Mission 可以由不同设备主持。每个 Mission 同一时刻最多有一个节点有权修改全局计划和分派新工作。
- **Master Agent** 是按需承担的决策角色，可与 Leader 位于不同设备。[Pilot](pilot.md) 优先接收结构化决策，按需提供 MCP 工具。Runtime 选择恢复会话或新建会话，等待期间无需模型调用。
- **Worker** 在本机持久化已授权计划，运行进程、监控退出状态、保存日志和产物。由设备本地统一仲裁多个 Mission 对 GPU 等资源的争用。

各节点使用同一 Rust 二进制。首版采用 [SQLite 当前状态、事件日志与按 Mission 划分的 Raft 共识](state.md)。必要的执行记录在获授权的参与节点间异步同步。缺少多数派时，Worker 仍可继续已提交且授权有效的本地步骤，新增调度决策等待恢复。

## 执行与成本

1. 默认先确认计划，再自主执行。允许配置更高自主程度。计划应说明可用设备、允许的操作、预算和完成条件。
2. 任务图支持依赖、参数拆分、独立探索和汇总。无环境约束的工作可分给任意满足权限与资源要求的节点。性能比较需要记录环境，必要时在同一环境复测。
3. Master 提出计划，Runtime 执行[两级调度](scheduler.md)。Mission Leader 选择执行位置，Worker 统一管理本机资源。默认偏向经济性，首版只对等待中的任务按优先级排序，不抢占运行中的作业。子任务按需拆分，受深度、并发和总预算限制。优先共享产物和结构化状态，消息默认不触发模型调用。
4. Agent 可以一次生成脚本，由 Worker 独立托管进程。监控、按规则重试、收集和校验均由程序完成。只有需要判断或分析时才调用模型。
5. 优先使用设备上已登录的 Codex 和 Claude Code 官方 CLI。保留 API 适配能力。凭据留在本机，未授权不得切换到额外付费渠道。
6. [额度与自动切换](quota.md)默认对新任务提前分流，已有任务尽量完成。默认考虑重置时间，仅作为排序参考。历史日志读取默认关闭，用户可按需开启以补充 Token 统计。

## 本机执行

[Ignition](architecture.md#ignition-首版执行后端) 首版使用 Native 后端与持久化 Supervisor，复用设备现有环境。Docker 执行后端仅预留接口。

## 开发与验证

先用 Docker Compose 启动多个节点，每个节点有独立身份、数据库、工作区和持久卷，通过真实网络连接。默认用模拟 Agent 和脱敏事件回放，真实模型调用显式启用。最后在 Mac 与 Arch 上验证系统休眠、局域网发现和硬件差异。

首批验收场景包括：

- 用虚拟时钟模拟 20 小时实验。从进程启动到结果收齐，监控触发的模型调用数为零。
- 同一对话中运行两个 Mission，暂停其中一个不改变另一个的计划。
- 注入额度耗尽、主动交接中断和网络分区，检查已启动的实验没有因 Agent 切换或连接恢复而重复启动。

## 首版网络

采用 **iroh + Minimal Preset**，首版支持 LAN 和用户已有的 Tailscale 网络，无需配置 SSH。详见[网络设计](network.md)。M2 已实现一次性邀请配对和协议的任务与产物子集，见 [Runtime 使用说明](../crates/runtime/README.md)。
