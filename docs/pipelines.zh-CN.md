# 一个主 Agent，管理多台设备

[English](pipelines.md) · [终端操作](tui.md) · [MCP 工具](mcp.zh-CN.md#工具参考) · [示例计划](../examples/pipeline.json)

在两台设备上[安装 Sundancer 1.4](../README.zh-CN.md#快速开始)，从仓库根目录或解压目录运行示例。一个 **Mission** 可以包含多轮对话和多份执行计划。每份计划是一个 **Pipeline**。其中一个阶段执行一次已授权的脚本或分析，阶段之间可以有依赖。

## 准备 Mac 和 Arch

1. [配对设备](tui.md#首次连接设备)。在 Mac 上把对端命名为 `arch`，在 Arch 上把对端命名为 `mac`。有需要时用 `/node` 启动执行端，两端分别用 `/doctor` 检查连接。
2. 在各自的仓库目录阅读 [throughput.sh](../examples/throughput.sh)。它测量 SHA-256 命令的吞吐量，包含启动和读写开销。一次测量仅适合检查流程。
3. 在 Mac 的 Sundancer 终端输入第一行，在 Arch 输入第二行。确认完整的调用方 ID、脚本摘要、参数、输出文件、超时和次数。每台设备各授予六次运行。

```text
/grant bench @local --id cpu --script examples/throughput.sh --interpreter /bin/sh --arg 1..3 --output benchmark.json --max-runs 6 --timeout 30
/grant bench @mac --id cpu --script examples/throughput.sh --interpreter /bin/sh --arg 1..3 --output benchmark.json --max-runs 6 --timeout 30
```

在 Mac 输入 `/grants` 检查两份授权。脚本使用执行端账号的原生权限运行，没有沙箱。配对和安装 Skill 都不会授予执行权限。

## 只和一个 Agent 对话

在 `/agents` 选择已登录的本机 Codex 或 Claude Code。Auto 会按已知额度从本机已安装的 CLI 中选一个。输入 `/chat bench`，然后说出目标。

> 请在 @local 和 @arch 上各跑一次 cpu，参数为 1。收集两边的 benchmark.json，等两份结果都通过校验。

第一次确认允许主 Agent 使用一次模型，可能消耗订阅额度。第二次确认前，核对实际设备、授权、脚本摘要、参数、依赖、重试上限和模型调用次数。按 **Y** 启动，按 **Esc** 保留计划。用 `/plan` 重新审阅最近的待确认计划，或用 `/dismiss` 确认拒绝。两条命令都可以附上指定的对话轮次 ID。

主屏会把目标、回答、各分支状态、测量值、已核验的文件名和子 Agent 的结论放在一起。完成后可以追问“这次哪台更快，差多少？”追问需要再确认一次主 Agent 调用。只想看进度可以用 `/status`、`/activity bench` 或 `/pipeline ID`，这些操作不调用模型。重启后默认回到上次选中的项目对话。用 `/chats` 在项目间切换，列表只显示 Mission 名、对话轮数和待确认的计划数。`/chat off` 返回原来的实验视图。`/alerts` 查看各项目的新结果和待审批申请，`/results` 打开已收集的文件。

如果缺少脚本授权，主 Agent 可以建议一台已配对且在线的设备。按 **Enter** 打开申请表或按 **Esc** 跳过。由你填写脚本和参数，再确认发送完整源码。工作节点批准后，控制端还要单独确认单阶段计划。也可以直接[申请一次脚本运行](tui.md#申请一次脚本运行)，无需调用主 Agent。

每个 Mission 的主对话保存在原控制器，终端显示最近 20 轮。每次提问会把当前问题、设备别名和资源、允许的程序和参数、最多六轮历史问答摘录和这个 Mission 的近期任务、矩阵与计划摘要发给选定的 CLI。较长内容会截短。上下文不包含私人笔记、原始文件、服务商会话 ID 和其他 Mission 的对话。CLI 可能把这些内容发给服务商。每次调用使用独立会话。外部 MCP 客户端保留自己的聊天记录。

![主屏显示两个执行端的 CPU 测量、Claude 分析和后续提问，侧栏显示三项任务都已完成](mission-chat.png)

这张[终端实录](../dev/v1/chat.py)中，`@local` 和 `@studio` 是同一台 Mac 上两个不同工作空间的执行端。两端实际运行了脚本，使用了相同输入。测试程序根据两份已校验的结果计算差值，模拟模型回复和用量事件。分析者获得了单独授权。

### 在命令行操作同一段对话

`ask` 请求一次本地主 Agent 调用。可选的 `--request` 用于重试时找回原回答。同一个键只能对应同一个请求。将返回的 `id` 填入 `TURN_ID`。只有带执行计划的回答才需要批准。

```sh
sundancer chat ask bench "Run cpu 1 on both @local and @arch and collect benchmark.json" --agent codex --request compare-1
sundancer chat list
sundancer chat history bench
sundancer chat review bench TURN_ID
sundancer chat approve bench TURN_ID
```

放弃计划用 `sundancer chat decline bench TURN_ID`。启动回执丢失时，重复批准同一 ID 会沿用原计划和执行记录。主 Agent 调用结果不明时不会自动再次请求。主 Agent 最多提出 12 个阶段，最多同时执行两个阶段，每个阶段只尝试一次。模型只能选择当前目录中的授权项，不能下发命令、修改解释器、创建授权或设定额度。

## 不调用模型，直接跑分

[示例计划](../examples/pipeline.json)并行测量 Mac 和 Arch。两份结果通过校验后，Arch 再测一次。Mac 需要一次授权，Arch 需要两次。检查预览中的脚本哈希。若要强制使用某一版脚本，给相应阶段填写 `digest`。

```sh
sundancer pipeline preview examples/pipeline.json
sundancer pipeline start examples/pipeline.json
sundancer pipeline status bench
sundancer activity --mission bench
sundancer pipeline read bench worker benchmark.json
sundancer pipeline fetch bench worker benchmark.json --into ./verified
```

终端用 `/pipeline start examples/pipeline.json`。确认页面固定解析后的计划，文件后续修改不影响本次启动。Shell 每次执行都会重新读取文件，也可用 `-` 从标准输入读取。自动化调用建议保存审阅过的计划，填写完整设备 ID 和脚本哈希。相同 ID 不允许替换计划，有意重跑时使用新 ID。接入 [MCP](mcp.zh-CN.md) 时把同一个对象放在 `spec` 下，分别调用 `preview_pipeline` 和 `start_pipeline`。

## 交给另一台设备上的 Agent 分析

可以直接追问主 Agent，也可以单独委托另一台设备分析。要让 Arch 的 Claude Code 分析一次，先在 Arch 执行下列命令。`CONTROLLER_ID` 换成 Mac 的完整设备 ID。若授权本机 Agent，填写本机 ID。

```sh
sundancer agent allow --peer CONTROLLER_ID --mission bench --agent claude --scope analysis --calls 1
```

控制端用 `sundancer task --device @arch programs --mission bench` 查看 `analysis` 列表。在一份新 ID 的计划中加入如下阶段，把 `ANALYSIS_GRANT_ID` 换成实际授权 ID。

```json
{
  "id": "compare",
  "needs": ["host", "worker"],
  "targets": [{"device": "@arch", "grant": "ANALYSIS_GRANT_ID", "agent": "claude"}],
  "analysis": {"question": "Compare the two measurements and state their limits.", "timeout_secs": 120}
}
```

含分析阶段的计划需要在 `pipeline start` 或 `pipeline resume` 时附加 `--allow-agents`。在 `chat ask` 中添加这个选项只向主 Agent 列出获准的分析者，批准含分析阶段的计划时还须在 `chat approve` 上再指定一次。终端会列出获授权的分析者，启动前单独审阅整个计划。MCP 需要用 `mcp --allow-agents` 启动。每台设备仍独立检查作用域、调用次数和有效期。

分析者收到本阶段的问题、依赖阶段和设备 ID、脚本摘要、耗时、文件元数据、已校验的基准测量和直接依赖的分析回答。原始文件、日志和主对话不会随交接一起发送。分析回答只作为数据使用。

## 调度与限制

| 字段 | 含义 |
| --- | --- |
| `id`、`mission` | 1 到 64 个 ASCII 字母、数字、连字符或下划线。使用未建立共识组的 Mission。Raft 任务仍需先提交分派。 |
| `stages`、`parallelism` | 1 到 32 个阶段，依赖深度最多 12。并发为 1 到 8，默认 2。文件最大 256 KiB。 |
| `needs`、`targets` | 所有前置阶段成功后才会继续。在 1 到 8 个候选中选 **一个**。每台都要跑时请拆成独立阶段。脚本阶段不会自动接收上游文件或文本。 |
| `args`、`digest`、`expect` | 最多 32 个有序字符串、可选的脚本 SHA-256 和最多 16 个顶层输出名。每阶段自动收集上限 64 MiB。主对话使用明确列出文件名的授权。 |
| `requires` | 可指定 `os`、`arch`、`min_cpus`、`min_memory_mib`、`gpu`、`runtime` 和 `max_load_per_cpu`。GPU 支持 `any`、`apple`、`nvidia`、`amd`、`intel`。运行环境支持 `sh`、`python`、`node`、`cargo`、`rustc`。硬件信息来自被动检测，实际可用性需在对应后端验证。 |
| `max_attempts` | 每阶段 1 到 3 次，默认 1，整份计划最多 64 次。明确的脚本失败、超时或模型额度拒绝才可触发重试，每次尝试可能消耗预算。 |

同时就绪时，候选更少的阶段先选择。候选数相同时优先考虑能解锁后续工作的阶段。即使只有一个空槽，控制器也会通盘考虑所有就绪阶段，在提交前调整暂定选择，让有限的授权覆盖更多任务。详见[调度与优先级](scheduler.md)。每个阶段优先选择尚未尝试且满足授权和资源条件的目标。分析阶段优先已知可用、使用比例更低的配额。随后比较每个 CPU 的负载与排队压力，同分按候选顺序。发出请求前可以换到其他获准设备，全部暂不可用时会等待。接单后或回执不明时只联系原设备，保持原 ID。模型结果不明时只查收据。出现 `needs_review` 时先核实原请求。

当就绪阶段有多份授权可选且部分授权次数有限时，控制器也会根据同一次探测结果考虑后续阶段的需求。这样可以把稀缺的授权留给依赖它的阶段，无需提前启动、扣减次数或额外探测其他设备。脚本事件和分析完成通知只会触发回执检查。核验成功后才能启动依赖该结果的阶段。

- `sundancer pipeline list --mission bench` 列出已收集的文件。`pipeline read` 重新校验 SHA-256，内联读取最多 128 KiB。`pipeline fetch` 校验导出的副本，拒绝覆盖已有文件。摘要匹配说明字节与收据一致，实验结论仍需判断。
- 关闭终端后，独立的控制进程继续工作。若控制进程中断，在原工作空间用 `sundancer pipeline resume ID` 恢复。收集结果和启动后续阶段需要控制器在线。
- `sundancer pipeline cancel ID` 停止新分派并请求取消运行中的脚本。已发出的模型调用可能继续完成，已消耗的授权次数不会恢复。
- `sundancer activity --mission bench` 汇总计划、矩阵和仍有权限查看的单任务。计划中的脚本任务收在所属计划下，`task list` 仍可逐条查询。`unavailable` 列出暂时读不到历史的执行端。请保护控制端的工作空间，远端撤权不会删除已取回的副本。

编译后运行 `python3 -B dev/v1/pipeline.py` 和 `python3 -B dev/v1/chat.py` 可以在两个临时执行端复验。前者完全不用模型，后者用固定回复验证任务交接和上下文。
