# Runtime · 双机协作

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

## 结果目录与下载

每个 Attempt 在执行端有独立目录 `runtime/attempts/<job>/out`，既是工作目录，也通过 `SUNDANCER_OUTPUT_DIR` 告知脚本。同时提供 `SUNDANCER_MISSION_ID`、`SUNDANCER_TASK_ID` 和 `SUNDANCER_ATTEMPT_ID`。作业结束后，Runtime 只登记该目录顶层的普通文件，文件名限 ASCII 字母、数字、`.`、`-`、`_`，不以点开头，最多 64 个，符号链接和子目录不会离开本机。

`fetch` 先写 `.<name>.part`，中断后再次执行从已有长度续传，核对长度与 SHA-256 后才改名发布。摘要不符时删除半成品并报错。目标文件已存在且内容一致时直接跳过，内容不同则拒绝覆盖。

## 已实现的协议子集

方法与线格式见[协议草案](../../docs/protocol.md)。M2 实现了 `node.hello`、`node.capabilities`、`task.submit`、`task.status`、`task.cancel` 和 `artifact.fetch`，与草案有以下差异：

- 尚无 Raft 提交的计划，`task.submit` 用 `grant_id` 加 `args` 代替 `plan_rev`、`assignment_index` 和 `spec_id`。参数由执行端按 grant 校验，仍然不接受任意命令。
- 接单后立即交给 Ignition，返回作业的真实状态（`starting`、`running` 或终态）。若 Attempt 已登记但 Supervisor 未确认，返回 `OUTCOME_UNKNOWN`，用同一请求重放即可补齐启动。
- 进度通过 `task.status` 按需查询。`event.subscribe` 和 `mission.snapshot` 留到 M4 与异步进度同步一起实现。
- Attempt 以 (对端, Mission, attempt_id) 为键，同键改换任务、grant 或参数返回 `CONFLICT`。执行端作业 ID 由这三者的哈希派生，`job list` 中显示为 `r-…`。

## 验收与测试

- [双设备测试](../cli/tests/fleet.rs)在本机回环上启动真实进程：配对与邀请重放、无授权拒绝、重放去重、`CONFLICT`、越界参数、跨 Mission 与第三台设备拒绝、执行端重启换端口后继续等待、断点续传与摘要校验、撤销、修改脚本、移除与重新加入。
- [Docker Compose 演示](../../dev/m2/demo.sh)在无默认路由的内部网络中运行两个只读容器。两个 Worker 各自只批准一半样本，控制端提交后离开，Arch 断网 3 秒，重连后重放请求仍只有一个作业，最后合并 CSV 核对 1 至 10 各出现一次。在仓库根目录运行 `sh dev/m2/demo.sh`，需要 Docker 和 `aarch64-linux-musl-gcc`，其他架构用 `SUNDANCER_TARGET` 与 `SUNDANCER_BIN` 指定。
- Mac 与 Arch 实机上的 LAN、mDNS 与已有 Tailscale 网络尚未验证，见[路线图](../../docs/roadmap.md)。mDNS 在 macOS 主机上能发现同机节点，但监听端启动后要过几秒才开始广播；在 Compose 内部网络中尚未观察到发现结果，演示因此统一使用 `--via`。
