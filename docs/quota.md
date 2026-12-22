# 额度、Token 记账与自动切换

当前版本通过本机 CLI 获取实际返回的窗口和用量。`/usage` 与 `sundancer quota show` 只读取本机数据库。额度是服务商报告的窗口用量百分比与重置时间，Token 是已发生的用量，二者不做换算。操作步骤见 [Pilot 说明](../crates/pilot/README.md)。

每台设备的 [Pilot 账本](../crates/pilot/src/quota.rs)按额度池和时间窗口记录观测值。[Runtime](../crates/runtime/src/analysis.rs) 在请求规划或分析时使用候选排序。普通脚本不需要模型额度，监控和重连不触发推理。

## 如何判断额度状态

`/usage` 中 Agent 名称旁的 `unknown` 表示当前工作空间还没有有效的额度记录。侧栏将同一状态写为 `no quota data`。首次打开、切换 `SUNDANCER_HOME` 或已知窗口全部到期时都可能出现。用 [`/setup`](tui.md#设置本机-agent) 单独检查本机 CLI 是否已安装、是否已登录。登录成功后仍可能没有额度记录。

在运行规划的设备上输入 `/refresh`，等查询完成后再看 `/usage`。当前版本只查询本机 Codex 的额度，整个过程不发起模型请求。Mac 和 Arch 各自保存观测记录。

Claude Code 的额度来自正常调用返回的限额事件或接入的状态栏数据。即使已有 Token 用量，额度仍可能显示 `unknown`。

`Auto` 优先选择 `available`，仍可能尝试 `unknown`，并跳过 `exhausted`。若本次只想用本机 Codex 规划，可在目标中用 [`@codex`](tui.md#只让-master-agent-规划) 指定唯一的规划者。

## 获取剩余额度

| 来源 | 触发方式 | 适用范围 |
| --- | --- | --- |
| [Codex App Server](https://learn.chatgpt.com/docs/app-server) | `/refresh` 或 `sundancer quota refresh` 按需调用 `account/rateLimits/read` | 保留服务商返回的各额度池、窗口、已用百分比和重置时间 |
| [Claude Code 原生事件](https://code.claude.com/docs/en/changelog) | 正常执行时监听 `rate_limit_event` | 只记录实际返回的状态、利用率和重置时间。只有告警时不推算百分比 |
| [Claude Code Status Line](https://code.claude.com/docs/en/statusline) | 将已有状态栏 JSON 的副本送入 `sundancer quota claude-status` | 仅采集可用的额度字段，允许缺少某个窗口 |
| 本机历史日志 | 尚未实现，当前无需读取历史会话 | 仅补充 Token 用量，不能还原订阅余额 |

Codex 使用本机已登录的 App Server，经标准输入输出请求额度。同一设备、同一池在 30 秒内复用缓存，查询失败也不立刻重试。Claude 可选接入现有 Status Line，仅读取 `rate_limits`。不改动 CLI 配置，不通过空 Prompt 探测。没有实时数据时显示未知。

Sundancer 启动一次性规划、分析和草稿 CLI 时，从子进程环境移除常见 API Key 和云平台计费开关，不修改用户环境。CLI 保存的登录和账户计费设置仍然有效。缺失或无效的 Token 计数保留为未知。Codex 同一次调用中若先有临时错误后有成功终态，不会重复向第二个 Agent 发起请求。

默认将不同设备的 CLI 分开。若两端共用订阅，在启动 Worker 和控制端之前将 `SUNDANCER_CODEX_POOL` 或 `SUNDANCER_CLAUDE_POOL` 设成相同的非默认值。远端分析根据设备与服务商关联池标识，不传登录凭据。同一个池的相同时间窗口保留最新一次观测。已耗尽的共享池不能通过切换到另一台设备再次入选。新的远端 Codex 查询只可清除该设备此前的临时拒绝记录，不能清除其他设备或周窗口的限制。

## Token 记账

每次准备启动本机 CLI 或提交远端调用前，先写入一条独立请求。`quota show` 下的 `requests.attempts` 是尝试次数。`reported` 是有用量报告的请求，`unreported` 是已收到结果但未报告用量的请求，`unresolved` 指尚未获得确认的请求。后两者的实际费用未知。`turns` 保留原有语义，表示去重后的用量记录条数。历史记录不回填请求数。两端都保留委托记录，同一次委托的用量不跨设备相加。

主对话的每次提问单独记账。[多阶段计划](pipelines.zh-CN.md)中，用户批准执行前的规划与后续分析分开统计。跨设备分析在控制器和执行端各记一次。控制器用同一收据 ID 去重，本机分支只由本机 Worker 登记。`/chats`、`/activity` 和读取历史不会发起模型请求。

账本将普通输入、缓存读取、缓存写入和输出分开。Codex 的 `input_tokens` 包含读取和写入，先扣除这两项再记录普通输入。Claude Code 分别报告三类输入。推理 Token 已计入输出。若两项缓存合计大于总输入，保留用量未知。[真实 CLI 和本地固定回复](acceptance.md#已安装-cli-的离线验收)可以检查相同总量在两端的分类。

若远端回执丢失，`/usage` 列出近期未确认的收据。`sundancer agent result --from ID --id RECEIPT` 核对发起时的设备和 Agent，取得结果时更新原请求及其用量，重复查询不会重复入账。查收据不会启动新的推理、应用计划或执行脚本。

账本按记录标识去重。同一会话的累计值只记相对上次的增量。例如依次收到 1000、1500、2100，重放末条后合计仍为 2100。这个行为可以用[账本测试](../crates/pilot/src/quota.rs)复验。

## 调度与切换

1. **排除已耗尽的池。** 任一仍有效的窗口耗尽，就跳过该池。短窗口重置不能清除周限额。窗口到期后旧值失效，余额要等下一次观测才能确认。
2. **按可用性排序。** 已知可用的候选排在未知候选之前。对于小请求，优先选择有余量且即将重置的窗口。参与此排序的窗口必须有未来的重置时间，且使用率低于 90% 或未提供百分比。其余条件相同时，保留调用方给出的顺序。
3. **只交接已确认失败的调用。** 候选明确失败或额度耗尽时，可以尝试下一个合适的 Agent。远端提交后若结果不明，停止切换并保留收据，先核对原请求。分析切换不重跑实验。

可用[双端测试](../crates/cli/tests/agent.rs)验证授权、用量和切换，也可用[已安装的 CLI 和固定回复](../dev/m6/cli.py)检查真实进程的输入输出。测试中的模拟用量不能代表服务商账单。

## 后续设计

v1 不扫描 CLI 的历史对话。若增加历史补录，需要在本机提取最少的计量和去重字段，单独标记无法归入 Mission 的用量。对话、工具参数和原始日志不随计量记录传输。按价格估算的金额与服务商确认的实际支出也需要分开显示。
