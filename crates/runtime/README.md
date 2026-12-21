# Runtime · 双机协作、实验矩阵、Mission 共识与按需推理

M2 让一台设备把已授权的脚本交给另一台设备执行，断线后恢复查询，再取回经过校验的结果。[Beacon](../beacon/src/lib.rs) 负责设备身份、一次性邀请和直连 QUIC，Runtime 负责授权、Attempt 去重和结果回传，进程托管沿用 [Ignition](../ignition/README.md)。全程无需模型、API Key、公网中继或 Docker。

## 两台设备跑一次

下面用同一台机器上的两个目录模拟 Mac（控制端，Fleet 所有者）和 Arch（执行端）。真机上把 `--via` 换成对方的局域网或 Tailscale 地址；局域网内可省略 `--via`，改用 mDNS 发现。

```sh
cargo build --locked
export MAC="$(mktemp -d)" ARCH="$(mktemp -d)"
sd() { home=$1; shift; SUNDANCER_HOME=$home target/debug/sundancer "$@"; }

MAC_ID=$(sd $MAC node id); ARCH_ID=$(sd $ARCH node id)
sd $MAC node serve --bind 127.0.0.1:7401 --no-mdns &         # 接受配对
sleep 1
sd $MAC fleet invite --for $ARCH_ID | sd $ARCH fleet join --via 127.0.0.1:7401 --no-mdns
sd $ARCH node serve --bind 127.0.0.1:7400 --no-mdns &        # 接受已授权任务
sleep 1

# Arch 的用户批准：只允许 Mac 在 m1 中用 /bin/sh 运行这份脚本，参数只能是 odd 或 even
sd $ARCH grant add --id g1 --peer $MAC_ID --mission m1 \
    --script examples/squares.sh --interpreter /bin/sh --arg odd,even --timeout 60

R="remote --to $ARCH_ID --via 127.0.0.1:7400 --no-mdns"
sd $MAC $R submit --mission m1 --task odd --attempt a1 --grant g1 -- odd
sd $MAC $R wait --mission m1 --attempt a1
sd $MAC $R fetch --mission m1 --attempt a1 --into results
cat results/squares-odd.csv
```

`submit` 返回后控制端可以退出。作业由 Arch 上的 Supervisor 托管，`node serve` 重启或断网都不影响它。重新连接后用同一条 `submit` 重放，返回原来的记录，不会再启动一次。`wait` 每秒查询一次，断线时自动重连，中断 `wait` 不会取消作业。

## 授权由执行端决定

- **配对只确认身份。** 邀请含所有者的 EndpointId、私有地址、过期时间和 32 字节随机凭据，最长 10 分钟，只能使用一次。`--for` 预先绑定加入方身份；省略时加入方先登记，所有者用 `fleet pending` 核对后再 `fleet approve`。邀请从标准输入或隐藏提示读取，不出现在命令行参数里。
- **成员身份不能运行任何东西。** 每次请求都要同时满足：握手确认的对端身份在最新签名名册中，引用的 grant 属于这台设备和这个 Mission，未撤销、未过期，参数逐个落在批准范围内。缺一项返回 `DENIED` 或 `EXPIRED`。
- **脚本按内容批准。** `grant add` 把脚本复制到 `runtime/scripts/<sha256>`，以后每次启动前重新校验这份副本。修改原文件不会改变已批准的内容，要运行新版本必须新建 grant。远端只传参数，不传命令行；`--arg a,b` 只接受列出的值，`--arg 1..5` 只接受规范写法的整数，`05`、`+3` 都会被拒绝。
- **撤销与移除即时生效。** `grant revoke` 后，依赖它的提交、查询、取消和下载都被拒绝，已在运行的进程继续，需要时在本机 `job cancel`。所有者 `fleet remove` 某台设备后，其他节点在下一次与持有新名册的成员握手时更新，`remote … ping` 即可同步。设备被移除后重新加入，旧 grant 一律作废。离线节点在收到新名册之前仍按旧名册放行，这一点与[网络设计](../../docs/network.md)一致。

## 快照、排队与实验矩阵（M3）

M3 在同一条执行链路上加入三件事。下面的例子在 Arch 上固定输入，再从 Mac 把 5 种批大小 × 4 种上下文 × 5 次重复共 100 个样本分给 Arch 和另一台 Worker。

