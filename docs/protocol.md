# Protocol Specification · Sundancer 1.4

本文描述 Sundancer 1.4在 Beacon 上使用的帧与方法，网络协议主版本仍为 1。两端请使用相同版本。[MCP](mcp.zh-CN.md) 面向本机可信客户端，使用 stdio。[本机 Worker](../crates/ignition/README.md#local-worker) 的 JSON Lines 可携带本机命令，只对可信本地调用开放。网络执行请求只能引用已登记的授权。数据库约束见[数据模型](data-model.md)。

## 建立连接

本机用 `sundancer node serve` 启动服务。程序先核对遗留进程、恢复共识组，绑定本机控制端口并原子替换 `runtime/control.json`，再向标准输出写入包含 `endpoint`、`addresses` 和 `mdns` 的一行 JSON。调用方读到这一行就可以向本机发送命令。该文件包含私有凭据，不要在日志里打印或发送给对端。

1. 使用 iroh Minimal、私网直连和各端持久身份。通过 LAN 发现或现有 Tailscale 网络找到地址，再由 QUIC 握手确认 EndpointId。地址、昵称和远端提供的文本均不能证明身份。
2. `sundancer/pair/1` 每个连接只处理一种配对方式，每条入站请求的 JSON 上限为 1 KiB。`pair.request` 提交手动邀请凭据，等待时继续使用原凭据。通用邀请等待拥有者批准，定向邀请预先绑定对端身份。`pair.nearby` 只在拥有者的限时窗口内接受请求，使用 QUIC 对端身份。窗口未开放或请求失效时返回 `NOT_READY`，拥有者明确拒绝时返回 `DENIED`。批准后加入端须在同一连接提交 `pair.finish`，拥有者核验本机请求和名册版本后登记成员并返回签名名册。两种方式均不创建执行、数据或模型授权。
3. `sundancer/node/1` 以 `node.hello` 开始，双方交换 `version`、`max_frame`、`features` 和 `roster`。主版本为 1，服务端返回双方特性的交集。使用双方较小的帧上限。节点检查所有者签名、名册版本及握手身份，拒绝已移除的设备。
4. 各业务方法再次检查成员关系及对应授权。旧成员重新加入后必须取得新授权。权限更新只对已收到新名册的设备生效。离线期间不能假定已得知其他节点的撤销。

## 线格式

每个请求新开一个 QUIC 双向流。首字节表示用途，随后是 4 字节大端无符号长度和 UTF-8 JSON 对象，长度只计 JSON 正文。默认上限 256 KiB。拒绝零长度、超限、重复键、非法编码和截断帧。请求方写完一帧后关闭写端。响应方使用相同的 JSON 帧格式，结束时发 FIN。`_ms` 时间戳为 Unix 毫秒。

| 字节 | 用途 | 响应 |
| --- | --- | --- |
| `0x01` | 控制 | 一帧结果或错误 |
| `0x02` | `event.subscribe` | 首帧确认订阅，后续事件、心跳或错误每条一帧 |
| `0x03` | `artifact.fetch` 或 `snapshot.fetch` | 一帧元数据加指定长度的原始字节，或一帧错误 |

请求包含 `id`、`method`、`params`。响应回显 `id`，且仅含 `result` 或 `error` 中的一项。请求 ID 只关联一次传输，禁止用它替代持久化的 Attempt ID 或分析回执 ID。

## 接单示例

直接分派模式的一次提交如下。参数数组对应执行端批准的逐位置规则，合法参数不会被拼入新的 Shell 命令。

```json
{"id":"r7","method":"task.submit","params":{"mission_id":"bench","task_id":"c000-r1","attempt_id":"trial-c000-r1-a1","grant_id":"gpu","args":["1"],"priority":0}}
```

`queued` 表示节点已持久接单。请求也可能直接返回 `starting`、`running` 或终态。执行端按 `(peer, mission_id, attempt_id)` 去重。同一请求重放读取原状态，修改任务、grant 或参数返回 `CONFLICT`。新 Attempt 在同一写事务中核算执行预算，重放不重复计数。计划允许的明确失败或不完整结果才能进入下一次尝试。

已有 Raft 组的 Mission 不允许直接 `task.submit` 或 `task.enqueue`。控制端通过本机私有通道提出 `mission.assign`，必要时转发给 Leader。多数派提交后由目标 Worker 本地应用并检查 grant。提交成功不等于执行端已接单。目标设备已知拒绝时会保留拒绝原因。

`task.submit` 和 `mission.assign` 均支持可选的 `queue`，例如 `{"run":"first","slots":1}`。目标 Worker 按原发送者、Mission 和运行限制本机并行数。相同尝试 ID 不允许更换队列，同一队列不允许更改额度。`task.status` 回传队列信息，控制器核对任务、尝试、参数、授权和额度后再计算接单进度。普通请求可省略此字段。

## 本机工作节点状态

`worker.status` 仅在使用本机控制凭据的回环通道上提供，返回设备 ID、PID、版本和附近配对能力。远程设备的能力查询不包含 PID。旧版缺少该方法时，本机命令会检查能力、启动记录和托管作业。重启由[工作节点所在设备](tui.md#重启工作节点)管理，局域网协议没有远程重启方法。

## 方法与授权边界

| 方法 | 关键输入 | 授权和结果 |
| --- | --- | --- |
| `node.capabilities` | 空对象 | 当前成员可读身份、版本、平台、并行度、资源池、解释器和 `resources`。后者含 CPU、内存、GPU 厂商提示、负载、队列及运行环境。未知信息留空，不启动测试脚本。`nearby_pairing` 说明协议支持附近配对，当前网络仍需允许组播。`script_review` 表示支持脚本审阅，`single_script` 表示允许没有位置参数的单次脚本 |
| `review.offer` | `id, mission, recipe, max_runs, timeout_secs, expires_ms` | 保存待审文本，返回 `id, state, digest`。重复提交返回当前决定，同 ID 更改申请内容会被拒绝 |
| `review.status` | `id` | 仅原发送者及原成员版本可读。已批准状态会重新检查授权。网络没有批准接口 |
| `grant.list`、`grant.describe` | 空对象或 `mission_id, grant_id` | 仅列出调用方有效的脚本权限，含参数、摘要、输出、剩余次数及到期时间，隐藏主机路径 |
| `task.submit` | 见上例 | 仅限直接分派，不能创建或扩大 grant |
| `task.enqueue` | 与 `task.submit` 相同 | 同样的授权、去重、预算和准入规则。记录尝试后即可回复，Worker 异步启动。旧端明确返回 `UNSUPPORTED` 时可用同一 ID 改发 `task.submit` |
| `task.list` | 可选 `mission, offset` | 1.1 新增。按接单倒序返回调用方仍有权限查看的单任务，每页最多 50 项。返回 `tasks` 和可为空的 `next_offset` |
| `task.status`、`task.cancel` | `mission_id, attempt_id` | 只操作属于请求方的 Attempt，检查授权和当前状态 |
| `event.subscribe` | `mission_id, source_id, after_seq` | `source_id` 是该请求方的 Attempt ID。首次从 0 开始，重连提交本地游标 |
| `artifact.fetch` | `mission_id, artifact_id, offset` | 仅限已登记的结果，检查授权、归属及长度 |
| `snapshot.manifest` | `share_id` | 指定成员的只读分享授权。只返回文件摘要、逻辑路径和外部输入要求，隐藏源端绝对路径 |
| `snapshot.fetch` | `share_id, digest, offset` | 只允许传输该清单中固定的普通文件对象，不传外部引用的数据 |
| `pilot.offer` | `mission_id, agent, scope?` | 单独授权后可读剩余次数、窗口和可选的 `installed` 可执行文件提示。不会启动模型 |
| `pilot.submit` | `id, grant_id, mission_id, agent, question, brief, handoff, timeout_secs, scope?` | 一次分析或规划，按用途单独授权，先登记预算。分析 `brief` 上限 48 KiB，规划清单上限 32 KiB，问题上限 4096 字节，超时上限 600 秒 |
| `pilot.result` | `id` | 在授权有效期内读取原回执。状态为 `pending`、`finished` 或 `unknown`。不启动推理 |
| `pilot.wait` | `id` | 对已有调用等待至多 4 秒，检查当前成员和授权，返回 `id, ready`。收到通知、旧端不支持或连接中断时仍按原 ID 查询 `pilot.result`。通知不能作为完成证据 |

Raft 复用节点控制流。`raft.append`、`raft.vote`、`raft.prevote`、`raft.snapshot` 和 `raft.transfer` 携带 `mission` 和 openraft 的 serde 结构。`mission.propose` 使用 `mission` 与 `command`，其中 `by` 必须等于已认证的直接发送者。`mission.status` 只对参与该组的节点开放。当前版本使用固定投票组。

`recipe` 仅允许 `language, source, params, repeats, outputs` 和可选 `retest`。源码为不超过 64 KiB、2048 行的 UTF-8 文本，拒绝终端控制符和隐藏方向字符。单份序列化请求上限 128 KiB。默认有效期 24 小时，每个发送者最多保留 64 份未过期的来信，含已处理的请求。解释器路径、资源池和接收端授予执行权的操作都留在接收端。

分析交接时，`brief` 可按用户的明确选择附带 `previous_decision`，只包括同一次运行的 ID、上一个问题和回答摘要。分析组的 `stage` 区分初测和复测。普通分析不附带上一次对话。

## 单任务映射

`start_task` 把 `task` 映射为 `task_id`，生成稳定的 `attempt_id` 为 `direct-TASK-1`。任务 ID 限 1 至 55 个 ASCII 字母、数字、下划线或连字符，保留前后缀后总长度不超过 64 字节。控制端不接受 Agent 自行指定的 Attempt ID。工作端按已认证身份、Mission 和 Attempt 去重，变更参数或程序授权会被拒绝。

`task.list` 在分页前过滤调用方、成员版本、授权有效期、撤销状态和上述 ID 形式。列表读取作业状态，不扫描结果目录。矩阵尝试的 ID 以 `-aN` 结尾，由 `run_status` 查询。结果校验仍使用 `task.status` 与 `artifact.fetch`。快照访问仍使用 `snapshot.manifest` 与 `snapshot.fetch`。`task_list` 缺失的旧节点应整体升级后再使用。

## 事件游标

首次响应携带 `subscription_id`、`mission_id` 和 `source_id`。事件正文包含 `seq`、`state`、`revision`、`progress`、`at_ms` 和 `snapshot`。心跳的 `result` 为 `null`，不改变游标。Worker 在状态变化后以 250 毫秒间隔检查本地证据，无变化时退避到最多 4 秒。空闲约 5 秒后发送心跳，读取超时 11 秒。

每个已授权 Attempt 保留最近 32 条变化。游标落后于保留范围时，直接返回 `snapshot: true` 的最新状态。游标超前时返回 `CURSOR_EXPIRED`。控制端在一次事务中更新投影和游标，忽略重复序号，终态仍回到 `task.status` 核对身份、授权和结果清单。订阅中断后从已提交游标恢复。事件流没有开放独立的 `mission.snapshot` 方法。

## 文件与恢复

传输元数据含 `artifact_id, name, size, digest, offset, length`，其中 `length = size - offset`。超出范围的偏移会被拒绝。下载先写同目录中锁定的 `.part` 文件，根据现有长度续传。核对完整 SHA-256 和长度后原子发布，目标文件已存在且内容不一致时拒绝覆盖。长传输按写入进度定期重新检查授权。

```json
{"id":"r8","error":{"code":"CONFLICT","message":"request not completed","retryable":false}}
```

| 错误 | 处理 |
| --- | --- |
| `INVALID_ARGUMENT`、`UNSUPPORTED` | 检查版本、方法及字段 |
| `DENIED`、`EXPIRED` | 核对设备成员关系与本机授权 |
| `NOT_FOUND`、`CONFLICT`、`INTEGRITY` | 核对持久化标识与证据，不能据此重复执行 |
| `BUSY`、`NOT_READY`、`NO_QUORUM` | 等待并重查同一请求。未确认的 Raft 提案可能随后提交 |
| `BUDGET_EXCEEDED`、`QUOTA_EXHAUSTED` | 检查授权计数和额度窗口，不自动扩大范围 |
| `CURSOR_EXPIRED` | 重新核对状态与游标，避免跳过缺失的事实 |

`scope` 省略时默认为 `analysis`。现有分析回执的请求摘要不变。`plan` 只允许单个 Mission 的已授权程序清单，模型响应包含索引和矩阵字段，控制端重新核验后再交由用户确认。规划请求和分析请求各自查找对应的有效授权。

远端决策的 `params.id` 在启动前持久化。同 ID 改内容会被拒绝。丢失回包后只查回执，超过截止时间仍无持久结果时保留 `unknown`，不会自行再花一次额度。外部程序与模型服务没有全局严格一次执行保证。

## 互操作验收

[MCP 集成测试](../crates/cli/tests/harness.rs)覆盖客户端调用、只读模式、授权和结果校验。[跨系统验收](../dev/v1/mcp.py)在新的只读会话中查询原单任务，再用 CLI 重放同一请求，检查执行端只启动一次。

[Beacon](../crates/beacon/src/wire.rs) 覆盖解帧和异常长度。[任务测试](../crates/cli/tests/fleet.rs)、[事件与预算测试](../crates/cli/tests/experiment.rs)、[快照共享](../crates/cli/tests/snapshots.rs)、[跨机分析](../crates/cli/tests/agent.rs)和[共识分派](../crates/cli/tests/mission.rs)用真实进程和私网 QUIC 复验协议。
