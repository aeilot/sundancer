# 工程架构与模块边界

Sundancer 采用单仓库、统一版本的 Rust Cargo Workspace，向用户交付一个 `sundancer` 二进制。Beacon、Strata、Pilot、Ignition 是内部模块名。四个库从一开始就可以单独测试，成熟后再考虑独立仓库、发布和品牌。当前 Cargo Workspace 包含 CLI、[Ignition](../crates/ignition/README.md)、Beacon、[Strata](../crates/strata/README.md)、[Pilot](../crates/pilot/README.md) 和 [Runtime](../crates/runtime/README.md)。Strata 不依赖其他 crate，Runtime 在启动 Attempt 前用它物化快照。CLI 的单次管理命令和本地 Worker 直接调用 Ignition；`node serve` 由 Runtime 处理经 Beacon 认证的远程请求，核对授权后交给 Ignition。下面的依赖图描述 Runtime 接入后的目标结构。

## 七个 crate

| 目录 | Cargo 包名 | 职责 |
| --- | --- | --- |
| `crates/beacon` | `sundancer-beacon` | [网络](network.md)中的设备发现、身份验证、配对、连接和数据流 |
| `crates/strata` | `sundancer-strata` | [虚拟文件系统](vfs.md)、快照、私有修改层、缓存和按需物化 |
| `crates/pilot` | `sundancer-pilot` | [适配 Codex 和 Claude Code](pilot.md)，统一会话、事件、用量和额度观测 |
| `crates/ignition` | `sundancer-ignition` | 本机进程托管、日志、退出状态、超时、取消和恢复核对 |
| `crates/core` | `sundancer-core` | [Workspace、Mission、Task](mission.md) 等领域类型与状态规则 |
| `crates/runtime` | `sundancer-runtime` | [Workflow](workflow.md) 展开、任务调度、授权、预算、持久化和跨模块协作 |
| `crates/cli` | `sundancer-cli` | 构建 `sundancer`，提供命令行、交互界面和进程入口 |

## 依赖方向

箭头从使用方指向依赖。每个节点使用同一套程序，Leader 和 Worker 是运行时角色。

```mermaid
flowchart TD
    CLI --> Runtime
    Runtime --> Core
    Runtime --> Beacon
    Runtime --> Strata
    Runtime --> Pilot
    Runtime --> Ignition
```

- 四个可复用库不依赖 Core、Runtime 或 CLI。各自的公开接口使用本领域的类型。Core 只承载 Sundancer 领域模型，避免把跨模块实现塞进公共库。
- 跨库适配放在 Runtime。例如 Strata 只需要按内容标识获取字节，Runtime 检查 Mission 权限后通过 Beacon 读取远程内容。Strata 无需了解 iroh。
- Pilot 报告额度和会话状态，Runtime 的 [Quota Manager](quota.md) 汇总共享额度池，为调度与交接提供依据。Ignition 管理本机作业，Runtime 维护作业与 Task 执行尝试的对应关系，决定是否重试。
- 每个可复用库配备自己的 README、最小示例和独立测试。跨节点、跨模块行为在仓库级集成测试中验证。首版不为各库分别部署服务。

## 一次双机实验

1. Mac 上的 Runtime 通过 Pilot 调用 Claude Code 生成脚本，Strata 固定这次使用的脚本版本。
2. Runtime 通过 Beacon 向 Arch 提交已授权的执行请求。Arch 核对请求与已有执行记录，借助 Strata 将脚本放入任务目录，复用本地数据。
3. Arch 上的 Ignition 运行脚本并记录输出。等待期间无需保留 Claude Code 会话。Mac 断线不会触发新一轮执行。
4. 恢复连接后，Runtime 核对原执行记录，通过 Beacon 按需收集结果。仅在需要分析时通过 Pilot 调用 Agent。

## 持久化与共识归属 Runtime

Runtime 为每个 Mission 管理 [Raft 控制状态和本地事件日志](state.md)。Beacon 只传输协议消息。Ignition 在本机保存作业证据，Strata 管理文件内容。选举与重连均不调用模型。

## 两级调度归属 Runtime

[Scheduler](scheduler.md) 在 Mission Leader 侧选择 Agent 和执行节点，在 Worker 侧仲裁多个 Mission 对本机资源的请求。Pilot 提供观测，Ignition 执行已获准启动的作业。日常排序、准入和排队无需模型调用。

## Experiment Matrix 归属 Runtime

Runtime 负责[实验矩阵](workflow.md#实验矩阵)的参数展开、跨设备分派、并发与预算控制、重试和结果汇总。Pilot 只在需要推理时接入 Agent。Ignition 接收已经确定的本机作业，负责进程生命周期和执行记录，无需理解参数组合、实验排名或跨节点策略。

## Ignition 首版执行后端

首版只实现 Native 后端。持久化 Supervisor 独立于 Worker 和 Agent 的生命周期，由同一个二进制启动，负责等待本机进程退出、保存日志和最终状态。原生进程以本机用户权限运行，任务目录不提供沙箱隔离。macOS 和 Linux 的系统级保护分别验证，见 [Native 执行边界](permissions.md#native-执行边界)。

仅为后续 Docker 后端预留启动、查询状态、取消和获取日志的接口。首版用户无需安装 Docker。开发环境仍使用 Docker Compose 模拟多个节点。

### M1 本机执行链路

`sundancer worker` 由控制程序通过标准输入输出驱动，启动时核对未完成记录，不监听端口。`sundancer job` 提供同一套能力的单次管理命令。两者都能在提交后退出。Supervisor 在独立会话中持有作业锁，直接等待前台子进程。Worker 重启后按相同 ID 和执行指纹查找原记录。

Supervisor 同时排空两路日志，用本地 FIFO 接收子进程退出和取消通知。无输出时低频核对取消标记和超时。资源与自报进度按查询采样，终态和最终观测一次落库。等待作业的 CLI 阻塞在作业锁上，监控全程无需 Agent 会话。没有已提交的终态且 Supervisor 锁已释放时，保留 `unknown`，不自动重启程序。主机重启后的应用级续跑另行讨论。
