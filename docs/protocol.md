# Protocol Specification · v1 草案

本规范定义 Beacon 与 Runtime 的互操作边界，供 M2 及后续阶段实现。M1 只在本机使用 [Job 与事件模型](data-model.md)，不监听端口。[本地 Worker](../crates/ignition/README.md#本地-worker) 的 JSON Lines 输入仅供可信本机控制程序使用，允许传入原始参数，禁止直接转发给网络客户端。下文的 ALPN、消息大小与方法名是首版提案，尚无线上兼容承诺。M2 已实现握手、配对、任务和产物方法，与本草案的差异见 [Runtime 使用说明](../crates/runtime/README.md#已实现的协议子集)。

## 建立连接

1. LAN 发现或 Tailscale 地址只提供路由。使用 [Beacon 的 iroh 配置](network.md)，完成握手并读取对端 EndpointId 后再处理请求。禁止用 0-RTT 发送有副作用的请求。
2. `sundancer/pair/1` 仅在用户打开配对窗口时接受 `pair.request`。加入方从可信渠道获得含目标身份、地址、过期时间和一次性随机凭据的邀请，先核对目标身份。发起方核对申请设备并同意后，原子消费邀请、记录成员关系。拒绝过期、重放或身份不符的邀请。凭据不写入日志，TUI 演示数字不能单独充当凭据。
3. 成员使用 `sundancer/node/1` 重新连接。先调用 `node.hello` 协商可选能力与收帧上限。未知主版本拒绝连接。可忽略未知的描述字段，涉及权限或执行语义的未知字段必须拒绝。
4. Worker 从连接身份、成员记录、已提交的任务归属、有效授权与本机策略核对每次操作。消息里的自报身份、任期或 Agent 的确认文字不能授权。离线节点按[离线规则](state.md)执行。

## 线格式

每个流以一个字节标识用途。JSON 帧为 4 字节大端无符号长度加 UTF-8 JSON 对象，长度只计正文。首版每帧上限 256 KiB，协商后取两端较小值。读取正文前检查长度，零长度、超限、重复键、截断和非法编码均拒绝。时间字段以 `_ms` 结尾，表示 Unix 毫秒。各类 ID 是不透明字符串，不作为文件路径。

| 字节 | 流 | 内容 |
| --- | --- | --- |
| 0x01 | 双向控制流 | 一问一答，各一帧，发送方随后关闭写端。请求可并发，响应按 id 关联 |
| 0x02 | 服务端单向事件流 | 首帧含 subscription_id、mission_id、source_id，随后每个事件一帧 |
| 0x03 | 双向产物流 | 请求一帧 artifact.fetch，响应一帧元数据或错误。成功时紧随约定长度的原始字节和 FIN |

控制请求包含 `id`、`method`、`params`。响应回显 `id`，且仅含 `result` 或 `error` 之一。请求 ID 仅用于关联一次往返。任务执行以持久化的 Attempt 去重。

## 接单示例

前提是计划已提交，目标节点持有执行描述及授权。调度方只传引用。Worker 要核对描述内容、目标节点和授权版本，不能把任意远端字符串直接交给 Shell。

```json
{"id":"r7","method":"task.submit","params":{"mission_id":"m1","task_id":"t9","attempt_id":"a3","plan_rev":4,"assignment_index":81,"grant_id":"g2","spec_id":"s5"}}
```

```json
{"id":"r7","result":{"attempt_id":"a3","state":"queued","revision":1}}
```

`queued` 只承诺节点已持久接单。相同 Attempt 与相同已解析描述重复提交时返回已有状态，即使第一次响应丢失。相同 ID 改换参数、输入版本、目标或授权时拒绝。任务重试必须由 Runtime 明确创建新的 Attempt。超时或断线不构成重试依据。

## 方法与授权边界

除配对和握手外，任务、计划、事件和产物操作必须带 mission_id。表中字段在此前提下列出。

| 方法 | 关键输入 | 成功结果与约束 |
| --- | --- | --- |
| node.hello | features、max_frame | 协商后的功能集合和上限。只向已验证成员开放 |
| node.capabilities | 可选的资源类型 | 授权可见的执行能力和采样时间，不能返回凭据 |
| task.submit | 见示例 | 只有可验证的已提交分派能创建 Attempt。接单、去重与事件同事务 |
| task.status | attempt_id | 状态、revision、终态证据。查不到记录不能推断别处未执行 |
| task.cancel | attempt_id | 登记取消意图或返回已知终态。重复请求不影响其他尝试 |
| event.subscribe | source_id、after_seq | subscription_id，随后发送授权范围内的增量事件 |
| mission.snapshot | source_id | 对应来源的状态与一致游标。超出帧上限时返回授权的快照产物引用 |
| artifact.fetch | artifact_id、offset | size、offset、length、digest。校验范围和授权，按内容版本续传 |

Raft 投票、日志复制及成员变更走独立的内部协议，具体编码随 Raft 库确定。M4 复用节点 ALPN 上的控制流：`raft.append`、`raft.vote`、`raft.prevote`、`raft.snapshot`、`raft.transfer` 携带 `mission` 和 openraft 的 serde 编码；`mission.propose` 把提案转给领导者，`mission.status` 只对投票节点开放。事件订阅者不能通过业务消息伪造共识提交。

## 恢复与错误

事件至少一次投递。接收端按 (mission_id, source_id, seq) 去重，应用事件和推进游标同事务。来源按授权视图维护连续序号，不能用跨 Mission 的本地 SQLite 行号推断缺口。遇到缺口从上一游标补发。游标过期则安装授权快照再订阅。授权变化使旧订阅失效。文件接收先写临时文件，核对长度和完整内容摘要后再发布。中断时保留可验证的偏移。

```json
{"id":"r8","error":{"code":"CONFLICT","message":"attempt specification changed","retryable":false}}
```

| 错误 | 客户端动作 |
| --- | --- |
| INVALID_ARGUMENT、UNSUPPORTED | 修正消息或版本，不自动重发 |
| DENIED、EXPIRED | 停止相关操作，重新核对身份与授权 |
| NOT_FOUND、CONFLICT | 核对归属与原记录，禁止自动生成新 Attempt |
| NO_QUORUM、BUSY | 等待恢复或按 retry_after_ms 退避。重发保留业务标识 |
| CURSOR_EXPIRED | 获取对应来源的状态快照 |
| OUTCOME_UNKNOWN | 对照 Worker 与 Ignition 作业证据，未核清前不改派 |

错误文本须脱敏。不可解码的流直接重置，不回显原始内容。断流、超时和 retryable 只决定是否可再次查询或重发同一请求。外部命令不承诺严格只执行一次。

## 互操作验收

- 分片发送长度头和多字节中文正文，验证精确解帧。发送超限长度时不分配对应正文缓冲区。
- 同一 Attempt 并发提交两次，模拟确认丢失后再换请求 ID 重发。作业仍只有一个，变更参数返回 CONFLICT。
- 撤销权限后终止既有订阅，拒绝断点续传。乱序、重复事件与游标过期恢复后，投影和有效样本数一致。
