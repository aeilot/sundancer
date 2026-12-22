# Sundancer 验收手册

先验证一个 Agent 会话能否在多台设备上使用已授权的程序和文件，关闭后从另一会话核对结果。再验证实验工作流、故障恢复与可选模型调用。原生进程使用当前用户的权限，只批准你已审阅的程序。

## v1.4 本地验证记录

2026 年 12 月 22 日 UTC，在 Apple Silicon Mac 上验证 1.4.0 发布候选版。使用独立工作空间和本地安装包。Linux 测试在容器中进行，x86-64 程序由 ARM64 主机模拟执行。尚未验证独立 Arch 主机、跨物理网络的组播或 CUDA。

| 范围 | 通过条件与结果 |
| --- | --- |
| 构建与测试 | macOS ARM64 与断网 Linux ARM64 容器各通过 181 项 Rust 测试，均无跳过。另通过格式、严格 Clippy、Rust API 文档和本地链接检查 |
| [终端主题](tui.md#主题与可读性) | 验证 13 套主题的预览、撤销和工作空间偏好。12 套彩色主题的测试色对在真彩色下最低对比度为 4.985∶1，在标准 xterm 256 色下为 4.559∶1。单色模式另验焦点与状态 |
| [工作空间](../dev/v1/workspace.py) | 在两个临时工作节点间申请并批准一次脚本运行，启动前替换原文件，结果仍来自审阅过的源码。Mac 分别调度 Linux x86-64 与 ARM64 执行[同一份 CSV 示例](#两台设备跑一次-csv)，下载内容和摘要一致。复核跨项目通知、离开期间的结果、上次对话、授权耗尽、日志和文件下载 |
| [回答预览](../dev/v1/streaming.py)与[语言](../dev/v1/language.py) | 用受控 CLI 事件分段返回回答。输入中的草稿保留，单独的推理事件不进入界面，最终回答只保存一次。验证中英文、自动选取、窄屏和确认页 |
| [工作节点重启](../dev/v1/restart.py) | 验证启动、离线时替换旧版托管进程、任务忙时拒绝、前台进程和同名前缀无关作业保护。另一终端先重启后，原来的确认失效。另测排队、有受托模型调用及停机时并发接单 |
| [主对话](pipelines.zh-CN.md) | 从 `/chats` 找回待审批的计划。主 Agent 提议两项 CPU 任务，确认后两个 Worker 实际执行，远端分析接收两份已核验的测量，主对话中可追问。重复批准不重复执行，跨 Mission 查不到原问答 |
| [Agent 接入](mcp.zh-CN.md) | 真实 Codex 和 Claude Code 各验证完整、只读和允许分析三种注册，确认 21、14、21 个工具并安全卸载。两款 CLI 均调用 `list_devices` 并收到真实测试身份。模型服务使用回环固定回复，未验证线上推理质量或账单 |
| 局域网与授权 | 两个独立 Linux 终端通过 mDNS 发现。拒绝后名册未变，确认后可双向查询资源，未自动授予任务权限。手动邀请仍可用，首次运行与离线复跑共核验 24 个样本 |
| [配对兼容](../dev/v1/nearby.py) | Linux ARM64 和 x86-64 均通过。第二个工作空间只发现对端。分别验证拒绝和直接关闭窗口、识别旧版后台 Worker，以及 1.3.0 与 1.4.0 互换邀请方后的手动配对。在 40、80、120 和 200 列宽度下检查邀请弹窗、默认隐藏与手动选取 |
| 调度与恢复 | 测过多级依赖、设备离线前后的选址、同一授权最后一次的竞争、控制器和 Worker 重启、取消、模型额度耗尽后的交接、用量去重及产物被更改后的拒绝读取 |
| 跨平台 | 原生 Mac 控制端分别调用 Linux ARM64 与 x86-64 程序。每轮完成两项并行测量和一项依赖任务，重连后可通过只读 MCP 复核。文档示例通过 MCP 和 CLI 重放，每轮仅启动同一份检查作业 |
| Linux 安装包 | 解包后的 ARM64 与 x86-64 程序分别通过[多阶段任务](../dev/v1/pipeline.py)、[主对话](../dev/v1/chat.py)、工作空间、预览、语言、重启、v1 和 M6 终端验收，共 16 轮。两端另在断网环境中接管 1.3.0 后台工作节点 |
| [控制器中断](../dev/v1/portable.py) | 原生 Mac 和 Linux ARM64 执行端接收 100 个首轮任务后，主动停止控制器。两端各自完成 50 个任务，恢复后追加 12 次复测。合计 112 次执行、112 份已校验样本，模型请求为零 |
| GPU | Apple M4 实机通过 Metal 计算、CPU 参考值和 SHA-256 校验。矩阵的 50 个样本覆盖 10 组输入。单独验证了多阶段调度对 GPU 厂商的筛选 |
| 安装包 | 核对三个压缩包的架构、执行权限、内置文档、示例和校验值。在 Mac 上从工作区用 Cargo 安装，另离线安装 npm 包和 wheel。用 npm 入口复验旧工作节点重启，Cargo 入口复验主对话和授权。校验两种 Linux 架构的 Arch、Debian、RPM 包与原程序和示例内容一致。另在断网 Arch x86-64 容器内用 `pacman` 安装并连续两次重启。镜像默认忽略 `/usr/share/doc`，另用容器内临时配置验证文档安装。所有安装均在临时目录或容器内 |
| 升级 | 分别从 0.1.0、1.0.0、1.1.0、1.2.0 和 1.3.0 升级。每次保留身份、授权、剩余次数和三份旧结果，复跑新增三份。1.1 及以上的已保存分析可以完整读回。错误校验值不会替换原程序。1.3.0 保留正在运行的后台进程，原位替换程序后用安装器给出的命令完成重启 |

## v1.3 本地验证记录

2026 年 12 月 21 日，在 Apple Silicon Mac 上用临时工作空间检查了 `1.3.0` 候选版本。未调用真实模型，也未改动用户的 Agent 安装。

| 检查 | 结果 |
| --- | --- |
| 工作空间 | 144 项 Rust 测试通过。双节点 MCP 客户端在重连后核验两份输出，模型请求为零 |
| [本机 Agent 设置](#本机-agent-设置) | 用模拟 CLI 验证了启动时只查找文件、安装与登录分开确认、窄屏审阅、中断登录、重新登录和重启后恢复默认 Agent |
| 升级 | 从 `0.1.0`、`1.0.0`、`1.1.0` 和 `1.2.0` 分别升级。每次保留设备身份、原授权与三份旧结果，复跑再核验三份结果。`1.1.0` 和 `1.2.0` 的已保存分析均可完整读回 |

## v1.2 本地验证记录

2026 年 12 月 21 日，在 Apple Silicon Mac 上用临时工作空间检查了 `1.2.0` 候选版本。下列容器仅模拟 Linux 环境，未使用独立 Arch 主机或真实模型账号。

| 检查 | 结果 |
| --- | --- |
| macOS ARM64 | 141 项 Rust 测试和两套伪终端验收通过。双节点 MCP 客户端核验了两个结果，模型请求为零 |
| 旧工作空间 | 从 `0.1.0`、`1.0.0` 和公开的 `1.1.0` 安装包升级后，身份、授权、用量与原结果均保留。能从 `1.1.0` 的离线分析记录恢复完整问答 |
| Linux 系统包 | 在隔离容器中用 APT、DNF 和 pacman 安装 x86-64 和 ARM64 包，核对版本、执行权限和原始二进制摘要。另用 `makepkg` 构建并安装 x86-64 包 |
| npm 和 Python | 在 Mac 上离线安装 npm 包和 wheel。另在 Debian 与 Alpine 容器中分别验证两种 CPU 架构的启动脚本、wheel 和二进制内容 |

## v1.1 本地验证记录

2026 年 12 月 21 日，使用本地构建的 `1.1.0` 完成下列检查。

| 环境 | 结果 |
| --- | --- |
| macOS ARM64 与 Linux ARM64 容器 | 两端各通过 135 项 Rust 测试。macOS 另通过两套伪终端验收 |
| 原生 Mac 控制端与 Linux Worker | ARM64 与模拟执行的 x86-64 二进制各跑一轮。重连、只读查询、CLI 重放和下载均通过，每轮仅启动一个作业 |
| 本地 MCP 客户端 | SDK 识别默认 14 个工具和只读 10 个工具。双节点示例校验两份输出，模型调用为零 |
| macOS 安装包升级 | 从 `0.1.0` 和 `1.0.0` 分别升级，保留身份、授权与三份旧结果。每次复跑各新增三份结果 |

以上结果不覆盖独立 Arch 主机、真实模型服务、GPU 或跨网段环境。

## 在开发机上复现

在仓库根目录运行。需要 Rust 2024 工具链、本机 C 编译器、Python 3 和可用的回环网络。终端测试使用临时身份、真实进程、两个伪终端和回放的模型事件，不需要 Agent 账号。

```sh
cargo build --locked -p sundancer-cli
cargo test --workspace --locked
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
python3 -B dev/check_docs.py
python3 -B examples/agent.py ./target/debug/sundancer
python3 dev/m6/terminal.py
python3 dev/v1/terminal.py
python3 -B dev/v1/pipeline.py
python3 -B dev/v1/chat.py
python3 -B dev/v1/workspace.py
python3 -B dev/v1/streaming.py
python3 -B dev/v1/language.py
python3 -B dev/v1/restart.py
```

在 macOS 上用 `SUNDANCER_NATIVE_BIN` 和 `SUNDANCER_BIN` 指向同一个解压后的绝对路径，可直接测试待分发的本机程序。要复验 1.3.0 后台工作节点的升级，另运行 `python3 -B dev/v1/restart.py --legacy-bin /path/to/1.3.0/sundancer`，旧程序须来自已核验的同平台安装包。这一测试使用临时工作空间，不操作日常使用的工作节点。

### 主对话与多阶段计划

- [`dev/v1/pipeline.py`](../dev/v1/pipeline.py) 读取[三阶段示例](../examples/pipeline.json)。缩窄终端，在读完前按 **Y** 不应创建计划。审阅后改写磁盘文件，再确认，控制器仍应执行原计划。重开终端，检查 `/activity bench` 中只显示一份计划，查看三个子任务的收据和文件。
- [`dev/v1/chat.py`](../dev/v1/chat.py) 使用两份临时身份、真实 CPU 脚本和固定模型回复。确认提问后退出，从 `/chats` 回到原对话，再用 `/plan` 确认。核对前置任务、远端分析和后续问答。固定回复程序根据两份真实测量计算差值，并检查主对话中的设备名和结果能否对应。拒绝不在授权目录中的参数、命令和授权 ID。可用 `python3 -B dev/v1/chat.py --capture target/mission-chat.svg` 保存临时工作空间的终端画面。
- 将 `SUNDANCER_BIN` 设为 Linux 静态程序的绝对路径后，运行 `python3 -B dev/v1/nearby.py` 验证真实组播、同机工作空间过滤、请求去重、双方确认和拒绝路径。通过 `python3 -B dev/v1/nearby.py --legacy-bin /path/to/1.3.0/sundancer` 验证旧版 Worker 提示及 1.3.0 和 1.4.0 双向手动邀请。旧程序须来自已核验的安装包。用 `python3 -B dev/v1/pipeline.py --linux` 让本机终端调度 Linux 容器内的 Worker。

### 本机 Agent 设置

上面的 `dev/v1/terminal.py` 在临时目录中模拟 npm、Codex 和 Claude Code。终端和键盘输入使用真实进程与伪终端。无需安装 Agent，也无需登录。

- 启动后检查欢迎页的 `Found` 和 `Missing`。此时没有执行任何模拟 CLI。打开 [`/setup`](tui.md#设置本机-agent) 后才检查版本和登录状态。
- 把安装预览缩到 40 × 14，在未看完整条命令时按 **Y**，确认没有发生安装。按 **Esc** 返回，再完整审阅并确认。
- 确认安装后还须单独批准登录。在登录过程中按 **Ctrl+C** 应回到设置页。重新确认并完成登录后，选中默认 Agent。重启后在 `/agents` 核对选择，检查模型调用次数仍为零。

### 对话界面回归

v1.2 增加[主屏问答、主题和状态面板](tui.md#对话与任务)。在仓库根目录先构建终端，再运行以下命令。

```sh
cargo test --locked -p sundancer-cli --bin sundancer live::theme:: -- --nocapture
python3 -B dev/v1/terminal.py --capture target/chat.svg
```

第一条命令检查 12 套彩色主题在真彩色与 256 色下的对比度。第二条命令用两个临时 Worker 和固定模型回复回放同一份对话，输出 `target/chat.svg`、`target/chat-light.svg` 和 `target/chat-themes.svg`。不带 `--capture` 的常规验收使用 256 色回放对话。两种回放均检查以下行为。

- 关闭单任务详情后，侧栏仍能显示完成状态、退出码和结果文件。授权用完后只保留查询入口。
- 输入区、已发送问题、正文、侧栏和选中项的背景可以区分。单色模式保留焦点标记。检查方向键预览、取消后恢复、保存后重启、环境变量优先级与清除偏好。
- 验证手动邀请默认隐藏、显式显示、手选纯文本和剪贴板失败后重试。输入本机邀请时应在提交前提示换设备，不应进入确认页。
- 重新打开已分析的运行，检查 40 × 14 下能读到首尾，回到宽屏后可以继续输入。用 `/runs` 和 **H** 只读查看，核对模型调用数与 Worker 执行次数不变。
- 默认历史保持摘要格式，`history ID --full` 能读到保存的发现与建议。私人笔记只在本地历史中可见。

`dev/m6/terminal.py` 另外检查新授权提示、草稿保留、跨设备切换和拒绝后的恢复。

### 分布式工具

- [双节点示例](../examples/agent.py)读取共享的 `candidate.sh`，提交两项检查，再用只读客户端读取两份校验过的输出。最后显示 `2 verified results, 0 model calls.`。两个节点使用同一操作系统。
- [MCP 集成测试](../crates/cli/tests/harness.rs)检查默认和只读工具目录、请求重放、参数冲突、额度、撤销、跨调用方拒绝、目录穿越拒绝、脚本失败、二进制输出、大小上限、篡改和取消。执行端还测试列表分页前过滤过期和旧成员授权。
- [终端测试](../dev/v1/terminal.py)从 README 读取快照与授权命令。核对退出预览后没有启动任务，确认后能从命令行找回结果，并验证排队和运行记录。随后测试单机实验、离线复跑、双机拒绝、重开终端、阶段复测和对话恢复。
- 使用[旧版本与本版的原生安装包](distribution.md#assemble-a-local-release-candidate)在临时目录验证错误校验值、设备身份、授权额度、旧结果和模板复跑。运行 `python3 -B dev/v1/upgrade.py OLD_DIR NEW_DIR`，两个目录分别提供压缩包和 `SHA256SUMS`。脚本支持从 0.1.0 和 1.0.0 到 1.3.0 的各次发布升级。矩阵尝试不应出现在 `task list` 中。

### Docker Compose 隔离网络

默认目标为 `aarch64-unknown-linux-musl`，需要对应 Rust target、`aarch64-linux-musl-gcc` 和 Docker Compose。其他架构可先编译对应的 Linux 静态二进制，设置 `SUNDANCER_BIN` 为绝对路径并设置 `SKIP_BUILD=1`。容器使用内部网络、临时数据目录、只读挂载和普通用户，未挂载 Docker socket、主机凭据或家目录。第一次拉取镜像和编译依赖需要联网。

```sh
sh dev/m2/demo.sh
sh dev/m6/demo.sh
python3 dev/m6/first_run.py
python3 dev/m6/partition.py
```

| 检查 | 通过条件 |
| --- | --- |
| [M2 双节点](../dev/m2/demo.sh) | 无默认路由的网络中通过 mDNS 找到对端。执行中断网 3 秒，合并 CSV 后 1 到 10 各一次 |
| [全新工作空间](../dev/m6/first_run.py) | 仅打开两端终端，按需启动 Worker、配对、取消脚本授权后再批准。直接读取[英文指南](quick-start.md)中的授权和运行命令，首次和复跑各有 12 个样本和 3 个比值，模型请求为零。两端撤销授权后本地收据仍可复核 |
| [M6 双节点](../dev/m6/demo.sh) | 两个投票节点运行同一脚本。断网期间已提交作业能结束，新增提交停止。恢复后 100 个样本、100 次执行、两端各 50 个，远端事件游标已持久化 |
| [独立复算](../dev/m6/verify.py) | 对照输入 SHA-256 和样本 ID，核对 20 组均值、范围及 10 个比值，每组 5 次测量 |
| [三节点分区](../dev/m6/partition.py) | 关闭组播，明确指定地址后复用缓存。断开 Leader 的网络，只有多数派能提交。恢复后各节点看到相同的两项分派，重放没有重复执行 |

容器名称 `mac` 和 `arch` 表示实验角色。容器内均运行 Linux，在 CPU 上对固定字节的输入计算 SHA-256，吞吐量包括进程启动和管道开销。容器结果只用于验证协作流程。Compose 默认结束后清理，`KEEP=1 sh dev/m6/demo.sh` 可以保留双机实验供检查。

### macOS 原生进程与 Linux 容器

[跨系统 MCP 验收](../dev/v1/mcp.py)从[工具指南](mcp.md#follow-one-task)读取任务、分享与下载命令。先设置 `SUNDANCER_BIN` 指向容器架构对应的 Linux 静态二进制绝对路径。控制端默认使用 `target/debug/sundancer`，可通过 `SUNDANCER_NATIVE_BIN` 指定安装后的版本。

```sh
python3 -B dev/v1/mcp.py
```

该用例要求 Linux 只启动一个作业。关闭第一个 MCP 会话，用第二个只读会话找回任务，再通过命令行重放并下载结果。两次取得的摘要必须一致。容器与模拟执行不代表 Arch 实机、GPU 或跨网段测试。

在完成本机编译和前述 Linux 交叉编译后运行。此项使用[独立的 Compose 配置](../dev/m6/host.yaml)，只在 `127.0.0.1` 绑定一个随机 UDP 端口。容器和本机有独立的临时身份。通过真实 QUIC 交换快照，本机身份目录不挂入容器。这项测试不需要 GPU 或外网服务。

```sh
python3 dev/m6/host.py --into target/host-comparison
python3 dev/v1/portable.py --into target/v1-comparison --capture target/v1-comparison.svg
```

关闭组播，配对后复用记录的地址。[同一份脚本](../examples/throughput.sh)只下载一次，第二次完全复用。撤销分享后，双方各自批准本地副本。预期每端 10 组输入，每组重复 5 次。核对 100 个原始文件、20 组统计及 10 个比值。`report.md` 和 `report.json` 会保留在新建目录。添加 `--repeats 1` 可缩短到 20 个样本。

[v1 跨平台测试](../dev/v1/portable.py)从真实终端分享脚本，在 Linux 独立审阅。首轮 100 个样本均获执行端确认后终止后台控制器。两端各自完成 50 次，恢复后依据首台设备的实测吞吐量选出两组参数，在两端各复测三次。独立核对第一轮 10 个比值和复测的 2 个比值。总计 112 次执行，零模型请求。可选的 `--capture` 会在重开终端后导出[实验视图](tui.md#实验视图)，使用尚不存在的文件路径。

本机用了 `shasum`，Linux 用了 `sha256sum`，结果包括进程启动、工具实现、虚拟化和 I/O 开销。两端的输入字节相同，吞吐量不能单独归因于硬件。实际 CUDA 对照需按下文在 Arch 执行。

### 长任务存续

[验收脚本](../dev/m6/endurance.py) 在隔离的 Compose 网络中启动两个节点，只允许一个作业，不调用模型。默认运行 **60 秒**，每 5 秒更新进度。要实测 20 小时，在 `start` 后加 `--seconds 72000`，进度改为每 5 分钟更新。每次选用新目录。

```sh
LAB=target/long-check
python3 dev/m6/endurance.py start --dir "$LAB"
python3 dev/m6/endurance.py offline --dir "$LAB"
sleep 12
python3 dev/m6/endurance.py check --dir "$LAB"
python3 dev/m6/endurance.py online --dir "$LAB"
python3 dev/m6/endurance.py collect --dir "$LAB"
```

`offline` 停止控制器并断开执行端网络。`check` 应显示执行端仍在推进，控制端保留旧进度。20 小时测试请将 `sleep 12` 改为 `sleep 610`，以便观察两次进度更新。`online` 恢复连接，`collect` 等待完成并核对收据。要测试离线完成，省略 `online`，直接让 `collect` 在作业结束后重连。

手动收尾时，待 `check` 显示 `valid` 为 1 后运行 `python3 dev/m6/endurance.py finish --dir "$LAB"`。成功时核对进程、执行次数、时长、结果及两端零模型请求，保留 `observations.jsonl`、`timing.json`、`report.json` 和 `passed.json`。提前中止可运行 `python3 dev/m6/endurance.py down --dir "$LAB"`，容器中的临时数据会随之清除。

### 在后台收尾

完成 `start` 和需要的断网操作后，可用 `collect` 接管收尾。它阻塞等待执行端的 Supervisor 释放作业锁。若执行端断网，它先记录离线完成的证据，再恢复网络并等待控制端取回结果。核对成功后只移除本次 Compose 项目，在测试目录写入 `passed.json`。发生断言错误时保留现场，检查日志后再处理。运行中的 `collect` 不需要再手动执行 `online` 或 `finish`。

```sh
export SUNDANCER_HOME="$PWD/target/acceptance/collectors"
target/debug/sundancer job start --id collect-long -- \
  "$(command -v python3)" -B -u dev/m6/endurance.py collect --dir "$LAB"
target/debug/sundancer job list
target/debug/sundancer job logs collect-long
```

每组测试使用独立目录和作业 ID。可关闭终端。主机要保持唤醒，Docker 需要持续运行。保留工作目录和 `target` 直到收尾。老版本若只有 `turns`，报告中的 `requests` 为 `null`，仅能证明用量记录数，不推断请求数。

### 本机 GPU

在具备 NumPy 和兼容 PyTorch 的 Python 环境里运行。macOS 需要 MPS，Linux 需要 CUDA。脚本不下载模型，不会在缺少 GPU 后端时继续做 CPU 测量。结果目录必须是新路径。

```sh
python3 -B dev/v1/pipeline.py --gpu
python3 dev/m6/accelerator.py --into target/ffn-local
python3 dev/m6/accelerator.py --verify target/ffn-local/report.json
```

每个样本执行 FP32 的两层线性变换和 ReLU。每批 64 个位置，宽度 512，中间维度 1024。先预热并按 CPU 参考值校验一行，再同步设备并计时。吞吐量单位是每秒处理的 FFN 位置数。它不能代表完整模型的生成速度或订阅额度。脚本记录环境、迭代次数、输入摘要与实测时长。

## 配对前的局域网检查

1.4 使用[附近设备配对](tui.md#首次连接设备)。在两端打开 `/pair`，让加入方选择拥有者，双方核对完整 ID 并分别确认。也可以先按以下步骤单独验证 Mac 和 Arch 间的 mDNS 发现。需要两份对应平台的安装包，无需 GPU、Python 或模型账号。两台机器各用自己的 `SUNDANCER_HOME`。已完成配对也可以重复检查，无需移除成员。

要保留 1.3 的工作空间，在 Mac 和 Arch 分别解压对应的 1.4 压缩包，在各自的解压目录运行以下命令。这里直接使用包里的程序，避免误用 PATH 上的旧版。重开终端后请重新设置同一个测试目录。

```sh
export SUNDANCER_HOME="$HOME/.sundancer-test-1.4"
./sundancer --version
./sundancer
```

两端均应显示 `sundancer 1.4.0`。在新工作空间打开 `/pair` 后应看到附近设备列表。若沿用旧工作空间，请在对应的设备和原来的 `SUNDANCER_HOME` 中运行 `./sundancer node status`。如果托管的空闲工作节点仍是旧版，用 `./sundancer restart` 升级。核对返回值中设备 ID 未变、`version` 与 `cli_version` 一致且 `nearby_pairing` 为真。前台和自定义启动方式见[工作节点重启步骤](troubleshooting.md#restart-a-worker-after-an-upgrade)。

1. 在 Mac 的 Sundancer 界面输入 `/node`。看到 `Serving as` 或 `This device is already serving.` 后，打开 `/fleet`，找到标为 `this device` 的完整 ID。让 Worker 保持运行。
2. 在 Arch 的解压目录中运行下面的命令。若已进入界面，先用 `/quit` 回到原来的 Shell。查询端无需启动 Worker。

   ```sh
   ./sundancer node discover --seconds 5
   ```

3. 在 JSON 数组中找出 `endpoint` 与 Mac 完整 ID 一致、`addresses` 非空的记录。该项的 `nearby_pairing` 应为 `true`，列表里不应出现本机。发现多个节点时，逐个核对 ID。若要验证反方向，在 Arch 运行 `./sundancer` 并输入 `/node`，再从 Mac 的 Shell 运行同一条发现命令。

若返回 `[]`，等几秒后重试。确认对端 Worker 已启动、启用了 mDNS 并监听局域网地址。检查两端的局域网访问权限、无线客户端隔离和组播限制。可用[显式私网地址](tui.md#首次连接设备)继续配对，单独记录发现检查的结果。

完成检查后用 `./sundancer` 重新进入界面。首次使用请按[终端配对步骤](tui.md#首次连接设备)加入并设置昵称。在 Mac 输入 `/doctor @arch`，在 Arch 输入 `/doctor @mac`。将发现、配对、双向连接三项分别记录。

## 两台设备跑一次 CSV

两端使用解压后的 1.4 程序。完成[配对和昵称设置](tui.md#首次连接设备)，在 Mac 上把 Linux 工作节点命名为 `arch`。这个练习直接使用包内的 [squares.sh](../examples/squares.sh)，无需 GPU 或模型账号。

1. **Mac** 在解压目录运行 `./sundancer`。依次输入 `/chat lab` 和 `/request @arch`，按 **Tab** 切换字段。

   | 字段 | 填写内容 |
   | --- | --- |
   | 脚本 | `examples/squares.sh` |
   | 输出文件 | `squares-odd.csv` |
   | 参数 | `odd` |
   | 超时 | 保留默认的 `120` 秒 |

2. **Mac** 按 **Enter** 审阅设备、参数和源码。读到末尾，确认只申请一次执行后按 **Y** 发送。
3. **Arch** 输入 `/review`，检查来源、输出、解释器与完整脚本。确认可信后按 **Y** 批准。此时任务还没开始。
4. **Mac** 审阅返回的计划并按 **Y** 启动。若中途关闭审阅页，输入 `/plan` 找回。看到计划已接受后可退出两边的终端界面。保持工作节点运行。
5. **Mac** 用原工作空间重新打开 `./sundancer`，查看 `/alerts` 和 `/results`。选择 `squares-odd.csv`，按 **V** 查看原文，按 **D** 核对路径并确认下载。

![终端显示已核验的 squares-odd.csv 和五行数据](squares-result.png)

表格的 6 条记录包括一行列名和五行数据，最后一行为 `9,81`。Mac 上用 `shasum -a 256 文件路径` 复核，应与预览一致。

```text
8fcd23d50c81d4a887624eedf916f1378175228b53c0ef1d30fc3b7bb129c667
```

开发机可在仓库根目录用 Docker 跑同一流程。将 `SUNDANCER_NATIVE_BIN` 和 `SUNDANCER_BIN` 分别设为本机和 Linux 解压后程序的绝对路径，运行 `python3 -B dev/v1/workspace.py --linux`。此测试使用独立身份和回环地址，另在两台实机上确认网络发现。

## Mac 与 Arch 双机复验

以下步骤验证 Metal 与 CUDA 工作负载、共识分派和断线恢复。只测试局域网发现和配对时，完成[配对前的局域网检查](#配对前的局域网检查)即可。

### 1. 准备设备

在两台设备上使用同一份代码。建议给验收使用单独的私有目录。两个终端都要设置同样的环境变量，且各设备各自保存身份。不要把 Mac 的设备目录复制到 Arch。

```sh
cargo build --locked -p sundancer-cli
export PATH="$PWD/target/debug:$PATH"
export SUNDANCER_HOME="$HOME/.sundancer-ffn"
sundancer node id
```

在本机已经装好 NumPy、PyTorch 的环境中记录 Python 解释器的绝对路径。分别单跑一个样本，确认输出的 `backend` 是 `Metal` 和 `CUDA`，且 `checked_against_cpu` 为真。

```sh
export PYTHON="$(python3 -c 'import sys; print(sys.executable)')"
"$PYTHON" examples/accelerator.py 1
```

两端各留一个前台终端运行 Worker。使用局域网时让本机网络允许两台设备间的 UDP 通信和 mDNS。使用现有 Tailscale 时，在命令末尾加 `--no-mdns`，后文改用已有的 Tailscale 私网 IP。无需配置 SSH 或公网中继。

```sh
sundancer node serve --bind 0.0.0.0:7400 --slots gpu=1
```

在管理终端重新设置上述 `PATH`、`SUNDANCER_HOME`、`PYTHON`，将两端 `node id` 返回的完整标识分别赋给 `MAC` 和 `ARCH`。在 Mac 端设置 `ARCH_ADDR` 为 Arch 的 `IP:7400`，在 Arch 端设置 `MAC_ADDR` 为 Mac 的 `IP:7400`。

### 2. 配对和验证地址

Mac 生成只允许该 Arch 身份使用的一次性邀请。通过可信的私密渠道发送给对方。

```sh
sundancer fleet invite --for "$ARCH"
```

Arch 在隐藏提示中粘贴邀请。局域网模式也可以直接用 `sundancer fleet join`。

```sh
sundancer fleet join --via "$MAC_ADDR" --no-mdns
```

回到 Mac。验证 LAN 发现时先运行前两条，首次连接不加 `--via`。禁用组播时只运行后两条，检查显式路由和缓存。两条路径都要核对返回的 `endpoint` 与 Arch 身份一致。

```sh
sundancer node discover --seconds 5
sundancer remote --to "$ARCH" ping

sundancer remote --to "$ARCH" --via "$ARCH_ADDR" --no-mdns ping
sundancer remote --to "$ARCH" --no-mdns ping
```

也可以用[终端配对](tui.md#首次连接设备)。在 `/pair` 按 C 复制邀请，另一端输入 `/join --via HOST:PORT` 并粘贴邀请，核对拥有者 ID 后按 Y。拥有者按 R 查看请求，核对完整设备 ID 后按 Y 批准。若要换到新网络，控制端通过 `/route @arch HOST:PORT` 认证并记住新地址。换网测试不要在矩阵命令上固定 `--route`。[端口变更测试](../crates/cli/tests/experiment.rs)覆盖关闭组播、占用旧端口、重启 Worker 并通过新地址重新订阅，结果必须来自原 PID。已配对的设备无需再次加入。配对本身不授予执行、快照读取或 Agent 调用权限。

### 3. 授权并建立投票组

在两台设备上分别审阅脚本，再运行下面同一条命令。两端的 `--peer` 都填 Mac 的身份。Mac 同时是控制端与本地执行端。每端允许 50 次执行，只回传 `benchmark.json`。

```sh
sundancer grant add --id gpu --mission ffn --peer "$MAC" \
  --script "$PWD/examples/accelerator.py" --interpreter "$PYTHON" \
  --pool gpu --arg 1..10 --timeout 120 --ttl 86400 \
  --output benchmark.json --max-runs 50
```

只在 Mac 建组一次。已建立的 Mission 用 `mission status` 查看，两台都在投票组内才继续。跳过建组时矩阵使用直接分派，不具备多数派约束。

```sh
sundancer mission create --id ffn --member "$ARCH" --route "$ARCH=$ARCH_ADDR"
sundancer mission status ffn
```

### 4. 从一个终端启动

Mac 运行 `sundancer`。用 `/fleet` 确认身份，用 `/name @设备前八位 arch` 给对端起短名。依次输入以下内容。

```text
/grants
/run ffn batch=1..10 x5 @local @arch --each --expect benchmark.json --id trial
```

确认页应有 100 个样本、最多 100 次执行、每端 50 次可用、两份相同的脚本摘要、Raft、Native 无系统沙箱、0 次模型调用。按 `Y` 开始，`Esc` 取消。`--each` 让每端都跑完整参数矩阵。省略该项时，两端分摊同一组样本。

也可以用 CLI 完成相同的启动。两种方式任选其一。对于禁止任何 LAN 发现的场景，使用此处显式的 `--no-mdns`。先执行带 `--plan` 的版本检查预算，确认后将最后的 `--plan` 改为 `--detach`。

```sh
sundancer matrix run --id trial --mission ffn --param batch=1..10 --repeats 5 \
  --target "$MAC:gpu" --target "$ARCH:gpu" --each-target \
  --expect benchmark.json --max-attempts 1 --per-device 1 --concurrency 2 \
  --no-mdns --into "$SUNDANCER_HOME/results/trial" --plan
```

### 5. 恢复并核对

1. 在运行过程中按两次 Ctrl+C 退出 TUI。保持两个 Worker 在线，再打开 `sundancer`，使用 `/watch trial` 查看进度。若设备面板未显示，按 **Tab** 打开。`/pause` 只暂停新样本，已接单的作业继续。`/resume` 恢复调度。
2. 可选地在 Arch 已接单后暂时断开控制端网络。两个投票节点分开时新增决策需要等多数派恢复。Mac 休眠期间不能保证本机计算继续，保持通电且未休眠的 Arch 能完成已接单的作业。
3. 换到另一条私网路径后，先用 `remote --to … --via … --no-mdns ping` 更新两端路由。若后台控制器意外退出，可用 `sundancer matrix resume trial`。不要用新的 Run ID 重提原实验。
4. `/report` 会复查已收文件。使用下面的命令刷新磁盘上的报告，再核对所有原始文件的长度、SHA-256、输入一致性、样本数、均值和比值。

```sh
sundancer matrix status trial
sundancer matrix report trial --write
python3 dev/m6/accelerator.py --paired --verify "$SUNDANCER_HOME/results/trial/report.json"
sundancer quota show
```

预期 100 份原始结果、20 个分组和 10 次同输入比较。配对校验要求同时存在 Metal 和 CUDA，单机报告不能通过。若文件缺失或被修改，报告保留历史状态并单独标明本次校验的缺口。原始样本在 `results/trial/<task>/benchmark.json`，可读报告在同目录的 `report.md`。对照开始前后的额度记录，纯脚本执行不会新增用量。

## 已安装 CLI 的离线验收

在 macOS 上安装两款 CLI 后，运行 `python3 -B dev/v1/agents.py` 测试注册、重复安装、工作空间绑定和卸载保护。运行 `python3 -B dev/v1/clients.py` 让两款客户端实际调用 MCP，再运行 `python3 -B dev/m6/cli.py` 验证规划、交接和主对话。回答预览测试在客户端收到文本后暂缓完成事件，核对输入草稿、最终记录及未创建作业。临时配置与用户配置隔离。后两项将模型服务限制到回环端口，缺少 `sandbox-exec` 时退出。固定回复经过真实 CLI 和 Pilot 解析，测试不读取订阅余额。

本机通过版本为 Codex CLI 0.166.0 和 Claude Code 2.1.337。每份成功回复包含普通输入 17、缓存读取 5、缓存写入 3、输出 10，合计 35 个模拟 Token。模拟 Codex 额度耗尽后 Claude 接手一次，下一次直接选择 Claude。草稿阶段共 5 次 CLI 请求、4 条用量记录、1 次未报告，草稿没有获准执行。

随后两个全新 Worker 通过回环 QUIC 配对。一个仅使用 Codex，另一个仅使用 Claude Code。终端中先确认规划，再批准运行固定测试脚本。两个 Worker 各完成 2 个样本。第一次分析允许本机 Codex 读取小文件。模拟额度耗尽后，另一个 Worker 上的 Claude 接手，第二次直接交给 Claude。测试端核对原始结果标记只出现在本机分析请求，交接前后共 4 次脚本执行。控制端有 4 次请求、3 份用量，合计 105 个模拟 Token。执行端记录的 2 次分析属于同一批请求，不重复相加。这项验收不验证云端模型质量、实际费用或订阅登录。

## 可选的脚本草稿

`python3 dev/m6/terminal.py` 包含无付费调用的草稿验收，覆盖取消后零调用、查看源码、审批前无授权、两次运行共四个样本且总共只启动一次回放 CLI。若要测试真实本机调用，请按[从目标生成脚本](tui.md#从目标生成脚本)核对 `/usage`、文件内容及审批时的摘要。草稿可能包含不安全的代码，审阅后再决定是否允许执行。

## 可选的远端 Agent 交接

这一步会调用已登录的本机 CLI，可能消耗订阅额度。前面的验收不依赖它。在 Arch 允许 Mac 为 `ffn` 使用一次 Claude Code 分析，授权一小时。

```sh
sundancer agent allow --peer "$MAC" --mission ffn --agent claude --calls 1 --ttl 3600
sundancer agent list
```

Mac 上的 `/analyze @codex @arch/claude 哪组参数的吞吐量最高？` 会先显示确认页。也可以在 CLI 下执行下列命令，CLI 命令本身代表同意。

```sh
sundancer analyze --run trial --results "$SUNDANCER_HOME/results/trial" \
  --agent codex --agent "claude@$ARCH" --question "哪组参数的吞吐量最高？"
```

如需在 Arch 上生成计划，先确保测试用脚本授权还有余量。分析权限不能用于规划，须在 Arch 额外批准。

```sh
sundancer agent allow --peer "$MAC" --mission ffn --agent claude --scope plan --calls 1 --ttl 3600
```

在 Mac 输入 `@arch/claude @mission-ffn 在两端各跑一遍批次 1 和 2，收集 benchmark.json`。确认推理后检查计划是否列出四个样本，按 Esc 取消。应仅消耗规划权限，不新增作业，也不影响原有分析权限。

Pilot 先根据观测到的可用性和重置时间排序。仅在条件相同时优先选择排在前面的候选。分析阶段远端只收问题和汇总，脚本不会被重启。遇到结果不确定时，按错误提示用 `agent result` 查原回执，避免重新发起模型调用。授权次数限制 CLI 启动次数，无法保证固定的 Token 消耗或实际费用。详见[额度与交接](quota.md)。
