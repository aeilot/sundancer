# 调度与系统基准

用 [bench.py](../dev/v1/bench.py) 在同一台机器上比较两个 release 版本。它会创建临时工作区、启动回环节点、执行真实脚本并核验结果。对话中的模型由固定响应代替。整个实验不需要服务商账号。

[一轮完整对照的结果](benchmark-results.md)列出了各场景的耗时、成本、有效产出，以及距离理想模型还有多远。

## 复测两个版本

在 macOS 或 Linux 的仓库根目录运行。安装 Rust、C 编译器和 Python 3.9 或更高版本。先把要比较的旧版本 release 可执行文件保存为 `target/sundancer-reference`。两次测量使用同一份基准脚本，避免同时编译或运行其他负载。

```sh
cargo build --locked --release -p sundancer-cli
python3 -B dev/v1/bench.py --binary target/sundancer-reference --repeats 20 --out target/reference.json
python3 -B dev/v1/bench.py --baseline target/reference.json --repeats 20 --out target/current.json
```

同一台机器负载有波动时，推荐在一次命令里交替运行两版。以下命令每版每个场景计分 20 次，每 5 次为一组。两版先后次序按组交换，各组重新创建集群并预热一次。`reference` 内嵌基线原始数据，各组的预热样本和执行顺序记录在 `blocks`。

```sh
python3 -B dev/v1/bench.py --reference-binary target/sundancer-reference --repeats 20 --block-size 5 --out target/paired.json
python3 -B dev/v1/bench.py --suite matrix --optimize-roi --reference-binary target/release/sundancer --matrix-scale 10 --repeats 5 --out target/roi.json
```

