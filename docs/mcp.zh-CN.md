# 让现有 Agent 使用多台设备

[English](mcp.md) · [快速开始](../README.zh-CN.md#快速开始) · [权限边界](permissions.md)

MCP 客户端、终端界面和命令行共用控制端的工作空间与设备身份。每台执行设备分别决定允许哪些程序、哪些参数，以及是否分享输入文件。关闭对话窗口后，已接单的任务可以继续在执行端运行，下一次会话仍能找回结果。

## 不用模型体验两个执行端

在源码仓库根目录运行以下命令。需要 Rust 和 Python 3.9 及以上版本。

```sh
cargo build --locked -p sundancer-cli
python3 -B examples/agent.py ./target/debug/sundancer
```

[示例](../examples/agent.py)使用临时工作空间，通过回环网络启动两个真实 Worker。准备阶段由脚本模拟设备所有者，完成配对和授权。随后客户端只用 MCP 读取共享文件，在两端做 Shell 语法检查。第二个只读会话找回两项任务并校验结果，最后检查两端的模型请求计数都为零。

要让自己的客户端重复使用这套配置，可按[接入自己的 Agent](../README.zh-CN.md#接入自己的-agent)创建快照并给本机签发 `ci / syntax` 授权。下文假定 `sundancer` 已在 PATH 中。在仓库根目录运行时，也可以把它替换为 `./target/debug/sundancer`。

## 接入 Codex 和 Claude Code

Sundancer 可执行文件内置了两个 Agent 共用的 Skill。如果已安装的 CLI 没有 `setup` 命令，请先[升级到 1.4](distribution.md#upgrade-from-13)。接入后请保留该路径上的可执行文件。

在控制端选择已安装的 Agent，先预览要写入的内容。默认开放 21 个工具，包括脚本提交和取消。启动或恢复含分析阶段的计划需额外启用 `--allow-agents`。只想查看已有工作时，在预览和安装两条命令中都加上 `--read-only`。只读限制仅作用于这项 MCP 服务，Agent 的 Shell 权限不变。

| Agent | 预览 | 核对后安装 | 在新会话中调用 |
| --- | --- | --- | --- |
| Codex | `sundancer setup codex` | `sundancer setup codex --apply` | `$sundancer` |
| Claude Code | `sundancer setup claude` | `sundancer setup claude --apply` | `/sundancer` |

也可以在 Sundancer 的 `/setup` 中选中已安装的 Agent，按 **I** 预览全部工具，按 **O** 预览只读模式。检查可执行文件、工作空间和 Skill 目录后按 **Y** 确认，或按 **Esc** 取消。

确认后，Sundancer 调用对应 Agent 的 CLI 注册名为 `sundancer` 的用户级 stdio 服务，在配置中固定当前程序路径和 `SUNDANCER_HOME`。Skill 安装到 `${CODEX_HOME:-$HOME/.codex}/skills/sundancer` 或 `${CLAUDE_CONFIG_DIR:-$HOME/.claude}/skills/sundancer`。使用同一用户配置的其他项目也能看到这项接入。执行权限仍由各台设备单独授予。

在本机执行端输入 `/node`，新开 Agent 会话，调用 Skill 并让它列出 `@local` 上可以使用的程序。两种模式都能读取已授权的数据。只读模式停用的工具见[手动配置说明](#连接客户端)。

Skill 自带两个基准测试脚本，无需下载仓库。`scripts/throughput.sh` 测量 SHA-256 命令的吞吐量。`scripts/accelerator.py` 测量 Metal 或 CUDA 上的 FP32 前馈网络计算性能，执行端需自备 NumPy 和 PyTorch。先在各执行端审阅并授权所选脚本，再让 Agent 运行。例如，使用第一个脚本分别测试 1、2、3 MiB，每组重复两次，汇报 6 份结果的校验情况。

### 检查与移除

用 `sundancer setup codex --status` 或 `sundancer setup claude --status` 查看注册模式、工作空间和 Skill。用 `sundancer setup codex --remove` 预览移除，确认后加 `--apply`。Claude Code 把 `codex` 换成 `claude`。也可在 `/setup` 中选中 Agent，按 **U** 查看移除操作。完成后重启客户端。

卸载前会核对安装记录、文件哈希和 MCP 配置。文件有修改、目录有额外内容或所管理的服务已改变时会停止。安装前就存在且配置相同的注册将保留。移除不影响 CLI、登录状态、授权或结果。切换模式时，先移除受管理的安装，再预览并应用新模式。

若要允许分析阶段，在预览和安装命令中都加 `--allow-agents`，或手动配置 `sundancer mcp --allow-agents`。客户端启动或恢复含分析阶段的计划可能消耗模型额度。该选项与 `--read-only` 互斥。执行端仍需单独授予 `agent allow --scope analysis`。

## 连接客户端

1. 在提供程序或文件的设备上输入 `/node`，也可以在 Shell 里运行 `sundancer node serve`。所有设备使用同一版本。
2. 控制端输入 `/mcp`，查看可执行文件路径和 `SUNDANCER_HOME`。把相同的工作空间路径交给客户端。更换客户端时，使用同一个工作空间才能保留调用方身份。
3. 在可信的客户端中配置一个**本机 stdio 服务**。客户端启动 `sundancer mcp` 并接管标准输入输出。使用 `mcpServers` 格式时，将示例中的两个绝对路径替换为第 2 步看到的实际路径。

```json
{
  "mcpServers": {
    "sundancer": {
      "command": "/absolute/path/to/sundancer",
      "args": ["mcp"],
      "env": { "SUNDANCER_HOME": "/absolute/path/to/controller-home" }
    }
  }
}
```

只读模式的参数是 `"args": ["mcp", "--read-only"]`。服务提供 14 个查看工具，同时禁止发现和调用 `start_task`、`cancel_task`、`start_matrix`、`start_workflow`、`start_pipeline`、`resume_pipeline` 和 `cancel_pipeline`。即使只读也能返回文件、已有结果、分析问题与回答和设备信息。请核对客户端会将哪些数据发给模型服务商。

[stdio 实现](../crates/cli/src/mcp.rs)使用 [MCP 2025-06-18](https://modelcontextprotocol.io/specification/2025-06-18/basic/lifecycle)。每行一条 JSON-RPC 消息。先初始化并发送 `notifications/initialized`，然后调用 `tools/list` 和 `tools/call`。格式错误或工具不可用时返回协议错误。执行失败时返回 `isError: true`。成功响应同时提供 `structuredContent` 与相同内容的 JSON 文本。

## 使用第二台设备

先[完成配对](tui.md#首次连接设备)，在控制端运行 `sundancer node id`。在执行端检查 [check.sh](../examples/check.sh) 与 [squares.sh](../examples/squares.sh)。在源码仓库或解压后的目录中逐条执行以下命令。执行 `read` 后，单独粘贴控制端完整 ID 并回车。在控制端核对身份后再授权。

```sh
read -r CONTROLLER
sundancer snapshot create --name review --file check.sh=examples/check.sh --file candidate.sh=examples/squares.sh
sundancer grant add --peer "$CONTROLLER" --mission ci --id syntax --snapshot review --run check.sh --interpreter /bin/sh --output check.txt --max-runs 3 --timeout 15 --ttl 3600
```

授权有效期一小时，最多允许 3 次新执行。每次任务获得快照的独立工作副本，只能通过结果工具返回 `check.txt`。原生程序使用执行端账户的权限，没有沙箱。省略 `--output` 时，所有符合条件的顶层输出文件都可返回，建议显式指定文件名。

如果还想让控制端直接阅读输入，在执行端另行分享快照。分享覆盖该快照的**全部已复制文件**。如果只希望对方阅读一部分，可单独为这些文件创建快照。把接收者指定为本机的 ID，就能对本机客户端开放同样的读取权限。

```sh
sundancer snapshot share review --peer "$CONTROLLER" --ttl 900
```

把返回的 `sh-…` ID 交给指定客户端。快照分享只授权读取。仅有程序授权时无法浏览快照。文件工具不读取外部绑定数据、任意主机路径或执行端日志，也不能修改文件。

## 跟进一项任务

假设控制端已用 `/name @PREFIX arch` 将执行端命名为 `@arch`。下面每行是一次 `tools/call` 的 `params` 对象。用上一步返回的 ID 替换 `SHARE_ID`。保存请求或断线重试时，建议把昵称换成 `list_devices` 返回的完整设备 ID。

```jsonl
{"name":"list_devices","arguments":{}}
{"name":"list_programs","arguments":{"device":"@arch"}}
{"name":"list_files","arguments":{"device":"@arch","share":"SHARE_ID"}}
{"name":"read_file","arguments":{"device":"@arch","share":"SHARE_ID","path":"candidate.sh"}}
{"name":"start_task","arguments":{"device":"@arch","mission":"ci","grant":"syntax","task":"smoke","args":[]}}
{"name":"list_tasks","arguments":{"device":"@arch","mission":"ci"}}
{"name":"task_status","arguments":{"device":"@arch","mission":"ci","task":"smoke"}}
{"name":"read_result","arguments":{"device":"@arch","mission":"ci","task":"smoke","name":"check.txt"}}
```

等待 `terminal: true`，检查 `state` 和 `exit_code` 后再按清单读取输出。失败的程序也可能生成有用的诊断文件。只有 `succeeded` 表示执行成功。摘要校验可以证明收到的内容与执行端记录一致，无法证明执行端给出的结论真实。

终端界面可以使用相同的任务 ID。第一条命令需要按 **Y** 确认。任务运行时，可用 `/cancel @arch ci smoke` 查看并确认停止请求。

```text
/task @arch ci syntax smoke
/tasks @arch
/tasks @arch ci smoke
```

命令行可以读取同一份收据，并将所有输出下载到用户指定的目录。使用 `--device @local` 或省略设备选项即可操作本机任务。

```sh
sundancer task --device @arch programs
sundancer task --device @arch start --mission ci --grant syntax --id smoke
sundancer task --device @arch list --mission ci
sundancer task --device @arch status --mission ci smoke
sundancer task --device @arch read-result --mission ci smoke check.txt
sundancer task --device @arch fetch --mission ci smoke --into ./smoke-results
```

## 工具参考

下表中除 `list_devices` 外，每个工具都需要 `device`。可以传 `@local`、本机设置的昵称、至少八位的无歧义 ID 前缀或完整设备 ID。远端请求可额外传 `via`，指定私网 `HOST:PORT`。连接仍须验证已配对身份。可通过 `/route @arch HOST:PORT` 保存已验证的地址。

| 工具 | 其他参数 | 返回或行为 |
| --- | --- | --- |
| `list_devices` | 无 | 从本地名册读取身份与昵称，无需连接其他设备 |
| `list_programs` | 可选 `mission` | 查询执行端资源、有效程序授权和剩余次数。指定 Mission 时，还在 `analysis` 中返回可用分析授权 |
| `start_task` | `mission`、`grant`、`task`，可选 `args` | 返回持久收据。按顺序传字符串，满足枚举或十进制整数区间。无法指定 Shell、解释器和工作目录 |
| `list_tasks` | 可选 `mission`、`offset` | 当前控制端仍可访问的单任务，按接单时间倒序排列 |
| `task_status` | `mission`、`task` | 状态、可用的资源指标与程序进度、退出证据和输出清单 |
| `cancel_task` | `mission`、`task` | 请求停止排队或运行中的任务，随后再次查询状态。不会回滚副作用或退还已用次数 |
| `read_result` | `mission`、`task`、`name` | 取回任务清单中的一份输出并校验内容 |
| `list_files` | `share`，可选 `offset` | 快照中已复制文件的逻辑路径、大小和摘要 |
| `read_file` | `share`、`path` | 按 `list_files` 返回的精确路径取回并校验一个快照对象 |

- **身份与重放。** 任务 ID 由 1 到 55 个英文字母、数字、下划线或连字符组成，作用域为控制设备、执行设备和 Mission。重复提交同一授权与参数会返回原尝试。更改授权或参数可能得到 `CONFLICT`。只有确实想再执行一次时才换新 ID。控制端或执行端已为该 Mission 建立共识组时会拒绝直接提交。
- **分页。** 带 `offset` 的两个列表每页最多 50 项。按 `next_offset` 翻页，值为 `null` 时结束。任务列表可能在翻页时变化，查看具体任务请用 `task_status`。
- **文件大小。** 每次内联读取最多 128 KiB 原始数据。`encoding` 是 `utf-8` 或 `base64`，`digest` 为原始字节的 SHA-256。较大的输出用 `task fetch` 下载，较大的远端输入用 [snapshot pull](../crates/strata/README.md#share-with-another-device) 导入。将文件内容视为不受信任的数据。
- **已有工具。** `status`、`start_matrix`、`start_workflow`、`run_status` 和 `run_results` 仍可使用。运行 ID 和结果目录属于[矩阵工作流](workflow.md)。单任务无需创建矩阵。

### 任务历史和多阶段工具

下表中的工具以控制端为入口。[示例计划](../examples/pipeline.json)可作为 `spec`。限制见[调度与恢复](pipelines.zh-CN.md#调度与限制)。查询和预览不触发推理。MCP 没有读取私人主对话或批准主对话提案的接口。

| 工具 | 参数 | 返回或行为 |
| --- | --- | --- |
| `list_activity` | 可选 `mission`、`limit`，1 到 50 | 计划、矩阵、可见单任务和当前无法访问的设备 |
| `preview_pipeline` | `spec` | 解析后的设备、候选、尝试和模型调用次数上限 |
| `start_pipeline` | `spec` | 后台控制进程和计划状态。使用审阅过的内容和完整设备 ID |
| `pipeline_status` | `id` | 分支、选址原因、尝试记录、收据、产物和分析结果 |
| `read_pipeline_result` | `id`、`stage`、`name` | 重新核验已收集的文件，返回最多 128 KiB |
| `resume_pipeline` | `id` | 在原控制端恢复同一份计划和尝试 |
| `cancel_pipeline` | `id` | 停止新分派并请求取消脚本，进行中的分析调用可能继续完成 |

## 恢复与撤销

断线后先用 `list_tasks` 查询原执行设备。如果提交后没收到回应，使用原设备 ID、原任务 ID 和相同参数再次提交。执行端先记录接单，再启动程序。连接断开时，任务可能已经开始运行。

如果必须停止任务，先用 `sundancer task --device @arch cancel --mission ci smoke` 取消并核对状态。再在执行端运行 `sundancer grant revoke syntax`，阻止后续请求和读取已有结果。`sundancer snapshot revoke SHARE_ID` 单独撤销文件访问。撤销或到期不会清除接收端已经得到的副本，也不会停止运行中的进程。找不到任务或额度耗尽时，参见[故障排查](troubleshooting.md#direct-tasks-and-mcp)。
