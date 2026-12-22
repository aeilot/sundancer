# Scheduling and orchestration measurements

## 1.5 release candidate on macOS

On December 22, 2026, the published 1.4.0 binary and a [local 1.5.0 build](https://github.com/aeilot/sundancer/commit/7432e9cfbc3888d6d5e8311092afb590e97a369d) ran on the same ten-core Apple M4. Both returned **880 verified results from 880 attempts**, excluding warm-ups. In each case the harness measured 20 trials per build in four blocks of five, alternating the build that ran first. The workers used loopback, the scripts ran locally and agent responses came from fixtures. Compilation and other developer tests ran on the shared host during parts of this measurement. The results describe this build and environment. They cannot isolate the cost of each individual change. The [release checks](acceptance.md) cover packaged binaries separately.

Read each pair from 1.4.0 to 1.5.0. Cost uses [illustrative resource prices](benchmarks.md), with one fixed charge per attempt plus worker time and reported token counts. The throughput column divides the candidate rate by the reference rate. The index combines throughput and output per cost unit, with 100 for the reference. Each interval resamples whole trials for that case.

| Workload | Median ms | P95 ms | Median cost | Throughput | ROI with 95% interval |
| --- | ---: | ---: | ---: | ---: | ---: |
| System and MCP | 335.5 → 301.8 | 345.6 → 379.1 | 0.0300 → 0.0300 | 1.11× | 105.4 (93.2–107.9) |
| Conversation with fixed replies | 2221.4 → 1553.9 | 2389.8 → 1644.0 | 6.5890 → 6.5970 | 1.43× | 119.5 (117.4–122.3) |
| Independent stages first | 2385.0 → 128.5 | 2516.0 → 163.0 | 0.1210 → 0.1115 | 18.56× | 448.8 (397.0–494.3) |
| Dependency chain first | 1649.0 → 129.0 | 1666.0 → 171.0 | 0.1190 → 0.1105 | 12.78× | 371.0 (324.9–401.2) |
| Two workers online | 2809.9 → 926.2 | 2828.1 → 982.6 | 2.1935 → 1.5895 | 3.03× | 204.6 (203.0–214.7) |
| Two workers planned offline | 2425.8 → 969.6 | 2441.3 → 1018.1 | 2.2070 → 1.3015 | 2.50× | 206.0 (202.7–208.5) |
| Two local slots | 2283.8 → 261.6 | 2318.5 → 286.2 | 0.3865 → 0.3890 | 8.73× | 294.5 (287.1–307.4) |

| All measured trials | 1.4.0 | 1.5.0 |
| --- | ---: | ---: |
| Trials | 140 | 140 |
| Verified outputs | 880 | 880 |
| Attempts | 880 | 880 |
| Simulated calls | 60 | 60 |
| Reported fixture tokens | 90,000 | 90,000 |
| Timed seconds | 282.00 | 86.40 |
| Worker seconds | 133.764 | 102.106 |
| Modeled cost | 232.564 | 200.906 |
| Outputs per second | 3.12 | 10.18 |
| Outputs per cost unit | 3.78 | 4.38 |

For this workload mix, 140 measured trials took 282.00 seconds on 1.4.0 and 86.40 seconds on 1.5.0. That gives **3.26× the verified output per second** over the full batch. Both totals include slow trials and exclude setup and warm-ups. Worker times can overlap.

The system and MCP case had a lower median but a higher P95, from 345.6 to 379.1 ms. Its interval includes the reference score. Repeat the test on an idle host before relying on a latency reduction for that case.

The geometric mean throughput ratio was **4.25×** and the output-per-cost ratio was **1.15×**. The equally weighted index was 221.4. The four blocks scored 229.1, 229.6, 209.9, 207.1. Omitting any one block produced an index between 210.9 and 227.7. The strict per-case check below **rejects this run**. Median cost rose by 0.12% for `chat` and 0.65% for `local`. Every median throughput improved.

The conversation workload returned two measurements per trial with three simulated model calls and 4,500 tokens. The median amount of work across the two scripts changed from 84 to 80 MiB per trial. Median throughput across the full conversation changed from 37.1 to 52.1 MiB/s. The median work per modeled cost unit changed from 12.7 to 12.2 MiB. These counters use actual loop iterations. They do not estimate model quality, network latency between computers or the cost of a subscription.

### Recheck the data

The [paired samples](measurements/1.5.0-macos-arm64.json) include both binary digests, the prices, measured trials and excluded warm-ups. Recompute the results from a checkout without starting a worker. The second command exits unsuccessfully if any workload costs more or has lower throughput.

```sh
python3 -B dev/v1/bench_replay.py docs/measurements/1.5.0-macos-arm64.json
python3 -B dev/v1/bench_replay.py docs/measurements/1.5.0-macos-arm64.json --max-cost-ratio 1 --min-speedup 1
```

The documentation check rebuilds the table from individual trials and compares it with this page. Replaying these rows cannot revalidate files from the original run. For fresh evidence use the [paired procedure](benchmarks.md#compare-two-builds).

Two earlier local pilot runs at different development revisions scored 206.5 and 225.1. The first exceeded the reference median cost for the system and independent-stages-first workloads. The second overlapped other local activity. Both predate the CPU work counters. A later run under concurrent development activity scored 223.1. Replaying that run exposed a false regression from averaging binary floating point prices. The middle observations for the two builds had the same median worker time of 2,063 ms and the same cost of 6.583. The scoring code now keeps decimal prices through the median. These pilot trials are excluded from the table above.

## Historical development runs

The first comparison ran on December 22, 2026 on one 10-core arm64 Mac. Each build, `e99dabd` and `9414d42`, delivered 880 verified outputs. Across seven equally weighted workloads, the **ROI index rose from 100 to 221.6**. The geometric mean throughput ratio was 4.07 and the geometric mean output-per-cost ratio was 1.21. Reduced polling and shifting work toward faster workers accounted for much of the observed improvement.

## Seven workloads

Both builds used the same [workloads and prices](benchmarks.md). Each case had 20 measured trials per version in four blocks with alternating execution order and an additional warm-up in each block. Times are milliseconds, read as baseline → candidate. Output counts are per trial. Parentheses give 95% intervals from resampling whole trials.

| Workload | Outputs | Median | P95 | Median cost | Throughput ratio | ROI |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| System and MCP | 2 | 359 → 307 | 532 → 424 | 0.0310 → 0.0300 | 1.17× | 109.8 (100.9–119.7) |
| Conversation and orchestration | 2 | 2263 → 1515 | 2626 → 1628 | 6.5805 → 6.5890 | 1.49× | 122.2 (119.7–123.7) |
| Independent stages declared first | 8 | 2369 → 152 | 2488 → 199 | 0.1180 → 0.1075 | 15.58× | 413.6 (390.1–436.7) |
| Dependency chain declared first | 8 | 1612 → 162 | 1647 → 231 | 0.1155 → 0.1060 | 9.98× | 329.8 (305.5–356.8) |
| Online two-worker matrix | 8 | 2774 → 951 | 2805 → 967 | 2.1710 → 1.2615 | 2.92× | 224.0 (221.0–225.9) |
| Offline two-worker matrix | 8 | 2410 → 937 | 2438 → 966 | 2.1745 → 1.2660 | 2.57× | 210.2 (208.7–211.7) |
| Two local slots | 8 | 2265 → 251 | 2345 → 286 | 0.3665 → 0.3575 | 9.03× | 304.2 (297.0–311.2) |

Scored independently, the four blocks produced 224.4, 227.3, 209.2 and 217.5. The overall index uses all samples. The conversation workload fixed three simulated model calls and 4,500 tokens. Median cumulative script time increased by 8.5 ms, raising modeled cost by 0.13%. A requirement that every median cost stay flat or decrease (`--max-cost-ratio 1`) would reject this result.

### Remote pipeline on loopback

All eight stages ran on a second loopback node. Twenty trials per case per version yielded 320 additional verified outputs per version. With independent stages declared first, the median fell from 2632 ms to 150 ms and P95 from 2668 ms to 158 ms. With the dependency chain declared first, the median fell from 1745.5 ms to 146.5 ms and P95 from 1772 ms to 156 ms. The combined ROI of 391.9 is reported separately from the seven workloads. Both versions differ in scheduling, progress notifications and connection management, so this comparison cannot isolate connection reuse.

## Interpreting the model bounds

The scheduler passed 2,505,957 [objective checks](benchmarks.md#model-bounds) under fixed durations, grants and slots. Each pricing objective on the same input counts separately. The largest graph test constructs a feasible schedule and proves the minimum round count from the work and the serial tail.

A separate set of 650,000 graphs joined branches before two serial steps. The earlier search took one extra round on 55 inputs. After rejecting choices that would miss a remaining stage's latest feasible round, all graphs in this set reached the known minimum with the same budget of 4,096 subsets. This set overlaps earlier cases. Bounded search can still miss an optimum on other inputs.

Two workers slept for 100 ms and 400 ms per job. Moving from a 4:4 to a 7:1 split achieved 73.6% of ideal throughput online and 74.7% offline. Based on measured service times and actual placement, service shares were 80.8% and 83.1%. The two-slot local run used 25 ms sleeps with a 100 ms ideal makespan. Observed throughput reached 39.8% of that ideal. Measurements include startup, supervision, authorization, persistence and collection.

## Speed and cost objectives

For `9414d42`, increase worker durations to 1 s and 4 s. Score each policy five times with eight verified outputs per trial. Ideal throughput and ideal ROI use their respective optima over all placements with coordination overhead removed. These percentages use different denominators from the version comparison above.

| Mode | Policy | Fast / slow | Median | Median cost | Ideal throughput attained | Ideal ROI attained |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Online | Default | 7 / 1 | 7.304 s | 11.188 | 95.8% | 88.9% |
| Online | `--roi` | 8 / 0 | 8.381 s | 8.171 | 83.5% | 97.2% |
| Offline | Default | 7 / 1 | 7.276 s | 11.188 | 96.2% | 89.1% |
| Offline | `--roi` | 8 / 0 | 8.288 s | 8.174 | 84.5% | 97.7% |

At these speeds and prices, `--roi` reduced cost by about 27% and added about one second. The ideal fastest placement takes 7 s at a cost of 11.08. The ideal ROI placement takes 8 s at a cost of 8.08 and has a smaller time–cost product. Changing speeds, prices or parallelism requires a new calculation. Online and offline runs shared warm-up history. A first run without comparable receipts lacks this information.

## Isolated changes

Each experiment changed one component and alternated execution order. Each reference scores 100. Optimizations overlap in the waits they remove, so multiplying the speedups would overstate the result. Times are milliseconds.

| Change | Trials per build | Median | P95 | ROI and 95% interval |
| --- | ---: | ---: | ---: | ---: |
| Refill slots before local collection, 8 tasks on 2 slots | 60 | 262.2 → 240.6 | 285.6 → 254.4 | 104.4 (103.0–105.8) |
| Refill slots before local collection, 16 tasks on 4 slots | 60 | 314.7 → 293.6 | 404.0 → 353.5 | 103.9 (102.6–105.7) |
| Refill slots before local collection, 64 tasks on 8 slots | 20 | 898.2 → 824.1 | 1082.0 → 895.8 | 104.7 (103.6–107.5) |
| Local queue acknowledgement, independent stages first | 60 | 152 → 127 | 266 → 197 | 109.7 (105.9–117.5) |
| Local queue acknowledgement, dependency chain first | 60 | 153 → 127 | 249 → 197 | 110.0 (106.7–117.6) |
| Remote queue acknowledgement, independent stages first | 60 | 149 → 134.5 | 163 → 154 | 104.8 (103.6–106.1) |
| Remote queue acknowledgement, dependency chain first | 60 | 151 → 132 | 164 → 158 | 106.4 (103.5–107.3) |
| Concurrent snapshot pull, 64 inputs | 20 | 682.9 → 613.7 | 708.1 → 667.0 | 106.3 (104.7–108.7) |
| Concurrent snapshot pull, one input | 20 | 304.4 → 297.2 | 310.9 → 305.4 | 101.2 (100.8–101.9) |

The initial 20-trial remote queue comparison scored 98.8. Both intervals included 100. The table reports 60 additional independent trials. All 12 subsequent remote blocks scored above 100 in aggregate. In both cases per-batch cost rose from 0.105 to 0.106. Local background load varied materially during this period, with a regression in one of the 12 local blocks.

The input size stayed at 1 MiB. Pulling 64 files and the script for the first time went from 345.2 ms to 279.5 ms. Reuse went from 28.3 ms to 26.2 ms. With a single input and script, the first pull went from 33.8 ms to 29.0 ms. Up to four distinct objects transfer concurrently. Each retains its own authorization check, partial file, flush and digest check.

Three alternatives were also measured on 8, 16 and 64 tasks. The tests parallelized local file synchronization, the three report writes or process launch. All nine ROI intervals included 100. None of those changes was adopted.

## Execution environments

The isolated 1.5 source tree used `887d3b6` with the concurrency and placement changes under test. Each batch used four distinct arguments on two slots. Docker and BoxLite used the same local arm64 Alpine 3.23 image. Every batch launched a new matrix. Each container reuse series created a disposable container once. BoxLite created a fresh VM per task. Each backend delivered 100 scored outputs plus eight verified outputs from the initial batches.

| Environment | 25 ms initial batch | 25 ms median / P95 | 25 ms cost | 1 s median | 1 s cost | ROI relative to native, short / long |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Native | 145 ms | 138 / 144 ms | 0.1860 | 2.161 s | 4.105 | 100 / 100 |
| Fresh container | 537 ms | 443 / 490 ms | 0.7915 | 2.672 s | 5.180 | 27.1 / 80.1 |
| Reused disposable container | 301 ms | 291 / 382 ms | 0.4780 | 2.349 s | 4.501 | 43.1 / 91.6 |
| BoxLite | 3,008 ms | 1,971 / 2,032 ms | 3.8470 | 4.620 s | 9.071 | 5.8 / 46.0 |

Each environment had 20 scored batches of 25 ms jobs and five batches of 1 s jobs. Creating the reusable container added 115 and 129 ms respectively. Grant creation and the first batch are excluded from medians. Native scores 100 at the same script duration. No value was assigned to isolation. Container modes had different resource limits. These numbers estimate overhead for this workload. The scheduler cannot use them to override an approved environment.

In the initial reuse test, `sleep` was PID 1. Batch 13 returned `timeout: fork: Resource temporarily unavailable` and delivered only three outputs. The entire series was discarded. A separate replay of 40 jobs left 40 defunct `timeout` processes after two seconds. With `--init` all were reaped within one second. Both comparisons used the same limit of 64 processes. The table uses the complete rerun.

Run the four [execution benchmarks](benchmarks.md#execution-environments) and repeat each with `--delay-ms 1000 --repeats 5` and a separate output file. The SHA-256 of this development binary was `bb2201a7651da21cafe24b7a14e83ce37acdcdfbb55e6c81169ec8408cd08b6d`.

## Reproduce the historical comparison

The two main comparisons used Rust release builds on macOS 27.2.1. Both binaries identified themselves as `sundancer 1.4.0`. Distinguish them by commit and executable digest. Platform, toolchain and build paths can change these digests.

| Commit | Executable SHA-256 |
| --- | --- |
| `e99dabd` | `3af2c93be563f090339b1c2f2bea6958cb6015c385a482d05a791114d747d369` |
| `9414d42` | `b6bd1bb507c6c2400905a8af7898590800207bb31965d079c73db678e5af00e6` |

Build both revisions, save the executables at the paths below and use the scripts from `9414d42`.

```sh
python3 -B dev/v1/bench.py --binary target/current --reference-binary target/reference \
  --repeats 20 --block-size 5 --out target/paired.json
python3 -B dev/v1/bench.py --binary target/current --reference-binary target/reference \
  --suite remote --repeats 20 --block-size 5 --out target/remote.json
python3 -B dev/v1/bench.py --binary target/current --reference-binary target/current \
  --suite matrix --matrix-scale 10 --optimize-roi --repeats 5 --block-size 3 --out target/long.json
```

Loopback covers local and cross-process execution. Prices are 0.01 per attempt, 1 per worker-second and 1 per thousand tokens in each category. Controller, network and idle costs are excluded. Measure wide-area transport, model quality and provider bills separately in the intended environment.
