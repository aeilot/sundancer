# Sundancer 2.0 个人集群

[English](cluster.md) · [双机实测](cluster-physical.zh-CN.md) · [本地验收](cluster-validation.md) · [MCP 接手任务](mcp.zh-CN.md)

用一个 Job ID 提交一批独立的脚本调用，让已配对的 Worker 按授权、资源和空闲槽位接单。关掉聊天客户端后，`node serve` 继续调度。若需要关掉发起作业的笔记本，请在**首次提交之前**为这个 mission 配好投票组。

## 用两台临时 Worker 跑一遍

解压 [2.0.0 安装包](distribution.md#local-installation) 后，在解压目录中运行以下命令。若使用源码，请先运行 `cargo build --locked -p sundancer-cli`，再将 `./sundancer` 替换为 `./target/debug/sundancer`。示例在同一台电脑上创建两个临时身份，仅绑定回环地址。第一个 MCP 会话提交求平方的八个样本后退出，第二个只读会话找回原作业并核验八个文件。无需使用模型或现有设备。

```sh
./sundancer --version
python3 -B examples/cluster.py ./sundancer
```

成功时应看到 `8 verified results`、`8 attempts` 和 `0 model calls`。两台 Worker 都能接单，实际分配随空闲情况变化。这个示例只演示会话交接。下文涉及的多数派接管另有[分区测试](cluster-validation.md)。

## 用自己的设备

在参与设备上[安装或升级至 2.0](distribution.md#upgrade-from-174)。先执行 `sundancer --version` 确认版本。在每台设备上使用独立的 `SUNDANCER_HOME`，按[配对指南](quick-start.md#pair-once)将它们加入同一设备名单。测试时可用新的工作空间，避免影响已有队列。

1. 在提交端运行 `sundancer node id`，记下完整 ID，作为下面的 `OWNER`。
2. 各设备启动 `sundancer node serve --slots cpu=1` 并保持运行。每个 Worker 的 `cpu` 池一次最多启动一个进程，多个 mission 共用此上限。已运行的节点无需重复启动。
3. 在愿意执行脚本的设备上检查 [cluster.sh](../examples/cluster.sh)，设置 `OWNER` 后，在仓库根目录执行以下命令。原生脚本拥有该系统用户的权限。每台机器都要为同一提交者授予相同名称且内容一致的脚本。

```sh
sundancer grant add --id bench --mission lab --peer "$OWNER" \
  --script "$PWD/examples/cluster.sh" --interpreter /bin/sh \
  --pool cpu --arg '1..1024' --output report.txt --max-runs 8 --timeout 30
```

在提交端运行预检。若局域网发现不可用，先把 `WORKER` 和 `ADDR` 设为目标 ID 与可达的 `HOST:PORT`，运行 `sundancer task --device "$WORKER" --via "$ADDR" programs` 确认直连。投票者和 Worker 也需要相互可达。

```sh
sundancer pool
sundancer pool check --file examples/cluster-check.json
sundancer pool --json
```

概览只读取设备能力。检查会额外查询指定授权，以第一个样本的实际参数评估。它们都不消耗授权次数，也不预留槽位。`preferred` 只是一份观测。`cluster_protocol: 1` 表示节点支持新队列。旧 Worker 可以通过普通脚本预检，加入集群调度前需要升级。缺失指标显示为未知。GPU 厂商提示按主机统计，槽位由人配置，不能用来推断显存或显卡数量。

## 选择是否允许发起设备离线

| 需要应对的中断 | 配置与恢复 |
| --- | --- |
| 退出 Claude Code、Codex 或 MCP 客户端 | 保持提交端节点运行。新会话使用同一 `SUNDANCER_HOME`。 |
| 提交端节点进程重启 | 本机队列落在 SQLite。用原工作空间重启节点，继续核对原尝试。 |
| 提交端整机离线 | 在提交前创建下面的复制组。三票中保持两票互通，另有已收到参数、授权有效且输入可用的 Worker。 |
| 已有 Matrix 或 Pipeline | 沿用原控制器和[恢复流程](workflow.md#resume-or-run-again)。不会自动转成集群作业。 |

只需本机队列可以直接跳到下一节。复制模式下，先在另外两个投票节点分别执行 `sundancer mission allow --mission lab --peer "$OWNER"`。在发起设备上设置 `A`、`B` 为它们的完整 ID，`A_ADDR`、`B_ADDR` 为可达地址，再执行以下命令。发起设备自动成为第三票。

```sh
sundancer mission create --id lab \
  --member "$A" --route "$A=$A_ADDR" \
  --member "$B" --route "$B=$B_ADDR"
sundancer mission status lab
```

第一次提交需要所有投票节点在线并支持集群协议。此后多数组可以继续做决定。两票丢一票会暂停新决策。已经启动的进程可以完成。已有本地队列的 mission 不能原地转成复制组，请另选 mission 并重新配置对应授权。

如果需要从另一台投票设备接手，在提交前把它的完整 ID 加入作业 JSON 顶层的 `readers`。每个产物来源 Worker 还需单独执行 `sundancer cluster allow-read --grant bench --reader "$A"`。可用 `revoke-read` 撤销。只授予投票权不会开放结果读取或脚本执行。复制组成员可以接触底层作业元数据，请只选择信任的投票者。

## 提交、接手和收取

```sh
sundancer cluster submit --id nightly-42 --file examples/cluster.json
sundancer cluster list --mission lab
sundancer cluster inspect nightly-42 --mission lab
sundancer cluster fetch nightly-42 --mission lab --sample 0 --name report.txt
mkdir -p results/0
sundancer cluster fetch nightly-42 --mission lab --sample 0 --name report.txt --into results/0
```

- 记录回执里的 `ref`，它包含 `mission`、原提交者 `by` 和 `id`。若提交响应丢失，先检查原作业。需要重试时保留原 ID 和相同配置，换内容会得到 `CONFLICT`。在另一台已授权的投票节点查询或收取时加 `--by "$OWNER"`。
- `pinned_remote_workers` 列出本次提交时已确认收到完整参数的远端 Worker。发起端离线前，请确认列表中的设备拥有可用输入、授权和槽位。
- 样本从 0 编号。`succeeded` 统计 Worker 确认成功的样本，`attempts` 包含失败后的重试。详情最多返回 50 行，有 `next_offset` 时传入 `--offset` 继续。`scheduler` 反映本机视角，分区中的副本可能滞后。
- `fetch` 每次向来源检查权限，并核验字节数与 SHA-256。内联最多 128 KiB。`--into` 指向已有目录，文件冲突会保留原文件。不同样本的同名输出应分别收取。成功保存后 `receipt_recorded` 表示本机是否记下了收取记录。`collected_count` 和 `verified_ms` 只说明此前保存时的核验情况，不能证明目标文件至今未变。内联读取不会写这份记录。
- 发起端用 `sundancer cluster cancel nightly-42 --mission lab` 停止新派发。远端进程未确认终止时显示 `cancelling`。撤权、取消和丢失连接是三个不同状态。

## 编写作业文件

参照[单样本预检](../examples/cluster-check.json)和[批量作业](../examples/cluster.json)。两条命令都接受 `--file -`。脚本变更后须重新审核授权，并从 `task programs` 或 `list_programs` 核对摘要。

| 字段 | 语义 |
| --- | --- |
| `program` | 必填 `mission`、`grant`、`digest`。可给公共 `args`、预期文件名 `expect` 和 `requires`。 |
| `requires` | 可指定 `os`、`arch`、`min_cpus`、`min_memory_mib`、`gpu`、`runtime`、`max_load_per_cpu` 及已有 `snapshot`。依赖上游文件的任务使用 Pipeline。 |
| `samples` | 每行是追加在公共参数后的字符串数组。省略时运行一次，最多 1024 行。整个作业文件经规范化后限 128 KiB。 |
| `priority`、`max_parallel`、`max_attempts` | 默认 0、1、1。优先级高的先选，同级按作业轮转。每个作业最多 32 个在途样本，每样本最多 3 次尝试。只有确认执行失败或执行超时才可能重试。 |
| `workers`、`readers` | 使用完整设备 ID。省略或空的 `workers` 固定首次提交时的成员集合，包含本机，最多 64 台。`readers` 只允许本组投票者。 |

提交端将完整参数交给满足脚本授权及摘要检查的候选 Worker。限定参与设备时请明确填写 `workers`。参数保存在各自的私有工作空间，复制日志只记录请求摘要及调度元数据。请勿将口令或私钥放进参数、作业名或输出名。提交时离线的 Worker 在原提交端重新可达后才能补齐参数。若计划马上关机，请先确认可用 Worker 已经接单。

## 任务没有推进时

| 观测 | 检查方法 |
| --- | --- |
| `capacity`、`no_match` | 运行单样本预检，查看池占用、参数范围、脚本摘要和硬件条件。 |
| `permission`、`inputs` | 确认成员资格、授权有效期和剩余次数，检查目标快照及外部输入。 |
| `unreachable`、`unsupported` | 检查来源节点、路由和协议版本。失联时保留原尝试与在途额度。 |
| `quorum`、`quorum_unconfirmed`、`electing` | 查看 `mission status lab` 并恢复多数派连接。 |
| `needs_review` | 核对原尝试的退出证据。`missing_output` 表示脚本正常退出但缺少指定文件。不要凭等待时间重投。 |
| 收取失败 | 恢复来源、读取权限或可写目标目录后，重试原样本的 `fetch`。摘要不符时保留原始证据，排查来源文件。 |
