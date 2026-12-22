# Data Model · 数据模型与持久化

各设备维护自己的 SQLite 状态。下文按版本列出实际落盘结构，并将后续扩展单列为目标表。网络映射见[通信协议](protocol.md)。

## 标识和所有权

```mermaid
erDiagram
    WORKSPACE ||--o{ MISSION : contains
    WORKSPACE ||--o{ WORKFLOW : saves
    MISSION ||--o{ RUN : groups
    MISSION ||--o{ DIRECT_TASK : scopes
    DIRECT_TASK ||--|| ATTEMPT : identifies
    WORKFLOW |o--o{ RUN : defines
    RUN ||--|{ TASK : contains
    TASK ||--o{ ATTEMPT : retries
    ATTEMPT ||--o| JOB : launches
    JOB ||--|{ JOB_EVENT : records
    ATTEMPT ||--o{ ARTIFACT : produces
    MISSION ||--o{ GRANT : authorizes
    NODE ||--o{ GRANT : receives
```

图中是逻辑关系。一个 Mission 可以有多次 Run。直接启动的 Run 无需模板。保存为 Workflow 后，每次复跑都会在原 Mission 下创建新 Run，重新检查现有授权和剩余次数。恢复中断的 Run 则沿用原标识。操作示例见[继续还是复跑](mission.md#继续还是复跑)。

v1.1 中的 `DIRECT_TASK` 是执行端 `attempts` 表里的一类记录，没有新增数据表。其稳定 ID 采用 [`direct-TASK-1`](protocol.md#单任务映射)。同一调用方在同一 Worker 和 Mission 内重复提交相同任务时复用已有记录。任务无需 Run，工作端按授权和成员版本筛选可见记录。相对 v1.0，运行时账本仍为版本 10，矩阵库仍为版本 6。

每个矩阵样本对应稳定的 Task。启用选优复测时，第二阶段追加新的样本，首轮结果保留。一次 Task 可以有多次 Attempt。重连时按原 Attempt 对账，明确失败后重试才追加 Attempt。执行端用 Ignition 管理本机 Job，控制端核验收回的 Artifact。下文按数据库版本记录实际表结构。

## M1 作业库

默认目录为 `~/.sundancer`，测试可用 `SUNDANCER_HOME` 指定独立目录。目录由当前用户独占，权限为 0700。数据库为 `state.db`，建表以 [Ignition SQL](../crates/ignition/src/schema.sql) 为准。当前版本为 2，首次打开旧库时在写事务中[升级 v1](../crates/ignition/src/migrate_v1.sql)，保留原有状态和事件。未知版本拒绝打开。时间戳为 Unix 毫秒，未知值为 NULL。每个独立目录构成一个本机去重范围。

| 表 | 标识与索引 | 写入规则 |
| --- | --- | --- |
| jobs | id 主键，按创建时间列出，未完成记录单独索引 | 命令参数、当前目录、超时和日志分段策略的指纹用于识别冲突。只存指纹，不保存完整参数和环境变量。PID 用于诊断与运行时采样 |
| job_events | (job_id, revision) 主键，外键指向 jobs | 初始登记和每次状态变化各一条。更新当前状态、递增版本和写入事件必须在同一 SQLite 事务内完成 |

输入标识限定为 1 至 64 个 ASCII 字母、数字、下划线或连字符。CLI 可以省略并自动生成，Worker 提交必须指定。相同 ID 和指纹返回已有作业，参数冲突拒绝。显式重跑使用新 ID。指纹不覆盖环境变量或脚本内容，不能替代 Strata 的输入版本校验。使用默认日志分段策略的提交保留 v1 指纹规则。

### 运行时观测与文件

- `jobs/<key>/` 的目录键在每个大写字母前插入 `~`，以便在大小写不敏感的卷上区分不同 ID。`supervisor.lock` 由独立 Supervisor 持有。`cancel` 保留本机取消意图，`wake.fifo` 只负责唤醒。
- `stdout.log` 和 `stderr.log` 各保留当前分段与上一个 `.log.1` 分段，默认每段 8 MiB。`logs.lock` 在轮转与打开读取快照时协调文件名变更。终态记录 `stdout_dropped_bytes` 和 `stderr_dropped_bytes`，分别表示两路因轮转删除的字节数。日志写入失败或管道未及时关闭时在 `detail` 中提示。
- 运行中查询按需读取主进程的 CPU 时间、当前 RSS 与 `progress.json`，不追加心跳事件。结束时写入 `elapsed_ms`、`cpu_ms`、`peak_rss_bytes` 和 `progress_json`。这些可选字段和退出证据在同一次状态更新中提交。脚本自报进度不会改变状态或触发重试。格式与限制见[脚本进度说明](../crates/ignition/README.md#reporting-progress)。
- 日志和自报进度可能含敏感数据，默认只保存在本机。程序应将需要完整保留的产物另存为文件。

### 作业状态机

| 当前状态 | 允许的下一步 | 证据 |
| --- | --- | --- |
| starting | running、failed、unknown | Supervisor 已取得独占锁并登记。尚未确认子进程启动 |
| running | succeeded、failed、cancelled、timed_out、unknown | 子进程已启动，Supervisor 负责等待退出 |
| succeeded、failed | 无 | 退出码、终止信号或启动失败原因 |
| cancelled、timed_out | 无 | Supervisor 执行终止并回收主进程。取消请求本身不等于已结束 |
| unknown | M1 保留记录，等待人工核对 | 存在未终结的记录但已能取得 Supervisor 独占锁。进程可能仍存活 |

文件锁由 Supervisor 持有。读取旧状态时需在取得锁后重新核对，不能仅凭过时 PID 发信号。启动命令与 SQLite 事务无法原子提交，崩溃后优先保留不确定性。失联与本机 unknown 分开表示。进程退出与业务验收也分开表示，退出码 0 不能证明结果文件正确。

子进程退出后若 SQLite 返回 `SQLITE_BUSY`，Supervisor 保留作业锁、退出证据和原时间戳，等待写锁释放后只重试终态写入。此时查询可能暂时看到旧状态，`job wait` 会等到 Supervisor 释放作业锁。若写入永久失败或 Supervisor 在提交前被强杀，下一次核对保留 `unknown`。

## M2 设备与授权库

M2 在同一目录新增两个库，均为 0600 且拒绝符号链接。未知的更高版本拒绝打开。

| 文件 | 表 | 写入规则 |
| --- | --- | --- |
| `beacon.db` | identity、invitations、routes | 节点私钥与 Fleet 所有者签名的完整名册。邀请只存凭据的 SHA-256，消费与名册更新同一事务。路由只是寻址提示，不作为身份证明 |
| `runtime/runtime.db` | grants | 执行端用户写入。绑定对端 EndpointId、其加入名册时的版本、Mission、脚本副本摘要、逐位置参数规则、超时和期限。撤销只写时间，不删除记录 |
| `runtime/runtime.db` | attempts | (对端, Mission, attempt_id) 主键，保存任务、grant、参数和派生的作业 ID。先持久化再启动作业，同键改换内容返回 CONFLICT |
| `runtime/runtime.db` | artifacts | 作业结束后登记的结果文件名、长度和摘要，与 attempts 的 `collected` 标记同事务写入 |

批准的脚本复制到 `runtime/scripts/<sha256>`，每个 Attempt 的工作目录和结果目录为 `runtime/attempts/<job>/out`。

M3 把 `runtime.db` 升级到版本 2，在写事务中原地迁移，M2 的 Attempt 视为已启动。grants 增加 `snapshot`、`run` 和 `pool`；attempts 增加 `priority`、`queued_ms`、`phase`（queued、launched、finished、cancelled、denied、blocked）和物化时的 `inputs`。快照 grant 的 Attempt 在 `runtime/attempts/<job>/work` 物化私有视图。

M4 把 `runtime.db` 升级到版本 3，新增 `voting(mission, peer, member_rev)`，记录只投票、不执行的同意。每个 Mission 组一个 `runtime/missions/<mission>.db`：`meta` 存投票、提交位置、应用位置、成员配置和快照；`log` 存 Raft 日志；`assignments` 是复制的已提交分派，按 Attempt 唯一；`dispatched` 只在本机记录对指定给本机的分派做了什么。应用命令与应用位置在同一事务内写入。`runtime/control.json` 保存本机控制通道的端口和令牌。

M5 把 `runtime/runs.db` 升级到版本 2：`workflows(name, version, spec)` 保存矩阵规格的各个版本；`analyses(id, step, run, agent, session, status, output)` 记录分析、规划和草稿每次决策的每一步，包括交接。草稿使用 `d-` 开头的标识关联本地 `drafts/<id>/experiment.py` 或 `experiment.sh`，目录权限为 0700，文件权限为 0600。草稿不创建工作项或执行授权。`pilot/pilot.db` 中，`observations` 按 (pool, window) 只保留最新观测；`usage_records` 按原生记录标识去重；`baselines` 保存累计型来源每个会话上次的累计值。

| 文件 | 表或目录 | 写入规则 |
| --- | --- | --- |
| `strata/` | `objects/<sha256>`、`snapshots/<id>.json`、`labels/<name>` | 对象只读且按内容去重。快照 ID 由排序后的条目决定，名称不能改指 |
| `runtime/runs.db`（控制端） | runs、run_tasks、run_attempts | 矩阵规格与稳定 Task 一次写入。Attempt 先记为 `submitting` 再发送，(run, task, ordinal) 唯一 |

## M6 控制器、授权与证据

| 库和版本 | 新增表或字段 | 核心约束 |
| --- | --- | --- |
| `runtime/runtime.db` v4 | `attempt_events(job, seq, state, revision, progress, at_ms)` | 以作业为单位保留最近 32 条变化。新订阅仍核对当前成员及 grant |
| v5 | `grants.outputs`、`grants.max_runs` | 旧授权的输出列表为空、次数无上限。新尝试与预算计数在同一写事务中检查，重放不加次数 |
| v6 | `agent_grants`、`agent_calls` | 同一设备、Mission、CLI 只有一份未撤销的分析授权。调用 ID 全局唯一，持久化请求摘要、截止时间和脱敏结果，未确认的调用仍占用次数 |
| v7 | `snapshot_shares` | 绑定成员加入版本、固定快照、期限和撤销时间，只允许读取清单及其中的固定对象 |
| v8 | `agent_grants.scope` | 旧授权只保留 `analysis`。同一设备、Mission 和 CLI 可以同时持有 `plan` 和 `analysis` 授权，分别计次、替换和撤销 |
| `runtime/runs.db` v3 | `run_context`、`run_observations`、`run_receipts` | 结果目录按 Run 唯一，保存执行参数、分派模式、批准的程序、暂停标志和后台控制器作业 ID。任务结束与有效收据同事务提交 |
| v4 | `run_cursors(run, attempt, seq)` | 以 Run 和 Attempt 绑定来源，进度投影和游标一起提交，重复序号不回退 |
| `pilot/pilot.db` | `agent_requests(id, scope, agent, pool, created_ms, status, reported)` | 先记录请求，再提交。`status` 为空表示尚无确认结果，`reported` 标识是否有用量报告。远端收据按 `delegated:<id>` 去重 |
| `pilot/pilot.db` | `quota_refreshes(pool, next_ms)` | 同一额度池的显式刷新在 30 秒内复用观测，避免并发启动多个查询 |

矩阵规格的 `each_target` 对旧记录默认为假。分摊模式下每个参数组合和重复号生成一项任务。比较模式的任务 ID 额外带 `d1-`、`d2-` 等前缀，目标顺序固定。一个任务可以有多次尝试，只有一份有效收据。控制端锁阻止同时推进同一 Run。直接分派和 Raft 分派不能在同一次运行中互换。

`summary.json` 保留任务和尝试历史。`report.json` 和 `report.md` 从历史记录及重新校验的文件生成。已完成记录与本次可核验的样本数分别存放。文件丢失不会重写曾经完成的事实，也不能继续参加统计。吞吐量按设备、脚本摘要、参数、硬件、后端、单位和输入指纹分组。

本机设备别名保存在 `runtime/names.json`。快照清单对外分享时移除本机外部路径，接收方显式绑定本地数据。已启用外部文件校验的条目保存 SHA-256。不同机器的本地快照 ID 可以不同，可移植清单 ID 用于比对逻辑输入。

## v1 升级

| 数据库 | 新增记录 | 兼容方式 |
| --- | --- | --- |
| `runtime/runtime.db` v9 | `attempts.queue_run`、`queue_slots` 与按提交方和 Mission 的索引 | 旧尝试两列为空，保持原资源池规则 |
| `runtime/runtime.db` v10 | `review_inbox` 保存对方的请求、成员版本、期限和决定，`review_outbox` 保存发起人已确认的请求和各端加入版本 | 过期请求不再可选，下次入箱或发出时清理。授权和执行历史独立保留 |
| `runtime/runs.db` v5 | `workspace_focus` 保存当前运行和本机 Agent 偏好，`notes` 保存私人笔记 | 对话按运行关联 `analyses`，不会导入原生 CLI 会话 |
| `runtime/runs.db` v6 | `run_tasks.stage`、`selections` 和 `retest_references` 保存复测任务、入选参数或受阻原因，以及每端入选组的测量条件 | 旧任务默认为首轮。选优和第二轮参数一次提交。模板只保存规则 |
| `runtime/missions/*.db` v1 | `assignments` 增加可空的队列运行 ID 和并发额度 | 原分派与已处理标记保留。旧快照缺省队列为空 |

`settings.offline` 缺省为假，`spec.retest` 缺省为空。新报告的样本、分组和比值都标明 `stage`。选优不改变旧样本或原始文件。旧版本程序不能继续写已升级的状态。备份与升级顺序见[安装说明](distribution.md)。

## 1.4 控制端数据

- `runtime/conversations/index.db` 保存每个 Mission 的问题、回答、计划、用量引用和决定。请求键按 Mission 唯一，进程锁避免同一主对话同时生成两个回答。中断的调用保留记录，重试原键不重新推理。
- `terminal_focus` 位于主对话数据库，仅保存该工作空间最近选择的 Mission。恢复时读取本机记录，不自动发起模型请求或重新执行待审计划。
- `runtime/pipelines/index.db` 保存不可替换的计划、阶段检查点、候选、每次分派的设备与 ID、收据、控制进程和取消标志。检查点写入不会重置取消请求。已校验的文件按尝试 ID 保存在独立目录，导出时再次核验。
- 设备成员库仅在开启附近配对时增建 `pair_window` 与 `nearby` 表。请求仅供本机界面和 Worker 协调。批准值为 0 时等待，1 时允许原连接确认，−1 时只向原连接报告拒绝。窗口、名册版本或短期心跳失效后不能完成新成员登记。
- `terminal-theme` 是当前设备工作空间下的可选文本文件。只有保存主题时才写入，文件只包含主题短名。终端启动时忽略未知值和软链接。
- `terminal-language` 保存 `auto`、`zh` 或 `en`。启动时 `SUNDANCER_LANG` 优先。`terminal-alerts.json` 保存本机通知的已读标记。初次启动时已有的已结束流水线和实验标记为已读。直接远程任务的提醒只保留在本次终端会话内。
- [单次脚本申请](tui.md#申请一次脚本运行)的本机投递记录带有 `mission_chat` 标志，旧记录默认关闭。返回批准后，用申请 ID 写入一份待确认的单阶段计划。重复检查同一申请不会创建新计划。原始脚本和本地路径不写入这条对话记录。
- `node-lifecycle.lock` 串行化同一工作空间的后台启动和重启。`listener.lock` 由正在监听的工作节点持有。两者均依靠进程持锁，文件存在本身不能说明服务正在运行。
- `/activity` 现场合并本机计划、矩阵和远端可见的单任务。按 Mission、设备和任务 ID 匹配计划内的尝试，归入所属计划。单任务列表按当前授权过滤。远端撤权不会清除控制端已经收集的文件和历史。

## Runtime 目标表

以下是后续设计，不能将表名作为已发布的 SQLite 接口。

| 关系 | 关键字段与约束 |
| --- | --- |
| fleets、nodes、members | fleet_id、node_id 联合唯一，节点身份与地址分开更新，保存成员版本、撤销状态 |
| workspaces、workflows | workspace_id 与可选资源映射，(workflow_id, revision) 对应不可变流程定义 |
| missions、plans | mission_id、workspace_id、root_task_id、plan_rev、可选工作流版本、预算、验收条件、状态。按工作区和状态索引 |
| grants | grant_id、mission_id、node_id、动作、资源、输入版本、预算和有效期。复跑重新匹配权限 |
| tasks、dependencies | task_id、mission_id、parent_id、矩阵键、优先级、状态。依赖边唯一且无自环，按 Mission 和就绪优先级索引 |
| attempts | attempt_id、task_id、ordinal、node_id、assignment_index、grant_id、spec_id、可选 job_id。唯一 (task_id, ordinal) 与 (node_id, job_id) |
| artifacts、snapshots | 产物归属 Attempt，记录内容标识、长度、位置与验证状态。快照以版本引用文件，回收前核对所有引用 |
| sessions、usage | 按适配器、会话与原生事件标识去重。累计量只记增量。外部用量无法归属时允许 Attempt 为空 |
| quota_windows | 共享额度池、服务商限制标识、窗口和观测时间。未知与零分开记录 |
| events、cursors | (mission_id, source_id, seq) 唯一。每个消费者单独保存已提交游标 |
| raft_state | 每个投票组独立维护任期、投票、日志、快照和应用位置。M4 存于 `runtime/missions/<mission>.db` |

## v1 一致性与迁移

- 仅显式建组的 Mission 要求分派经过 [Raft 提交](state.md)。各执行端仍在本地核验授权、登记尝试和计数。作业日志与进度不写入共识日志。
- 接单后以稳定 Attempt 标识关联本机作业，超时重发查询原记录。重复结果只能产生一份有效样本。发出取消请求后还要核对进程终态。
- 本地数据库按组件记录模式版本，启动时拒绝不认识的更高版本。变更在事务内迁移，迁移失败不能清空用户记录。业务事件的清理不得破坏 Raft 恢复所需的数据。