第二条命令用相同二进制对照速度优先和 [ROI 优先](scheduler.md#按成本和速度选择分配)。`--optimize-roi` 只改变新版的共享矩阵策略，使用 `--prices` 或默认价格折算出固定费用对应的 Worker 毫秒数，四舍五入到整数。基线和本机单设备负载都保留默认策略。算分仍使用完整单价。

只测当前版本时省略 `--baseline`，仍可查看每秒产出、每单位成本产出和全部原始样本。用 `--suite system`、`--suite chat`、`--suite pipeline` 或 `--suite matrix` 缩小范围。每个场景的第一轮记在 `warmup` 中，不计分，随后按 `--repeats` 计数。默认测 5 次，至少 20 次才给出按样本顺序统计的 P95。两个流水线场景和三个矩阵场景分别交替执行，减少固定顺序的影响。

| 场景 | 计时范围 | 每次要求的有效产出 |
| --- | --- | --- |
| 系统与 MCP | 初始化工作区、配对、连接、创建和拉取 1 MiB 快照、重复拉取、授权、MCP 提交、读取、重放和核账 | 本机、远端各一份内容和摘要都正确的 64 KiB 产物，重复请求沿用原 ID |
| 对话 | 从首次提问到计划审批、两次 CPU 测量、分析和追问结束，不含试验集群初始化 | 两份有效测量、正确分析和回答，恰好三次模拟调用，4500 个去重后的 token |
| 流水线 | 从控制器创建记录到最后一次状态更新，两槽并发，四个独立任务和一条四阶段链，交换声明顺序 | 八份脚本摘要和文件摘要正确的收据，满足依赖顺序 |
| 矩阵 | 从启动 CLI 到生成并复核报告，包含连接、分派、执行、文件传输和落盘 | 八个不同参数对应的八份正确文件，无漏样、重复或重试 |

对话中的[吞吐脚本](../examples/throughput.sh)每次迭代处理 1 MiB 全零输入，持续至少一秒。基准检查输入摘要、参数和计量单位，从收据中的吞吐量和执行秒数还原整数迭代数。`work_mib` 是两份测量的总处理量，`work_mib_per_s` 按整段对话的墙钟时间计算。`work_mib_per_unit` 是各轮处理量除以当轮计价成本后的中位数。三个指标用于检查实际工作量，七项指数仍把两份有效测量计为两份产出。

用 `--suite remote` 单独测跨设备流水线。它使用同样的两种声明顺序，八个阶段全部交给第二个回环进程，同时检查目标身份和两边模型调用次数。单列这两项可以观察重复建连的影响，默认七项综合分的权重保持不变。

用 `--suite layered` 在本机执行 [Rust 调度测试](../crates/runtime/src/pipeline/schedule/bench.rs) 中的 24 阶段图。六个槽位先处理 16 个前置任务，其余八项各依赖其中 12 项。前两轮完成最早声明的 12 项，第三轮就能执行剩下的四项和两个依赖已满足的任务，第四轮完成最后六项。这是等时模型的最少轮数。实测分别让每个脚本休眠 25 和 250 ms，核对 24 份不同输出、授权与设备、程序摘要和 96 条依赖的先后顺序。计时范围与普通流水线相同。`first_leaf_ms` 记录首次分派后续任务的时间偏移。两项独立计分，均不影响默认七项。

用 `--suite grants` 分别测本机和远端的多授权流水线。每轮在一台 Worker 上使用 16 个不同脚本和 16 份有次数限制的授权，并发上限为四。计时从启动 `pipeline preview` 到 `job wait` 返回，样本分别保留 `preview_ms` 和 `run_ms`。逐项核验预览目标、实际设备、授权、脚本摘要和对应的不同文件摘要。准备授权和事后验收不计时，这两项也不计入默认指数。

该项的 `finalize_ms` 从最后一个脚本退出算到控制器写完最终状态，包括通知、产物核验和状态持久化。这段时间已包含在 `run_ms` 里。回环节点和控制器共用本机时钟，跨物理主机时不能直接相减。

用 `--suite local` 单独测本机矩阵。它与七项里的本机项运行相同的脚本，只启动一个本地节点。每次要求参数覆盖完整、任务和尝试编号唯一、脚本摘要正确，且文件内容和收据里的 SHA-256 都与预期值一致。

用 `--suite snapshot` 单独测小文件传输。将系统场景中 1 MiB 的输入分成 64 份各不相同的 16 KiB 文件。连同脚本，首次拉取须下载 65 个对象，再次拉取须复用全部对象。本机和远端都要交付正确的 64 KiB 输出。逐次数据中的 `snapshot_pull_ms` 和 `snapshot_reuse_ms` 分别记录两次拉取时间，ROI 按完整流程计算。该项独立于默认七项。

矩阵脚本通过环境变量控制每台设备的休眠时间。本机模式为两个 25 ms 槽位，双机模式为 100 ms 和 400 ms 各一个槽位。在线和离线模式共享同一组临时设备，离线控制器能看到预热与先前实测的已核验收据。首次没有可比记录时按队列长度分配。详见[离线分配规则](scheduler.md#预先分派和离线执行)。

用 `--matrix-tasks 64 --matrix-slots 4` 可测 64 个不同参数、共 8 个槽位的压力场景。`--matrix-tasks` 支持 2 到 1024，`--matrix-slots` 支持每台 1 到 128 个槽位。本机模式将两个设备的槽位数相加。每份结果都要单独验证。较大的数值可能消耗大量进程和磁盘资源，先从少量槽位开始测试。

## 单独测执行后端

[bench_execution.py](../dev/v1/bench_execution.py) 每次只运行显式选中的后端，默认用两个槽位执行四个不同参数。首批执行、临时容器的创建时间和添加授权的时间分别记录。后续批次计入中位数，至少 20 批才给出 P95。每个批次从命令启动计时到矩阵执行并生成报告完毕，随后由基准独立核验结果、设备身份和实际执行后端。执行后端数据独立于七项综合分。

```sh
python3 -B dev/v1/bench_execution.py --native --repeats 20 --out target/native.json
python3 -B dev/v1/bench_execution.py --docker-image alpine:3.23 --repeats 20 --out target/image.json
python3 -B dev/v1/bench_execution.py --docker-container alpine:3.23 --repeats 20 --out target/container.json
python3 -B dev/v1/bench_execution.py --microvm /path/to/local-oci --repeats 20 --out target/boxlite.json
```

后三条需要支持相应后端的 1.5 构建和已经准备好的本机镜像。Docker 只连接本机 Unix 套接字。`--docker-container` 用镜像新建一个临时断网容器，启用 `--init` 回收孤儿进程，在各批之间复用，结束后释放。BoxLite 使用本机架构的 OCI 目录。用 `--delay-ms 25`、`250` 或 `1000` 改变每个脚本的休眠时间，观察启动开销占比。这里的 `--slots` 是本机并发总数。用 `--prices` 可以传入下文相同的单价文件。

## ROI 指数

每个场景都固定了任务量和验收条件。缺少产物、重复执行、错误摘要或用量不一致会使测试失败。设通过核验的脚本结果数为 `V`，耗时中位数为 `T` 秒，成本中位数为 `C`。两个版本都按当前指定的单价对原始样本重新计价。

```text
吞吐量 = V / T
单位成本产出 = V / C
ROI = 100 × √((本版吞吐量 / 基线吞吐量) × (本版单位成本产出 / 基线单位成本产出))
```

基线为 100。相同产出下，耗时和成本都减半得 200 分。各场景等权取几何平均，总分只在所有场景通过时生成。总分允许成本和时间互相补偿，因此还应查看单项指标。可以设定 `--max-cost` 和 `--max-ms`，任何一次实测超限都会令命令以非零状态退出并抑制总分。限额作用于所选场景的每次完整运行，不会在执行中途终止任务。

要估算整批任务的资源消耗，查看报告里的 `totals`。它累加所有计分样本的耗时和成本，包含慢请求，排除预热与计时范围外的准备工作。`verified_per_s` 和 `verified_per_unit` 分别用整批核验产出除以累计计时秒数和总成本。耗时较长或费用较高的场景对这两个比值影响更大。对照运行的旧版总量在 `reference.totals` 中。复算工具会按指定单价从原始样本重新计算 `totals.reference` 和 `totals.candidate`，也支持没有总量字段的旧报告。

有基线时可以加 `--max-cost-ratio 1 --min-speedup 1`，要求每项的成本中位数不增加且吞吐量不下降。根据实测波动调整容忍度。两个版本每项都达到 20 次时，`roi_interval_95` 给出 1,000 次重复抽样的 ROI 百分位区间。每次从两个版本分别有放回抽取整条样本，保留同一轮的耗时和成本关系。区间反映样本波动，无法消除两次测试之间系统负载变化的影响。

默认成本单位按每次脚本尝试 0.01、每个 Worker 执行秒 1、各类模型 token 每千个 1 计算。并行机器分别累计执行时间。输入、缓存命中、缓存写入和输出分别计量。用 `--prices prices.json` 覆盖任意单价，例如以下配置。

```json
{
  "attempt": 0.01,
  "worker_s": 1,
  "input_1k": 1,
  "cached_input_1k": 0.1,
  "cache_write_1k": 1,
  "output_1k": 4
}
```

这些示例单价只用于比较资源效率。控制器 CPU、空闲设备、网络流量、持久化存储和真实模型费用均未计入。回环测试不能预测广域网、不同硬件或线上模型的延迟、质量和账单。报告保留可执行文件摘要、主机类型和逐次指标。不同负载、设备或背景负载下的分数不宜直接比较。

## 用同一批结果复算

[bench_replay.py](../dev/v1/bench_replay.py) 读取用 `--reference-binary` 生成的双版本 JSON，检查两边的负载、分组、样本数和计量，再从逐次记录重新算分。它不启动节点或重跑任务。未指定的价格和限额沿用原值。

```sh
python3 -B dev/v1/bench_replay.py target/paired.json
python3 -B dev/v1/bench_replay.py target/paired.json --prices prices.json --max-cost-ratio 1 --min-speedup 1
```

`speedup` 和 `output_per_unit_ratio` 是各场景吞吐量倍数和单位成本产出倍数的几何平均。每组的 `roi_without_block` 表示从两版同时移除这一组后，按剩余样本重新计算的总分，可用于检查单组异常对结论的影响。只有一组时省略该字段。任何一项超限都会隐藏总分并返回非零状态。

复算时任务分配保持不变。要观察不同价格如何改变设备选择，需要带上 `--prices` 和 `--optimize-roi` 重新运行矩阵对照。

## 理论上界与实测差距

```sh
cargo test --locked --release -p sundancer-runtime --lib bench_ -- --ignored --nocapture --test-threads=1
cargo test --locked --release -p sundancer-runtime --lib stress_joined_dags -- --ignored --nocapture --test-threads=1
cargo test --locked --release -p sundancer-runtime --lib stress_gated_dags -- --ignored --nocapture --test-threads=1
cargo test --locked --release -p sundancer-runtime --lib stress_wide_dags -- --ignored --nocapture --test-threads=1
cargo test --locked --release -p sundancer-runtime --lib stress_layered_dags -- --ignored --nocapture --test-threads=1
python3 -B dev/v1/test_bench.py
python3 -B dev/v1/bench.py --suite matrix --matrix-scale 10 --repeats 3 --out target/long.json
```

Rust 检查分别调用实际的调度函数和独立枚举的参照算法。差异会让测试失败。

| 检查 | 固定假设 | 参照目标 |
| --- | --- | --- |
| [授权分配](../crates/runtime/src/pipeline/schedule/bench.rs) | 四个就绪阶段，四台设备，每台剩一次授权，候选集合非空，共 50,625 种 | 最大可分派阶段数 |
| [单槽分派](../crates/runtime/src/pipeline/schedule/bench.rs) | 四个就绪阶段，三台设备，每台剩一到三次授权，候选集合非空，共 64,827 种 | 首次分派后仍可达到原有最大可分派数 |
| [依赖图](../crates/runtime/src/pipeline/schedule/bench.rs) | 六个等时阶段，固定拓扑编号下的 32,768 个边集合，各测二、三、四个槽位，授权充足 | 最少完工轮数 |
| [十二阶段依赖图](../crates/runtime/src/pipeline/schedule/rounds.rs) | 固定种子生成 6,000 张不同密度的图，三个槽位，授权充足 | 与独立的最少轮数计算比较。若搜索预算耗尽，实际调度会沿用原优先级 |
| [三十二阶段依赖图](../crates/runtime/src/pipeline/schedule/bench.rs) | 固定种子生成 7,500 张图，在 3、4、5、6、8 个槽位上打乱声明顺序 | 先构造能排满的等时任务组，再随机添加跨组依赖。其中 4,500 张图另含汇合后的两步串行收尾。最短轮数由组数和收尾长度直接给出 |
| [单根依赖](../crates/runtime/src/pipeline/schedule/bench.rs) | 唯一就绪的首阶段可选三份授权，其余三阶段的目标集合非空，三份授权各剩一到三次，共 9,261 种 | 首阶段的选择保留最大可分配数 |
| [共享队列](../crates/runtime/src/matrix/placement.rs) | 两台设备，单位耗时和授权次数各取 1 到 8，每端槽位取 1 到 4，枚举全部可行任务数，共 147,456 种 | 先使预计完工时间最短，再使总执行时间最少 |
| [ROI 优先](../crates/runtime/src/matrix/placement.rs) | 同一组分配，固定费用另取 0、1、10 个时间单位，共 442,368 种 | 最小化时间和成本的乘积，同分时使完工时间最短 |
| [三台部分占用设备](../crates/runtime/src/matrix/placement/oracle.rs) | 单位耗时 1 到 4，已分派数和剩余授权分别取 0 到 2，每端 1 到 3 个槽位。419,904 种可行输入各测速度优先和三种固定费用 | 枚举每种分配，检查已分派任务保留、授权上限及四个目标，共 1,679,616 次 |

第二条命令单独扩展串行收尾的测试，覆盖 65 万张图。该集合与表中的三十二阶段测试有重叠。第三条命令覆盖 20 万张分两批执行的图。每一项后续任务直接或间接依赖全部前置任务，两批最少轮数可分别计算再相加。若某阶段有 `k` 个不同后继均需从启动起至少 `h` 轮才能完成自身和下游，则从本阶段启动起至少需要 `h + ceil(k / 槽数)` 轮。调度器用这个条件提前排除无法按时完成的安排。

第四条命令覆盖 8 万张图，改变第二轮可启动的后继数量及其依赖集合。设有 `w` 个槽、`q` 个前置任务和 `w + 1` 个后续任务，其中 `w < q < 2w`。总工作量至少需要三轮。第一轮优先完成一个后续任务所需的全部前置任务，再用其他前置任务填满槽位。第二轮执行该后续任务和剩余前置任务，第三轮恰好完成其余 `w` 项。常规测试另覆盖 3 至 14 槽的 56 个确定性案例。

第五条命令覆盖 20 万张需要四至八轮的图。每张图先排满各轮，再让后续任务只依赖更早轮次的前置任务，最后打乱声明顺序。已知排法用满所有槽位，因此总工作量给出的下界可达。五组各 4 万张图，分别改变依赖数量和重叠程度。常规测试还覆盖了两组依赖范围交错的任务，以及在它们之后增加统一汇总步骤的情况。

调度微基准分别报告依赖图优先级计算和固定资源快照下候选分配的 P50、P95。每个案例先预热 100 次，再计时 1,000 次。它不包含设备探测、数据库检查点或网络。真实流水线一有空槽就可以补任务，样本中的 `batches` 是按本机时间戳估算的分派批数，和等时模型中的同步轮数含义不同。

矩阵另算一个忽略进程启动、连接、验证和落盘开销的理想模型。默认双机分给快机 `n` 个任务时，时间为 `max(100n, 400(8−n))` 毫秒。枚举 0 到 8 得到最快分配 7 比 1，用时 700 ms。本机的理想用时为 100 ms。`--matrix-scale 5` 或 `10` 等比例延长休眠时间，可观察控制开销在长任务中的占比。

- `ideal_throughput_fraction` 等于理想最短用时除以实测用时中位数。
- `ideal_roi_fraction` 等于理想模型中最小的 `T × C` 除以实测的 `T × C` 后开平方。默认单价下八个任务全交给快机的乘积最小，但比最快分配多用 100 ms。两个上界对应的分配可能不同。
- `measured_floor_ms` 固定本次实际分配和脚本耗时，取最长单个任务耗时、各设备总执行时间除以各自槽位数的最大值。`service_fraction` 为它除以本次实测时间。这个指标可以帮助区分脚本耗时和调度间隙。分配不均或脚本运行变慢时，它也可能变高，应与吞吐量和成本一起看。

这些上界仅适用于上述限定模型。实际工作节点还会执行授权复核、资源池限流和故障恢复。调度策略不会为追求基准分数绕过这些检查。

## 设计依据与取舍

- [Orr 和 Sinnen 关于消除重复调度状态的研究](https://arxiv.org/pdf/1901.06899#page=21) 讨论了相同任务的排列冗余。宽图实验中，单独检查留给后继的容量就能达到已知下界。分层图中还会出现多轮内反复枚举相同就绪集合的问题。只有在中途解锁的任务无法改善排程，或可以安全推迟时，搜索才合并连续的满载轮次。
- [Coffman、Sethuraman 和 Timkovsky 对 Coffman–Graham 算法的说明](https://www.cs.columbia.edu/~coffman/webpapers/cst.pdf#page=3) 给出了从末端按直接后继标签排序的方法。流水线用它决定就绪任务的优先顺序。多槽位下再用有限搜索尝试减少轮数，授权和实际就绪状态仍由运行时决定。
- [Sparrow，SOSP 2013](https://cs.stanford.edu/~matei/papers/2013/sosp_sparrow.pdf#page=5) 讨论了推迟分配对排队误差的改善，以及等待新分派时槽位空闲的代价。这里测试在线补位和离线预分派。在线模式只调整尚未分派的任务，不会把同一份工作发给多台机器争抢。
- [Drizzle，SOSP 2017](https://people.eecs.berkeley.edu/~alig/papers/drizzle.pdf#page=2) 将多批处理合并调度，用预分派摊薄协调开销。这里保留逐任务的授权、身份、结果和重试边界，单独测量合并提交和并行启动各自的收益。
- [Firmament，OSDI 2016](https://www.usenix.org/conference/osdi16/technical-sessions/presentation/gog) 用最小费用最大流求解大规模放置问题。Sundancer 的流水线上限为 32 个阶段，用增广路径处理有限授权的匹配，用独立枚举检查能分派多少阶段。这个检查不涉及全局最小费用。
- [Gavel，OSDI 2020](https://www.usenix.org/conference/osdi20/presentation/narayanan-deepak) 用有效吞吐量描述不同加速器对工作负载的影响，并分轮落实资源分配。本基准用相同程序和输入的历史收据估计每台设备的耗时，单独列出单位时间和单位费用的有效产出。没有可比收据时不外推速度。
