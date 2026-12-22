# 终端交互

运行 `sundancer` 打开真实工作空间。终端与 MCP 客户端可以使用相同的 `SUNDANCER_HOME`，共享设备身份、授权和任务记录。`/task` 用于运行一个程序，`/run` 用于批量实验。两条命令都无需模型。首次打开时输入模式为 `New plan`。如果上次选择了主对话，终端会回到那个项目。发送目标前会先确认是否调用 Pilot。

## 一个主 Agent 管理多台设备

在 `/agents` 选择本机主 Agent，输入 `/chat bench` 打开一个 Mission 的对话。先确认发送目标、设备和授权摘要及近期问答，再单独核对计划中的设备、参数和分析调用。按 **Esc** 可保留计划，`/plan` 重新打开，`/dismiss` 拒绝。主屏保留每轮问答、任务状态、测量值和分析结论。`/status` 查看进度无需调用模型。重启后自动回到上次打开的项目。用 `/chats` 查看各项目的对话轮数和待审批计划数，按 **Enter** 切换。`/chat off` 返回实验视图并取消本次项目的自动恢复。

`/activity [MISSION]` 浏览计划、单任务和矩阵。`/pipeline start FILE` 读取 JSON 并显示候选设备和总预算。`/pipeline ID` 查看分支，`/pipeline read ID STAGE NAME` 核验并读取小文件。`/pipeline resume ID` 和 `/pipeline cancel ID` 需要另行确认。见[双机演练](pipelines.zh-CN.md)。

## 语言和实时回答

输入 `/language` 打开选择器，或直接用 `/language zh`、`/language en` 和 `/language auto`。选择会保存在当前工作区。启动时环境变量 `SUNDANCER_LANG` 优先，自动模式按 `LC_ALL`、`LC_MESSAGES`、`LANG` 取第一个非空值。中文语言环境显示简体中文，其余显示英文。命令、参数、设备名、源码、模型回答和文件内容保留原文。CLI 的机器可读字段不变。

发出模型请求后，输入框上方会显示阶段和已用秒数。Claude 有可用的结构化增量时逐段显示，Codex 按 CLI 实际提供的消息更新。只有完整消息的客户端会先显示等待状态。草稿仅在当前界面临时展示，验证通过的最终回答才进入对话。工具事件和推理过程不会展示。可在等待时编辑下一条消息。

## 回到上次的工作

`/alerts` 汇总最近的流水线、矩阵和待审计划、脚本，并列出当前会话跟踪到的单任务结果。重新打开终端时会提示离开期间未读的本地记录。列表按未读优先显示，打开即标为已读，按 **Enter** 打开详情。直接提交的远端任务只在本次会话中跟踪，重启后可用 `/tasks @arch` 重新查询。

| 操作 | 入口 |
| --- | --- |
| 当前项目的最近结果 | `/results` |
| 指定流水线、实验矩阵、当前单任务 | `/results ID`、`/results run ID`、`/results task` |
| 从单任务或流水线详情选择文件 | **V** |
| 切换格式化视图和原文 | 文件预览中按 **V**，CSV、TSV 可按 **←→** 移动列 |
| 下载 | **D** 查看路径并确认，已有文件会保留 |
| 本机作业日志 | 用 `/jobs` 找到作业，再用 `/logs JOB` 或 `/logs JOB --stderr` 查看最后 32 KiB |