```sh
# Arch：脚本和配置按内容固定，数据集只记位置
sd $ARCH snapshot create --name baseline --file bench.sh=bench.sh --file conf=conf/ \
    --external data=/data/ds --data-version data=v3
sd $ARCH grant add --id g3 --peer $MAC_ID --mission m3 --snapshot baseline --run bench.sh \
    --interpreter /bin/sh --arg 1,2,4,8,16 --arg 128,256,512,1024 --pool gpu
sd $ARCH node serve --bind 0.0.0.0:7400 --slots gpu=1

# Mac：展开矩阵并收集结果，同一命令可中断后续跑
sd $MAC matrix run --id bench --mission m3 --param batch=1,2,4,8,16 --param ctx=128,256,512,1024 \
    --repeats 5 --expect result.csv --target $ARCH_ID:g3 --target $OTHER_ID:g3 \
    --concurrency 4 --into results
sd $MAC matrix status bench
```

- **快照 grant。** `--snapshot` 与 `--run` 代替 `--script`。每个 Attempt 启动前把快照物化到 `runtime/attempts/<job>/work`，作为工作目录并通过 `SUNDANCER_INPUT_DIR` 告知脚本。脚本可以改写自己的副本，其他任务和快照不受影响。外部数据以符号链接原地读取，不复制。外部位置缺失时 Attempt 进入 `blocked`，不会带着空输入运行。`task.status` 的 `inputs` 列出每个输入的摘要或位置，外部输入标为未验证。细节见 [Strata](../strata/README.md)。
- **本机优先级队列。** grant 用 `--pool` 指定资源池，`node serve --slots POOL=N` 限制该池同时运行的 Attempt 数，未列出的池不限。池满时 `task.submit` 返回 `queued`；名额释放后按 `priority` 从高到低、同级按入队顺序启动。启动前重新核对授权，期间被撤销或过期的进入 `denied`。用同一请求换更高的 `--priority` 重放只调整等待顺序。运行中的作业不会为高优先级任务让路。排队的 Attempt 可直接取消，进入 `cancelled`。
- **实验矩阵。** `matrix run` 在控制端按参数顺序展开笛卡儿积，第一个参数变化最慢，每个组合与重复序号对应稳定的 Task，如 `c007-r3`。Attempt ID 为 `<run>-<task>-a<n>`，先写入本地 `runtime/runs.db` 再发送，控制端崩溃后续跑只会重发同一个 Attempt。`failed` 和 `timed_out` 在 `--max-attempts` 内用新 Attempt 重试；`unknown`、`cancelled`、`denied`、`blocked` 和授权拒绝不自动重试，记为 `blocked` 等人处理。成功但缺少 `--expect` 文件的结果视为无效并重试。每个有效样本的结果存进 `<into>/<task>/`，`<into>/summary.json` 列出每个 Task 的全部 Attempt。整个过程只按规则执行，不调用模型。并发上限作用于整个矩阵，`--per-device` 可再限制单台设备。续跑必须使用相同的参数、重复次数、目标和期望文件；路由、并发和优先级可以修改。

## Mission 共识（M4）

