# 分布式编程工作区

[English](coding-workspaces.md) · [项目配置](projects.md) · [委托审批](approvals.md) · [MCP 接口](mcp.md#coding-workspaces)

从 1.7.2 开始，主 Agent 可以让 Mac 和 Arch 在各自的项目副本里改代码、运行普通命令，也可以让每台设备各运行一个编程 Agent。主控收回变更，合并、复测，最后由你确认写回。中途退出不会把候选修改写进原仓库。

## 先在本机试一次

准备 Python 3.9 以上版本和 Git 2.29 以上版本。下面的示例使用临时示例目录，不需要模型或第二台机器。需要启动本机 worker 时，先在终端界面执行 `/node`。

```sh
mkdir sundancer-cow-demo
cd sundancer-cow-demo
mkdir tests
printf 'base\n' > tests/text
printf 'test "$(cat tests/text)" = edited\n' > tests/check.sh
sundancer init --file tests
sundancer cow run --git --on @local --edit tests/text -- python3 -c 'from pathlib import Path; Path("tests/text").write_text("edited\n")'
```

核对文件、目标和命令后按 **Y**。用返回的 `cw-…` 替换 `EDIT_ID`。运行完成时，原目录的 `tests/text` 仍然是 `base`。

```sh
sundancer cow status EDIT_ID
sundancer cow diff EDIT_ID
sundancer cow test EDIT_ID
sundancer cow status TEST_ID
sundancer cow apply EDIT_ID
cat tests/text
```

`test` 会返回新的 `TEST_ID`。等测试通过，再拿最初的 `EDIT_ID` 执行 `apply`。确认后文件才会变为 `edited`。终端界面输入 `/cow` 查看帮助，用 `/cow` 替代 `sundancer cow`。可从第一页按 **Y** 确认，也可按 **End** 直接到底。

## 选择谁来执行

| 方式 | 各设备做什么 | 何时选 |
| --- | --- | --- |
| 默认 `central` | 主 Agent 给出程序和参数，worker 在副本里执行。省略命令时可复用项目配置的 `test.command`。 | 只有主控调用模型，让其他设备负责编辑、编译和测试。 |
| `--mode agents` | 每台设备启动指定的 Agent，在副本中自行阅读、修改、调用工具和迭代。 | 多台机器需要独立判断，各自已有客户端和模型额度。 |

已有项目先执行一次 `sundancer init`，检查 `sundancer.json` 的 `files`、测试命令、结果文件和时间限制。以下两条命令任选一条。这里假设项目包含 `src/cache.py`、`tools/fix.py` 和必要的测试，另一台设备已配对并命名为 `@arch`。

```sh
sundancer cow run --on @local,@arch --git --edit src/cache.py -- python3 tools/fix.py
sundancer cow run --on @local,@arch --git --mode agents --agent codex --goal '修复缓存淘汰测试，在自己的副本里验证，不提交或推送。' --edit src/cache.py
```

`--` 后面按原样传程序和参数。每台设备收到同一条命令或目标。要给不同目标，见[分别指挥每台设备的 Agent](#分别指挥每台设备的-agent)。普通程序也可以根据 `SUNDANCER_COW_DEVICE` 分工。`SUNDANCER_COW_MODE` 是协作模式，`SUNDANCER_COW_EDIT` 是能回传的路径数组。额外的实验结果用 `--output metrics.json` 声明，写到 `SUNDANCER_OUTPUT_DIR` 下。使用 `--agent codex` 或 `--agent claude` 时，先在目标设备安装并登录客户端。目标从标准输入传入，每台设备都可能向模型服务商发送项目内容并消耗额度。

## 分别指挥每台设备的 Agent

每台设备可以有自己的客户端和目标。先把参与的设备都升级到 1.7.3，并在各自设备上登录客户端。

```sh
sundancer cow run --git --mode agents --on @local,@arch --edit policy.py \
  --assign '@local=codex:保留 FIFO 顺序，跑固定回放' \
  --assign '@arch=claude:优先选择新增冷专家最少的请求，跑相同回放'
```

第一个 `=` 和 `:` 之后的文字原样传入。目标较长时用 `--assignments 文件`，或用 `--assignments -` 从标准输入读取 JSON 数组。

```json
[{"on": "@local", "agent": "codex", "goal": "保留 FIFO 顺序"},
 {"on": "@arch", "agent": "claude", "goal": "减少冷专家换入"}]
```

预览会列出每个收件人、目标、对话和消息上限。每台设备的快照里只有自己的目标。想让两台同时运行，`sundancer.json` 的 `parallelism` 不能小于设备数。

Claude Code 可以直接运行一条命令，也就是 `sundancer.json` 里的 `test`，预览会完整显示它。其他命令仍按那台设备上 Claude Code 自己的设置处理。如果测试命令的参数里有空格、引号或通配符，就不会预先放行，请把它写进 `tests/check.sh` 这样的脚本。Codex 在它自己的工作区沙箱里运行命令。Agent 可以修改测试会执行的文件，所以这只是为了方便，不是安全边界。

Agent 工作时，可以只给其中一台追加要求。

```sh
sundancer cow tell EDIT_ID @arch '平分时保持原始顺序' --message-id arch-tie-1
sundancer cow status EDIT_ID
sundancer cow finish EDIT_ID @arch
```

| 消息状态 | 含义 |
| --- | --- |
| `queued` | 已存到 worker。Codex 会尽量并入当前轮，Claude Code 在下一步或下一轮处理。 |
| `sent`、`acknowledged` | 已交给客户端，随后由客户端确认收到。 |
| `completed` | 包含这条消息的那一轮已成功结束。 |
| `failed`、`needs_review` | 没有执行，或客户端中途退出、结果不明。Sundancer 不会自动重发。 |

`tell` 返回 `unconfirmed` 时，用同一个消息 ID 重试。worker 只保存一份，同一 ID 换了内容会被拒绝。每台设备最多接收 16 条，每条不超过 8 KiB。安静 10 秒后自动交回结果，也可以用 `finish` 提前收尾。追加消息不会延长原来的时限，也不能改变文件范围或启动别的设备。

继续下一轮前先处理冲突，再从已完成的工作区开始。每台设备会在合并后的新副本里接着自己的对话。

```sh
sundancer cow run --from EDIT_ID --mode agents --on @arch \
  --assign '@arch=claude:根据刚才的平分用例，再检查重复专家'
```

某一轮没选中的设备，之后仍能接上它自己的对话。每台设备要沿用原来的客户端，想重新开始就加 `--new-session @arch`。以下情况也需要它：worker 上的历史已丢失、设备重新配对过，或对话已在别的工作区里继续。一轮里有设备失败时，成功的那台也属于最后一种。`sundancer cow list` 列出当前项目的工作区。

在终端的[编程模式](tui.md#direct-coding-agents)里，可以直接用自然语言让 Master 完成这些操作。

## Git 怎么协调两台机器

1. 主控仅用批准的文件建立共同快照，包含这些文件还没提交的修改。启用 `--git` 后，从快照创建独立的根提交。工作仓库的历史、远端地址、钩子和 Git 配置留在原地。
2. 每台设备重建并核对根提交，在独立的 `worker` 分支上创建 Git worktree。Agent 可以运行 `git status`、`git diff`，通过 `SUNDANCER_COW_GIT_BASE` 读取基线。各设备的文件优先用 APFS 克隆或 Linux FICLONE，不支持时复制到独立文件，写入互不影响。
3. 任务结束时，Sundancer 只用声明的编辑路径生成一份提交。即使 Agent 暂存了别的文件，那些改动也不会回传。主控根据已核实的文本和执行位重建每台设备的提交，核对树和提交 ID。无需把整个 `.git` 传到对方机器。
4. `cow diff` 在主控的私有 Git 仓库记录 `base`、`worker-1`、`worker-2` 等分支。合并成功后，`candidates/PIN` 的父提交包含各 worker 的贡献。原文件在运行期间有新改动时，`live/PIN` 单独记录这部分内容。冲突解决前保留各设备的提交。

把下面的 `HISTORY_DIR` 替换为界面显示的路径，或 JSON 中的 `git_workspace.directory`。`CANDIDATE_ID` 对应 `git_history.candidate.commit`。每轮使用独立的私有仓库。大数据集会占用额外的 Git 存储空间，可以省略 `--git`。

```sh
git --git-dir=HISTORY_DIR log --graph --oneline --all
git --git-dir=HISTORY_DIR diff base worker-1
git --git-dir=HISTORY_DIR show CANDIDATE_ID:src/cache.py
```

## 减少重复确认

交互模式一次确认本次文件共享和本地执行。有远端设备时，按正常 CI 流程审批。如果 Arch 已把对应项目的审批权委托给这台主控，可以在 `run`、`delegate` 或 `test` 加 `--use-delegation`，只审批与本次预览一致的请求。超出范围时仍会等待设备审核。用 `cow status ID` 看状态，审批完成后用 `cow resume ID` 继续原请求。

在非交互环境、`--json` 或 `--preview` 下，先返回预览，核对后执行 `sundancer cow start ID --confirm HASH`。同一确认值不会重复启动。每次新的编辑、冲突分派和测试都有独立编号。

可信客户端可单独启动 `sundancer mcp --cow-project /项目绝对路径`。需要内置 Agent 模式时加 `--allow-agents`，需要使用已有审批委托时加 `--allow-approvals`。已有 MCP 配置不会自动开启这些工具。下面是一段给主 Agent 的提示词。

> 先检查 @local 和 @arch 的可用性、项目输入和依赖锁。用 cow_preview 开启 git，两台设备从同一份快照开始。只允许修改指定路径。按我的授权执行，等待并核验每个结果，遇到冲突只把该文件交给 @arch。合并后在两台设备复测，给我看差异和测试结果，保留原分支和暂存区。

## 冲突只交给一台设备

`cow diff` 自动合并互不重叠的修改。同一位置发生冲突时，可以用 `sundancer cow resolve EDIT_ID src/cache.py --from @arch` 采用完整的 Arch 版本。也可以用 `--keep`、`--delete`、`--file PATH` 或 `--text TEXT` 选择其他处理方式。

```sh
sundancer cow delegate EDIT_ID src/cache.py --on @arch --agent claude --goal '按 conflict.json 合并双方改动，把完整文件写到 resolution.txt。'
sundancer cow status RESOLVER_ID
sundancer cow resolve EDIT_ID src/cache.py --delegate RESOLVER_ID
```

分派只发送运行器和这个文件的 `conflict.json`，其中可能包含你的本地修改。也可以指定普通程序读取它并输出 `resolution.txt`。主控核对返回内容对应的冲突版本后才会纳入候选。想继续迭代时，执行 `sundancer cow run --from EDIT_ID --on @local -- python3 tools/fix.py`，沿用编辑路径和 Git 模式，无需先写回。接下来使用新编辑编号。

## 复测与写回

```sh
sundancer cow test EDIT_ID --on @local,@arch
sundancer cow status TEST_ID
sundancer cow apply EDIT_ID
```

测试默认只跑 `@local`。指定多台时，所有设备都要通过项目原有的测试和结果检查。JSON 模式下审阅最终差异后，使用 `sundancer cow apply EDIT_ID --confirm HASH`。候选内容、原文件、相关暂存条目或 HEAD 变化时需要复核并重新测试。其他输入发生变化时要重新捕获。

写回只修改已确认的文件，保留原分支、提交和暂存区，不会推送。多文件写入中途出错会尝试回滚。若进程被中断，先查提示中的 `write-back.json` 恢复记录和保留的备份。

## 范围和权限

- 每轮可指定 1 到 32 个 UTF-8 文本路径，基线合计最多 96 KiB。每个回传文件最多 96 KiB，每份序列化变更最多 128 KiB。新文件的父目录需要已包含在快照中。隐藏路径、链接、排除项和二进制编辑会被拒绝。运行器和计划也计入项目快照上限。
- COW 隔离项目副本。原生命令仍有 worker 账号本来的文件和网络权限，可以访问其他路径。`--cow-project` 允许客户端请求原生命令，`--allow-agents` 只控制内置 Agent 流程。最终写回保留在 CLI 或终端界面。谨慎选择可信客户端、目标设备和共享文件。
- 会话 ID、凭据和工具原始输出留在 worker。主控只收到消息状态、最多 2 KiB 的回复和核验过的文件。回复是不可信文本，不会自动触发任何操作。客户端把历史存在自己的目录里，保留多久由客户端决定。
- 各设备可以用同一份 [uv.lock](projects.md#locked-python-libraries) 分别建环境。Git ID 和收据可核对内容一致性。实验是否可信还取决于执行设备和检验方法。
