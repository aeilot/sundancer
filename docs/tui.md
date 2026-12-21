# 终端交互

运行 `sundancer` 打开真实工作空间。终端与 MCP 客户端可以使用相同的 `SUNDANCER_HOME`，共享设备身份、授权和任务记录。`/task` 用于运行一个程序，`/run` 用于批量实验。两条命令都无需模型。输入普通文字则先确认是否调用 Pilot 生成计划。

## 让 Agent 和操作者查看同一任务

`/mcp` 显示接入所需的二进制路径、参数和工作空间。想先看已有任务时，可以指定 `mcp --read-only`。完整步骤见 [MCP 指南](mcp.zh-CN.md)。

| 输入 | 作用 |
| --- | --- |
| `/grants` | 读取设备允许当前控制端使用的 Mission、程序和参数 |
| `/task @arch ci syntax smoke` | 查看并确认在 `@arch` 上，以 `ci` 下的 `syntax` 授权运行 `smoke`。需要位置参数时按顺序追加 |
| `/tasks @arch` | 查看自己在该设备上仍有权限访问的单任务。只输入 `/tasks` 查看本机 |
| `/tasks @arch ci smoke` | 检查任务状态、应用进度、退出码和结果清单。使用 `task fetch` 下载完整结果 |
| `/cancel @arch ci smoke` | 查看并确认停止请求。取消后再次检查任务状态 |

按 **Esc** 退出预览不会提交。按 **Y** 提交前核对完整设备 ID、脚本摘要、参数和输出范围。原请求可重复提交，已有任务不会重复扣次。任务与矩阵运行分别用 `/tasks` 和 `/runs` 查看。

## 实验视图

![两个 Linux 容器各完成六个样本后的终端](live.png)

上图来自[首次启动验收](../dev/m6/first_run.py)的第一轮实验。两个临时 Worker 通过隔离网络通信，输入框里是尚未提交的分析草稿。终端主题决定实际背景色。

## 首次连接设备

