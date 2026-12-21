# 终端交互

运行 `sundancer` 打开真实工作空间。终端与 MCP 客户端可以使用相同的 `SUNDANCER_HOME`，共享设备身份、授权和任务记录。`/task` 用于运行一个程序，`/run` 用于批量实验。两条命令都无需模型。默认输入模式为 `New plan`，发送目标前会先确认是否调用 Pilot。

## 设置本机 Agent（开发版）

此功能在 v1.2.0 标签之后加入。启动时，欢迎页会显示是否在本机 `PATH` 中找到了 Codex 和 Claude Code。此时只查看可执行文件，不启动任何模型工具。配对、运行已授权的任务和读取结果都可以跳过设置。

1. 输入 `/setup`，或在 `/agents` 中按 **S**。Sundancer 会检查标准 CLI 的版本和登录状态，不发送测试问题，不显示邮箱或账号信息。
2. 用 **↑↓** 选择工具。缺少工具时，按 **Enter** 查看安装命令和可执行文件路径。Mac 优先使用 Homebrew，其他情况使用 npm 全局安装。两者都没有时，可按官方说明自行安装 [Codex](https://developers.openai.com/codex/cli/) 或 [Claude Code](https://code.claude.com/docs/en/setup)。
3. 读完预览后按 **Y** 执行，按 **Esc** 取消。安装和登录分开确认。登录时只在官方 CLI 或浏览器中操作。
4. 按 **R** 重新检查。选中已登录的工具，按 **Enter** 保存为默认 Agent。要恢复自动选择，在 `/agents` 选择 **Auto**。登录状态和剩余额度是两件事，额度记录在 `/usage` 中查看。

如果安装后需要修改 `PATH`，请在新 Shell 中重新打开 Sundancer。设置了 `SUNDANCER_CODEX_BIN` 或 `SUNDANCER_CLAUDE_BIN` 时，Sundancer 只检查自定义程序是否存在，不调用它来检查登录，也不会替换它。

## 对话与任务

从 **v1.2.0** 开始，分析结果留在主屏。[从 v1.1 升级](distribution.md#upgrade-from-11)后，用原来的 `SUNDANCER_HOME` 启动 `sundancer`，即可回看旧回答。

![两台临时设备完成八个样本后，左侧保留问题、分析和建议，右侧显示设备、实验和 Agent 状态](chat.png)

截图由[终端验收](../dev/v1/terminal.py)生成。两个临时 Worker 真实执行了脚本，模型回复使用固定测试数据。另见[浅色主题](chat-light.png)。

- **查看回答**。用 `/runs` 找到有 `analysis` 标记的运行。按 **Enter** 切换，按 **H** 只读历史，保留当前运行。主屏按时间排列问答，长回答从最新一条的标题开始显示。用 **PgUp / PgDn** 翻页，空输入框下用 **Home / End** 跳到开头或末尾。
- **选择下一步**。空输入框按 **↓** 或 **Enter** 打开 `Actions`。用 **↑↓** 选择，**Enter** 打开，**Esc** 返回。随时可使用原来的斜杠命令。
- **查看状态**。终端宽度达到 100 列时，右侧默认显示 `Mission Control`。用 **Tab** 显示或隐藏。较窄时 **Tab** 在对话和状态之间切换，保留草稿。补全菜单打开时 **Tab** 仍用于补全。
- **跟踪单任务**。用 `/tasks @arch` 选择任务，按 **Enter** 查看详情。启动或打开任务后，侧栏跟踪本次会话最近查看的一项，显示状态、退出码和首个输出文件。看到 `last known` 表示自动刷新已中断，重新打开对应任务即可重查。单任务和实验分别显示。

输入框上方的 **›** 标出当前模式。选中实验后按 **Shift+Tab** 切换。切换只改变普通文字的用途，保留输入内容。

| 模式 | 按 Enter 后 |
| --- | --- |
| `New plan` | 预览一次规划请求。模型返回计划后需另行确认才会执行 |
| `Analyze results` | 相当于 `/analyze 问题`，预览谁能读取本次运行的结果 |
| `Follow up` | 相当于 `/followup 问题`，额外预览将附带的上次问题和摘要。有成功分析或设计时可用 |

回答返回时，若输入框空闲，界面切到 `Analyze results`。正在输入的草稿和已打开的确认页会保留。重开终端或切换运行后，默认恢复 `New plan`。用 `@codex` 等引用指定本次 Agent，发送前核对候选列表。查看状态、翻页、切换运行和回看回答均不调用模型。

## 主题与可读性

输入 `/theme`，用 **↑↓** 选择，按 **Enter** 应用。也可以直接输入 `/theme dark`、`/theme light` 或 `/theme mono`。更换主题保留当前运行与对话，只影响当前终端。想固定启动主题，可在启动前设置 `SUNDANCER_THEME=dark`、`light` 或 `mono`。

未指定主题时，非空的 `NO_COLOR` 或 `TERM=dumb` 会启用单色。终端用 `COLORFGBG` 提示浅色背景时优先使用浅色，其余情况默认深色。程序不会把探测回复混入键盘输入。仅声明 256 色能力的终端使用 xterm 扩展调色板。

### 为什么这样分区

| 界面选择 | 设计依据 |
| --- | --- |
| 自己的提问整段着色，Agent 回答放在连续的正文区，侧栏和输入区各自使用独立底色 | [Palmer，1992](https://doi.org/10.1016/0010-0285(92)90014-S) 的共同区域研究说明，同一区域内的元素更容易被看作一组。提问与编辑区的区分也参考了 [Codex CLI 的样式实现](https://github.com/openai/codex/blob/main/codex-rs/tui/src/style.rs)。 |
| 只有当前选中行和输入模式使用强对比高亮。授权风险另有明确的说明文字 | [Fisher 与 Tan，1989](https://pubmed.ncbi.nlm.nih.gov/2707816/) 发现高亮是否有助于搜索，取决于高亮方式、它指示目标的可靠程度及用户注意的顺序。 |
| 同时提供深浅主题，检查文字与底色之间的亮度差。单色仍可通过 **›**、反显和状态词识别焦点 | [Buchner 与 Baumgartner，2007](https://pubmed.ncbi.nlm.nih.gov/17510822/) 的校对实验发现，色相差异无法补偿亮度对比不足。我们借用 [WCAG 的普通文字对比度目标](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html) 检查内置配色，最低要求为 4.5∶1。终端自定义调色板可能改变实际显示效果。 |
| 当前任务和回答同时可见。授权提醒不打断输入，追问时先显示要分享的摘录 | [Amershi 等，CHI 2019](https://www.microsoft.com/en-us/research/publication/guidelines-for-human-ai-interaction/) 建议结合当前任务展示信息、支持用户方便地退出并利用近期交互。 |

这些研究为设计选择提供参考。具体颜色、布局和快捷键由本项目选定。[终端验收](acceptance.md#对话界面回归)检查可见性和交互行为，尚未衡量真实用户的阅读速度。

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

![Mac 和 Linux Worker 各完成 56 个样本，主屏显示 112/112，右侧显示本次运行和两台设备的进度](live.png)

这张图来自[跨系统恢复测试](../dev/v1/portable.py)。`@local` 是 Mac，`@arch` 是临时 Linux 容器。控制端中断后，两台设备各自跑完 50 个样本。恢复后，控制端选出两组参数，在每台设备上各复测三次。每台共完成 56 个样本，整个过程没有调用模型。

在 `PER DEVICE` 下核对分配给各设备的进度。用 `/report` 验证收集的文件，或用 `/analyze` 预览一次分析请求。

## 首次连接设备

v1.2.0 会自动查找局域网地址。要查看附近节点，可在 Shell 中执行[局域网检查](acceptance.md#配对前的局域网检查)。`/fleet` 显示成员和配对请求，首次入组仍需一次性邀请。

1. 在两台设备上分别启动 `sundancer`。在准备发起任务的一端输入 `/pair`。首次配对会按需启动本机 Worker。单独启动 Worker 可用 `/node`。
2. 在配对窗口按 **C** 复制。看到 `Copied to clipboard` 后，通过可信渠道把邀请发给另一端。对方在空输入框粘贴邀请，看到 `/join` 和遮罩后按 **Enter**。核对拥有者的完整设备 ID 后按 **Y**。邀请有效期五分钟，只能使用一次。
3. 收到请求后，拥有者在配对窗口按 **R** 查看。若有多条请求，用 **↑↓** 选择，按 **Enter** 打开详情。也可以随时从 `/fleet` 进入。对照另一端核对完整设备 ID，按 **Y** 批准或 **N** 拒绝。批准后还要等对端完成握手，`/fleet` 会自动更新为已配对。
4. 在两端打开 `/fleet`，找到标为 `paired` 的对端，记下 ID 前八位后按 **Esc**。下表中的 `PREFIX` 换成各自对端的 ID 前缀。前缀有歧义时多输入几位。昵称仅在本机生效，`@local` 始终指向本机。

| 在哪台设备输入 | 为对端命名 | 检查连接 |
| --- | --- | --- |
| Mac | `/name @PREFIX arch` | `/doctor @arch` |
| Arch | `/name @PREFIX mac` | `/doctor @mac` |

两端的 `Device check` 应显示对方的平台、版本和解释器。若出现 `unavailable`，先在对端执行 `/node`，再重试。配对不会授予执行权。在执行设备上用 `/grant` 或 `sundancer grant add` 授权脚本，在控制端用 `/grants` 查看可用程序。

复制使用 macOS 的 `pbcopy`、Wayland 的 `wl-copy` 或 X11 的 `xclip`、`xsel`。剪贴板不可用时，可以直接选中从 `sd1.` 开始的无边框邀请，或按 **C** 重试。**Ctrl+C** 仍用于退出。

等待批准时，加入端会显示剩余秒数。按 **Esc** 可停止本机轮询。拥有者仍可能看到待处理请求，直到拒绝、批准或过期。拥有者也可以用 `/approve 前八位` 或 `/reject 前八位` 处理，前缀有歧义时请多输入几位。

在已有 Tailscale 网络或禁用组播的 LAN 上，先输入 `/join --via 主机:端口` 并粘贴邀请。输入框保留可编辑的地址，隐藏邀请内容。确认页显示目标地址和两端身份。加入设备组后，若已有地址失效，可在控制端使用 `/route @arch 主机:端口` 更新。核验身份成功后缓存新地址。终端启动的实验在下次重连时读取该地址，不需要重复配对。

## 第一次实验

只试本机时先用 `/node`，再用 `/start @local`。已配对两台设备时，控制端输入 `/doctor` 检查连通性和解释器，输入 `/start` 比较两端。设备更多时写明 `/start @local @arch`。程序内置脚本，无需复制文件或登录模型。

1. 发起端核对目标、参数、次数和源码，用方向键或 Page Down 滚到末尾再按 Y。包含本机时，这一步也批准本机执行。远端只收到待审请求。
2. 另一端用 `/review` 查看唯一的待审请求。多个请求先用 `/inbox`，再选 `/review ID`。可追加 `--interpreter /absolute/path` 和 `--pool gpu`。按 Esc 只关闭预览，用 `/decline ID` 明确拒绝。
3. 通过后发起端还会展示完整计划。按 Y 启动，Esc 取消。等待时可按 Esc 停止查询。重开后用 `/sent` 和 `/launch ID` 找回同一份请求。已提交的运行用 `/watch ID` 或 `/resume ID`。
4. 看到 `All samples received` 后，各端可在控制器断开时继续执行。控制器恢复后收取结果。首次比较共 12 个样本，每端有一次复跑额度。用 `/report`、`/save quick` 和 `/run quick --offline` 核验和复用。

## 只让 Master agent 规划

本例用 Mac 上已登录的 Codex 规划，Arch 提供已授权的程序。Arch 只需保持 Worker 在线，无需登录 Codex。先按[配对步骤](#首次连接设备)设置昵称，再在 Mac 输入 `/grants`。如果已有 `@arch` 的 `lab / squares` 授权，直接记下剩余次数。

若尚未授权，在 Arch 的解压目录审阅 `examples/squares.sh`，再从该目录启动 Sundancer，输入下列命令。确认调用方是这台 Mac，参数仅允许 `odd`，授权有效期为一小时。批准后回到 Mac 用 `/grants` 核对。

```text
/grant lab @mac --id squares --script examples/squares.sh --interpreter /bin/sh --arg odd --output squares-odd.csv --max-runs 3 --timeout 15 --ttl 3600
```

在 Mac 输入 `/agents`，用 **↑↓** 选择默认规划者，按 **Enter** 保存。若只想指定本次调用，跳过这一步，在目标里写 `@codex` 即可。这里的 `@arch` 指定执行设备，`@mission-lab` 限定程序目录。

```text
@codex @arch @mission-lab 运行一次 squares，参数仅 odd，收集 squares-odd.csv。
```

| 确认页 | 只测试规划时的操作 |
| --- | --- |
| `Ask Pilot for a plan?` | 核对 `Eligible CLIs` 只有 `codex`。按 **Y** 将目标和授权程序摘要发给本机 Codex，可能消耗订阅额度。此处按 **Esc** 可在调用前退出。 |
| `Review plan` | 核对设备、`squares odd`、最多执行一次和回传文件 `squares-odd.csv`。按 **Esc** 取消计划。此页的 **Y** 会启动脚本。 |

在 Mac 用 `/usage` 核对新增的模型请求。取消计划后，`/runs` 应无新增实验，`/grants` 的剩余次数应保持不变。若看到 `unknown`，参见[如何判断额度状态](quota.md#如何判断额度状态)。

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
| `/setup`（开发版） | 检查本机 CLI，分别确认安装和登录 |
| `/agents` | 选择 Auto、Codex 或 Claude Code。默认仅考虑本机 CLI |
| `/usage`、`/refresh` | 查看已记录的 Token 与额度，显式读取 Codex 的最新窗口 |
| `@codex @arch/claude @mission-ffn 比较两个批次并收集 benchmark.json` | 根据额度从候选中选择规划者。异机规划需要 `agent allow --scope plan`，返回矩阵后再次确认 |
| `/analyze @codex @arch/claude 比较各组吞吐量` | 先确认调用范围。跨设备分析需单独颁发 `agent allow` 授权 |
| `/help`、`/quit` | 快捷帮助、离开终端 |

同一个终端可以切换 Mission。暂停、查看和恢复作用于当前运行，或命令中显式给出的运行 ID。普通目标优先使用已授权的程序目录。没有匹配的授权且只选择了本机 Agent 时，程序可以提议新脚本。异机规划使用一个 Mission 的程序目录。详见 [Pilot](pilot.md)。

## 接着上次的实验

重开终端会恢复选中的运行和本机 Agent 偏好。用 `/watch ID` 把已有回答带回主屏。`/status` 和「现在跑到哪了？」直接读取进度。`/history` 或 `/history @mission-math` 列出近期决策与笔记。`/note 内容` 只写入本机。`/analyze` 分析本次结果，`/followup @arch/claude 上一轮的结论还能成立吗？` 另附当前运行最近一次成功分析或设计的问题和摘要，每段最多 1000 个字符。确认前请检查摘录是否含有敏感信息。远端仍需独立的分析授权。凭据、原生会话和私人笔记不会随交接传输。

`/history ID` 按从新到旧的顺序展示最近 100 条记录，包含私人笔记和成功分析的完整结论、发现与建议。主屏仅展示当前运行最近 100 条 Agent 记录。在 Shell 中使用 `sundancer history ID` 读取原有摘要格式，加 `--full` 查看分析明细。将 `ID` 换成实际运行 ID。分享历史前先检查内容。

## 键盘与布局

- **Tab** 切换状态面板。**Shift+Tab** 切换当前实验的输入模式，见[对话与任务](#对话与任务)。
- 在空输入框键入 `/` 或按 Ctrl+K 打开命令。输入 `@` 检索设备、Agent 和 Mission。两个菜单均贴着输入框向上展开。方向键选择，Tab 补全，Esc 关闭。输入 `/start @local` 等完整命令后，按一次 Enter 即可提交。只输入了 `@loc` 时，Enter 会先补全设备名。
- 候选随命令和参数位置变化。`/start @` 和 `/doctor @` 只列设备，`/watch @` 只列实验。设备为蓝色，Agent 为绿色，Mission 为橙色。引用末尾按退格可整段删除。
- **← →** 移动光标，编辑时 **Home** 和 **End** 跳到行首和行尾，**Delete** 删除右侧字符。Ctrl+U 清空输入或命令筛选。命令报错后，若底栏提示 `↑ Edit failed command`，可在空输入框按 **↑** 找回原文。仅在当前会话内保存最近一条可恢复的失败命令，邀请、私人笔记和模型提示不进入记录。
- 一次粘贴一条命令。换行和制表符会分隔参数，折行的邀请仍按完整邀请码处理。粘贴不会自动提交或确认。
- 看到 `Read to end` 时，用 **↓**、**Page Down** 或 **End** 滚到末尾再确认。窗口小于 40 列或 14 行时只显示尺寸提示，隐藏的操作和粘贴暂时停用，仍可用 Ctrl+C 退出。
- Ctrl+C 第一次仅提示，两秒内再按一次退出。其他按键取消提示。`/quit` 直接退出。已提交的执行不依赖终端继续打开。

## 表格与权限高亮

`/grants`、`/runs` 和 `/tasks @设备` 都能用方向键选行。窄屏将每行的说明移到下一行。选中项带有 **›**，警告和状态保留文字标签。

1. 在控制端输入 `/grants`。例如 `@arch`、`lab / squares`、`3/3 attempts · 59m` 表示该授权允许 3 次尝试，还剩 3 次，约 59 分钟后到期。一次实验可能包含多次尝试。按 **Enter** 查看参数规则、输出、超时、摘要和完整设备 ID。
2. 按 **T** 填入可编辑的 `/task` 草稿。只有唯一取值的前置参数会自动填入，其他参数按提示补齐。按 **Enter** 重新核对当前授权，再按 **Y** 启动。授权耗尽或过期时，详情页保留 **L**，可尝试查询该设备和 Mission 下仍能访问的任务。
3. 在 Worker 上用 `/grants here` 核对剩余次数和期限。列表会标出已耗尽、已过期或已撤销的权限。按 **Enter** 看详情，**Esc** 回到原先选中的授权。批准脚本前检查调用方、解释器、参数、次数与输出范围。无沙箱、次数不限和允许回传全部合规文件等情况有醒目提示。长确认页须读到末尾。

### 主动提醒新授权

打开终端后，已配对设备首次成功返回的授权列表作为基准。之后出现新的可用授权时，主屏会出现类似提示。

```text
New grant   @arch   lab / squares   ·   3 attempts left  /grants
```

- 输入 `/grants` 或清空输入后按 **↓**，选择 `View new grants`。成功打开包含该授权的列表后，提示消失。多条新增授权合并显示。提示保留当前草稿和确认页。
- 终端约每 12 秒检查一批已配对设备，每批最多 4 台，仅使用已有地址，每台最多等待 5 秒。探测失败显示 `unreachable`，可用 `/doctor @arch` 排查。后台检查不扫描待配对设备、不启动脚本、不调用模型。
- 提醒按设备身份、Mission 和授权 ID 在当前会话内去重。改昵称、使用一次授权或恢复连接不会重播旧提示。重连后会补报新增且仍可用的授权。实际余量以 Worker 接收请求时的检查为准。

## 原型预览

以下历史预览使用 `sundancer --demo` 的模拟数据。演示中的命令和状态仅用于试用交互。默认入口的真实功能见上文。

![默认对话](conversation.png)

![输入框上方的命令列表](commands.png)

![设备、Agent 与 Mission 补全](mentions.png)

![展开的 Mission Control](control.png)
