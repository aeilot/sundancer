# 在新会话里接手 Sundancer 作业

参见[完整 MCP 参考](mcp.md)、[2.0 个人集群](cluster.zh-CN.md)和[项目概览](../README.zh-CN.md)。2.0 默认开放 27 个工具。使用 `sundancer mcp --read-only` 可开放 18 个只读工具。只读会话仍能读取授权范围内的敏感文件，请使用可信客户端。

## 从一个客户端换到另一个

在第一个会话中调用 `list_devices` 和 `list_programs` 核对设备、授权、脚本摘要、参数和输出。用 `inspect_pool` 预检[一个完整样本](../examples/cluster-check.json)。确认后以固定 `id` 和[批量配置](../examples/cluster.json)调用 `submit_cluster_job`。保存返回的 `ref`。如果提交响应丢失，先查原 ID。重试时保持 ID 和内容一致。

在同一工作空间启动另一个只读客户端。使用原来的 `SUNDANCER_HOME`，保持本机节点运行。下例的 `nightly-42` 是原始作业 ID。

```jsonl
{"name":"list_activity","arguments":{"mission":"lab"}}
{"name":"list_cluster_jobs","arguments":{"mission":"lab","limit":10}}
{"name":"inspect_cluster_job","arguments":{"mission":"lab","id":"nightly-42","limit":10}}
{"name":"read_cluster_result","arguments":{"mission":"lab","id":"nightly-42","sample":0,"name":"report.txt"}}
```

| 工具 | 用法 | 只读可用 |
| --- | --- | --- |
| `inspect_pool` | 省略 `check` 查看概览。指定 `check` 时给出候选和排除原因。每页重新探测。 | 是 |
| `submit_cluster_job` | 提交原生或受隔离的授权脚本批次。用 `workers` 限定可以接收全部参数的设备。 | 否 |
| `list_cluster_jobs` | 按 `mission` 列出可见作业。可以加上原提交者 `by`。 | 是 |
| `inspect_cluster_job` | 查看作业、样本、尝试、等待原因和本机保存记录。用 `next_offset` 继续翻页。 | 是 |
| `read_cluster_result` | 从原 Worker 取回文件并校验，内联上限 128 KiB。大文件使用 CLI 的 `cluster fetch --into`。 | 是 |
| `cancel_cluster_job` | 原提交者请求取消，随后检查在途尝试。 | 否 |

作业 ID 可以重名。集群作业同时核对 `mission`、`by` 和 `id`，直接任务核对完整设备 ID、`mission` 和 `task`，Matrix 与 Pipeline 核对 `kind` 和 `id`。引用不能替代授权。在已授权的另一投票节点查看集群作业时，传入原提交者的完整 `by`。读取文件还需来源 Worker 的独立授权。

## 查昨天的任务

`list_activity` 默认查看近期记录，最多 50 条。留意 `unavailable` 和 `cluster_available`。查更早的本地 Matrix 与 Pipeline 时传入 `history: true`，用毫秒时间戳 `since_ms` 和 `until_ms` 限定左闭右开的创建时间范围。下一页用相同筛选条件和上一页的 `next_cursor` 作为 `cursor`。远端直接任务始终按当前授权读取。

```jsonl
{"name":"list_activity","arguments":{"history":true,"mission":"lab","limit":10}}
{"name":"run_status","arguments":{"run":"overnight"}}
{"name":"run_results","arguments":{"run":"overnight"}}
```

`run_status` 与 `sundancer matrix status overnight --details` 返回相同的只读详情。样本计数与各次尝试来自同一份数据库快照。`last_update_ms` 是最近一次记录尝试状态、进度或连接信息变化的时间。该值可以为空，也不能单凭时间较早判定 Worker 离线。

核对 `summary.valid`、`summary.attempts` 和本次文件检查的 `verified`、`missing`、`issues`。`run_results` 也可以用原结果目录的绝对路径 `into`，与 `run` 二选一。每页最多 512 个文件。若 `controller_active` 为假且还有待派发工作，检查 `paused` 和 `controller_job_state`，确认后可在原工作空间显式执行 `sundancer matrix resume overnight`。只读查询不会接管控制器。

Pipeline 用 `pipeline_status`，直接任务用 `task_status`。断网时保留原尝试。遇到 `collect_existing` 先保护冲突文件，再[补收原结果](workflow.md#collection-recovery)。只查询进度时不提交、恢复、取消或调用模型。

[中文 1.4 归档](https://github.com/aeilot/sundancer/blob/v1.4.0/docs/mcp.zh-CN.md)
