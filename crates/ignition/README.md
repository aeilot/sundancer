# Ignition · 本机作业

Ignition 是 Sundancer 的 Rust 执行库，独立于模型、网络和任务调度。CLI 和本机 Worker 都能提交可信的前台程序。每份作业由一个独立的 Supervisor 持有，它等待子进程、轮转日志并把退出证据写入 SQLite。

## 直接使用 CLI

在仓库根目录构建。下面的临时目录便于重复测试。重新打开终端时要指向同一个目录，省略环境变量时使用 `~/.sundancer`。

```sh
cargo build --locked
export SUNDANCER_HOME="$(mktemp -d)"
target/debug/sundancer job start --id sample --timeout 60 -- /bin/sh examples/squares.sh odd
target/debug/sundancer job list
target/debug/sundancer job status sample --json
target/debug/sundancer job wait sample
target/debug/sundancer job events sample
target/debug/sundancer job logs sample
target/debug/sundancer job logs sample --stderr --tail-bytes 256
```

[示例脚本](../../examples/squares.sh)约五秒后完成。应看到 `starting → running → succeeded` 三条事件、退出码 0 和五行样本数据。用 `even` 参数和新 ID 可同时跑另一半样本。

- `start` 后用 `--` 分隔程序和参数。仅在显式启动 Shell 时解释 Shell 表达式。标准输入关闭，继承提交者的环境和用户权限。工作目录默认继承提交者，`--cwd` 可固定为指定目录，此时从任何目录重放都对应同一作业。**没有系统沙箱**。请勿把密钥放进命令行、进度或日志。
- 省略 `--id` 会生成 UUID。相同 ID、工作目录、参数、超时和日志分段大小返回同一条记录，失败或状态未知时也不会重跑。参数冲突会被拒绝。环境变量和文件内容不参与比较。主动重跑请换 ID。
- `start` 成功表示作业已登记。程序不存在也会登记为 `failed`。管理命令的退出码只表示管理操作是否成功。判断实验结果请读 `state`、`exit_code`、`signal` 和 `detail`，并另行校验产物。
- `wait` 阻塞等待 Supervisor 释放锁，无需轮询数据库。中断等待不会取消作业。`status` 会采样运行中的主进程，`list` 只列出已登记的状态。除原始日志外均可加 `--json`。

## 脚本如何报告进度

每个程序都能读取 `SUNDANCER_JOB_ID` 和 `SUNDANCER_PROGRESS_FILE`。后者是当前作业专属的绝对路径。脚本可以用原子替换写入一个最多 16 KiB 的 UTF-8 JSON 对象。唯一必需的字段是 0 到 1 之间的数值 `progress`，其他字段由实验决定。

```sh
printf '%s\n' '{"progress":0.42,"epoch":42,"total_epochs":100,"loss":0.031}' > "$SUNDANCER_PROGRESS_FILE.tmp"
mv "$SUNDANCER_PROGRESS_FILE.tmp" "$SUNDANCER_PROGRESS_FILE"
```

`status --json` 在 `progress` 下返回该对象。缺失、格式错误、过大、非普通文件或符号链接都会得到 `null`。Supervisor 在进程结束时采集一次最终值，和退出状态一起写入数据库。进度达到 100% 也可能伴随非零退出码。

运行中按需读取主进程的累计 CPU 毫秒和常驻内存字节数。结束时使用系统对子进程的资源统计，保存 CPU 毫秒、峰值常驻内存和基于单调时钟的耗时。系统不可用的计数保留为 `null`。运行中和结束后的统计范围可能不同，尤其是脚本另起子进程时。M1 不采集 GPU 数据。

## 日志和取消

