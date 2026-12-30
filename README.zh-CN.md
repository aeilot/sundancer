<p align="center">
  <img src="docs/brand/sundancer.svg" width="100%" alt="Sundancer">
</p>

<p align="center">
  <strong>Personal Computing Infrastructure + Distributed Harness</strong><br>
  在同一个对话里，调度你的设备和 Agent。
</p>

<p align="center">
  <a href="https://studio.aeilot.top/sundancer?lang=zh-Hans">官网</a> ·
  <a href="#快速开始">快速开始</a> ·
  <a href="docs/cluster.zh-CN.md">2.0 个人集群</a> ·
  <a href="docs/personal.zh-CN.md">Mac 原生应用 1.0</a> ·
  <a href="docs/mcp.zh-CN.md">MCP 工具</a> ·
  <a href="docs/README.md">技术文档（英文）</a> ·
  <a href="CONTRIBUTING.md">参与贡献</a> ·
  <a href="README.md">English</a>
</p>

从手边的一台电脑开始，也可以把 Mac 和 Linux 工作站配对。你可以为每台设备单独设置权限，决定允许运行哪些程序、共享哪些文件、调用哪些 Agent。

通过任务对话、命令行或 MCP 启动工作流。Sundancer 根据每一步所需的资源和权限分配任务，记录每次执行并核验输出文件。关掉终端后，你可以稍后回到同一个工作空间取回结果。

