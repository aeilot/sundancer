# Scheduler and system benchmarks

[bench.py](../dev/v1/bench.py) starts temporary loopback fleets, runs real scripts, verifies their outputs and supplies fixed provider responses. It needs no model account. Compare the [1.5 measurements and earlier trials](benchmark-results.md) with the [release acceptance record](acceptance.md) before generalizing from a score.

## Compare two builds

Use one macOS or Linux host, a Rust toolchain, a C compiler and Python 3.9 or later. Save the old release binary at `target/sundancer-reference`. Use the same benchmark scripts and avoid compiling or running other loads during measurement.

```sh
cargo build --locked --release -p sundancer-cli
python3 -B dev/v1/bench.py --reference-binary target/sundancer-reference --repeats 20 --block-size 5 --out target/paired.json
```

The comparison runs four blocks of five measured trials per case and build. Each block creates a new fleet, warms it up once and alternates which build runs first. Inspect `reference` for raw baseline data and `blocks` for order and warm-ups. To retain a separate reference file, run the following pair.

```sh
python3 -B dev/v1/bench.py --binary target/sundancer-reference --repeats 20 --out target/reference.json
python3 -B dev/v1/bench.py --baseline target/reference.json --repeats 20 --out target/current.json
```

Omit the baseline for absolute rates and raw samples only. There are five measured trials by default. The initial `warmup` is excluded. P95 requires at least 20 samples. The two pipeline and three matrix cases alternate order within their suites.

| Suite | Timing boundary | Required verified work per trial |
| --- | --- | --- |
| `system` | Workspace initialization, pairing, connection, creating and pulling a 1 MiB snapshot, reuse, authorization, MCP submit, read, replay and accounting | Local and remote 64 KiB outputs with expected contents and digests. Replay keeps the original ID. |
| `chat` | First question through approval, two CPU measurements, analysis and follow-up. Exclude fleet setup. | Two measurements, expected analysis and answer, exactly three simulated calls and 4,500 deduplicated tokens. |
| `pipeline` | Creation through last controller update. Two slots, four independent stages and a four-stage chain, tested in both declaration orders. | Eight receipts with matching program and file digests in dependency order. |
| `matrix` | CLI launch through report creation and checks, including admission, connection, execution, file transfer and persistence. | By default eight outputs for eight distinct arguments with unique task and attempt IDs, expected bytes, correct receipts and no retries. |

In the conversation workload, each iteration of the [throughput script](../examples/throughput.sh) processes 1 MiB of zeros. Each measurement runs for at least one second. Verify the input digest, arguments and units, then recover a whole iteration count from the recorded rate and duration. `work_mib` sums the work for both measurements. `work_mib_per_s` divides that total by the wall time of the entire conversation. `work_mib_per_unit` is the median of the work divided by the cost of each trial. These counters describe the work performed. The aggregate score continues to count two verified measurements per trial.

The aggregate weights seven cases equally. Run subsets with `--suite`.

* `remote` puts all eight pipeline stages on a second loopback process. Both declaration orders check the actual target and model use on both nodes. These additional cases do not change the default weights.
* `grants` runs sixteen different programs on one worker with four parallel slots, first locally and then on a second loopback process. Sixteen finite grants are created outside the timed section. The harness compares preview and actual worker, grant, program digest and individual output digest. `preview_ms` and `run_ms` cover the time from preview through `job wait`. `finalize_ms` is the part of `run_ms` from the last process exit to the final controller update. Comparing these two timestamps requires a common clock. This suite does not affect the seven-case index.
* `layered` runs the [24-stage graph](../crates/runtime/src/pipeline/schedule/bench.rs) on six local slots. Each of eight leaves depends on twelve of sixteen roots. With equal durations, the first twelve roots can finish in two rounds, leaving the next four roots and two leaves for the third round. The last six leaves fill a fourth round. Total work proves that fewer rounds are impossible. The two workloads use script delays of 25 and 250 ms. The throughput reference assumes four rounds of the specified delay with no overhead. The cost reference charges for 24 attempts and 24 script delays. Each checks 24 distinct outputs, worker and grant identity, script digests and the ordering of all 96 dependency edges. Timing uses the same boundaries as `pipeline`. `first_leaf_ms` measures the offset of the first dependent dispatch. Neither workload changes the seven-case index.
* `local` isolates the single-node matrix with the same script and evidence checks as the aggregate.
* `snapshot` replaces the 1 MiB input with 64 distinct 16 KiB objects. Require 65 new objects including the script, then full reuse and two verified 64 KiB outputs. `snapshot_pull_ms` and `snapshot_reuse_ms` report both pulls. The score covers the entire operation.