M4 让分派经过按 Mission 组织的 Raft 组（[openraft](https://github.com/databendlabs/openraft) 0.10）。分派先由多数派提交，Worker 只执行已提交且指定给本机的部分。控制端离线后，已提交的工作照常进行；缺少多数派时，新分派一律不会提交。

```sh
# 每个投票节点都要同意参与。对某设备有该 Mission 的 grant 即视为同意；只投票、不执行的设备用 mission allow
sd $ARCH grant add --id g --peer $MAC_ID --mission m4 --script bench.sh --interpreter /bin/sh --arg 1..9
sd $SERVER mission allow --mission m4 --peer $MAC_ID

# Mac（node serve 运行中）：建组，本机自动成为投票节点
sd $MAC mission create --id m4 --member $ARCH_ID --member $SERVER_ID \
    --route $ARCH_ID=192.168.1.20:7400 --route $SERVER_ID=192.168.1.30:7400
sd $MAC mission assign --mission m4 --task t1 --attempt t1-a1 --device $ARCH_ID --grant g -- 3
sd $MAC mission status m4                 # 领导者、任期、投票节点、已提交分派
sd $MAC mission handoff m4 --to $ARCH_ID  # 离开前交出领导权
sd $MAC remote --to $ARCH_ID --via 192.168.1.20:7400 status --mission m4 --attempt t1-a1
```

- **投票组默认是控制端加全部执行端。** 两个投票节点需要两票，三个需要两票。成员按 EndpointId 识别，`--route` 只是地址提示，会随成员配置复制给每个投票节点。成员变更、只读副本和 learner 尚未实现。
- **分派以执行端授权为准，领导者不增加权限。** 分派记录 `by`，即提出分派的设备。Worker 按自己对 `by` 的 grant 校验，与谁当领导者无关。转发给领导者的提案只能代表发送方自己。被拒绝的分派仍会提交，执行端记为 `refused:<代码>`，不会重试。
- **等不到多数派时报 `NO_QUORUM`。** `mission assign` 默认等 5 秒。这条分派可能已写入领导者日志，多数派恢复后仍会提交并执行。用同一个 Attempt 重试是安全的：状态机按 Attempt 去重，返回 `fresh: false`。
- **只有投票节点能读控制数据。** Raft RPC 和 `mission.status` 只接受当前成员配置中的设备；组尚未建立时，只接受已同意参与的设备。其他 Fleet 成员一律收到 `DENIED`。
- **进度仍按需拉取。** 结果和日志留在执行端，控制端用 `remote … status`、`fetch` 读取，不经过共识。执行端推送进度和事件游标尚未实现。
- **本机控制通道。** CLI 通过回环 TCP 与本机节点通信，令牌在 `runtime/control.json`（权限 0600）。`mission` 命令都需要本机正在运行 `node serve`。

## 按需推理与 Workflow（M5）

监控、重试和汇总都由 Runtime 按规则完成，只有需要判断时才调用 Agent。[Pilot](../pilot/README.md) 驱动本机的 `claude` 和 `codex`。

```sh
# 分析一次运行：按偏好顺序尝试，额度耗尽的 Agent 自动交给下一个
sd $MAC analyze --run bench --question "哪组参数吞吐最高？" --agent claude --agent codex --results results
sd $MAC quota show                        # 各额度池的窗口、可用性与 Token 用量

# 保存并复跑纯脚本流程，全程不调用模型
sd $MAC workflow save bench-flow --from bench
sd $MAC workflow run bench-flow --id bench-2 --repeats 5 --into results-2   # 覆盖只作用于本次
sd $MAC workflow run bench-flow --id bench-3 --repeats 5 --keep --into r3    # 同时保存为新默认值

# 在已有的 Claude Code 或 Codex 会话中使用：把 `sundancer mcp` 配置为 stdio MCP 服务器
```

- **分析只读，不碰实验。** `analyze` 把运行规格、计数、每个 Task 的 Attempt 和不超过 128 KiB 的小结果文件交给 Agent，要求按固定 JSON Schema 回答。Agent 没有任何工具。分析过程中不会提交、取消或重启任何 Attempt，输出中的 `submitted` 恒为 0。
- **额度耗尽即交接。** 第一个 Agent 被拒绝时，Runtime 记录这次额度观测，把目标、已完成的步骤和原因写成交接说明，交给下一个可用的 Agent。之后的分析直接跳过已耗尽的额度池，不会为了探测额度再去调用它。每一步都记在 `runtime/runs.db` 的 `analyses` 表。
- **Workflow 保存的是做法，不是结果。** 保存时只记录矩阵规格（Mission、参数、重复次数、重试上限、期望文件、目标设备与 grant），不包含批准、会话、进程或完成标记。复跑时创建新的 Run，重新经过执行端授权；临时覆盖不影响下次复跑，`--keep` 才写成新版本。
- **MCP 入口。** `sundancer mcp` 提供 `status`、`run_status`、`run_results`、`start_matrix`、`start_workflow` 五个工具。启动的运行是本机 Ignition 作业，作业 ID 由 Run 决定，所以重复调用不会重复启动，关闭会话后运行继续。这个入口不调用任何模型，规划由用户当前的 Agent 完成。

## 结果目录与下载

每个 Attempt 在执行端有独立目录 `runtime/attempts/<job>/out`，既是工作目录，也通过 `SUNDANCER_OUTPUT_DIR` 告知脚本。同时提供 `SUNDANCER_MISSION_ID`、`SUNDANCER_TASK_ID` 和 `SUNDANCER_ATTEMPT_ID`。作业结束后，Runtime 只登记该目录顶层的普通文件，文件名限 ASCII 字母、数字、`.`、`-`、`_`，不以点开头，最多 64 个，符号链接和子目录不会离开本机。

`fetch` 先写 `.<name>.part`，中断后再次执行从已有长度续传，核对长度与 SHA-256 后才改名发布。摘要不符时删除半成品并报错。目标文件已存在且内容一致时直接跳过，内容不同则拒绝覆盖。

## 已实现的协议子集

方法与线格式见[协议草案](../../docs/protocol.md)。M2 实现了 `node.hello`、`node.capabilities`、`task.submit`、`task.status`、`task.cancel` 和 `artifact.fetch`，与草案有以下差异：

- 尚无 Raft 提交的计划，`task.submit` 用 `grant_id` 加 `args` 代替 `plan_rev`、`assignment_index` 和 `spec_id`。参数由执行端按 grant 校验，仍然不接受任意命令。可选的 `priority` 只影响本机等待顺序。
- 接单即持久化。池有空位时同步交给 Ignition，返回作业的真实状态（`starting`、`running` 或终态）；池满或 Supervisor 未确认时返回 `queued`，节点每 250 毫秒重新尝试准入，Ignition 对重复启动去重。
- 进度通过 `task.status` 按需查询。`event.subscribe` 和 `mission.snapshot` 留到 M4 与异步进度同步一起实现。
- Attempt 以 (对端, Mission, attempt_id) 为键，同键改换任务、grant 或参数返回 `CONFLICT`。执行端作业 ID 由这三者的哈希派生，`job list` 中显示为 `r-…`。

## 验收与测试

- [双设备测试](../cli/tests/fleet.rs)在本机回环上启动真实进程：配对与邀请重放、无授权拒绝、重放去重、`CONFLICT`、越界参数、跨 Mission 与第三台设备拒绝、执行端重启换端口后继续等待、断点续传与摘要校验、撤销、修改脚本、移除与重新加入。
- [Docker Compose 演示](../../dev/m2/demo.sh)在无默认路由的内部网络中运行两个只读容器。两个 Worker 各自只批准一半样本，控制端提交后离开，Arch 断网 3 秒，重连后重放请求仍只有一个作业，最后合并 CSV 核对 1 至 10 各出现一次。在仓库根目录运行 `sh dev/m2/demo.sh`，需要 Docker 和 `aarch64-linux-musl-gcc`，其他架构用 `SUNDANCER_TARGET` 与 `SUNDANCER_BIN` 指定。
- [矩阵测试](../cli/tests/matrix.rs)用两台 Worker 跑 100 个样本：一个样本注入一次失败，控制端在中途被强杀后续跑，最终 100 个有效样本、101 次执行，两台 Worker 的作业总数也是 101。结果按快照中的配置计算，数据集没有进入任何快照、任务目录或结果。另一个测试验证同池单名额下按优先级启动、重放提高优先级、取消排队、撤销后启动前拒绝，以及其他池不受阻塞。
- [Mission 测试](../cli/tests/mission.rs)覆盖 M4 的四个验收场景。双投票节点：交接领导权后控制端下线，已提交的作业照常完成，新分派报 `NO_QUORUM` 且不执行；控制端回来后，挂起的分派提交，执行端因不是给领导者的 grant 而拒绝；Worker 在作业中途重启后仍只有一个作业。三投票节点：控制端被隔离，多数派选出新领导者并提交、执行分派，少数派无法提交；恢复后控制端追上新领导者，旧请求没有启动任何作业，用同一 Attempt 重试只执行一次，三个副本的已提交分派一致。不在组内的 Fleet 成员读取 Mission 状态被拒绝。分区通过测试专用的 `SUNDANCER_TEST_PARTITION` 文件丢弃 RPC，所有进程保持运行。存储层另外通过了 openraft 自带的存储一致性测试套件。
- [Pilot 测试](../cli/tests/pilot.rs)用回放事件的假 `claude`、`codex` 覆盖 M5 验收。实验进行中 Claude 额度耗尽，Codex 接手分析；执行端作业数不变，矩阵进程没有中断，最后仍是 4 个样本、4 次执行；第二次分析直接跳过 Claude。保存的 Workflow 带临时覆盖复跑后默认值不变；通过 MCP 启动 Workflow，重复调用只启动一个作业，关闭会话后运行照常完成，全程没有调用任何 Agent CLI，记录的模型轮次为 0。
- Mac 与 Arch 实机上的 LAN、mDNS 与已有 Tailscale 网络尚未验证，见[路线图](../../docs/roadmap.md)。mDNS 在 macOS 主机上能发现同机节点，但监听端启动后要过几秒才开始广播；在 Compose 内部网络中尚未观察到发现结果，演示因此统一使用 `--via`。