**[个人集群](docs/cluster.zh-CN.md)** 用 `sundancer pool` 检查设备余量，使用 `sundancer cluster submit` 提交整批样本，在新会话中收取并核验结果。提交前配置复制组后，只要多数投票节点在线，还有具备授权和输入的可用 Worker，发起设备离线后仍能继续派发。试试[双节点示例](examples/cluster.py)，升级前请先阅读[迁移说明](docs/distribution.md#upgrade-from-174)。

**[Sundancer 2.0.0](https://github.com/aeilot/sundancer/releases/tag/v2.0.0)** 按 **F2** 查看[设备、任务和待审批事项](docs/tui.md#dashboard)。在[已保存的项目](docs/projects.md#remember-a-checkout)里运行 CI，或让[多个 Agent](docs/pilot.md#review-a-team-plan) 分别分析再汇总结论。

用[分布式编程工作区](docs/coding-workspaces.zh-CN.md)让主 Agent 指挥多机执行命令，或让每台机器独立运行 Agent。加上 `--git` 可以保留各设备的提交，把冲突交给指定设备处理。合并结果通过复测后再写回。还可以[给两台设备的 Codex 和 Claude Code 分派不同任务](docs/coding-workspaces.zh-CN.md#分别指挥每台设备的-agent)，运行中单独追加要求，下次接着各自的对话继续。

在同一对话中确认一次，接下来就能按回车直接发送。[把审批委托给已配对的设备或 AI](docs/approvals.md)，用同一份 [Python 依赖锁文件](docs/projects.md#locked-python-libraries)在各个设备上独立建环境。

每次运行 `sundancer` 都会打开新对话。在同一目录运行 `sundancer resume --last` 继续上次对话，或用 `sundancer resume` [选择历史对话](docs/tui.md#start-a-conversation)。进入主屏后，用 `/new` 新开对话，`/chats` 切换对话，[`/effort`](docs/pilot.md#reasoning-effort-and-live-progress) 设置主 Agent 的思考强度。

**[每秒交付的有效结果达到 1.4 版的 3.37 倍，估算总成本降低 13%](#性能实测)**。在同一台 Apple 芯片 Mac 上，[调度器基准测试](docs/benchmark-validation.md)的两个版本都完成了七项负载，预期的 880 个结果全部通过核验。

| 使用场景 | 可以验证什么 |
| --- | --- |
| [Mac 和 Linux 跨平台测试](docs/daily.md#run-the-same-tests-on-two-machines) | 固定同一份代码快照，在两台设备上并行运行已批准的测试，核对两份 CI 报告。 |
| [在 GPU 工作站上做向量检索](docs/daily.md#query-an-existing-embedding-index) | 数据留在工作站，指定 Metal 或 CUDA，只取回最相近的几条结果。 |
| [多个 Agent 分工](docs/pilot.md#parallel-analysis-and-delegation) | 先核对可见数据和调用上限，再交给本机或远端的 Agent 分析。 |
| [离开电脑后继续运行](docs/workflow.md#resume-or-run-again) | 重连后查看原任务。已成功的脚本遇到本地文件冲突时，可以补收产物。 |

## 快速开始

在 Apple 芯片 Mac 或 x86-64、ARM64 的 Linux 设备上，可以先[查看安装脚本](install.sh)，再运行以下命令。

```sh
curl -fsSL https://studio.aeilot.top/sundancer/install.sh | sh
```

脚本会核对发布包的 SHA-256，把程序安装到 `~/.local/bin/sundancer`。如果终端找不到命令，请把该目录加入 `PATH`。需要指定版本或安装目录时，参见[脚本选项](docs/distribution.md#shell-installer)。

也可以使用包管理器，每台设备选择一种安装方式即可。

| 安装方式 | 命令 | 适用环境 |
| --- | --- | --- |
| [npm](https://www.npmjs.com/package/sundancer) | `npm install -g --ignore-scripts https://github.com/aeilot/sundancer/releases/download/v2.0.0/sundancer-2.0.0.tgz` | 提供 Apple Silicon Mac、Linux x86-64 和 ARM64 的预编译版 |
| [Cargo](https://crates.io/crates/sundancer-cli) | `cargo install --locked sundancer-cli` | 在 macOS 或 Linux 上用稳定版 Rust 和 C 工具链从源码构建 |

习惯用 [Homebrew](https://github.com/aeilot/homebrew-tap) 或 [uv](https://pypi.org/project/sundancer/) 的话，运行 `brew install aeilot/tap/sundancer` 或 `uv tool install sundancer`。[GitHub Releases](https://github.com/aeilot/sundancer/releases/tag/v2.0.0) 也提供独立压缩包和 [Linux 安装包](docs/distribution.md#linux-packages)。

先用 `sundancer --version` 核对版本，再运行 `sundancer` 打开终端。试跑本机 CPU 实验时，依次输入 `/node` 和 `/start @local`。要连接另一台设备，输入 `/pair`。两项操作都无需模型账号。

输入 [`/setup`](docs/tui.md#set-up-local-agents) 检查本机 Codex 和 Claude Code 的安装与登录状态。安装和登录分开确认，完成后可以选择默认 Agent。启动时只查找可执行文件。

### 在一台机器上试用两个 Worker

[示例客户端](examples/agent.py)使用刚装好的 Sundancer 和 Python 3.9 及以上版本的标准库。下载仓库是为了获取示例脚本，无需重新编译。

```sh
git clone --depth 1 --branch v2.0.0 https://github.com/aeilot/sundancer.git
cd sundancer
python3 -B examples/agent.py "$(command -v sundancer)"
```

示例在本机回环网络上配对两个临时 Worker，读取共享脚本，让两端分别运行一次 [Shell 语法检查](examples/check.sh)。它会关闭第一个 MCP 会话，换用只读会话取回结果。最后应看到 **`2 verified results, 0 model calls.`** 两个 Worker 都使用宿主机的操作系统，原有工作空间不受影响。

## 接入自己的 Agent

Sundancer 内置了 [Codex 和 Claude Code 共用的 Skill 与 MCP 接入功能](docs/mcp.md#codex-and-claude-code)。Skill 自带 CPU 和 GPU 基准测试。运行 `sundancer setup codex` 或 `sundancer setup claude` 预览用户级配置，核对后加上 `--apply` 安装。也可以在终端的 `/setup` 中选中已安装的 Agent，按 **I** 预览全部工具或按 **O** 预览只读模式，确认后按 **Y**。

要让自己的 Agent 使用这项检查，先阅读 [check.sh](examples/check.sh) 和 [squares.sh](examples/squares.sh)。在仓库根目录固定这两个文件，再打开终端界面。

```sh
sundancer snapshot create --name review --file check.sh=examples/check.sh --file candidate.sh=examples/squares.sh
sundancer
```

逐条输入以下命令。查看授权详情，确认后按 **Y**。

```text
/node
/grant ci @local --id syntax --snapshot review --run check.sh --interpreter /bin/sh --output check.txt --timeout 15 --max-runs 3
/mcp
```

新开会话，在 Codex 里输入 `$sundancer`，在 Claude Code 里输入 `/sundancer`。也可以按 `/mcp` 显示的程序路径和工作空间[手动配置客户端](docs/mcp.md#connect-a-client)。以下请求需要开启全部工具。

> 查看 @local 上我能运行的程序。使用 ci 下的 syntax 授权，启动名为 smoke 的任务。结束后读取 check.txt，告诉我退出码和检查结果。

在终端界面输入 `/task @local ci syntax smoke`，确认后用 `/tasks @local ci smoke` 查看同一项任务。整个操作不需要模型。重复提交完全相同的请求不会多扣次数。

> [!IMPORTANT]
> 配对本身不授予执行权限。原生程序使用执行端账户的磁盘和网络权限。批准前请检查源码、参数与输出范围。只读客户端也可能收到私密数据。详见[权限说明](docs/permissions.md)。

## 加入第二台设备

两端打开 [`/pair`](docs/tui.md#pair-devices)。在 Linux 上选择 Mac，按 **Enter**，核对双方完整 ID 后按 **Y**。在 Mac 上按 **R** 审阅，按 **Y** 批准。手动配对时按 **M**，再按 **C** 复制私密邀请。请勿把邀请发到聊天或公开问题中。

配对后按 **Enter** 查看设备，按 **N** 命名为 `arch`。用 `/device @arch` 查看硬件、负载、授权和最近任务。如果升级后后台仍运行旧版 Worker，在那台机器上执行 [`sundancer restart`](docs/tui.md#restart-a-worker)。

## 在对话中安排任务

1. 用 `/chat ci` 进入主对话。先在 **Chat** 里讨论，想看执行方案时按 **Shift+Tab** 切到 **Plan**。用 `@local @arch` 指定两台设备，或用 `@all` 选中本机和所有已配对设备。发送前核对实际接收方。
2. 用 `/model` 选择默认模型，也可以在当前消息中用 `@` 临时指定 Agent。**Enter** 使用当前模型，**→** 展开该 Agent 的模型列表。本机可选 [Codex、Claude Code、Gemini CLI 和 OpenCode](docs/pilot.md)。用 `/open PATH` 打开项目，确认允许模型接收相应文件片段后，再开启 [`/trust`](docs/permissions.md#project-trust-and-models)。
3. 用 `/request @arch` 提交脚本，工作站在 `/review` 中审阅授权。回到控制端，打开 `/plan` 核对并确认启动。[流水线](docs/pipelines.md#whole-graph-preflight)会提前检查所有阶段的授权需求。`needs` 只规定顺序，不自动传递文件。
4. 在 `/activity`、`/alerts` 和 `/results` 查看进度与结果。`/tracking` 可以在重启后继续跟踪原任务和待审批请求。收取产物时出现本地冲突，可以[从原任务补收](docs/workflow.md#collection-recovery)。用 `/diagnostics` 查看本地磁盘占用和恢复状态。

![主对话、任务结果与设备状态](docs/mission-1.5.svg)

*[终端测试](dev/v1/chat.py)运行真实脚本，使用固定模型回复。`/language` 可切换六种界面语言，`/theme` 提供 13 套主题。*

执行端可以为适用的脚本选择[原生运行、新建 Docker 容器、已有可信容器或实验性的 BoxLite 微虚拟机](docs/execution.md)。原生脚本拥有执行账户的权限。指定的容器或虚拟机不可用时，任务会停止。调度、等待和校验无需调用模型，外部 Agent 的模型用量由相应客户端管理。

## 项目 CI

在两台设备上使用同一版本的 [Sundancer 2.0](docs/distribution.md)，配对后将工作站命名为 `@arch`。在项目目录运行以下命令，分享之前先检查 `sundancer.json`。

```sh
sundancer init --on @local,@arch
sundancer ci --wait
sundancer ci status
```

在工作站运行 `sundancer ci pending`，用 `sundancer ci review ID` 查看申请，确认后执行 `sundancer ci approve ID`。代码没变且授权还有余额时，再次运行 `sundancer ci` 就能复测。[项目 CI](docs/projects.md) 支持 Cargo、Python、shell 和自定义命令。需要跨设备分阶段处理数据时，可以[传递指定的已核验文件](docs/pipeline-inputs.md)。

运行 `sundancer project open . --on @local,@arch` 就能把设备选择保存在本机。以后在主屏输入 `跑一下 CI` 即可检查当前版本，重复审查会复用已核验的文件。详见[项目设置](docs/projects.md#remember-a-checkout)和[中断恢复](docs/operations.md#after-an-interruption)。

## 复跑与核验

用 `/start @local` 试跑内置 CPU 示例。读完源码、批准授权并单独确认启动后，在 `/report` 检查 **6 / 6 verified**。[参数扫描](docs/experiments.md)还支持离线队列、复测和保存工作流。

在[中断恢复测试](docs/acceptance.md#cross-system-laboratory)中，Mac 和 Linux 容器在控制器停止后完成了 100 个样本。恢复控制器后，系统选出两组输入，再完成 12 次测量。可查看[验收范围](docs/acceptance.md#15-development-verification)和[基准方法](docs/benchmarks.md)，结合自己的硬件判断。

可以用[实机记录](docs/daily.md#field-procedure)追踪已校验的结果，以及手动重连、重新授权和重跑的次数。[1.5 可靠性策略](docs/roadmap.md)说明了如何用这些记录判断改进是否有效。

## 性能实测

每个版本各跑 140 次计时测试。交付同样的 880 个核验结果，调度器候选版本（SHA-256 前缀 `e6ccbbefcecb`）累计用时 **83.6 秒**，1.4 版用时 **281.8 秒**。七项负载覆盖 MCP、对话编排、两种流水线声明顺序和三种矩阵运行方式。执行端都在同一台 Mac 上，通过本机接口或回环网络通信。对话采用固定模型回复，成本按执行次数、执行时间和 token 示例单价估算。

以 1.5 版为 100，七项默认负载的综合 ROI 为 **100.33**，整体持平。四个执行端共享三个并发槽时，收益更明显。有历史耗时数据并启用 `--roi=10` 后，调度器让一个短任务和两个长任务同时启动。中位耗时从 1,228 毫秒降到 931 毫秒，**缩短 24%**，成本基本不变。两版各测 20 轮，每轮 7 个结果全部通过核验。计入校准开销后，ROI 为 103.24。

[实测报告与原始数据](docs/benchmark-validation.md) · [复测方法](docs/benchmarks.md) · [调度原理](docs/scheduler.md)

## 项目资源

CLI 和运行时使用四个独立的 Rust 库。每个仓库都提供可运行的示例，并在 macOS 和 Linux 上单独测试。

| 库 | 用途 |
| --- | --- |
| [Beacon](https://github.com/aeilot/sundancer-beacon) | 管理设备身份、配对审批和 QUIC 直连 |
| [Strata](https://github.com/aeilot/sundancer-strata) | 按内容寻址存储文件，生成经过校验的工作副本 |
| [Pilot](https://github.com/aeilot/sundancer-pilot) | 调用编码 Agent 的 CLI，解析事件并记录用量 |
| [Ignition](https://github.com/aeilot/sundancer-ignition) | 持久化本地任务、监督进程和控制日志大小 |

- [文档索引](docs/README.md) · [架构](docs/architecture.md) · [故障排查](docs/troubleshooting.md)
- [安装和升级](docs/distribution.md) · [变更记录](CHANGELOG.md) · [获取帮助](SUPPORT.md)
- [参与贡献](CONTRIBUTING.md) · [行为准则](CODE_OF_CONDUCT.md) · [私密报告漏洞](SECURITY.md)

Sundancer 采用 [MIT 许可证](LICENSE)。