The default local matrix has two 25 ms slots. Two-worker matrices have one 100 ms slot and one 400 ms slot. Online and offline cases share temporary workers. Verified warm-up and earlier results can inform [placement](scheduler.md#estimate-service-time). Without comparable history the scheduler uses occupancy.

`--matrix-tasks 64 --matrix-slots 4` runs 64 different inputs across eight slots. Supported ranges are 2–1,024 tasks and 1–128 slots per worker. The local case combines both workers' slot counts. Start small because high values consume processes and space. Every result must pass verification.

## Execution environments

[bench_execution.py](../dev/v1/bench_execution.py) selects one backend per invocation. The default workload has four arguments and two slots. Record grant creation, disposable container setup and the first batch separately. Later batches contribute to the median. P95 requires 20 measured batches. Timing starts at command launch and ends with the matrix report. Independently verify output, worker identity and backend before including a sample. Keep these measurements separate from the seven-case comparison.

```sh
python3 -B dev/v1/bench_execution.py --native --repeats 20 --out target/native.json
python3 -B dev/v1/bench_execution.py --docker-image alpine:3.23 --repeats 20 --out target/image.json
python3 -B dev/v1/bench_execution.py --docker-container alpine:3.23 --repeats 20 --out target/container.json
python3 -B dev/v1/bench_execution.py --microvm /path/to/local-oci --repeats 20 --out target/boxlite.json
```

The last three commands require the selected [runtime](execution.md) and prepared local images. Docker uses a local Unix socket. Here `--docker-container` creates a disposable offline container from the named image with `--init` to reap orphan processes. It reuses the container across batches and releases it at the end. BoxLite requires a native-architecture OCI layout. Choose `--delay-ms 25`, `250` or `1000` to vary the share of startup overhead. `--slots` limits total local concurrency. `--prices` accepts the file below.

## ROI index

If an output is missing, a duplicate runs, a digest is wrong or usage does not reconcile, reject the measurement. For a fixed workload let `V` be the verified script output count, `T` the median wall time in seconds and `C` the median modeled cost. Reprice raw measurements from both builds using the same rates.

```text
throughput = V / T
output_per_unit = V / C
ROI = 100 × sqrt((throughput / reference_throughput) × (output_per_unit / reference_output_per_unit))
```

The reference scores 100. Halving time and cost at equal output scores 200. The overall score is the equally weighted geometric mean across passed cases. Inspect per-case values because a faster run can mask higher cost. `--max-cost` and `--max-ms` reject any measured trial over its limit and suppress the aggregate. Limits are evaluated on complete trials. They do not interrupt running jobs.

For the full workload, `totals` sums every measured trial, including slow requests. It excludes warm-ups and setup outside the timer. `verified_per_s` divides the verified count by the sum of measured seconds. `verified_per_unit` divides the same count by total cost. Long and expensive tasks have more influence on these rates. A paired report includes the baseline in `reference.totals`. Replay recomputes `totals.reference` and `totals.candidate` from individual trials at the selected prices, even for older reports that lack totals.

Trial charges and the median of each group use decimal arithmetic. The same median cost can come from different pairs of middle observations. Test limits on the underlying values before rounding the table. The speed ratio uses the two wall times at the same verified output count.

With a baseline, `--max-cost-ratio 1 --min-speedup 1` requires each median cost to stay flat or fall and each throughput to stay flat or rise. Choose tolerances based on observed variance. With 20 or more trials on both sides, `roi_interval_95` gives a percentile interval from 1,000 resamples. Independently resample whole trials with replacement from each build to keep paired time and cost observations intact. These intervals cannot eliminate drift in system load.

Default prices are 0.01 per attempt, 1 per worker-second and 1 per thousand tokens of each type. Sum elapsed worker time even for concurrent tasks. Input, cached input, cache writes and output are counted separately. Override any subset using `--prices prices.json`.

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

To compare the default and [cost-aware schedules](scheduler.md#balance-cost-and-completion-time) on the same binary, run this command.

```sh
python3 -B dev/v1/bench.py --suite matrix --optimize-roi --reference-binary target/release/sundancer --matrix-scale 10 --repeats 5 --out target/roi.json
```

`--optimize-roi` converts the fixed attempt cost into equivalent worker milliseconds rounded to the nearest integer, with half milliseconds rounded up, for shared candidate matrices. The reference and local cases retain the default policy. Scoring uses the original prices.

These prices measure relative resource efficiency. They omit controller CPU, idle hardware, network, storage and actual provider charges. Use the recorded binary digest, host and raw trials to evaluate reproducibility. Measure wide-area latency and production model quality independently.

## Recalculate from recorded trials

Use [bench_replay.py](../dev/v1/bench_replay.py) with the paired JSON from `--reference-binary`. It checks that both builds used comparable workloads, complete blocks, trial counts and accounting, then recomputes the summaries directly from the samples. It launches no workers. Unspecified prices and thresholds retain their recorded values.

```sh
python3 -B dev/v1/bench_replay.py docs/measurements/1.5.0-macos-arm64.json
python3 -B dev/v1/bench_replay.py target/paired.json
python3 -B dev/v1/bench_replay.py target/paired.json --prices prices.json --max-cost-ratio 1 --min-speedup 1
```

`speedup` and `output_per_unit_ratio` are the geometric means of throughput ratios and verified output per unit of cost, respectively. With more than one block, `roi_without_block` drops the same block from both sides and recomputes the entire index. A single anomalous block can be visible in this comparison. Any failed threshold suppresses the aggregate index and gives a nonzero exit status.

Repricing holds placement fixed. To check how new prices change placement, repeat the matrix run with `--prices` and `--optimize-roi`.

## Model bounds

```sh
cargo test --locked --release -p sundancer-runtime --lib bench_ -- --ignored --nocapture --test-threads=1
cargo test --locked --release -p sundancer-runtime --lib stress_joined_dags -- --ignored --nocapture --test-threads=1
cargo test --locked --release -p sundancer-runtime --lib stress_gated_dags -- --ignored --nocapture --test-threads=1
cargo test --locked --release -p sundancer-runtime --lib stress_wide_dags -- --ignored --nocapture --test-threads=1
cargo test --locked --release -p sundancer-runtime --lib stress_layered_dags -- --ignored --nocapture --test-threads=1
python3 -B dev/v1/test_bench.py
python3 -B dev/v1/bench.py --suite matrix --matrix-scale 10 --repeats 3 --out target/long.json
```

The Rust checks compare production scheduling functions to independently enumerated or constructed objectives. A discrepancy fails the test.

| Check | Fixed model | Reference objective |
| --- | --- | --- |
| [Grant assignment](../crates/runtime/src/pipeline/schedule/bench.rs) | Four ready stages, four one-use devices and all nonempty candidate sets, 50,625 cases | Maximum assignable count |
| Single slot | Four ready stages, three devices with 1–3 uses and all nonempty choices, 64,827 cases | Retain the optimum after the first dispatch |
| Single root | A single ready stage can use any of three grants. Three later stages have nonempty choices. Each grant has 1–3 uses, 9,261 cases. | Preserve the assignable count when choosing the first target |
| Reassigned grants | Five stages on one device with six grants. Test every preference order and either one use per grant or one extra use on any grant, 2,016 cases. | Preserve the first feasible assignment in stage and preference order after a swap |
| Six-stage DAG | 32,768 edge sets under fixed topological numbering, tested on two, three and four slots with sufficient grants | Minimum completion rounds |
| [Twelve-stage DAG](../crates/runtime/src/pipeline/schedule/rounds.rs) | 6,000 seeded graphs across densities with three slots and sufficient grants | Compare with independent minimum-round search. Bounded search can retain the initial priority. |
| Thirty-two-stage DAG | 7,500 seeded graphs, shuffled declarations, 3, 4, 5, 6 or 8 slots. Of these, 4,500 include two serial steps after a join. | Construct full batches, add dependencies between batches, use group count plus serial tail as the lower bound |
| [Shared queue](../crates/runtime/src/matrix/placement.rs) | Two workers, durations and grant counts 1–8, slots 1–4, all feasible job counts, 147,456 cases | Minimize completion time, then total service time |
| ROI | Same inputs with fixed costs 0, 1 and 10, 442,368 cases | Minimize time × cost, then completion time |
| [Three partly occupied workers](../crates/runtime/src/matrix/placement/oracle.rs) | Duration 1–4, existing work and remaining grants 0–2, slots 1–3. Test four objectives on 419,904 feasible inputs. | Enumerate all assignments, preserve dispatched work and respect capacity, 1,679,616 checks |

The separate `stress_joined_dags` run covers 650,000 graphs overlapping the 32-stage test. `stress_gated_dags` covers 200,000 graphs in two batches. Each stage in the second batch depends directly or indirectly on the entire first batch. The two lower bounds add. More generally, if `k` distinct descendants each need at least `h` rounds from their own start to finish their downstream work, a stage needs at least `h + ceil(k / slots)` rounds from its start. Shared descendants count once for each value of `h`.

`stress_wide_dags` varies the number of successors that can start in the second round and how much their prerequisites overlap. It covers 80,000 graphs. The regular test also covers 56 deterministic cases with 3–14 slots. With `w` slots, `q` roots and `w + 1` leaves, where `w < q < 2w`, total work requires at least three rounds. For these inputs there is at least one leaf with at most `w` parents. Start all its parents in the first round and fill the remaining slots with other roots. Run that leaf and the remaining roots in round two. The last `w` leaves fit in round three.

`stress_layered_dags` tests 200,000 graphs in five groups of 40,000 with different parent counts and degrees of overlap. Each graph fills four to eight rounds. Every dependency goes to an earlier round, so the constructed schedule attains the lower bound from total work. The generator then shuffles the declaration order. The regular suite covers two patterns of overlapping dependencies with and without a shared final stage.

Microbenchmarks time priority construction and candidate assignment on a fixed resource snapshot separately. Each case reports P50 and P95 over 1,000 calls after 100 warm-ups. They exclude device probes, database checkpoints and network time. Live pipelines fill slots as they free up. The `batches` estimate uses controller timestamps and can differ from synchronized rounds.

For two default matrix workers, assigning `n` jobs to the faster one yields `max(100n, 400(8−n))` ms before overhead. Enumerating 0 through 8 gives a 7:1 split at 700 ms. The local ideal is 100 ms. Use `--matrix-scale 5` or `10` to lengthen all sleeps.

* `ideal_throughput_fraction` is the ideal shortest time divided by the observed median.
* `ideal_roi_fraction` is the square root of the ideal minimum `T × C` divided by the measured product. With default prices the best product puts all eight jobs on the faster worker, taking 100 ms longer than the fastest split.
* `measured_floor_ms` is the larger of the longest individual duration and the largest per-device total service time divided by that device's slots. `service_fraction` divides that bound by observed duration. Slower scripts or poor placement can raise this fraction. Read it with throughput and cost.

Model assumptions exclude many operational costs. Real admission, authorization, recovery and verification remain active in end-to-end tests.

## Design references

* [Coffman, Sethuraman and Timkovsky](https://www.cs.columbia.edu/~coffman/webpapers/cst.pdf#page=3) describe reverse successor labeling. Sundancer uses it for ready priorities with bounded search for shorter schedules.
* [Orr and Sinnen](https://arxiv.org/pdf/1901.06899#page=21) examine duplicate states in task scheduling. In the wide-graph comparisons, checking capacity after deferring a ready task reached the same known optima as grouping equivalent choices. For layered graphs the same ready set can recur over consecutive rounds. The search batches full rounds only when newly available stages cannot improve the schedule or can safely wait.
* [Sparrow](https://cs.stanford.edu/~matei/papers/2013/sosp_sparrow.pdf#page=5) motivates measuring both queue delay and idle slots. Online placement changes only undispatched work.
* [Drizzle](https://people.eecs.berkeley.edu/~alig/papers/drizzle.pdf#page=2) motivates testing preassignment. Individual grants, identities, results and retries remain separate.
* [Firmament](https://www.usenix.org/conference/osdi16/technical-sessions/presentation/gog) addresses placement through minimum-cost maximum flow. With at most 32 stages Sundancer checks assignment cardinality using augmenting paths and independent enumeration.
* [Gavel](https://www.usenix.org/conference/osdi20/presentation/narayanan-deepak) motivates workload-specific rates. Sundancer estimates duration only from comparable program and input receipts and reports both verified rates.
