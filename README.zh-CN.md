<p align="center">
  <img src="docs/brand/sundancer.svg" width="100%" alt="Sundancer">
</p>

<p align="center">
  <strong>Distributed Agent Harness · 让一个 Agent 调用你自己的多台设备。</strong>
</p>

<p align="center">
  <a href="#快速开始">快速开始</a> ·
  <a href="docs/mcp.zh-CN.md">MCP 工具</a> ·
  <a href="docs/README.md#中文文档">中文文档</a> ·
  <a href="CONTRIBUTING.md">参与贡献</a> ·
  <a href="README.md">English</a>
</p>

告诉一个 Agent，在 Mac 和 Linux 工作站上分别运行一次已授权的检查。Sundancer 负责分派任务、按执行端记录的 SHA-256 摘要校验文件。关闭终端后，仍能找回每份结果。

**[1.4 新功能](https://github.com/aeilot/sundancer/releases/tag/v1.4.0)** · 用 `/chat bench` 打开[一个 Mission 的主对话](docs/pipelines.zh-CN.md)，在同一段对话里说出跨设备目标、审阅计划、查看分支结果和追问。也可以直接运行[三阶段示例](examples/pipeline.json)，全程不调用模型。

Sundancer 通过模型上下文协议（MCP）接入你正在使用的 Agent。你也可以从终端界面或命令行操作同一批任务。每台设备运行同一个 Rust 程序，通过私网直连。允许谁运行哪些程序、传入哪些参数、读取哪些文件，都由执行端单独决定。

| 想做的事 | 使用的工具 |
| --- | --- |
| 选择执行设备 | `list_devices` 查看已配对的身份，`list_programs` 查询平台、已授权程序和剩余次数。 |
| 后台运行一项任务 | `start_task` 接受授权 ID 和位置参数。用相同的任务 ID 和输入重试会返回原记录。 |
| 关闭会话后继续查看 | `list_tasks` 和 `task_status` 找回进度、退出状态和输出清单。`cancel_task` 请求停止任务。 |
| 查看文件 | `list_files` 和 `read_file` 读取明确分享的快照。`read_result` 取回校验过的任务输出。 |
| 批量比较参数 | [实验矩阵和工作流](docs/workflow.md)支持重复采样、重试、离线队列和报告。 |

## 快速开始

每台设备都要安装 Sundancer。任选一种方式即可。

| 安装方式 | 命令 | 适用环境 |
| --- | --- | --- |
| [npm](https://www.npmjs.com/package/sundancer) | `npm install -g sundancer` | 提供 Apple Silicon Mac、Linux x86-64 和 ARM64 的预编译版 |
| [Cargo](https://crates.io/crates/sundancer-cli) | `cargo install --locked sundancer-cli` | 在 macOS 或 Linux 上用稳定版 Rust 和 C 工具链从源码构建 |

习惯用 [Homebrew](https://github.com/aeilot/homebrew-tap) 或 [uv](https://pypi.org/project/sundancer/) 的话，运行 `brew install aeilot/tap/sundancer` 或 `uv tool install sundancer`。[GitHub Releases](https://github.com/aeilot/sundancer/releases/tag/v1.4.0) 也提供独立压缩包和 [Linux 安装包](docs/distribution.md#linux-packages)。

先用 `sundancer --version` 核对版本，再运行 `sundancer` 打开终端。试跑本机 CPU 实验时，依次输入 `/node` 和 `/start @local`。要连接另一台设备，输入 `/pair`。两项操作都无需模型账号。

输入 [`/setup`](docs/tui.md#设置本机-agent) 检查本机 Codex 和 Claude Code 的安装与登录状态。安装和登录分开确认，完成后可以选择默认 Agent。启动时只查找可执行文件。

### 在一台机器上试用两个 Worker

[示例客户端](examples/agent.py)使用刚装好的 Sundancer 和 Python 3.9 及以上版本的标准库。下载仓库是为了获取示例脚本，无需重新编译。

```sh
git clone --depth 1 --branch v1.4.0 https://github.com/aeilot/sundancer.git
cd sundancer
python3 -B examples/agent.py "$(command -v sundancer)"
```

示例在本机回环网络上配对两个临时 Worker，读取共享脚本，让两端分别运行一次 [Shell 语法检查](examples/check.sh)。它会关闭第一个 MCP 会话，换用只读会话取回结果。最后应看到 **`2 verified results, 0 model calls.`** 两个 Worker 都使用宿主机的操作系统，原有工作空间不受影响。

## 接入自己的 Agent

Sundancer 内置了 [Codex 和 Claude Code 共用的 Skill 与 MCP 接入功能](docs/mcp.zh-CN.md#接入-codex-和-claude-code)。Skill 自带 CPU 和 GPU 基准测试。运行 `sundancer setup codex` 或 `sundancer setup claude` 预览用户级配置，核对后加上 `--apply` 安装。也可以在终端的 `/setup` 中选中已安装的 Agent，按 **I** 预览全部工具或按 **O** 预览只读模式，确认后按 **Y**。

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

新开会话，在 Codex 里输入 `$sundancer`，在 Claude Code 里输入 `/sundancer`。也可以按 `/mcp` 显示的程序路径和工作空间[手动配置客户端](docs/mcp.zh-CN.md#连接客户端)。以下请求需要开启全部工具。

> 查看 @local 上我能运行的程序。使用 ci 下的 syntax 授权，启动名为 smoke 的任务。结束后读取 check.txt，告诉我退出码和检查结果。

在终端界面输入 `/task @local ci syntax smoke`，确认后用 `/tasks @local ci smoke` 查看同一项任务。整个操作不需要模型。重复提交完全相同的请求不会多扣次数。

> [!IMPORTANT]
> 配对本身不授予执行权限。原生程序使用执行端账户的磁盘和网络权限。批准前请检查源码、参数与输出范围。只读客户端也可能收到私密数据。详见[权限说明](docs/permissions.md)。

## 加入第二台设备

两端都打开 [`/pair`](docs/tui.md#首次连接设备)。在 Linux 上选择 Mac，按 **Enter**，核对双方完整 ID 后按 **Y**。在 Mac 上按 **R** 审阅，按 **Y** 批准。也可以在 Mac 上按 **C** 复制私密邀请，适用于 1.3 或组播不可用的网络。

配对完成后按 **Enter** 检查工作站，按 **N** 命名为 `arch`。以后用 `/device @arch` 查看硬件、负载、授权和最近任务。升级后若后台仍在运行旧版本，请在对应设备上用 `sundancer restart` [重启工作节点](docs/tui.md#重启工作节点)。在工作站上可以分别[授权程序和分享文件](docs/mcp.zh-CN.md#使用第二台设备)。控制端用 `/tasks @arch` 查看自己提交的单任务。

## 在同一段对话里分派任务

用 `/request @arch` 提交脚本和单次运行申请。对方在 `/review` 审阅并批准后，你再在控制端核对计划、确认执行。完成授权后，可以试试[双机演练](docs/pipelines.zh-CN.md#只和一个-agent-对话)。每份计划会列出设备、预算和依赖。用 `/activity` 查看计划、单任务和矩阵，用 `/pipeline ID` 查看各分支。也可以[单独授权分析 Agent](docs/pipelines.zh-CN.md#交给另一台设备上的-agent-分析)读取已核验的测量结果。模型回答不能创建授权。

重新打开终端会回到上次的项目对话。用 `/alerts` 查看各项目待审批的申请和结果，`/results` 预览已校验的文件，`/language zh` 切换到简体中文。详见[终端操作指南](docs/tui.md)。

## 批量实验与按需推理

输入 `/node` 和 `/start @local` 即可试用内置 CPU 实验。读完脚本、批准授权，再确认 6 个样本的计划。完成后输入 `/report`，预期显示 **6 / 6 verified**。还可以[比较两台设备](docs/v1.md#先跑一次)，或[选出表现最好的参数再次测量](docs/workflow.md#从实测结果选优复测)。

![两个执行端各完成 56 个样本，包含第二阶段复测](docs/v1-terminal.svg)

*在这次[恢复测试](dev/v1/portable.py)中，Mac 与 Linux 容器在控制器停止期间完成了 100 个样本。控制器重启后选出两组输入，追加了 12 个样本。*

调度、等待和结果校验都不会调用模型。MCP 客户端自行管理它的模型用量。你还可以让 [Pilot](docs/pilot.md) 在确认后调用已安装的 Codex 或 Claude Code CLI 起草脚本、规划实验或分析结果。

[主屏保留 Agent 回答，侧栏跟踪设备与任务](docs/tui.md#对话与任务)。用 `/chats` 切换主对话，`/runs` 找回实验记录。输入 `/theme` 预览 [13 套终端主题](docs/tui.md#主题与可读性)，按 **Enter** 临时应用，按 **S** 保存默认主题。

## 项目资源

- [文档索引](docs/README.md#中文文档) · [架构](docs/architecture.md) · [故障排查](docs/troubleshooting.md)
- [安装和升级](docs/distribution.md) · [变更记录](CHANGELOG.md) · [获取帮助](SUPPORT.md)
- [参与贡献](CONTRIBUTING.md) · [行为准则](CODE_OF_CONDUCT.md) · [私密报告漏洞](SECURITY.md)

Sundancer 采用 [MIT 许可证](LICENSE)。
