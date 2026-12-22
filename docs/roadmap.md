# M1–M6 路线图与历史验收记录

1.4支持从终端、命令行和本地 MCP 客户端[用一个主对话管理多机任务](pipelines.zh-CN.md)。当前目标平台为 macOS ARM64、Linux x86-64 和 Linux ARM64。Windows 支持列为 2.0 的候选项，版本尚未确定。浏览器与手机入口留待后续版本。

下文保留 0.1.0 阶段的范围和证据。单任务与客户端接入见 [MCP](mcp.zh-CN.md)，两阶段复测与离线接单见 [v1.0](v1.md)，构建和升级见[分发说明](distribution.md)。

这一版以双设备实验为交付范围。用户在一个真实 TUI 或 CLI 里确认计划，设备按授权执行，控制端重新打开后能核对进度、原始结果和用量。以下区分已通过的软件验证和仍需两台实机才能确认的结果。复现命令见[验收手册](acceptance.md)。

## M1–M6 历史验收

2026-12-21 UTC 在 Apple Silicon 上，macOS 原生进程和断网的 Linux ARM64 容器各通过 99 项 Rust 测试。`cargo fmt` 与严格 Clippy 检查通过。三份试用包覆盖 macOS ARM64、Linux ARM64 和 Linux x86-64。解包后分别运行，核对示例与 SHA-256。x86-64 程序由 ARM64 Docker 主机模拟运行，另与原生 Mac 配对完成 100 个 CPU 样本，不能据此判断实际 Arch 性能。试用包未公证，未对外发布。

## 已实现和已验证

| 阶段 | 已交付 | 验收依据 |
| --- | --- | --- |
| M1 持久执行 | Native 脚本、独立 Supervisor、超时、取消、状态恢复、日志轮转与进度 | [Worker](../crates/cli/tests/worker.rs) 强制重启后恢复原进程和离线退出证据。[本机测试](../crates/cli/tests/jobs.rs)覆盖并发请求、进程组与未知状态 |
| M2 双机协作 | Beacon 配对、mDNS、显式私网路由、脚本和结果授权、断点续传 | [Compose](../dev/m2/demo.sh) 在无默认路由的网络里验证发现和断网恢复，10 个 CSV 样本各一次。[Fleet](../crates/cli/tests/fleet.rs) 覆盖成员移除、重放和越权拒绝 |
| M3 可复现实验 | 内容快照、按需分发、外部文件可选摘要、按池排队和矩阵重试 | [矩阵](../crates/cli/tests/matrix.rs) 中途强杀控制端，100 个有效样本共 101 次执行。[快照](../crates/cli/tests/snapshots.rs) 验证对象复用、数据留在本地、内容变更阻止启动 |
| M4 分布式恢复 | Mission 独立 Raft 组、经提交的矩阵分派、领导权交接、事件流和持久游标 | [双节点断网](../dev/m6/demo.sh) 停止新增提交，已提交工作继续。[三节点断网](../dev/m6/partition.py) 多数派选举和提交，旧 Leader 恢复后收敛。[提案测试](../crates/cli/tests/mission.rs) 验证发送者身份与去重 |
| M5 按需推理 | 本机草稿、跨设备规划和结果分析、按授权交接、额度窗口、Token 记账、Workflow 与 MCP | [本机回放](../crates/cli/tests/pilot.rs) 与[异机回放](../crates/cli/tests/agent.rs) 走真实进程和 QUIC。实验不重启，脚本复跑不调用模型。[安装版 CLI](../dev/m6/cli.py) 通过本地固定回复验证草稿、分项用量、额度拒绝和切换。真实 Codex App Server 在本机返回了可用窗口与重置时间，重复查询命中缓存 |
| M6 用户流程 | [默认终端](tui.md)、确认后脱离终端运行、每设备完整比较或分摊、按收据核对报告 | [首次启动](../dev/m6/first_run.py) 从空白容器按[英文指南](quick-start.md)完成两轮共 24 个样本，模型请求为零。[伪终端](../dev/m6/terminal.py) 覆盖配对、私网地址切换、拒绝计划、退出再打开、复用、跨 Mission 暂停恢复和交接。一次本地 CLI 回放生成脚本，审阅授权后两轮共四次执行未再次调用模型。Compose 运行 2 × 10 × 5 个 CPU 样本。[原生 Mac 与 Linux 容器](../dev/m6/host.py)再运行 100 个 CPU 样本，核对快照复用、原始文件和不同平台的结果。Apple M4 独立完成 10 × 5 个 Metal 样本 |

离线、重连和长时间等待由程序处理。20 小时边界使用[虚拟时钟](../crates/runtime/src/matrix.rs)验证，覆盖重复恢复和零模型调用。真实进程重启、事件游标、撤销、预算、结果缺失和篡改由[实验测试](../crates/cli/tests/experiment.rs)覆盖。[隔离网络存续测试](acceptance.md#长任务存续)默认运行 60 秒。中途断线重连的 60 秒用例和离线结束的 24 秒用例都只执行一次，两个节点的模型请求均为零。[后台回收](acceptance.md#在后台收尾)通过后写入 `passed.json`。两组 20 小时实测已提前停止，未计作通过。

## 待实机复验

- **Mac 与 Arch**　按[双机步骤](acceptance.md#mac-与-arch-双机复验)验证物理 LAN、实际 mDNS 和已有 Tailscale 网络切换。Compose 已经验证隔离 LAN 和关闭组播后的显式路由。
- **Metal 与 CUDA**　同一份脚本、相同输入，每端 10 组参数，每组 5 次。使用 `--paired --verify` 检查完整的 100 份原始数据及 10 个对比值。当前没有 Arch CUDA 的实测数据。
- **真实 Agent 成功调用**　两个回环 Worker 用已安装的 Codex 和 Claude Code 配合本地固定回复，验证了规划、执行、额度拒绝和跨节点分析交接。额度读取、固定回复和真实订阅推理分别验收，最后一项仍待复验。

## 当前边界

一个 `SUNDANCER_HOME` 是一个本地工作空间，能管理多个 Mission，不要求 Git 仓库。当前 Workflow 是有版本的参数矩阵。自然语言规划从已批准的程序中选择。模型返回的命令、文件路径和权限变更不会被执行。

用户显式建组后才有 Raft 多数派保护。Leader 可以交接，矩阵控制器和结果库仍在启动它们的设备，失去控制端时已提交且已下发的作业可以继续。两台投票设备互相断开时无法提交新分派。执行端在离线期间只知道本机已收到的成员版本与授权。

多阶段任务图、完整的会话恢复、历史 CLI 日志补录、自动迁移控制器、动态投票成员、只读副本、系统级文件挂载、安全抢占、Docker 执行后端和公网中继均在本版范围之外。Docker Compose 只用于开发验收。
