# Sundancer

Sundancer 让自己的设备分工跑实验。目标是在一个对话里安排多个 Agent，脚本执行期间由程序等待、记录进度和收集结果。

**M1 已可在 macOS 和 Linux 上运行可信的本机脚本。** 关闭终端或重启本地 Worker 后，独立 Supervisor 继续托管作业。监控无需模型、API Key、Docker 或网络服务。

**M2 已能让两台设备分工。** 设备用一次性邀请配对，执行端用户逐个批准脚本、参数范围和期限，控制端提交后可以离开，重连重放不会重复执行，结果按摘要校验后取回。已在 Docker Compose 双节点环境验证，Mac 与 Arch 实机验证尚未完成。

**M3 已能复现实验。** 输入可固定为按内容寻址的快照，大数据只记位置不复制；每个任务得到私有可写副本。执行端按资源池和优先级排队。控制端展开参数矩阵、重试明确失败的样本，中断后续跑不会重复执行。

**M4 已能在多数派约束下分派。** 每个 Mission 运行一个 Raft 组，分派经多数派提交后才会执行；控制端离线时，已提交的工作继续，新分派等待多数派。

**M5 只在需要时推理。** `analyze` 调用本机的 Claude Code 或 Codex 分析结果，额度耗尽时交给另一个 Agent，实验不受影响；保存的纯脚本 Workflow 复跑时不调用模型；已有的 Agent 会话可以通过 `sundancer mcp` 查看和启动运行。真实 TUI 和实机验收仍在[路线图](docs/roadmap.md)中。

## 跑一次五秒实验

安装支持 Rust 2024 的稳定版工具链和本机 C 编译器，在仓库根目录执行以下命令。首次构建可能需要下载依赖。

```sh
cargo build --locked
export SUNDANCER_HOME="$(mktemp -d)"
target/debug/sundancer job start --id odd -- /bin/sh examples/squares.sh odd
target/debug/sundancer job start --id even -- /bin/sh examples/squares.sh even
target/debug/sundancer job status odd --json
target/debug/sundancer job wait odd
target/debug/sundancer job wait even
target/debug/sundancer job logs odd
target/debug/sundancer job logs even
```

两个作业并行计算 1 到 10 的平方。每份 CSV 含五个样本。用 `job logs odd --stderr` 查看进度日志，或用 `job events odd` 查看持久化的状态变化。示例使用独立临时目录，日常使用默认保存在 `~/.sundancer`。

Native 作业使用本机用户权限，没有系统沙箱。仅运行可信命令。

## 继续探索

- [Ignition 使用说明](crates/ignition/README.md)介绍本地 Worker、脚本进度、取消、日志轮转和恢复边界。
- [Runtime 使用说明](crates/runtime/README.md)介绍配对、授权、远程提交、断线恢复、结果下载、优先级队列和实验矩阵。[Strata 说明](crates/strata/README.md)介绍输入快照。`sh dev/m2/demo.sh` 运行 Docker 双节点演示。
- [设计文档](docs/README.md)介绍模块分工、数据模型和双机协作方案。
- `cargo run --locked -- --demo` 打开使用模拟数据的终端原型。按 Tab 展开 Mission Control，连续按两次 Ctrl+C 退出。
- `cargo test --workspace --locked` 运行本机作业、Worker 重启、双设备协作和终端回归测试。
