# 网络设计

## 已确定的范围

首版采用 Rust 的 [iroh Minimal Preset](https://docs.rs/iroh/latest/iroh/endpoint/presets/struct.Minimal.html)。LAN 和已有的 Tailscale 网络共用 iroh 的 QUIC 连接与应用协议。局域网用户无需安装 Tailscale。首版不提供 SSH 接入、自建公网协调服务或 Sundancer 中继。

| 路径 | 如何找到对端 | 使用条件 |
| --- | --- | --- |
| LAN | [通过私网接口发现 mDNS 服务](../crates/beacon/src/transport.rs)，组播不可用时可在邀请中携带局域网地址 | 设备之间允许 UDP 通信 |
| Tailscale | 已有的 Tailscale IP，或通过系统解析 [MagicDNS 设备名](https://tailscale.com/docs/features/magicdns) | 两端已有可达的 Tailscale 网络，访问规则允许对应端口 |

## v1.2.0 的局域网发现

Worker 默认通过 mDNS 在局域网发布设备 ID 和候选地址。Beacon 使用 `swarm-discovery` 在符合条件的私有或链路本地 IPv4 接口上发布和浏览 `sundancer-v1`。同一隔离 LAN 中即使没有默认路由也能发现节点。

| 操作 | 行为 |
| --- | --- |
| `sundancer node discover --seconds 5` | 在 Shell 中列出五秒内发现的其他节点。可在配对前执行，不会将候选设备加入名册或写入地址缓存 |
| `/pair` 与 `/join` | 首次加入仍需传递一次性邀请。连接时优先尝试邀请中的地址，必要时按拥有者 ID 查找地址 |
| `/fleet` 与 MCP 的 `list_devices` | 查看本机已知的成员。`/fleet` 还会显示配对请求。两者都不扫描附近设备 |
| 连接已配对设备 | 默认先尝试缓存地址等已知路径，必要时按设备 ID 自动发现。核验身份和名册后保存地址 |

发现结果只能用来寻找设备。首次配对仍须[核对双方身份](tui.md#首次连接设备)。要单独测试 mDNS，请按[配对前的局域网检查](acceptance.md#配对前的局域网检查)操作。邀请中的地址或缓存地址也可能让连接成功，因此配对成功本身无法证明 mDNS 可用。

### 显式路由与换网

`--via` 只尝试指定地址，`--no-mdns` 跳过该次操作的组播。首次加入可用 `/join --via HOST:PORT` 后粘贴邀请。配对后可用 `sundancer remote --to ID --via HOST:PORT ping` 或 `/route @arch HOST:PORT` 验证并缓存新地址。

未指定固定 `--route` 的矩阵会在重连时重新读取地址，沿用原 Attempt 和已保存的事件游标。显式指定固定路由的运行继续使用原地址。详见[换网复验](acceptance.md#mac-与-arch-双机复验)。

## Fleet 与授权

采用 Fleet 成员身份与 Mission 授权相结合的模型。设备加入一次，其他节点在验证成员记录后即可识别它。加入 Fleet 不授予读取 Workspace、启动任务、调用 Agent 或邀请其他设备的权限。

### 从 Agent 连接执行端

[MCP 客户端](mcp.zh-CN.md#连接客户端)通过标准输入输出与本机的 `sundancer mcp` 通信，无需在网络上开放 MCP 端口。该进程用控制端的设备身份连接 Worker。远程请求沿用 Beacon 的私网连接与成员校验。可以在工具参数中传入 `via`，或在同一工作空间运行 `sundancer task --device @arch --via HOST:PORT programs` 核对远程授权。

关闭客户端会结束这次 MCP 会话。已接单的任务仍保存在执行端，重新连接时要用同一控制端身份和原任务 ID。文件分享与程序授权分别到期，详见[恢复与撤销](mcp.zh-CN.md#恢复与撤销)。

### 配对与执行分开确认

1. **核对双方身份。** 所有者用 `/pair` 创建五分钟有效的邀请。加入方在终端界面粘贴邀请，核对所有者 ID 后按 Y 提交。所有者用 `/fleet` 核对完整的待加入设备 ID，再用 `/approve PREFIX` 批准。前缀至少八个字符且必须唯一。若已通过可信渠道取得对端完整 ID，也可用 `sundancer fleet invite --for ID` 预先批准该设备。见[配对操作](quick-start.md#pair-once)。
2. **审阅脚本并授权。** 使用 `/start` 或 `/send` 时，发起人确认脚本和接收设备。每个远端在本机用 `/review` 核对调用方、完整源代码、参数、结果名和次数后决定是否批准。被批准的调用方可以在此范围内直接用 CLI 或 MCP 提交任务。
3. **启动实验。** 在交互终端中，发起人还要确认运行计划。执行端每次启动前都核对成员资格和授权。重试用掉新的执行次数，重连对账沿用已接收的标识。详见[权限边界](permissions.md)。

例如 Mac、Arch、Server 同属一个 Fleet。实验只授权 Mac 与 Arch 跑脚本、交换结果。Server 可以识别这两台机器，但不能读取实验日志、领取任务或接替 Leader。若 Arch 已获准参与调度，交接时无需重新配对，仍须满足 [Raft 多数派条件](state.md)。

Fleet 所有者签发版本化成员名册。移除成员后，已收到撤销记录的节点拒绝其后续请求。分区期间 Worker 使用本地可见的最新成员版本和未过期的授权，无法实时获知异机上的撤销。

## 实现约束

- 从 Minimal 出发，在 [Endpoint Builder](https://docs.rs/iroh/latest/iroh/endpoint/struct.Builder.html) 显式设置 `RelayMode::Disabled`，不注册公共地址发布或查询服务。只向允许的局域网接口发布必要地址，不广播任务、账号或配对凭据。
- Tailscale 负责自己的[直连或中继](https://tailscale.com/docs/reference/connection-types)。关闭 iroh Relay 不代表 Tailscale 一定直连。不能将 Tailscale 地址当作物理直连的证明。
- 两种路径都用握手确认的 [EndpointId](https://docs.rs/iroh/latest/iroh/endpoint/struct.Connection.html) 识别设备，节点私钥在本机持久保存。名称和 IP 仅用于寻找候选节点。换网不改变任务归属、Leader 或权限。
- 即使同在一个 tailnet，也要验证 Fleet 成员身份和操作权限。网络重连和状态同步由 Runtime 处理，无需唤醒 Agent。

## 通信与配对

帧格式、方法、幂等语义与错误处理见[通信协议](protocol.md)。配对与传输由 [Beacon](../crates/beacon/README.md) 实现，执行授权由 [Runtime](../crates/runtime/README.md) 管理。当前一个 Fleet 只有一个名册签发者。

1. 用 `sundancer/pair/1` 和 `sundancer/node/1` 两个 ALPN 标识区分首次配对与已配对通信。节点协议在握手后检查可信设备和操作权限。配对协议仅在用户主动开启的短时间内接受请求。
2. 配对使用一次性邀请。有邀请权限的发起方生成包含自身 EndpointId、可达地址和高熵随机凭据的邀请，通过可信渠道交给对端。加入方核对邀请中的身份后才提交凭据。发起方核对加入设备并确认，原子消费邀请、登记成员，再同步可验证的成员记录。凭据不出现在命令行参数、日志或发现广播里。
3. 控制请求使用独立双向流与长度受限的 JSON 帧。状态事件使用独立的双向流，先发订阅与游标，再接收增量和心跳。产物用独立流传原始字节，按需拉取。不要将大文件编码进控制消息。
4. Worker 持久化接单后再应答。重发同一执行请求时返回已有记录，不能再启动一次。若崩溃导致进程状态不明，先核对本地执行记录。重连按事件游标补齐进度，游标过期时读取快照。

## 验收场景

- 第三台设备加入后，三端同步名册即可互认。新设备不能读取已有 Mission 的产物。向它共享一份快照后，它仍不能执行脚本或读取未共享的文件。
- 断开互联网，仅通过 LAN 配对并执行任务。检查无公共发现或 iroh Relay 请求。
- 在禁用局域网组播的环境中，通过可达的 Tailscale 地址配对。已配对设备换网后恢复同一任务，不重启进程。
- 拒绝过期、重复使用或身份不匹配的邀请。未授权节点即使知道地址也不能执行任务或读取产物。
- 模拟 Worker 已接单但应答丢失，验证重发只产生一次执行。模拟持续 20 小时的实验，监控与重连触发零次模型调用。

## 后续设计 · 免传邀请的局域网配对

**待 Mac 与 Arch 实机复验后实施。v1.2.0 尚未提供此功能。**

打开配对界面后自动列出附近设备。用户选中目标，两端分别核对并确认身份，即可完成配对。正常流程无需复制邀请、输入 IP 或手填设备 ID。

### 验收条件

- 附近设备与已配对成员分开显示。列表刷新或设备离线时，选中项始终绑定原设备 ID，不能自动改选另一台设备进行确认。
- 只有双方确认且握手身份匹配后才能入组。任一方拒绝、取消或超时，均不新增成员。配对不授予执行、文件读取或模型调用权限。
- 发现广播中不含邀请凭据。组播不可用或对端仍运行旧版本时，保留复制邀请和指定私网地址的方式。
