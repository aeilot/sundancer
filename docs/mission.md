# 工作空间、Mission 和运行记录

可以把一项持续的工作命名为一个 Mission，例如 `ci`。在这个范围内，Agent 或用户可以用 `/task @arch ci syntax smoke` 对应的授权运行一次检查。用 `/tasks @arch ci smoke` 找回它。批量测量时可使用独立的 Run ID，并用原 Run ID 继续中断的实验。

## 名称与归属

| 名称 | 例子 | 保存什么 |
| --- | --- | --- |
| Workspace | 本机的 `~/.sundancer` | 设备身份、名称、授权、运行、用量及本地记录 |
| Fleet | Mac、Linux 工作站 | [设备组名册](network.md#fleet-与授权)与成员身份。每个设备都有自己的工作空间 |
| Mission | `ci`、`compare` | 一组相关工作使用的稳定名称，关联脚本授权、Agent 授权、可选投票组及多次运行 |
| Direct task | `smoke` | 一个调用方在指定 Worker 和 Mission 下的一次执行。重复同一请求可找回原尝试，见[分布式工具](mcp.zh-CN.md#跟进一项任务) |
| Workflow | `quick` | 可复用的矩阵版本，包括目标、参数、重复次数、授权引用和可选的复测规则 |
| Run | `first`、`replay` | 一次执行的计划、进度、选择和结果目录 |
| Task | 在某台设备上对 4 MiB 输入做第二次测量 | 一个需要完成的样本及其记录 |
| Attempt | 一次具体尝试 | 发起端在发送前登记的尝试 ID。重连使用原 ID，明确失败后允许的重试使用新 ID |
| Job | 执行端的本机进程 | 进程状态、日志、退出结果和进度 |
| Artifact | `benchmark.json` | 允许取回的结果文件及对应收据 |

工作空间无需 Git 仓库。启动程序前可以设置 `SUNDANCER_HOME` 来选择本机目录。换目录也会切换设备身份与本地记录。跨设备共享输入时使用[快照](vfs.md)，不要把一个工作空间复制为另一台活动设备的身份。

## 继续还是复跑

以[双机手动授权示例](quick-start.md#optional-manual-setup)为例。首轮运行名为 `first`，属于 `compare`，授权覆盖一次首跑和一次复跑。

| 意图 | 操作 | 结果 |
| --- | --- | --- |
| 查看首轮结果 | `/watch first`，然后 `/report` | 在本地核对已收取的文件 |
| 恢复被暂停的首轮 | `/resume first` | 恢复已有 Run，保留已接收任务和已验证结果 |
| 保存首轮的参数 | `/watch first`，然后 `/save quick` | 保存可复用的 Workflow 版本 |
| 再做一次测量 | `/run quick --id replay --offline` | 预览新 Run，确认后消耗同一 Mission 下剩余的授权次数 |
| 查看本项研究最近一次运行 | `/watch @mission-compare` | 选中该 Mission 最近的 Run |
| 回看研究过程 | `/history @mission-compare` | 查看同一 Mission 下的多次运行和本机记录 |

`/pause` 只影响指定 Run 的后续分派。已被执行端接收的离线队列仍能继续。结束后台进程、撤销授权与暂停调度是三个独立操作，详见[停止作业或撤销权限](troubleshooting.md#stop-a-job-or-revoke-access)。

## 研究记录与交接

`/note 文字` 在当前 Run 保存一条本地笔记。`/history` 读取本机历史。询问「现在跑到哪了？」会直接显示记录的进度。以上操作不调用模型。

`/analyze` 可把问题与汇总数据交给已授权的分析端。`/followup` 还会显示可选的上次问题和摘要，用户确认后才发送。私人笔记、原始结果文件和 CLI 会话不会随摘录自动传输。详见 [Pilot](pilot.md)。

## 当前边界与后续设计

v1 支持固定矩阵及一次按首轮结果选优的复测。已保存的 Workflow 只引用执行授权，不能续期或扩大额度。跨设备自动迁移控制器、共享整个工作空间、任意父子任务图和自然语言追加运行分支均属于后续设计。参见[工作流设计](workflow.md#更复杂的流程设计)。
