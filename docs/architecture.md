# 工程架构与模块边界

Sundancer 是面向自有设备的 Distributed Agent Harness。六个 crate 共享一个 Cargo 工作空间和版本号，最终交付一个 `sundancer` 可执行文件。Agent 通过本地 MCP 服务使用设备，操作者也可以从终端和命令行操作相同的任务。接单的 Worker、托管进程的 Supervisor 和可选的矩阵控制器可以分别存续。

[English overview](concepts.md) · [终端操作](tui.md) · [通信协议](protocol.md) · [持久化结构](data-model.md)

## 六个 crate

| 模块 | 主要职责 | 从哪里读代码 |
| --- | --- | --- |
| [CLI](../crates/cli/README.md) | 终端、命令行、受信任的本机 MCP 入口和进程启动 | [交互状态](../crates/cli/src/live/mod.rs) · [脚本审阅](../crates/cli/src/live/share.rs) |
| [Runtime](../crates/runtime/README.md) | 单任务、文件授权、矩阵展开、执行端准入、可选共识、结果收集 | [单任务接口](../crates/runtime/src/harness.rs) · [矩阵控制器](../crates/runtime/src/matrix.rs) · [授权账本](../crates/runtime/src/ledger.rs) |
| [Beacon](../crates/beacon/README.md) | 持久身份、名册、发现与 QUIC 连接 | [配对](../crates/beacon/src/fleet.rs) · [传输](../crates/beacon/src/transport.rs) |
| [Ignition](../crates/ignition/README.md) | 本机作业、日志、超时、取消和崩溃恢复 | [进程托管](../crates/ignition/src/supervisor.rs) |
| [Strata](../crates/strata/README.md) | 内容寻址、输入快照、数据绑定与物化 | [文件视图](../crates/strata/src/lib.rs) |
| [Pilot](../crates/pilot/README.md) | Codex 和 Claude Code 的结构化调用、额度窗口与用量 | [额度账本](../crates/pilot/src/quota.rs) |

## 一段对话如何管理多台设备

[主对话](../crates/runtime/src/conversation/mod.rs)把问题、回答和待确认的计划按 Mission 保存在控制端。主 Agent 从当前授权中选择编号并提出依赖关系。Runtime 校验参数、脚本摘要与输出名，用户确认后才会启动[多阶段控制器](../crates/runtime/src/pipeline/drive.rs)。控制器可以独立于终端运行。每次派发前保存设备和尝试 ID，遇到回执不明时只跟原设备核对。

[任务历史](../crates/runtime/src/activity.rs)汇总多阶段计划、矩阵和仍可查询的单任务。主对话将已核验的结果和分析回答显示在原问题下。下游 Agent 只收到审阅过的问题以及直接前置阶段的摘要。授权、调用计费和数据范围见[多设备对话](pipelines.zh-CN.md)。

## 依赖方向

箭头从调用方指向它依赖的 crate。下图只表示编译依赖，网络连接和进程关系见[一次运行的过程](concepts.md)。

```mermaid
flowchart TD
    CLI --> Runtime
    CLI --> Beacon
    CLI --> Ignition
    Runtime --> Beacon
    Runtime --> Strata
    Runtime --> Pilot
    Runtime --> Ignition
```

Beacon、Ignition、Strata 和 Pilot 可以独立测试。跨模块的授权与状态转换由 Runtime 协调。例如 Strata 按内容标识查找缺失文件，Runtime 检查快照分享的范围，再通过 Beacon 拉取对应字节。普通脚本执行、重试和收取结果无需启动模型。

## 从 Agent 到执行端

1. Agent 客户端用 stdio 启动 `sundancer mcp`。服务读取控制端的设备身份。[工具目录](../crates/cli/src/mcp/catalog.rs)同时约束工具发现和实际调用。只读模式拒绝提交、取消和启动工作流。
2. `list_devices` 只读本机名册。`list_programs` 连接指定 Worker，返回平台与对本控制端有效的程序授权。昵称在发起端解析成完整 ID。本机走私有控制通道，远端走 Beacon 身份认证连接。
3. `start_task` 在工作端复用 `task.submit`，按设备、调用方、Mission 和任务 ID 识别一次执行。接单、预算核算和重放去重沿用原账本。单任务独立于矩阵控制器，已建立共识组的 Mission 仍须经多数派提交。
4. MCP 服务退出后，重新打开相同工作空间，用 `list_tasks` 和 `task_status` 找回执行记录。`read_result` 仅取回该任务清单中登记的结果。`read_file` 另行核验快照分享权限，两种读取都先校验长度和摘要。

已有 Agent 负责自己的会话上下文、决策与模型用量。Sundancer 负责执行、权限、状态和文件校验。需要通过本机 CLI 单独发起一次规划、草稿或分析时才进入 Pilot。参见[客户端接入与工具参考](mcp.zh-CN.md)。

## 一次双机实验

1. **确认身份。** 发起端运行 `/pair`，加入端核对邀请。所有者确认对方 ID，Beacon 保存版本化名册。配对后尚无脚本、快照和模型权限。
2. **审阅程序。** `/send` 从本机读取源文件。`/design` 可以在用户确认后请求模型提出脚本和参数。发起端核对目标和预算，各执行端独立批准程序、解释器和资源池。未批准的请求只保存为文本。
3. **确认计划。** 控制器计算每端的样本和尝试次数。选优复测也计入总预算。用户确认后再启动运行。受信任的 CLI 或 MCP 客户端也可在已有授权范围内直接提交。
4. **执行和接收。** 控制器在发送前保存 Attempt ID。接收端持久化任务，核对本机额度和资源池，在启动前再次检查授权。Ignition 的 Supervisor 直接等待原生子进程并记录退出证据。
5. **校验结果。** 控制器取回允许的文件，按收据核对长度与摘要。开启复测时，[选优逻辑](../crates/runtime/src/refine.rs)先核对完整性，再把入选参数和第二轮任务一起保存。[报告](../crates/runtime/src/report.rs)分开统计两轮数据。

## 控制器、执行端与多数派

| 组件 | 管理的决定 | 中断后的行为 |
| --- | --- | --- |
| 原发起端的控制器 | 运行计划、分派、重试、复测与收集 | 同一工作空间中用 `/resume ID` 恢复 |
| 执行端的节点服务 | 接收任务、检查授权、选择可用的资源池槽位 | 已接收的离线队列在节点运行时可以继续。节点重开后先核对已有作业 |
| 作业 Supervisor | 单个本机进程的生命周期与日志 | 退出终端或节点服务不会主动取消该进程。若退出证据缺失，保留 `unknown` |
| 可选的 Mission 投票组 | 提交必须经多数派同意的分派记录 | 缺少多数派时无法提交新分派。选出新 Leader 后，控制器和结果仍在原设备上 |

普通运行直接向 Worker 提交。启用投票组的 Mission 先经过[共识提交](state.md)，再由执行端接收。只有执行端确认的工作才能计入离线接收进度。调度上限与接收进度见[调度与优先级](scheduler.md)。

## Native 执行边界

v1 仅实现 Native 执行。脚本使用本机账户的权限，任务目录和快照不能阻止脚本访问其他文件或网络。Docker Compose 用于开发验收。详情见[权限说明](permissions.md#native-执行边界)。

`sundancer worker` 使用受信任的本机标准输入输出协议。`sundancer node serve` 接收配对和经授权的网络请求。两种接口的信任边界不同，请勿把本机直接执行接口暴露到网络。
