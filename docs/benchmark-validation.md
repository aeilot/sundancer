# Scheduler and orchestration measurements

Use the default policy when completion time matters most. With stable, comparable workers, `--roi` can reduce worker time by deliberately leaving an expensive device idle. In these tests it saved 26.7% online on the longer two-worker jobs at the cost of 1.07 extra seconds. With a fixed number of jobs per device, changing the launch order reduced latency without shifting work to another device.

## Reading the comparisons

All tests ran on one 10-core arm64 Mac with local worker processes and loopback networking. Scripts, admission, storage, transfer and verification were real. The conversation used fixed replies. Each conversation case charged 3 simulated calls reporting 4,500 tokens. No live provider, wide-area link or sandbox overhead was measured. See the [published release measurements](benchmark-results.md) for a separate experiment.

Fresh matrix histories on this host used [SQLite write-ahead logging](https://sqlite.org/wal.html) with full synchronous writes. In a separate comparison holding scheduling fixed, 60 batches of 64 jobs on eight local slots per build gave a median of 731.1 → 680.9 ms and a median modeled charge of 2.8990 → 2.9105. The ROI index was 103.42. Only new writable histories on recognized local filesystems opt in. The gain may not apply to an existing installation.

Unless otherwise indicated we alternated four paired blocks per case, with one warm-up followed by five measured trials per build in each block. Each block used new homes and workers. Warm-ups can supply timing history but do not count towards the score. A missing file, incorrect digest, duplicate execution or unexpected model call invalidates a trial.

The [ROI index](benchmarks.md#roi-index) gives equal weight to verified outputs per second and verified outputs per cost unit. Both rates use medians. At fixed output, the index is 100 times the square root of the reference time–cost product divided by the candidate product. Each case has equal weight in the geometric mean. The example prices charge 0.01 per attempt, 1 per worker-second and 1 per thousand tokens of every type. Controller CPU, idle hardware, storage and network charges are excluded.

The [original comparison](measurements/scheduler-macos-arm64.json) covers the cumulative changes since `e99dabd`. These include dependency ordering, grant assignment, completion notifications, result collection, placement and other changes in the 1.5 branch. The [1.5 comparison](measurements/control-macos-arm64.json) uses `6f81552` as the reference. Both comparisons use default settings. Neither invokes the optional ROI search. Their difference matters when attributing gains.

### Changes since `e99dabd`

| Workload | Median ms | P95 ms | Median cost | Throughput | ROI with 95% interval |
| --- | ---: | ---: | ---: | ---: | ---: |
| System and MCP | 335.7 → 295.6 | 347.5 → 303.3 | 0.0300 → 0.0300 | 1.14× | 106.6 (106.0–107.4) |
| Conversation with fixed replies | 2228.4 → 1506.7 | 2304.1 → 1613.3 | 6.5830 → 6.5880 | 1.48× | 121.6 (121.0–122.4) |
| Independent stages first | 2291.5 → 108.5 | 2497.0 → 115.0 | 0.1200 → 0.1060 | 21.12× | 489.0 (480.9–497.0) |
| Dependency chain first | 1645.0 → 108.5 | 1654.0 → 116.0 | 0.1180 → 0.1070 | 15.16× | 408.9 (406.1–415.6) |
| Two workers online | 2808.1 → 924.3 | 2820.9 → 930.4 | 2.2035 → 1.5915 | 3.04× | 205.1 (204.6–205.7) |
| Two workers planned offline | 2436.4 → 981.0 | 2448.2 → 1007.6 | 2.2060 → 1.2940 | 2.48× | 205.8 (203.9–207.1) |
| Two local slots | 2296.1 → 240.3 | 2306.4 → 256.3 | 0.3935 → 0.3790 | 9.56× | 315.0 (310.7–319.2) |

| All measured trials | 1.4.0 | Development build |
| --- | ---: | ---: |
| Trials | 140 | 140 |
| Verified outputs | 880 | 880 |
| Attempts | 880 | 880 |
| Simulated calls | 60 | 60 |
| Reported fixture tokens | 90,000 | 90,000 |
| Timed seconds | 281.82 | 83.59 |
| Worker seconds | 134.297 | 103.975 |
| Modeled cost | 233.097 | 202.775 |
| Outputs per second | 3.12 | 10.53 |
| Outputs per cost unit | 3.78 | 4.34 |

The throughput column compares medians. Intervals resample whole trials independently in each arm 1,000 times. P95 is the nineteenth of twenty sorted measurements. These small samples cannot characterize rare stalls. The totals include slow trials and give longer or more expensive cases more influence than the equal-weight index.

Relative to `e99dabd`, the candidate delivered **3.37×** the outputs per measured second across all trials at **13.0%** lower total modeled cost. Both arms completed all 880 outputs on the first attempt. The largest effect came from the dependency graph. When independent stages were declared first, the median time to start the chain fell from 716.5 to 11.0 ms.

### Changes since 1.5

The following trials compare the same candidate with a fresh build of `6f81552`. Each row uses the default policy on both sides. The new placement rules for sharing fewer slots than devices are exercised separately below.

| Workload | Median ms | P95 ms | Median cost | Throughput | ROI with 95% interval |
| --- | ---: | ---: | ---: | ---: | ---: |
| System and MCP | 296.4 → 296.6 | 302.7 → 299.8 | 0.0300 → 0.0300 | 1.00× | 100.0 (99.6–100.5) |
| Conversation with fixed replies | 1506.8 → 1508.8 | 1600.9 → 1582.9 | 6.5850 → 6.5880 | 1.00× | 99.9 (98.9–101.1) |
| Independent stages first | 111.0 → 108.5 | 122.0 → 113.0 | 0.1050 → 0.1060 | 1.02× | 100.7 (98.6–102.7) |
| Dependency chain first | 113.0 → 109.5 | 122.0 → 115.0 | 0.1050 → 0.1060 | 1.03× | 101.1 (99.7–102.3) |
| Two workers online | 923.4 → 926.2 | 937.0 → 936.4 | 1.5860 → 1.5930 | 1.00× | 99.6 (99.3–100.2) |
| Two workers planned offline | 999.2 → 982.1 | 1024.2 → 1001.4 | 1.3010 → 1.2955 | 1.02× | 101.1 (100.0–102.3) |
| Two local slots | 239.6 → 237.5 | 254.5 → 247.6 | 0.3760 → 0.3795 | 1.01× | 100.0 (98.6–101.5) |

Against `e99dabd`, only the conversation failed the strict test requiring every case to match or improve both cost and speed. Its median cost rose 0.076%. The scripts processed 1,675 and 1,672 MiB in total, respectively. The verified output count stays fixed at two per trial. With either threshold breached the scorer suppresses the combined index. The tables here show the unrestricted scores.

Against 1.5, the same strict conditions rejected `system`, `chat`, `leaves-first`, `chain-first`, `online`, `local`. Each of the seven 1.5 control intervals included 100. These trials provide little evidence for a change across the default mix.

To check sensitivity to machine load, we enumerated all 256 ordered ways to draw four matched blocks with replacement. Each draw keeps the five measurements in a block together and recalculates the medians. The unrestricted index ranged from 229.8 to 230.8 against the original and from 100.1 to 100.9 against 1.5. In the original comparison, conversation cost changed by -0.06% to +0.17%. All seven strict limits held in 19 draws against the original and 0 against 1.5. These ranges describe the four observed blocks only.

## Which decisions changed

The first table drops one matched block at a time, then resamples whole block pairs with replacement. Its intervals use all 256 ordered selections of four blocks. A strict pass requires median time and cost to hold steady or decrease for every workload in the same draw. The pass count describes sensitivity to the observed blocks. It does not predict how often an unseen deployment will meet either limit.

The second table compares each case with its own reference. Percentages give shares of two independent, overhead-free model optima. The fastest schedule and the highest-ROI schedule can differ.

| Seven workloads | ROI | Throughput | Output per cost unit | Range omitting one block | Matched 95% interval | Strict passes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Original baseline | 230.37 | 4.524× | 1.173× | 230.24–230.76 | 229.84–230.76 | 19/256 |
| 1.5 baseline | 100.33 | 1.011× | 0.996× | 100.09–100.37 | 100.05–100.74 | 0/256 |

| Comparison | Median ms | P95 ms | Median cost | ROI (95% interval) | Share of ideal throughput | Share of ideal ROI |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 16 local grants | 267.0 → 219.6 | 295.8 → 227.9 | 0.2140 → 0.2185 | 109.1 (107.1–110.8) | — | — |
| 16 loopback grants | 286.6 → 257.0 | 303.8 → 264.9 | 0.2120 → 0.2160 | 104.6 (102.9–106.6) | — | — |
| 64 local jobs | 834.4 → 669.6 | 1035.0 → 845.2 | 2.9145 → 2.9100 | 111.7 (109.0–116.5) | 24.0% → 29.9% | 42.9% → 47.9% |
| 16 local grants, repeat | 266.2 → 229.2 | 402.0 → 319.7 | 0.2155 → 0.2220 | 106.2 (104.8–108.0) | — | — |
| 16 loopback grants, repeat | 294.4 → 264.7 | 346.8 → 405.1 | 0.2160 → 0.2185 | 104.9 (103.5–105.9) | — | — |
| 64 local jobs, repeat | 846.7 → 689.3 | 1080.3 → 794.6 | 2.8150 → 2.8180 | 110.8 (109.4–112.6) | 23.6% → 29.0% | 43.4% → 48.0% |
| Fixed counts | 758.6 → 583.1 | 769.3 → 597.5 | 0.8570 → 0.8540 | 114.3 (113.4–115.6) | 52.7% → 68.6% | 70.6% → 80.7% |
| Flexible counts | 758.4 → 807.4 | 777.7 → 825.7 | 1.0765 → 0.9010 | 105.9 (104.8–106.9) | 76.5% → 71.8% | 78.6% → 83.2% |
| Flexible, high fee | 759.7 → 754.0 | 777.4 → 766.2 | 9.0385 → 9.0405 | 100.4 (99.7–101.0) | 76.3% → 76.9% | 87.1% → 87.4% |
| Four workers, three slots | 1227.5 → 930.7 | 1247.1 → 940.3 | 2.0765 → 2.0745 | 114.9 (114.4–115.6) | 57.0% → 75.2% | 73.6% → 84.5% |
| Two slots per worker | 762.3 → 592.2 | 778.0 → 605.2 | 1.2985 → 1.2955 | 113.6 (113.1–114.2) | 52.5% → 67.5% | 70.8% → 80.4% |
| Short, online | 925.9 → 1207.0 | 937.2 → 1235.3 | 1.5910 → 1.0000 | 110.5 (109.4–111.8) | 75.6% → 58.0% | 69.1% → 76.4% |
| Short, offline | 988.6 → 1133.2 | 1002.8 → 1152.2 | 1.2990 → 1.0070 | 106.1 (105.1–107.4) | 70.8% → 61.8% | 74.0% → 78.5% |
| Short, local control | 237.6 → 239.3 | 246.8 → 244.4 | 0.3845 → 0.3795 | 100.3 (98.2–102.6) | 42.1% → 41.8% | 55.4% → 55.5% |
| Long, online | 7378.9 → 8451.7 | 7408.6 → 8481.7 | 11.2115 → 8.2145 | 109.2 (109.0–109.3) | 94.9% → 82.8% | 88.4% → 96.5% |
| Long, offline | 7327.7 → 8362.2 | 7350.0 → 8388.9 | 11.2185 → 8.2160 | 109.4 (109.2–109.5) | 95.5% → 83.7% | 88.7% → 97.0% |
| Long, local control | 1196.7 → 1204.6 | 1213.7 → 1221.0 | 2.1960 → 2.2000 | 99.6 (99.0–100.0) | 83.6% → 83.0% | 89.0% → 88.6% |
| DAG, 25 ms | 1982.0 → 328.5 | 2052.0 → 351.0 | 1.1420 → 1.0985 | 250.4 (244.5–255.2) | 5.0% → 30.4% | 19.3% → 48.2% |
| DAG, 250 ms | 3442.5 → 1293.0 | 3655.0 → 1325.0 | 6.5600 → 6.5255 | 163.6 (158.8–167.4) | 29.0% → 77.3% | 52.6% → 86.0% |

### Previewing workers

In a separate [matrix preview comparison](measurements/preview-macos-arm64.json), both controllers queried the same 1.5 workers with `matrix run --offline --plan`. Each plan had eight inputs, one slot per worker and a global limit equal to the worker count. The candidate overlapped up to four read-only checks. Both builds returned the same plans. Each invalid request named the first failing target and left the grants unused. No jobs or model calls ran.

We alternated the controller order across eight blocks and reversed the worker-count order every two blocks. Each block and worker count had one warm-up and five timed CLI calls per controller. P95 is the 38th of 40 sorted observations. The last column counts blocks in which the candidate median was lower. These comparisons stay outside the index because they produce no task outputs.

| Workers | Median ms | P95 ms | Speedup | Faster blocks |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 16.8 → 16.9 | 18.5 → 17.8 | 1.00× | 4/8 |
| 2 | 25.6 → 22.2 | 31.2 → 24.7 | 1.15× | 8/8 |
| 4 | 43.3 → 33.7 | 51.7 → 41.7 | 1.29× | 8/8 |
| 8 | 78.9 → 59.0 | 91.1 → 61.9 | 1.34× | 8/8 |

### Short jobs and many grants

The [grant experiment](measurements/grants-macos-arm64.json) times a preview and a pipeline with 16 distinct script grants on four slots. It includes the cost of live permission checks. A short independent script, with no fixed delay, has no modeled service-time optimum. The [64-input local matrix](measurements/wide-macos-arm64.json) runs 25 ms jobs on eight slots. Both use the default policies against the 1.5 reference.

Median time with 16 grants changed by -17.8% locally and -10.3% over loopback. Median costs changed by +2.1% and +1.9%, respectively. For the 64-job matrix, median time changed by -19.7% and cost by -0.2%.

We also ran fresh [grant](measurements/repeat-grants-macos-arm64.json) and [64-input](measurements/repeat-wide-macos-arm64.json) trials in 12 paired blocks of five trials per build. In these rows, marked “repeat”, P95 is the 57th sorted observation. Each set has its own warm-ups. The two runs remain separate.

As a check on block effects, we resampled these twelve matched blocks 5,000 times with seed `472889497`. The median-based indices and central 95% ranges were local grants 106.2 (104.1–108.8, 11/12 blocks above 100), loopback grants 104.9 (103.5–105.8, 11/12 blocks above 100), 64 local jobs 110.8 (109.5–112.8, 12/12 blocks above 100). These ranges preserve the pairing and can differ from the trial-level intervals in the table.

### Three devices sharing two slots

Both arms use `--roi=10`, two controller slots and one slot per device. The workers sleep for 200, 200 and 380 ms per task. The first device has one use left. Two matched inputs on each device supply timing history before every trial. These six scripts are verified separately. They are excluded from the tables above. The product never spends grants automatically to build this history.

The [fixed-count trial](measurements/dispatch-macos-arm64.json) requires one job on each worker. The slower device received one of the first two inputs in 20 of 20 trials, up from 0. Median time fell 23.1%. Starting the long job beside a shorter one gives a model minimum of 400 ms. Including all 6 calibration tasks, median time changed from 2,702.7 to 2,526.8 ms, median cost from 2.5695 to 2.5670 units and the relative ROI was 103.5.

The [flexible-count trial](measurements/shared-macos-arm64.json) places four jobs. The 1.5 reference chose 1 / 2 / 1 in 20 of 20 trials. The candidate chose 1 / 3 / 0 in 20 of 20 trials. This saved 16.3% at a 6.5% increase in median time. A strict speed floor rejects this trade. The model gives the first split a 580 ms finish. The second takes 600 ms but uses 180 ms less worker time. Including all 6 calibration tasks, median time changed from 2,709.7 to 2,755.9 ms, median cost from 2.7890 to 2.6175 units and the relative ROI was 102.4.

With the [fixed fee raised to 2](measurements/high-macos-arm64.json), both builds use `--roi=2000`. Now the faster of the two splits has the smaller product. The reference chose 1 / 2 / 1 in 20 of 20 trials and the candidate chose 1 / 2 / 1 in 20 of 20 trials. Including all 6 calibration tasks, median time changed from 2,712.4 to 2,700.8 ms, median cost from 22.6920 to 22.6980 units and the relative ROI was 100.2.

### Four devices sharing three slots

The [three-slot trial](measurements/three-slots-macos-arm64.json) uses three 500 ms workers with one job each and one 100 ms worker with four jobs. Starting all three long jobs together takes 900 ms in the model. Two short jobs before the third long job and two after its launch allow the batch to finish in 700 ms. The short worker received one of the first three inputs in 0 of 20 reference trials and 20 of 20 candidate trials. Median time fell 24.2%. Including all 8 calibration tasks, median time changed from 4,929.2 to 4,625.4 ms, median cost from 5.4765 to 5.4760 units and the relative ROI was 103.2.

### Two slots per device

The [parallel-worker trial](measurements/multi-slot-macos-arm64.json) gives each of two 200 ms workers one job and a 400 ms worker two jobs. Each device can run two jobs at once. With three global slots, starting one job per worker takes 600 ms. Starting both long jobs immediately reduces the minimum to 400 ms at the same total service time. Both long jobs appeared among the first three inputs in 0 of 20 reference trials and 20 of 20 candidate trials. Median elapsed time changed by -22.3% and median charge by -0.23%. Including all 6 calibration tasks, median time changed from 2,745.7 to 2,578.1 ms, median cost from 3.0490 to 3.0500 units and the relative ROI was 103.2.

### Two workers and the local control

The [short](measurements/roi-short-macos-arm64.json) and [long](measurements/roi-long-macos-arm64.json) trials compare two policies on the same executable. Each batch contains eight inputs. The reference uses the default policy. The candidate adds `--roi=10` on shared matrices. Local tasks always use the default two slots. Online runs share timing history with offline runs in their block.

For the long jobs, the two workers take 1 and 4 seconds per task. Enumerating the nine splits gives a minimum of 7 seconds with seven fast jobs and one slow job. At example prices this costs 11.08 units. The minimum time–cost product is 8 seconds × 8.08 units with all eight on the fast worker. The model ignores launch, transfer, competition, retry and verification costs.

Online, the default achieved 94.9% of ideal throughput. It chose seven fast jobs in 20 of 20 trials. The price-aware policy chose eight in 20 trials and achieved 96.5% of ideal ROI. Offline, the default achieved 95.5% of ideal throughput. It chose seven fast jobs in 20 of 20 trials. The price-aware policy chose eight in 20 trials and achieved 97.0% of ideal ROI. The offline cost reduction was 26.8% with an extra 1.03 seconds per batch. Neither cost-saving policy matched default latency.

Short jobs take 100 or 400 ms. The time–cost products for 8 / 0 and 7 / 1 cross at a fixed charge of 0.1625 per attempt with worker time priced at 1 per second. At 0.01, enabling `--roi` reduced cost by 37.1% online and 22.5% offline but added 281 and 145 ms. In the online cost-aware trials the median difference between elapsed time and the busiest worker's measured service time was 285 ms. This includes admission, handoff, collection and CLI overhead.

The first online run in each block has no history. The first offline run follows it but still lacks two comparable inputs executed on both workers. In all four short offline warm-ups per arm the jobs split evenly, taking a median of 1,799.5 ms by default and 1,806.9 ms with `--roi`. These first runs are outside the index. A new workload may never see the later savings if the necessary history is unavailable.

### Dependencies and short work

The [24-stage graph](measurements/layered-macos-arm64.json) has 96 dependencies and six slots. Each stage runs on the same worker. Four full rounds are necessary and feasible. With 25 ms tasks the median time fell by a factor of 6.03 compared with `e99dabd`, but still exceeded the 100 ms lower bound by 228 ms. With 250 ms tasks the minimum is one second and throughput reached 77.3% of the bound. This timer runs from pipeline creation to its final checkpoint. It excludes CLI startup and the later status query.

## Testing the limit

The [model checks](benchmarks.md#model-bounds) test grant assignment, dependency rounds and worker placement against separately calculated objectives. These checks exclude all process, storage and network overhead. The seven-workload index is relative to a reference build. It has no single theoretical maximum.

### Two shared slots

Suppose each worker can run one job and the three jobs take 2, 2 and 4 seconds. Starting both short jobs first takes 6 seconds. Starting the long job alongside the first short job takes 4 seconds. The controller constructs a schedule to choose the next eligible worker. It never sleeps until a projected start.

For a fixed partition, group a worker's tasks on each slot. The maximum of the two slot loads and the largest worker load is attainable by the [two-processor open shop construction of Gonzalez and Sahni, Theorem 2.1](https://sites.cs.ucsb.edu/~teo/papers/JACM-Open.pdf#page=5). The controller starts with a feasible split using [Graham’s longest processing time rule](https://arxiv.org/pdf/1801.05489#page=4). It handles a worker's equal durations in one step. It tries at most 4,096 branch choices across deadlines before falling back to a bounded table of subset sums.

The [Rust tests](../crates/runtime/src/matrix/placement/oracle.rs) compare the product of cost and time and the simulated finish time against all launch orders for 34,560 three-worker cases. A separate sweep checked all six worker declaration orders for 82,944 cases. All 497,664 checks agreed. A second reference enumerated capacity changes and exact attainable loads for 3–16 devices and 3–64 jobs. Both seeds, `615229833` and `347852107`, matched the optimal product in all 299,852 feasible cases.

Forcing the branch budget to zero left 686 suboptimal splits in 99,977 fixed-assignment cases. The worst still achieved 99.903% of the optimal ROI. A separate set of 100,000 difficult splits with the normal budget matched all optima. Cases in these sweeps can repeat. The guarantee below does not depend on the samples.

### Two-slot bound

The following guarantee assumes two controller slots shared by more than two single-slot workers, a fresh run with no pinned work, interchangeable tasks, fixed per-device limits and positive integer service times. Cost is proportional to worker time plus the same nonnegative attempt fee in integral worker milliseconds. The implementation limits this comparison to service times that fit in 32 bits. The model has no communication delays, failures, competing jobs or release dates.

For any deadline H, each device can run at most ⌊H / service⌋ tasks up to its grant limit. The fastest eligible tasks minimize charge. If an alternative fits on two slots by H, replace its tasks with the fastest ones, matching durations in sorted order. Neither slot load increases. The load of each device also fits H. The two-processor open shop construction reorders the tasks on those slots to keep each device serial. This last step is essential when both slots contain tasks for the same device.

The first deadline checked uses device capacity, the fastest possible number of waves and total slot capacity as lower bounds. Each later deadline is the next time a cheaper device could take an additional task. Between these times the cheapest multiset stays fixed. The planner can stop when even the minimum charge without any deadline, multiplied by the next deadline, is no better than the best product already found.

Let L be the time lower bound for the current assignment, W its total worker time and T* its optimal finish. Then W ≤ 2L and L ≤ T*. If the shortest ⌈n/2⌉ jobs leave at most L work on the other slot, their split is optimal. At least one slot must contain that many jobs. For the remaining cases, the fallback uses a size separation and rounding argument adapted from [Hochbaum and Shmoys, pp. 150–151](https://www.columbia.edu/~cs2035/courses/ieor6400.F07/hs.pdf).

1. If n < 512 and L ≤ 131,072, find the best split exactly. Otherwise a schedule ending by L + L/512 suffices. For a worse incumbent, separate the jobs longer than L/256. Fewer than 512 such jobs can fit in W. Round their durations down in units of L/131,072, retaining integer durations exactly when L ≤ 131,072.
2. Use attainable subset sums up to half the rounded work. Record the first worker to reach each sum. Walking the sums backward reconstructs a split with the smallest possible maximum rounded load. Its load, converted back to time, is at most T* because dropping the small jobs and rounding down can only shorten an optimal schedule. Each affected duration rounds to at least 512 units, so restoring exact durations multiplies the larger load by at most 513/512.
3. Assign remaining jobs longest first to the lighter slot. If a small job of duration p finishes last on the heavier slot, its starting load was at most (W − p)/2. Its finish is at most W/2 + p/2 ≤ L + L/512. Otherwise that slot kept its large-job load. Reordering to respect device limits takes the maximum of the two slot loads and the longest device load, preserving the bound.

Consider the cheapest assignment available at the optimal deadline. Its charge is no higher than the optimum's and its constructed time is at most 513/512 times as long. Choosing the smallest time–cost product therefore gives at least **√(512/513), or 99.90% of optimal ROI**, at fixed verified output. This is a guarantee on the planned schedule in the model. It gives no guarantee on elapsed CLI time, additional slots or an execution with imperfect information.

The simulation always selects the eligible task with the earliest projected start. Suppose a task is the first to miss its start T. Its device must be free by T, since its earlier tasks started on time. At least one of the two jobs still running at T must have had a planned start after T. When this later job launched, any unstarted task due by T had to belong to the device occupying the other slot. Otherwise the simulator would have preferred a free device with earlier work. That device could therefore keep its slot until all its work due by T had started, contradicting the delay. This relies on immediate completion notifications. Live workers can take longer or reject a launch.

### More than two shared slots

The exchange argument depends on the two-slot construction. With more slots an extra worker can justify higher cost by finishing earlier. For at most 64 tasks the controller compares feasible launch orders and can try one substitution. A branch is discarded if its remaining jobs cannot fit in the slots. When a worker could no longer improve the finish time after waiting for the next completion, it must start now or that branch can be discarded.

The [four-worker test](../crates/runtime/src/matrix/placement/oracle.rs) matched the exhaustive objective on 46,368 cases with three slots. Further launch-order comparisons matched all 247,968 cases in a small grid and all 672,828 feasible cases in two sweeps with variable grants. The variable sweeps used four to six devices, three to five controller slots and common fees of 0, 3, 24 or 1,000 time units.

Above 64 jobs the initial order favors the worker with the most remaining work. For up to 256 jobs the [controller](../crates/runtime/src/matrix/placement/refine.rs) compares alternative orders, including packing whole jobs into slots. It replays each proposed order with serial workers and keeps an earlier finish for the same worker counts.

For example, take 111 jobs, six slots, seven workers with durations 67, 80, 91, 5, 63, 78 and 1, respective grant limits 31, 4, 14, 11, 8, 9 and 111, and a fee of 1,000 per job. No deadline earlier than 95 is possible. By time 94 the workers can run only 110 jobs in total. Starting all five long jobs immediately leaves the two short-job queues sharing one slot until time 63. The initial order takes 107. Reordering reaches 95 at a cost of 111,529. This is the cheapest allocation by 95. Even 96 times the fees alone would be a worse product.

### Measuring the effect of ordering alone

Before the final adjustment to counts, we compared launch orders on 50,000 queues from four to 256 jobs with up to 128 workers and seed `347852107`. For each possible device deadline, a separate computation minimized cost and bounded the time needed to pack whole jobs into controller slots. It ignored worker conflicts and treated an exhausted packing search as potentially feasible. That relaxation can overstate achievable ROI. It cannot establish that the planner is optimal in general.

Across five queue sizes and five distributions of service times, the mean ratio to that ROI upper bound was 99.95%. The median reached the bound in each group. Five cases fell below 95%. The lowest ratio was 93.03%. The real gap can be smaller when the relaxed schedule is infeasible.

For a separate check we froze the policy and used two new seeds, `2937227231` and `7180323659`. Across 100,000 queues the new ordering improved 3,948 finishes, including 520 gains of at least 1% in ROI. No simulated finish worsened and all counts were identical. The mean share of the common relaxed upper bound went from 99.9294% to 99.9484%. The number below 95% fell from 46 to 19. The lowest ratio after changing the order was 91.85%. These are synthetic results with fixed durations. On 65 to 128 workers, the median of the ten group P95 planning times rose from 12.83 to 66.90 microseconds. Each group had 2,000 queues. Both policies ran in the same optimized program with debug assertions and alternated which went first.

The 93.03% result in the first sweep illustrates how a relaxed bound can be misleading. Eight jobs share five slots with zero attempt fee. One worker can take any number of 1-second jobs. Three workers can each run one 2-second job and three others can each run one 3-second job. The relaxation packs 15 worker-seconds into 3 seconds. In reality at least five jobs take 2 seconds or more. Every one must run at time 1.5 to finish by 3. If exactly five such jobs run, the 1-second worker also needs the full three seconds, so six slots would be required.

With whole-second durations a schedule can advance each start to zero or a preceding completion, giving a whole-second finish. For deadlines of 4, 5, 6, 7 and 8 seconds the cheapest possible charges are 13, 11, 10, 9 and 8. The planner reaches 4 × 13 = 52, the optimum. The apparent shortfall comes entirely from comparing it with 3 × 15 = 45.

The lowest ratio in that two-seed check also occurs at a true optimum. Eleven jobs share five slots at a fee of 1,000. Three 1-unit jobs are available, one worker takes 28 units per job, and the other five need 63, 64, 66, 66 and 86. Before time 112, any feasible schedule would need all five long jobs, three 1-unit jobs and three 28-unit jobs. For a deadline T below 112, all five long jobs occupy the interval from T − 63 to 63. The 28-unit worker would have less than 49 units on each side, enough for at most two jobs. At 112 the planner uses four 28-unit jobs and drops the 86-unit one. Its product is 112 × 11,374. The same minimum cost applies through time 115. From 116 onward even the fees alone exceed that product.

### Rechecking the assignment after replay

The last adjustment tries giving a cheaper worker one more job. It also examines a deadline just before the busiest worker can finish its assigned jobs. In both cases the new plan must finish no later. When spending more to use an earlier deadline, we require a predicted ROI improvement of at least 1% and cap the price increase at 2% over the incumbent. For a fixed number of attempts the exact test is 10,201 × new cost × new time ≤ 10,000 × old cost × old time. Only the final adjustment has this guard. It applies to forecasts and gives no live spending guarantee.

For example, 82 tasks share seven slots at a fee of 1,000 units per task. The first mix needs 75 consecutive unit tasks and seven tasks of length at least 40. Meeting a deadline of 75 would require eight slots at the midpoint. Replacing the 66-unit task with one more unit task brings the finish from 88 to 76 and lowers cost from 82,454 to 82,389. The [regression test](../crates/runtime/src/matrix/placement/oracle.rs) checks that assignment. The earlier mix was cheapest at 75, the new one is cheapest at 76 and the fees alone would cost too much at 77.

We used the previous 250,000 examples to develop the adjustment and an additional packing pass. After freezing both changes, we drew 150,000 further cases with seeds `3485291879`, `5103299129` and `942558431`. We compared the same queues against the previous order-only version using the actual ranking function and a separate event loop. In 3,281 queues ROI improved, 226 by at least 1%. No simulated queue finished later or lost ROI. Estimated cost fell in 2,683 cases and rose in 63, by at most 1.82%. There were 2,017 earlier finishes, including 1,419 that also cost less.

Mean ROI as a fraction of the same optimistic bound rose from 99.9490% to 99.9555%. Thirty cases fell below 95%, down from 35. The lowest ratio to this relaxation was 90.22%. On 65–128 workers, the median of 15 group P95 planning times went from 72.75 to 76.33 microseconds. Each group consisted of 2,000 queues and we alternated which planner ran first.

The worst apparent result was optimal. Six jobs share three slots with a fee of 1,000. Workers can run up to six jobs of length 715, two of 1,351, one of 1,380 and two of 1,464. Before time 2,702 the first worker can run only three jobs. All three others must run once. For a deadline T below 2,702 their jobs overlap from T − 1,351 to 1,351. That leaves room for only one 715-unit job on each side. At 2,702 the planner runs three jobs on the first worker, two on the second and one on the third. The minimum charge stays at 12,227 through 2,859. At 2,860 the cheapest charge is 11,562 and the product already exceeds 2,702 × 12,227. From 3,575 onward even the cheapest six jobs cost too much to improve that product.

Across all 400,000 draws, 60 scores fell below 95% of the relaxed bound, including the 30 from the held-out set. We tested whether any feasible schedule could make the true share that low. Capacity tests ruled out six, checking which workers could run at selected time points ruled out 41 and an integer solver ruled out the other 13. This certifies a 95% floor on these draws only.

Raising that floor to 96% fails. In a 16-job example with seven slots, the chosen schedule takes 5,454 time units and costs 47,091. The optimum takes 4,837 and costs 48,276. The minimum charge for an earlier finish is 48,276, about 2.52% more. The chosen plan is optimal within a 2% price increase and earns 95.35% of the unrestricted optimum. The example uses seed `7180323659`, profile `tiny`, family 1 and draw 1,979.

### When the estimates are wrong

[Balkanski, Ou, Stein and Wei](https://arxiv.org/pdf/2205.01247#page=2) separate decisions made with predicted worker speeds from the schedule possible once the true speeds are available. Their model commits to groups before assigning machines. Here we measure the effect of incorrect timings on individual task placements and launch orders. The models have different constraints and guarantees.

For the earlier order-only build we also replayed a separate set of 25,000 two-slot and 25,000 three-to-fifteen-slot forecasts using seed `5141731439`. We varied each worker’s duration once per queue. In the runs with more than two slots, uniform independent errors of up to 5% gave a mean of 99.63–99.68% of optimal ROI. At up to 20% error, the mean fell to 97.79–97.85% and the fifth percentile to 91.55–91.61%. Doubling the fastest eligible worker’s duration put the fifth percentile at 86.45–86.58%. Two-slot queues with up to 20% error averaged about 98.47%.

The lower comparison uses the relaxation for the actual durations. The upper comparison uses the best observed feasible schedule, including one planned with knowledge of actual durations. These are model ranges. A forecast error can reverse the benefit of an ordering change. Use recent timings from comparable inputs and inspect tail latency as well as the average.

### Planning time on long queues

For a fresh queue of more than 64 jobs on single-slot workers sharing fewer controller slots, the planner checks the first eight deadlines directly. A later deadline admits a new wave that fills one device until that time. With two slots, the rest fits on the second slot. With more slots, these long queues already use the aggregate capacity bound for pricing.

For any interval, multiplying its earliest time by the minimum charge available at its end gives a lower bound on the product. The planner skips the interval when even this optimistic result cannot win. Against sequential enumeration, a separate seed checked all counts and 64,391,948 launch rankings over 67,000 queues with up to 100,000 jobs. All agreed.

With 128 workers and 100,000 inputs on two shared slots, the median of six P95 planning times fell from 14.72 ms to 0.085 ms. The median of the individual runs’ P50 values fell from 36.6 to 23.2 microseconds. We alternated the two implementations, each compiled with `rustc -O -C debug-assertions=on`, using matching seeds, 100 warm-ups and 600 timed cases per run. Each run used zero-based indices 300 and 570 in the sorted sample. Only the deadline enumeration changed. The [mixed-queue benchmark](../crates/runtime/src/matrix/placement/oracle.rs) exercises the same distribution families. All these timings exclude worker I/O.

### Several slots per worker

A fresh online run can give each worker up to s slots under a smaller shared budget of k slots. The [planner](../crates/runtime/src/matrix/placement/parallel.rs) assumes an idle start, independent slots, stable service times, equal fees and one grant use per completion. Worker i has a per-job duration pᵢ and receives nᵢ tasks. It needs at least ⌈nᵢ/s⌉ waves of service. The busiest worker gives a lower bound P = maxᵢ pᵢ⌈nᵢ/s⌉. The total work W = Σᵢ nᵢpᵢ requires at least ⌈W/k⌉ time.

The [preemptive relaxation described by Karger, Stein and Wein](https://people.csail.mit.edu/karger/Papers/scheduling.pdf#page=14) motivates using both the busiest slot and total work. The [longest remaining processing time rule](https://web-static.stern.nyu.edu/om/faculty/pinedo/scheduling/schwiegelshohn2006.pdf#page=112) can preempt running jobs. Sundancer makes decisions only between whole jobs. A preemptive optimality result does not carry over.

**Which order should run?** For fixed counts, rotate starts on a device among s logical slots. At every launch the next logical slot must be free. A job still running there would imply at least s active jobs on that device, since subsequent jobs last just as long. At most s logical slots share the device's one grant. Its next slot has the greatest remaining work among its free slots. With r jobs still to assign, that work is pᵢ⌈r/s⌉. Pick the device with the largest such value and break ties by remaining total work, then load and declaration order.

**When can we skip the replay?** For each distinct duration d, at least one controller slot must handle ⌈N(d)/k⌉ of the N(d) jobs that take at least d. This gives a lower bound L = max(P, ⌈W/k⌉, max_d d⌈N(d)/k⌉) for those counts. To bound the new order from above, take the k largest durations in the multiset with min(s,nᵢ) copies of pᵢ per worker. Let their sum be B. The order finishes by U = max(P, ⌊(W+B)/k⌋).

To see why, suppose a logical slot is waiting with R work left at time t. Each of the k running jobs started on a logical slot that then had at least R work left. If one had started with less, every logical slot with at least R remaining must already have been running then. There were fewer than k such slots and their number can only decrease. Each therefore keeps its place while it still has that much work. None of them could be waiting at t.

All k controller slots have stayed occupied up to t because the number of unfinished logical slots never increases. Each running logical slot has used at most one job since its latest start. Thus W − kt ≥ kR − B, giving t + R ≤ (W+B)/k. On any logical slot, time plus remaining work increases only during waits. A slot that never waits finishes by P. Integer finish times give the stated floor.

**How much work does planning require?** The initial policy gives free capacity to the least occupied worker in declaration order. While that worker still has queued jobs it keeps its existing slots. The planner can jump between times when a worker gains a slot, redistributing its remaining jobs across those slots at equal intervals. The compact calculation matches the event simulation on 1,986,768 exhaustive three-worker cases and 131,120 additional random allocations with up to 128 workers and 100,000 tasks. These checks also compared two independent replay implementations and verified L and U.

For up to 256 tasks, the scheduler also tries plans on logical slots. A grant with c uses permits ⌈(c−j)/s⌉ tasks on logical slot j, starting at zero and stopping after min(s,c) slots. The planner tries the original counts and, if capacity permits, a new split. It merges the starts and checks the physical limits. A faster forecast can win only within the initial charge. A cheaper forecast must also finish on time.

For longer queues, the initial cost search accounts for the global work bound when pruning deadline intervals. It preserves the earliest device deadline on ties. If the chosen order takes longer than the projected minimum, the planner can now give additional jobs to cheaper devices. It replays that assignment and accepts only a strictly lower charge with no delay. Above 256 jobs it skips this extra price search within 1/128 of the initial relaxed time bound. Above 8,192 it also skips per-task replay within that margin. The original price search minimized the relaxed product, so a plan within that margin already earns at least √(128/129), about 99.61%, of the corresponding ROI bound. A strictly faster order can still follow directly from U. Other cases have no such blanket guarantee.

### Checking the multiple-slot model

We compared the new decisions to the original policy of giving each free slot to a least occupied eligible worker. All rows use a fresh start and fixed durations. The comparison policy and candidate each select an assignment, then an independent event loop runs their actual rankings. In the small grid we enumerated the possible worker sequences on three devices. For each sequence the next job can start as soon as both a worker slot and a controller slot are free, in nondecreasing order of start time. Advancing a start this way never delays a later job on that worker because the durations there are equal.

The grid covers durations of 1–6 time units, two or three slots per worker, eight combinations of grant limits, up to nine jobs and fees of 0, 1, 10 or 1,000. The planner reached the best ROI subject to matching or improving the original time and charge on all 240,192 queues. Removing those two constraints, it reached the optimum on 240,174, up from 196,253. In the 18 remaining cases a cheaper but later finish won. With eight jobs, four shared slots, durations of 2, 6 and 3, respective limits of 2, 3 and 8 and no fee, the earlier finish costs 8 × 28. Waiting longer costs 9 × 22. The first schedule earns 94.02% of the second's ROI.

For larger problems a lower bound on the product of time and charge gives an upper bound on ROI. At a proposed deadline, retain the shortest jobs available under the grant and worker limits, ignoring controller contention. Sorted by duration, any feasible set of the same size is at least as long at each position. We can therefore apply the total work and whole-job bounds to the retained set. For a positive integer d, the number of full d-unit pieces in all jobs cannot exceed k⌊T/d⌋ at finish time T. We also check the largest possible piece lengths ⌊pᵢ/j⌋ for j from 1 to 4.

For short queues we check each change of worker capacity and try to pack the jobs on k slots, ignoring which worker owns each job. If the 4,096-step search runs out of steps we allow the packing. For long queues we skip intervals using the earliest possible finish and the cheapest assignment at the end of the interval. We test piece lengths only when the initial bound leaves more than 1% of ROI unaccounted for. These relaxations can give an unattainable target. They are used to evaluate plans offline.

We used five seeds to develop the short-queue planner and two for the long one. We then used new seeds `6924611281` and `2174494291` for short queues and `8219471359` and `7102457189` for long queues. The samples include up to 128 devices with different grant limits. The short study covers 269,021 queues and the long one 61,400. The table shows only the additional seeds.

| Tasks per queue | Queues | Earlier finish | Lower charge | Both | ROI up at least 1% | Mean share of relaxed ROI bound, before → after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 3–256 | 76,850 | 58,951 | 5,445 | 5,105 | 53,916 | 92.0592% → 99.8285% |
| 257–100,000 | 30,700 | 28,753 | 1,413 | 1,400 | 27,542 | 85.2690% → 99.7852% |

No forecast finished later or cost more in these comparisons. The count below 95% of the relaxed bound fell from 43,036 to 53 short queues and from 24,765 to 18 long queues. Among the 53 short queues, tighter capacity checks, forced overlaps and integer scheduling ruled out an actual loss that large in 46. Three had cheaper, later alternatives and one a faster, more expensive option. For three others we constructed faster schedules with the same task counts. Across 190, 138 and 170 jobs these finish in 3,664, 3,629 and 2,546 time units instead of 4,060, 4,025 and 2,822. We verified each start against the grant limit, device availability and total concurrency. A feasible improvement does not establish optimality.

For short queues, the median P95 over the 14 groups rose from 2.3 to 332.5 microseconds. The corresponding timing excludes the independent simulation. At 100,000 tasks on 128 workers with two to eight slots each, the two 250-queue groups gave P95s of 5.37 → 0.054 and 5.89 → 0.053 ms. The selected counts were identical. Changing the order finished 487 of those 500 queues earlier. Their mean share of the relaxed ROI bound rose from 79.05% to 99.996%. Those timings include the price search and ranking preparation. They exclude the time to submit and execute 100,000 jobs.

In a separate test with 18,627 other queues we varied the actual service time per device after both plans were chosen. The lower end of each range uses an optimistic bound on the best product. The upper end uses the best feasible schedule observed, including a plan made with the true durations. The ranges bracket model quality, independently of uncertainty from sampling.

| Error in each worker estimate | Mean share of optimal ROI | Fifth percentile | Queues losing ROI against the previous policy |
| --- | ---: | ---: | ---: |
| None | 99.62–100% | 97.98–100% | 0 |
| Uniform up to ±5% | 98.92–99.36% | 95.76–97.01% | 196 |
| Uniform up to ±20% | 96.63–97.11% | 87.41–88.23% | 367 |
| Fastest worker takes twice as long | 93.63–94.03% | 65.28–65.33% | 760 |

With up to 20% error, 354 queues finished later and 177 became more expensive. Predictions do not account for contention between slots on the same computer, network delays or a change in load during execution. A mean near 100% on the fixed-time study cannot rule out substantial losses for a particular live run.

## Reproduce the results

The [benchmark guide](benchmarks.md) explains the workloads and price conversion. Recompute each table and inspect the two resource limits without launching workers. The final command exits unsuccessfully whenever at least one case fails the strict limits.

```sh
python3 -B dev/check_docs.py
python3 -B dev/v1/bench_replay.py docs/measurements/shared-macos-arm64.json
python3 -B dev/v1/bench_replay.py docs/measurements/control-macos-arm64.json --matched-blocks
python3 -B dev/v1/bench_replay.py docs/measurements/scheduler-macos-arm64.json \
  --max-cost-ratio 1 --min-speedup 1
```

The builds use `cargo build --release --locked -p sundancer-cli` with Rust 1.98.0. The table identifies the executables used in these trials. A different toolchain or path can change a binary digest.

| Revision | SHA-256 |
| --- | --- |
| Original `e99dabd` | `3af2c93be563f090339b1c2f2bea6958cb6015c385a482d05a791114d747d369` |
| 1.5 `6f81552` | `61e5a64006500c38800650affdd44f9f34679fd851da7a4147a322aaf599abd6` |
| Scheduler candidate | `e6ccbbefcecb24407b78ea63c6b30b45652a08ec77315fe10a77a6c3ad88b0cc` |

For fresh measurements put the original executable at `target/original`, the 1.5 reference at `target/v15` and the candidate in the usual release directory. The following commands use the same number of trials and block order.

```sh
candidate=target/release/sundancer
trials=20
measure_pair() {
  name=$1
  before=$2
  shift 2
  python3 -B dev/v1/bench.py --binary "$candidate" --reference-binary "$before" \
    --repeats "$trials" --block-size 5 --out "target/$name.json" "$@"
}
measure_pair scheduler target/original
measure_pair control target/v15
measure_pair grants target/v15 --suite grants
measure_pair wide target/v15 --suite local --matrix-tasks 64 --matrix-slots 4
measure_pair dispatch target/v15 --suite dispatch
measure_pair shared target/v15 --suite shared
printf '%s\n' '{"attempt":2}' > target/benchmark-high-price.json
measure_pair high target/v15 --suite shared --prices target/benchmark-high-price.json
measure_pair three-slots target/v15 --suite three-slots
measure_pair multi-slot target/v15 --suite multi-slot
measure_pair roi-short "$candidate" --suite matrix --optimize-roi
measure_pair roi-long "$candidate" --suite matrix --matrix-scale 10 --optimize-roi
measure_pair layered target/original --suite layered
trials=60
measure_pair repeat-grants target/v15 --suite grants
measure_pair repeat-wide target/v15 --suite local --matrix-tasks 64 --matrix-slots 4
```