默认每路保留前后两个分段，每段最多 8 MiB。标准输出和错误输出合计最多 32 MiB。用 `start --log-bytes 4096` 可缩小分段，支持范围为 4096 到 1073741824 字节。按字节轮转可能从行或字符中间切开。CLI 按时间顺序原样输出保留的字节，`--tail-bytes` 可跨段截取。结束后查询 `stdout_dropped_bytes`、`stderr_dropped_bytes` 了解轮转删除了多少字节。完整实验产物应由脚本另存为文件。

```sh
target/debug/sundancer job start --id slow -- /bin/sleep 60
target/debug/sundancer job cancel slow
target/debug/sundancer job wait slow
```

取消请求会先留下本地标记。Supervisor 通过私有 FIFO 接收唤醒，空闲时每 30 秒兜底核对一次。若无法使用 FIFO，回退到每 250 毫秒核对一次。取消和超时都先向作业进程组发送 TERM，继续排空日志，500 毫秒后尝试 KILL。只有主进程被回收后才写入终态。若组信号失败，详情会提示检查后代进程。

## 本地 Worker

`sundancer worker` 在前台从标准输入读取 JSON Lines，每行返回一个 JSON 对象。仅供可信本地控制程序使用，不监听端口。Worker 启动时核对尚未结束的作业，输入结束时退出。已提交的程序继续由独立 Supervisor 托管。

```sh
target/debug/sundancer worker <<'REQUESTS'
{"op":"start","id":"offline","argv":["/bin/sh","examples/squares.sh","even"],"timeout":60}
{"op":"status","id":"offline"}
REQUESTS
target/debug/sundancer job wait offline
target/debug/sundancer worker <<'REQUESTS'
{"op":"events","id":"offline"}
{"op":"logs","id":"offline"}
{"op":"logs","id":"offline","stderr":true,"tail_bytes":256}
REQUESTS
```

| 请求 | 输入 | 成功返回的字段 |
| --- | --- | --- |
| `start` | 必填 `id` 和非空字符串数组 `argv`，可选 `timeout` 秒、`log_bytes` | `job` |
| `list` | 无 | `jobs` |
| `status`、`cancel` | `id` | `job` |
| `events` | `id` | `events`，按版本递增 |
| `logs` | `id`，可选 `stderr`、`tail_bytes` | `text` 和本次从保留内容跳过的 `skipped_bytes` |

成功时 `ok` 为 true，失败时为 false 并附带 `error`。每个请求含换行最多 64 KiB。单次日志请求默认且最多读取末尾 64 KiB，非法 UTF-8 会被替换。完整的保留字节请用 CLI 获取。自动化提交须指定稳定 ID，确认丢失时用同一请求核对。本地输入允许直接执行命令，切勿把这个接口转发给网络客户端。

## 恢复边界与验收

- 同一台主机上退出客户端、关闭 Worker 或重启 Worker，均不会主动终止已登记的作业。任务在 Worker 离线期间结束，仍可读取退出码、信号、日志和事件。
- 其他写事务占用 SQLite 时，Supervisor 保留退出证据并等待写入终态。期间可能暂时看到旧状态，脚本不会再次执行。
- Supervisor 自身被强杀时，若找不到已提交的终态，下一次核对会保留 `unknown`。进程有可能继续，也可能因日志管道断开而退出。不会按历史 PID 发信号或自动重跑。核对进程及实验产物后再决定是否换 ID 重跑。
- 使用前台程序。脱离进程组的后台服务、用户注销、主机断电及重启后的恢复没有保证。主进程退出后最多再等待 250 毫秒排空日志。继承管道的后台程序或磁盘写入异常可能导致日志不完整，请检查 `detail`。
- 在 macOS 或 Linux 上运行 `cargo test --workspace --locked`。[Worker 测试](../cli/tests/worker.rs)会强杀并重启真实进程，核对同一 PID、离线退出码 17、日志和无重复执行。[CLI 测试](../cli/tests/jobs.rs)覆盖双流轮转、进程组取消和 Supervisor 丢失。[存储测试](tests/store.rs)验证 v1 升级与恢复。详见[数据模型](../../docs/data-model.md)。
