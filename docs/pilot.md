# Pilot 与 Master Agent

> **M5 已实现：** Claude Code 与 Codex exec 适配器、额度耗尽时交接分析、`sundancer mcp` 入口，见 [Pilot 说明](../crates/pilot/README.md)。按阶段恢复会话尚未实现，目前每次分析都新建会话。

Master 是 Mission 在某个阶段需要的决策角色。Pilot 负责与设备上的官方 CLI 交互。Runtime 保存计划、执行记录和预算，即使原会话退出也能继续工作。

## 两种入口

- **从 Sundancer 发起。** Runtime 提供精简的目标、相关资源、授权范围和必要的结果摘要。优先请求结构化输出。只有需要探索时才开放相应的 MCP 工具。Runtime 独立校验参数、路径、权限与预算，再按 Mission 的确认策略执行。
- **从现有 Codex 或 Claude Code 发起。** 用户当前的 Agent 通过 Sundancer MCP 查看资源、提交计划和查询结果。提交后取得 Mission 标识，无需额外启动一个规划 Agent。用户可以关闭原会话。

## 按阶段选择会话

每次需要决策时，Runtime 综合任务连续性、上下文大小、以往实际用量和会话可用性选择恢复或新建。Pilot 提供相应操作和观测数据。

| 场景 | 优先行为 |
| --- | --- |
| 同一 Agent 继续修改刚编辑的代码 | 原会话可用且上下文仍相关时恢复 |
| 长实验结束，只需比较汇总数据 | 新会话读取目标、关键决策、指标摘要和产物引用 |
| 换设备或换 Agent，无法恢复原会话 | 用任务记录、变更和待办交接，先核对仍在运行的作业 |
| 已保存的脚本流程可直接执行 | 跳过模型调用 |

会话标识仅用于找回对应适配器的会话。恢复会话仍可能消耗 Token。按实际用量评估策略，不能用 CLI 启动次数代替模型请求数。

## 适配器参考

- [Codex App Server](https://learn.chatgpt.com/docs/app-server) 使用 `thread/resume` 恢复会话。需要结构化输出时在当次 `turn/start` 指定 `outputSchema`。
- [Claude Code CLI](https://code.claude.com/docs/en/cli-reference) 在打印模式使用 `--json-schema`，需要延续指定会话时使用 `--resume`。适配器按本机版本探测能力。

## 成本与验证

监控、重连和规则明确的重试均由 Runtime 完成。Pilot 分别报告额度快照与 Token 记录，无法观测外部会话的完整用量时标注覆盖范围。按用户授权从本机历史日志补充用量，默认关闭。共享额度池、重置时间和自动切换由 Runtime 的 [Quota Manager](quota.md) 管理。

使用 Mock 和 Replay 验证两种入口不会重复规划，模拟 20 小时等待期间无监控推理。关闭原会话后，用另一个 Agent 完成分析，核对未重复提交作业。
