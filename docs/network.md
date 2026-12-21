# 网络设计

## 已确定的范围

首版采用 Rust 的 [iroh Minimal Preset](https://docs.rs/iroh/latest/iroh/endpoint/presets/struct.Minimal.html)。LAN 和已有的 Tailscale 网络共用 iroh 的 QUIC 连接与应用协议。局域网用户无需安装 Tailscale。首版不提供 SSH 接入、自建公网协调服务或 Sundancer 中继。

| 路径 | 如何找到对端 | 使用条件 |
| --- | --- | --- |
| LAN | [通过私网接口发现 mDNS 服务](../crates/beacon/src/transport.rs)，组播不可用时可在邀请中携带局域网地址 | 设备之间允许 UDP 通信 |
| Tailscale | 已有的 Tailscale IP，或通过系统解析 [MagicDNS 设备名](https://tailscale.com/docs/features/magicdns) | 两端已有可达的 Tailscale 网络，访问规则允许对应端口 |

MVP 使用 `swarm-discovery` 在本机符合条件的私有或链路本地 IPv4 接口上发布和浏览 `sundancer-v1`。没有默认路由也能在同一隔离 LAN 中发现节点。`--via` 只尝试指定地址，`--no-mdns` 跳过该次操作的组播。缓存地址失效时可通过 `remote --to ID --via HOST:PORT ping` 或 `/route @arch HOST:PORT` 更新。先核验设备身份，成功后写入本机缓存。在终端中，`/join --via HOST:PORT 邀请` 可以跳过组播。未指定固定 `--route` 的矩阵会在重连时重新读取地址，沿用原 Attempt 和已保存的事件游标。显式指定固定路由的运行继续使用原地址。[验收手册](acceptance.md)列出了显式路由和换网复验方法。

## Fleet 与授权

采用 Fleet 成员身份与 Mission 授权相结合的模型。设备加入一次，其他节点在验证成员记录后即可识别它。加入 Fleet 不授予读取 Workspace、启动任务、调用 Agent 或邀请其他设备的权限。

默认交互尽量只保留两个决定：

1. **添加设备时确认身份。** 首台设备自动建立个人 Fleet，界面只显示「设备」。后续设备从「加入已有设备组」进入，确认一次即可。无需选择角色、填写网络配置或逐对配对。
2. **确认计划时确认范围。** 计划列出参与设备、各自能执行的操作、要交换的产物和预算。沿用 Mission 已有的确认步骤。范围内的分派、重试和重连无需重复确认。需要新增设备或扩大权限时，只确认变更部分。自动模式也受预授权上限约束。

例如 Mac、Arch、Server 同属一个 Fleet。实验只授权 Mac 与 Arch 跑脚本、交换结果。Server 可以识别这两台机器，但不能读取实验日志、领取任务或接替 Leader。若 Arch 已获准参与调度，交接时无需重新配对，仍须满足 [Raft 多数派条件](state.md)。

Worker 对每次操作检查已验证的成员身份、对应 Mission 的授权和本机限制，三者都允许才执行。移除成员后，已收到撤销记录的节点拒绝其后续请求。离线节点无法立即获知撤销，界面应区分待同步和已生效。Fleet 所有者签发版本化成员名册。分区期间 Worker 使用本地可见的最新成员版本和未过期的授权，无法实时获知异机上的撤销。

## 实现约束

- 从 Minimal 出发，在 [Endpoint Builder](https://docs.rs/iroh/latest/iroh/endpoint/struct.Builder.html) 显式设置 `RelayMode::Disabled`，不注册公共地址发布或查询服务。只向允许的局域网接口发布必要地址，不广播任务、账号或配对凭据。
- Tailscale 负责自己的[直连或中继](https://tailscale.com/docs/reference/connection-types)。关闭 iroh Relay 不代表 Tailscale 一定直连。不能将 Tailscale 地址当作物理直连的证明。
- 两种路径都用握手确认的 [EndpointId](https://docs.rs/iroh/latest/iroh/endpoint/struct.Connection.html) 识别设备，节点私钥在本机持久保存。名称和 IP 仅用于寻找候选节点。换网不改变任务归属、Leader 或权限。
- 即使同在一个 tailnet，也要验证 Fleet 成员身份和操作权限。网络重连和状态同步由 Runtime 处理，无需唤醒 Agent。

## 通信与配对

帧格式、方法、幂等语义与错误处理见[通信协议](protocol.md)。M2 已按以下四点实现，用法与差异见 [Runtime 使用说明](../crates/runtime/README.md)。首版名册由 Fleet 所有者单点签发，执行授权由 Worker 管理，本版不支持多个名册签发者。

1. 用 `sundancer/pair/1` 和 `sundancer/node/1` 两个 ALPN 标识区分首次配对与已配对通信。节点协议在握手后检查可信设备和操作权限。配对协议仅在用户主动开启的短时间内接受请求。
2. 配对使用一次性邀请。有邀请权限的发起方生成包含自身 EndpointId、可达地址和高熵随机凭据的邀请，通过可信渠道交给对端。加入方核对邀请中的身份后才提交凭据。发起方核对加入设备并确认，原子消费邀请、登记成员，再同步可验证的成员记录。凭据不出现在命令行参数、日志或发现广播里。
3. 控制请求使用独立双向流与长度受限的 JSON 帧。状态事件使用独立的双向流，先发订阅与游标，再接收增量和心跳。产物用独立流传原始字节，按需拉取。不要将大文件编码进控制消息。
4. Worker 持久化接单后再应答。重发同一执行请求时返回已有记录，不能再启动一次。若崩溃导致进程状态不明，先核对本地执行记录。重连按事件游标补齐进度，游标过期时读取快照。

## 验收场景

- 第三台设备加入后，与前两台互认无需额外配对。它不能读取已有 Mission 的产物。仅授权读取一份结果后，仍不能执行脚本或读取其他文件。
- 断开互联网，仅通过 LAN 配对并执行任务。检查无公共发现或 iroh Relay 请求。
- 在禁用局域网组播的环境中，通过可达的 Tailscale 地址配对。已配对设备换网后恢复同一任务，不重启进程。
- 拒绝过期、重复使用或身份不匹配的邀请。未授权节点即使知道地址也不能执行任务或读取产物。
- 模拟 Worker 已接单但应答丢失，验证重发只产生一次执行。模拟持续 20 小时的实验，监控与重连触发零次模型调用。