文本预览最多读取 128 KiB，表格显示前 200 条记录，原文显示前 1000 行并限制单行宽度。预览会核验文件大小和 SHA-256。大文件在下载时核验。默认保存到当前目录下的 `sundancer-摘要前12位/文件名`。可将 `SUNDANCER_DOWNLOADS` 设为绝对目录。检查文件和日志不会调用模型。可按[两台设备跑一次 CSV](acceptance.md#两台设备跑一次-csv)核对从申请到下载的完整流程。

## 设置本机 Agent

从 **v1.3.0** 开始，启动时欢迎页会显示是否在本机 `PATH` 中找到了 Codex 和 Claude Code。此时只查看可执行文件，不启动任何模型工具。配对、运行已授权的任务和读取结果都可以跳过设置。

1. 输入 `/setup`，或在 `/agents` 中按 **S**。Sundancer 会检查标准 CLI 的版本和登录状态，不发送测试问题，不显示邮箱或账号信息。
2. 用 **↑↓** 选择工具。缺少工具时，按 **Enter** 查看安装命令和可执行文件路径。Mac 优先使用 Homebrew，其他情况使用 npm 全局安装。两者都没有时，可按官方说明自行安装 [Codex](https://developers.openai.com/codex/cli/) 或 [Claude Code](https://code.claude.com/docs/en/setup)。
3. 读完预览后按 **Y** 执行，按 **Esc** 取消。安装和登录分开确认。登录时只在官方 CLI 或浏览器中操作。
4. 按 **R** 重新检查。选中已登录的工具，按 **Enter** 保存为默认 Agent。要恢复自动选择，在 `/agents` 选择 **Auto**。登录状态和剩余额度是两件事，额度记录在 `/usage` 中查看。

要在 Agent 里调用 Sundancer，等 `/setup` 检查完成，选中已安装的标准 CLI，按 **I** 预览全部 MCP 工具，或按 **O** 预览只读模式。检查程序路径、工作空间和 Skill 目录后，按 **Y** 注册用户级 MCP 服务并安装内置 Skill，按 **Esc** 取消。新开会话后，在 Codex 输入 `$sundancer`，在 Claude Code 输入 `/sundancer`。按 **U** 审阅移除操作。配置位置、模式切换和移除方法见[接入指南](mcp.zh-CN.md#接入-codex-和-claude-code)。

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

输入 `/theme`，用 **↑↓** 浏览 13 套主题。预览用示例消息展示提问、回答、授权提醒和任务状态，不会发起模型或设备请求。按 **Enter** 只在本次会话使用，按 **S** 保存为本机工作空间默认值，按 **Esc** 恢复原配色。切换时保留当前的任务和对话。

![在真实终端预览 Catppuccin Mocha，左侧列出主题和色样，右侧展示对话、权限提醒和输入框](themes.png)

| 外观 | 可用于 `/theme 名称` 的短名 |
| --- | --- |
| 原有主题 | `dark`、`light`、`mono` |
| 高对比纯黑底 | `midnight` |
| 冷色深底 | `nord`、`tokyo-night`、`mocha`、`dracula` |
| 暖色与绿色深底 | `gruvbox`、`forest` |
| 浅底 | `latte`、`solarized-light`、`rose-pine-dawn` |

`/theme mocha` 临时应用 Catppuccin Mocha。用 `/theme save` 记住当前主题，或用 `/theme save nord` 直接应用并保存 Nord。`/theme reset` 清除工作空间偏好，重新按启动规则选择。

启动时优先使用有效的 `SUNDANCER_THEME`。未显式指定时，非空的 `NO_COLOR` 或 `TERM=dumb` 会启用单色。随后依次考虑工作空间的 `terminal-theme` 文件和 `COLORFGBG` 的浅色背景提示。没有提示时使用深色。真彩色和 xterm 256 色分别配色。单色模式保留文字、焦点箭头和反显。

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

打开 `/pair` 时，终端自动查找附近设备。发现列表过滤本机身份和本机网卡地址。同一台机器上的多个工作空间可以通过手动邀请连接。`/fleet` 显示已有成员和手动邀请请求。可在 Shell 中单独执行[局域网检查](acceptance.md#配对前的局域网检查)。

1. 两端分别启动 `sundancer` 并输入 `/pair`，保持窗口打开。需要时会自动启动 Worker。单独启动可用 `/node`。
2. 在 Arch 上用 **↑↓** 选择作为拥有者的 Mac，按 **Enter**，对照两端完整 ID 后按 **Y**。在 Mac 上按 **R** 查看请求，核对两端 ID 后按 **Y** 批准或 **N** 拒绝。等待两边都显示配对完成。
3. 如果组播不可用，或对端显示 `Invitation only`，在拥有者一侧按 **M** 打开五分钟有效的一次性邀请，或按 **C** 创建并复制。通过可信渠道传递。加入方在空输入框粘贴后按 **Enter**，核对拥有者 ID 后按 **Y**。拥有者用 **R** 或 `/fleet` 审阅并确认。
4. 在两端打开 `/fleet`，找到标为 `paired` 的对端，记下 ID 前八位后按 **Esc**。下表中的 `PREFIX` 换成各自对端的 ID 前缀。前缀有歧义时多输入几位。昵称仅在本机生效，`@local` 始终指向本机。

| 在哪台设备输入 | 为对端命名 | 检查连接 |
| --- | --- | --- |
| Mac | `/name @PREFIX arch` | `/doctor @arch` |
| Arch | `/name @PREFIX mac` | `/doctor @mac` |

两端的 `Device check` 应显示对方的平台、版本和解释器。若出现 `unavailable`，先在对端执行 `/node`，再重试。配对不会授予执行权。在执行设备上用 `/grant` 或 `sundancer grant add` 授权脚本，在控制端用 `/grants` 查看可用程序。

复制使用 macOS 的 `pbcopy`、Wayland 的 `wl-copy` 或 X11 的 `xclip`、`xsel`。默认隐藏邀请串。剪贴板不可用时，按 **V** 显示纯文本，选中从 `sd1.` 开始的邀请，或按 **C** 重试。**V** 可以再次隐藏，复制成功也会自动隐藏。**Ctrl+C** 仍用于退出。

1.3 等旧版本会在打开 `/pair` 时直接显示全宽的邀请串。可以在旧版按 **C**，再到另一端粘贴。免传邀请需要两端的工作节点都支持 1.4。升级后请[检查并重启工作节点](#重启工作节点)。

配对成功后，在空白输入行按 **Enter** 打开新设备，按 **N** 设置本地昵称，按 **Esc** 可跳过。也可以用 `/device @arch` 或在 `/fleet` 按 **D** 查看系统版本、CPU、内存、GPU 厂商、负载、排队数和最近任务。远程分析只列出对当前项目和控制端已授权的 Agent。**R** 刷新，**G** 查看授权，**T** 查看任务，**A** 申请授权。离线时按 **F** 补全地址，再由 `/route` 验证对端身份。

等待批准时，加入端会显示剩余秒数。按 **Esc** 可停止本机轮询。拥有者仍可能看到待处理请求，直到拒绝、批准或过期。拥有者也可以用 `/approve 前八位` 或 `/reject 前八位` 处理，前缀有歧义时请多输入几位。

在已有 Tailscale 网络或禁用组播的 LAN 上，先输入 `/join --via 主机:端口` 并粘贴邀请。输入框保留可编辑的地址，隐藏邀请内容。确认页显示目标地址和两端身份。加入设备组后，若已有地址失效，可在控制端使用 `/route @arch 主机:端口` 更新。核验身份成功后缓存新地址。终端启动的实验在下次重连时读取该地址，不需要重复配对。

## 重启工作节点

请在要重启的设备上，用 **1.4** 和启动工作节点时的 `SUNDANCER_HOME` 运行以下命令。从压缩包解压后将 `sundancer` 换成 `./sundancer`。

```sh
sundancer node status
sundancer restart
```

第二条命令等价于 `sundancer node restart`。在终端界面用 `/restart`，核对工作区、作业和版本后确认。关闭界面不会关闭工作节点。

- 只重启本机由 Sundancer 托管的默认后台工作节点。没有工作节点时会启动默认服务，使用默认网络监听和局域网发现。
- 存在活动、排队任务或未完成的受托模型调用时会拒绝重启。请等待完成再试。
- 前台或自定义的 `node serve` 需要在原终端停止并按原参数启动。不要依靠作业名称猜测需要停止哪个进程。
- 重启会短暂断开连接，保留身份、配对、授权和已有结果。完成后用 `sundancer node status` 核对 `version`、`cli_version` 和 `nearby_pairing`。

## 申请一次脚本运行

1. 用 `/chat bench` 进入项目，再输入 `/request @arch`。也可在主 Agent 提示需要授权时按 **Enter**。Agent 只能建议一个已配对的在线设备，不能选择本机路径或批准请求。
2. 填入本地 `.sh` 或 `.py` 脚本路径、1 至 16 个预期输出文件名、可选参数和超时秒数。路径一栏直接填写，不加引号。输出名和参数按空格分隔，含空格的参数用引号包住。**Tab** 切换，**Ctrl+U** 清空当前字段。
3. 按 **Enter** 后核对目标、源码、参数和次数。读到末尾再按 **Y** 分享。远端在 `/review` 独立审阅并批准或拒绝。脚本以工作节点账户权限运行，没有操作系统沙箱。只批准可信代码。
4. 控制端等待批准，按 **Esc** 可停止检查。之后用 `/sent` 找到申请，输入 `/launch ID` 重新检查。审批通过后，控制端还需确认同一份脚本的单次计划。可按 **Esc** 保留方案，用 `/plan` 恢复。过程不需要模型调用。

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
| `/setup` | 检查本机 CLI，分别确认安装和登录。按 **I** 或 **O** 预览 MCP 与 Skill 接入 |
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
- 终端约每 12 秒检查一批已配对设备，每批最多 4 台。刚配对的设备可以按身份重新发现地址，后续优先使用已核验的地址。可达性变化和新增授权都会提示。用 `/doctor @arch` 排查连接。后台检查不启动脚本，不调用模型。
- 提醒按设备身份、Mission 和授权 ID 在当前会话内去重。改昵称、使用一次授权或恢复连接不会重播旧提示。重连后会补报新增且仍可用的授权。实际余量以 Worker 接收请求时的检查为准。

## 原型预览

以下历史预览使用 `sundancer --demo` 的模拟数据。演示中的命令和状态仅用于试用交互。默认入口的真实功能见上文。

![默认对话](conversation.png)

![输入框上方的命令列表](commands.png)

![设备、Agent 与 Mission 补全](mentions.png)

![展开的 Mission Control](control.png)