1. 在两台设备上分别启动 `sundancer`。在准备发起实验的一端输入 `/pair`。首次配对会按需启动本机 Worker。单独启动 Worker 可用 `/node`。
2. 在配对窗口按 **C** 复制。看到 `Copied to clipboard` 后，通过可信渠道把邀请发给另一端。对方可以直接粘贴，也可输入 `/join 邀请`。输入框隐藏邀请内容。核对拥有者的完整设备 ID 后按 Y。邀请有效期五分钟，只能使用一次。
3. 收到请求后，拥有者在配对窗口按 **R** 查看。若有多条请求，用 **↑↓** 选择，按 **Enter** 打开详情。也可以随时从 `/fleet` 进入。对照另一端核对完整设备 ID，按 **Y** 批准或 **N** 拒绝。批准后还要等对端完成握手，`/fleet` 会自动更新为已配对。
4. 用 `/name @设备前缀 arch` 设定仅本机可见的昵称。`@local` 始终指向本机。配对不会授予执行权。在执行设备上用 `/grant` 或 `sundancer grant add` 授权脚本，在控制端用 `/grants` 查看可用程序。固定端口和 Tailscale 地址见[实机步骤](acceptance.md#mac-与-arch-双机复验)。

复制使用 macOS 的 `pbcopy`、Wayland 的 `wl-copy` 或 X11 的 `xclip`、`xsel`。剪贴板不可用时，可以直接选中从 `sd1.` 开始的无边框邀请，或按 **C** 重试。**Ctrl+C** 仍用于退出。

等待批准时，加入端会显示剩余秒数。按 **Esc** 可停止本机轮询。拥有者仍可能看到待处理请求，直到拒绝、批准或过期。拥有者也可以用 `/approve 前八位` 或 `/reject 前八位` 处理，前缀有歧义时请多输入几位。

在已有 Tailscale 网络或禁用组播的 LAN 上，先输入 `/join --via 主机:端口` 并粘贴邀请。输入框保留可编辑的地址，隐藏邀请内容。确认页显示目标地址和两端身份。加入设备组后，若已有地址失效，可在控制端使用 `/route @arch 主机:端口` 更新。核验身份成功后缓存新地址。终端启动的实验在下次重连时读取该地址，不需要重复配对。

## 第一次实验

只试本机时先用 `/node`，再用 `/start @local`。已配对两台设备时，控制端输入 `/doctor` 检查连通性和解释器，输入 `/start` 比较两端。设备更多时写明 `/start @local @arch`。程序内置脚本，无需复制文件或登录模型。

1. 发起端核对目标、参数、次数和源码，用方向键或 Page Down 滚到末尾再按 Y。包含本机时，这一步也批准本机执行。远端只收到待审请求。
2. 另一端用 `/review` 查看唯一的待审请求。多个请求先用 `/inbox`，再选 `/review ID`。可追加 `--interpreter /absolute/path` 和 `--pool gpu`。按 Esc 只关闭预览，用 `/decline ID` 明确拒绝。
3. 通过后发起端还会展示完整计划。按 Y 启动，Esc 取消。等待时可按 Esc 停止查询。重开后用 `/sent` 和 `/launch ID` 找回同一份请求。已提交的运行用 `/watch ID` 或 `/resume ID`。
4. 看到 `All samples received` 后，各端可在控制器断开时继续执行。控制器恢复后收取结果。首次比较共 12 个样本，每端有一次复跑额度。用 `/report`、`/save quick` 和 `/run quick --offline` 核验和复用。

## 从目标生成脚本

输入 `/design @codex @local @arch @mission-math 分别计算 2 和 3 的平方，各重复两次，写入 value.txt`。本机 CLI 收到目标和选定设备的能力摘要，返回源码、位置参数、重复数和文件名。设备及授权范围由程序和用户决定。未指定设备时只选本机。授权与启动仍按上面的步骤分别确认。

已有文件时可用 `/send score @local @arch mib=1..10 x5 --script examples/throughput.sh --output benchmark.json --timeout 30 --top 2 --retest 3`。这会预算 100 个首轮样本和 12 个复测样本。`--copies 2` 允许按相同额度再跑一次。省略时只为一轮完整实验申请次数。已有草稿时可用 `/send squares @local @arch n=1..3 --draft ID`。

用 `/draft sh @claude 读取正整数 n，把平方写入 value.txt` 或 `/draft python @codex 生成实验数据` 申请一次本机模型调用。确认页列出候选 CLI，Esc 取消不消耗额度。选择一个 CLI 可限制为最多一次启动。使用 Auto 时允许在失败后换用另一个本机 CLI。模型只收到目标和脚本格式要求。返回的文件没有执行权限。

`/drafts` 列出近期文件。`/drafts ID` 重新查看内容，不调用模型。若内容变化，界面要求检查磁盘上的实际文件。

查看源文件，确认代码、参数和输出后，再用 `/grant squares @local --draft DRAFT_ID --interpreter /bin/sh --arg 1..5 --output value.txt --max-runs 10 --timeout 30`。请将 `DRAFT_ID` 替换为页面上的 `d-` 开头的标识。运行 `/run squares n=1..5 @local --expect value.txt`，输入 `/save five` 后用 `/run five` 重复一次。两次共十个样本，生成后的授权、运行和复跑不调用模型。其他设备需[单独获取并核准文件](../crates/strata/README.md#share-with-another-device)。

## 在终端批准脚本

执行端先给控制设备起本机昵称 `mac`。控制端同时参与计算时，在控制端用 `@local` 代替 `@mac`。以下命令需要先在本机准备并审阅 `bench.sh`。

```text
/grant compare @mac --id cpu --script bench.sh --interpreter /bin/sh --arg 1..10 --output benchmark.json --max-runs 50 --timeout 60
```

计划中核对完整调用方 ID、脚本摘要、解释器、参数范围、期限、次数与回传文件。按 Esc 取消，不复制文件、不创建授权。按 Y 批准时重新核对成员版本和脚本摘要。路径包含空格时可以加引号，不展开 shell 变量。`/grants here` 显示本机发出的授权，`/revoke cpu` 经确认后拒绝后续提交及下载，不会终止已经开始的进程。

## 运行和复用

```text
/run ffn batch=1..10 x5 @local @arch --each --expect benchmark.json --id trial
```

计划页列出设备、参数、脚本摘要、授权剩余次数、过期时间、执行上限、传输文件和结果目录。原生进程继承本机账户权限。核对后按 Y 启动，Esc 取消。设备比较模式在每台机器上完整运行矩阵，分摊模式则省略 `--each`。任务在独立控制器中运行，退出后重新打开仍可查看。

| 输入 | 行为 |
| --- | --- |
| `/runs`、`/watch trial` | 列出运行记录，切换到指定运行 |
| `@mission-ffn` 或 `/watch @mission-ffn` | 聚焦该 Mission 最新的一次运行 |
| `/jobs` | 查看本机作业与运行状态 |
| `/pause`、`/resume` | 暂停新分派、恢复或重启已停止的控制器。已运行的进程保持原状 |
| `/report` | 根据收据重新核验文件，查看完整组的相对吞吐量、均值和缺口 |
| `/save quick`、`/workflows` | 保存当前矩阵、列出本机模板 |
| `/run quick x2 --grant gpu-v2` | 覆盖本次重复次数并选择各执行端已有的新授权，保留模板 |
| `/agents` | 选择 Auto、Codex 或 Claude Code。默认仅考虑本机 CLI |
| `/usage`、`/refresh` | 查看已记录的 Token 与额度，显式读取 Codex 的最新窗口 |
| `@codex @arch/claude @mission-ffn 比较两个批次并收集 benchmark.json` | 根据额度从候选中选择规划者。异机规划需要 `agent allow --scope plan`，返回矩阵后再次确认 |
| `/analyze @codex @arch/claude 比较各组吞吐量` | 先确认调用范围。跨设备分析需单独颁发 `agent allow` 授权 |
| `/help`、`/quit` | 快捷帮助、离开终端 |

同一个终端可以切换 Mission。暂停、查看和恢复作用于当前运行，或命令中显式给出的运行 ID。普通目标优先使用已授权的程序目录。没有匹配的授权且只选择了本机 Agent 时，程序可以提议新脚本。异机规划使用一个 Mission 的程序目录。详见 [Pilot](pilot.md)。

## 接着上次的实验

重开终端会恢复选中的运行和本机 Agent 偏好。`/status` 和「现在跑到哪了？」直接读取进度。`/history` 或 `/history @mission-math` 列出近期决策与笔记。`/note 内容` 只写入本机。`/analyze` 分析本次结果，`/followup @arch/claude 上一轮的结论还能成立吗？` 另附当前运行最近一次成功分析或设计的问题和摘要，每段最多 1000 个字符。确认前请检查摘录是否含有敏感信息。远端仍需独立的分析授权。凭据、原生会话和私人笔记不会随交接传输。

## 键盘与布局

- Tab 展开或收起 Mission Control。宽屏并排显示设备、实验和用量，窄屏切换整页，保留草稿。
- 在空输入框键入 `/` 或按 Ctrl+K 打开命令。输入 `@` 检索设备、Agent 和 Mission。两个菜单均贴着输入框向上展开。方向键选择，Tab 补全，Esc 关闭。输入 `/start @local` 等完整命令后，按一次 Enter 即可提交。只输入了 `@loc` 时，Enter 会先补全设备名。
- 候选随命令和参数位置变化。`/start @` 和 `/doctor @` 只列设备，`/watch @` 只列实验。设备为蓝色，Agent 为绿色，Mission 为橙色。引用末尾按退格可整段删除。
- **← →** 移动光标，**Home** 和 **End** 跳到行首和行尾，**Delete** 删除右侧字符。Ctrl+U 清空输入或命令筛选。命令报错后，若底栏提示 `↑ Edit failed command`，可在空输入框按 **↑** 找回原文。仅在当前会话内保存最近一条可恢复的失败命令，邀请、私人笔记和模型提示不进入记录。
- 一次粘贴一条命令。换行和制表符会分隔参数，折行的邀请仍按完整邀请码处理。粘贴不会自动提交或确认。
- 看到 `Read to end` 时，用 **↓**、**Page Down** 或 **End** 滚到末尾再确认。窗口小于 40 列或 14 行时只显示尺寸提示，隐藏的操作和粘贴暂时停用，仍可用 Ctrl+C 退出。
- Ctrl+C 第一次仅提示，两秒内再按一次退出。其他按键取消提示。`/quit` 直接退出。已提交的执行不依赖终端继续打开。

## 原型预览

以下历史预览使用 `sundancer --demo` 的模拟数据。演示中的命令和状态仅用于试用交互。默认入口的真实功能见上文。

![默认对话](conversation.png)

![输入框上方的命令列表](commands.png)

![设备、Agent 与 Mission 补全](mentions.png)

![展开的 Mission Control](control.png)
