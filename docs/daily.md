# Operating a laptop and workstation

These procedures use the same Sundancer 1.5 build on both devices and the `examples/` directory from that release. The examples use no language model. They require Python 3 and `jq` on the controller. The worker needs the interpreter for its approved job.

The helper [daily.py](../examples/daily.py) prints a plan, verifies completed work or keeps an optional local journal. It never creates an authorization or starts a task. Review the JSON from `pipeline preview` before running `pipeline start`.

For 1.6, [project CI](projects.md) automates the snapshot, grant requests, launch and per-worker checks. The manual steps below remain useful when inspecting individual grants and receipts.

## Prepare the devices

1. [Pair once](quick-start.md#pair-once). Start the worker on each device with `/node`. Check `sundancer node status` after replacing an executable.
2. Run `sundancer node id` on each machine and compare the full IDs against the paired entries. Record the laptop ID as `CONTROLLER` and the workstation ID as `STATION` in the respective shells. These are public identities. Never paste a private invitation into a shell command.
3. Use two new working directories for the first trial. Keep `SUNDANCER_HOME` on each device stable across restarts. Commands below assume a shell in the repository or the extracted archive.

On the laptop, enter the workstation's full ID when `read` waits for input.

```sh
CONTROLLER=$(sundancer node id)
read -r STATION
```

On the workstation, enter the laptop's full ID.

```sh
STATION=$(sundancer node id)
read -r CONTROLLER
```

## Run the same tests on two machines

The example runs [a shell test suite](../examples/ci-tests.sh) on the laptop and a Linux workstation. Both stages use the same content-addressed snapshot. It contains only the runner, the test and the code under test. Inspect all three files before granting access. Native tests have the worker account's file and network access.

**On the laptop**, create the snapshot and share it for 15 minutes with the workstation. A share grants access to copied files. It does not permit execution.

```sh
SNAP=$(sundancer snapshot create --file ci.sh=examples/ci.sh \
  --file project/squares.sh=examples/squares.sh \
  --file project/tests/check.sh=examples/ci-tests.sh | jq -er .id)
sundancer snapshot verify "$SNAP" --exact
SHARE=$(sundancer snapshot share "$SNAP" --peer "$STATION" --ttl 900 | jq -er .id)
printf '%s\n' "$SHARE" "$SNAP"
```

**On the workstation**, enter the share ID and expected snapshot ID on separate lines. If there is no usable stored route, add `--via HOST:PORT --no-mdns` to `snapshot pull`.

```sh
read -r SHARE
read -r EXPECTED
SNAP=$(sundancer snapshot pull --from "$CONTROLLER" --share "$SHARE" | jq -er .snapshot)
test "$SNAP" = "$EXPECTED" && sundancer snapshot verify "$SNAP" --exact
sundancer snapshot show "$SNAP"
```

Stop on a mismatch. Inspect each file against an independently trusted checkout or its reviewed digest. A matching hash confirms the selected bytes, without assessing the code. This example uses copied files only. External bindings can differ by host.

**On the laptop**, end the share after the successful transfer. Existing copies remain available.

```sh
sundancer snapshot revoke "$SHARE"
```

**On each device**, approve one execution of the shell suite by this controller. Both owners choose the same grant name. Only `ci.json` is declared as output. Authorized callers may also read process logs, so keep credentials out of test output.

```sh
sundancer grant add --peer "$CONTROLLER" --mission ci --id ci \
  --snapshot "$SNAP" --run ci.sh --interpreter /bin/sh --arg shell \
  --output ci.json --max-runs 1 --timeout 120 --ttl 3600
```

**On the laptop**, use a fresh ID for a new operation. Keep this ID for recovery. The plan contains one host stage and one worker stage. Confirm both resolved identities, `budget.status` equal to `sufficient`, one allowed attempt per stage and zero agent calls.

```sh
RUN=ci-first
python3 examples/daily.py ci "$RUN" "$SNAP" --peer "$STATION" --suite shell > ci-plan.json
sundancer pipeline preview ci-plan.json
```

After review, start the controller. Inspect the same run until its state is `succeeded`.

```sh
sundancer pipeline start ci-plan.json
sundancer pipeline status "$RUN"
```

Verify recorded attempt IDs, snapshot ID, script digest, exit status, worker count, output sizes and SHA-256 digests.

```sh
python3 examples/daily.py verify "$RUN" --journal ./field-log
sundancer pipeline read "$RUN" worker ci.json
```

Repeating `verify` records one successful run. To test another source revision, create a new reviewed snapshot, grant fresh IDs on both workers, pass the chosen common name to `--grant` and select a fresh run ID. An existing pipeline ID cannot refer to a different plan.

### Use a real repository

Prepare a clean, reviewed `project/` directory containing only required files. Use `--file project=./project` instead of the two sample project files. Exclude credentials, hidden paths, build products, caches, symlinks and proprietary data. The [snapshot reference](vfs.md) lists file name and size limits. Ensure the same compiler and dependency versions are available where needed.

| Value for both `grant add --arg` and `daily.py ci --suite` | Operation in `project/` |
| --- | --- |
| `python` | Discover standard-library unit tests under `tests/`. Require a successful run and at least one passing test on each worker. Skipped and expected-failure cases alone cannot qualify |
| `cargo` | Run `cargo test --locked --offline --workspace` with a committed lock file and a populated local cache. Require at least one pass in the standard Rust test summaries on each worker |
| `shell` | Run `/bin/sh -eu tests/check.sh` |

The grant restricts which suite runs. Review code executed by the suite, including build scripts. An offline Cargo resolver cannot prevent a test from using the network. The snapshot runner uses native execution in this release.

### Check the meaning of an output

The Python and Cargo runners write the number of successful tests to `ci.json` as `tests_passed`. Empty suites and suites that only skip tests fail. Cargo must exit successfully even when earlier targets passed. The runner sums standard libtest summaries across targets and doctests. A custom harness without recognizable summaries needs its own reviewed check. The shell suite relies on the exit status of `tests/check.sh` and makes no claim about a test count.

After checking the original receipt and file digest, `verify` applies all requested rules to **each** worker. For example, require ten passes on both workers in a Cargo or Python run.

```sh
python3 examples/daily.py verify "$RUN" --min-passed 10 --require arch --journal ./field-log
```

Use `--require FIELD` for a non-null top-level field, `--range FIELD MIN MAX` for a finite number within inclusive bounds and `--samples FIELD N` for an array of exactly N elements. Repeat rules to require several checks. A retrieval run with three queries can use `--samples matches 3 --range k 1 10`. A missing counter fails `--min-passed`, including for shell jobs. Checks do not start jobs. A failed check exits with an error and adds no success record. A journal counts runs verified at least once. Recheck the current policy before using a result.

### Test Sundancer itself

This variant uses the repository checkout on the laptop. Both workers need Python 3.9 or later. The outer suite remains `shell`. It runs the benchmark accounting tests, including a check that a verified receipt matches the actual downloaded file. The tests require no registry access, model account or GPU.

Assemble a small project from the reviewed modules. The archive alone does not contain these development tests.

```sh
PROJECT=$(mktemp -d)
mkdir -p "$PROJECT"/dev/v1 "$PROJECT"/dev/m6 "$PROJECT"/examples "$PROJECT"/tests
cp dev/v1/bench.py dev/v1/bench_replay.py dev/v1/bench_policy.py \
  dev/v1/bench_chat.py dev/v1/chat.py dev/v1/pipeline.py dev/v1/test_bench.py "$PROJECT/dev/v1/"
cp dev/m6/host.py dev/m6/lab.py dev/m6/verify.py dev/m6/terminal.py "$PROJECT/dev/m6/"
cp examples/agent.py "$PROJECT/examples/"
cat > "$PROJECT/tests/check.sh" <<'SH'
set -eu
cd dev/v1
python3 -B - <<'PY'
import unittest
import test_bench

suite = unittest.defaultTestLoader.loadTestsFromModule(test_bench)
if not suite.countTestCases():
    raise SystemExit("No accounting tests found")
result = unittest.TextTestRunner(verbosity=2).run(suite)
if not result.wasSuccessful() or result.skipped:
    raise SystemExit("Accounting suite incomplete")
PY
SH
SNAP=$(sundancer snapshot create --file ci.sh=examples/ci.sh \
  --file "project=$PROJECT" | jq -er .id)
sundancer snapshot verify "$SNAP" --exact
```

Continue from the share step in [the two-machine procedure](#run-the-same-tests-on-two-machines). Review this snapshot and use a fresh grant and run ID. For example, use `--id ci-sundancer` in each grant, and `--grant ci-sundancer` when generating the plan. Inspect both receipts and verify both outputs before recording the work as successful.

## Query an existing embedding index

Use [retrieval.py](../examples/retrieval.py) when document vectors already live on the workstation. It computes cosine similarity in blocks on CUDA or Metal, then returns row numbers and scores. The source documents stay on the workstation. Embeddings and rankings may themselves be sensitive.

The worker needs a Python environment with NumPy and PyTorch and a working GPU backend. The input files must be two-dimensional, finite, nonzero float32 vectors of equal width. Use up to 4,096 columns, one million corpus rows and 256 query rows. Each array is limited to 512 MiB and the snapshot must fit the local storage limits. Row indices start at zero. Equal scores at a cutoff may select different rows on different backends.

**On the GPU worker**, review the script and input files. Use the absolute interpreter from the intended environment. These files remain on the worker and do not need a share.

```sh
GPU_SNAP=$(sundancer snapshot create --file retrieval.py=examples/retrieval.py \
  --file corpus.npy=corpus.npy --file queries.npy=queries.npy | jq -er .id)
sundancer snapshot verify "$GPU_SNAP" --exact
sundancer grant add --peer "$CONTROLLER" --mission retrieval --id retrieval \
  --snapshot "$GPU_SNAP" --run retrieval.py --interpreter "$(command -v python3)" \
  --arg 1..10 --output matches.json --max-runs 1 --timeout 120 --ttl 3600
printf '%s\n' "$GPU_SNAP"
```

**On the laptop**, enter the snapshot ID and check that the workstation has the intended accelerator. Set `--k` between 1 and the smaller of 10 or the number of corpus rows. For local Metal, issue the grant to the local ID and replace `--peer "$STATION" --gpu nvidia` with `--peer @local --gpu apple`. If the accelerator is missing the job cannot silently substitute a CPU implementation.

```sh
read -r GPU_SNAP
python3 examples/daily.py retrieval search-first "$GPU_SNAP" \
  --peer "$STATION" --gpu nvidia --k 5 > search-plan.json
sundancer pipeline preview search-plan.json
```

After confirming the plan, start it. Wait for `succeeded` before reading results.

```sh
sundancer pipeline start search-plan.json
sundancer pipeline status search-first
python3 examples/daily.py verify search-first --journal ./field-log
sundancer pipeline read search-first search matches.json | jq -r '.content | fromjson'
```

The verification tool checks the receipt and output against the plan. The [GPU acceptance test](../dev/v1/daily.py) separately compares a deterministic fixture against NumPy. For a new data source, include an independent numerical check.

## Field procedure

Use a dedicated private journal per device, build and test period. Keep it outside the Sundancer home. Run `sample` before the first job and after each drill on the same device. For each CI or retrieval pipeline, record its state after starting and after each interruption. Keep failed and incomplete work in the record. Run `verify` once the files are available.

```sh
python3 examples/daily.py sample ./field-log
python3 examples/daily.py observe "$RUN" --journal ./field-log
python3 examples/daily.py summary ./field-log
```

Record a note only when you actually intervened. A passive reconnect needs no note. For example, after a manual route repair, associate the action with the original run. Omit `--run` if no pipeline exists, such as a preflight refusal.

```sh
python3 examples/daily.py note ./field-log route --run "$RUN"
python3 examples/daily.py summary ./field-log
sundancer diagnostics --save after.json
```

Use `connection`, `route`, `approval`, `budget`, `restart`, `collection`, `retry`, `manual-resume` or `other`. Deliberate approvals have a separate category. Two notes for one run count as two interventions and one affected run.

Add `--recovery-ms N` to a note once per disruption if you measured the time to the first verified status on the same clock. Omit it when timing is incomplete. Record a confirmed incident with `python3 examples/daily.py incident ./field-log duplicate-execution --run "$RUN"` or use `lost-result`. Confirm this from receipts before recording it. A temporary outage or an approved retry alone does not establish loss or duplication.

| Summary field | Interpretation |
| --- | --- |
| `days_with_records` | UTC dates with a new record. Re-reading an identical checkpoint adds no day. |
| `observed_runs` and `attempts_observed` | Distinct runs and attempts in their latest recorded checkpoints. Runs you never inspect are absent. |
| `verified` | Checks that read and validate the original files and receipts. A status of `succeeded` alone is insufficient. |
| `unverified_by_last_state` | Runs without a successful verification, grouped by last recorded state. Observe again after recovery. |
| `interventions`, `runs_with_interventions`, `unlinked_interventions` | Actions by reason, distinct affected runs and notes without a pipeline. |
| `observed_recoveries`, `total_recovery_ms`, `reported_incidents` | Only explicitly timed recoveries and reported incidents. With no timing the total is null. |
| `storage` | Change in logical and allocated bytes between the first and last complete local scans. Incomplete scans are counted separately. See [scan limits](troubleshooting.md#local-diagnostics). |

Each event uses a derived run key, counts, elapsed time from the controller checkpoint and a UTC day. Verified entries also include platform labels. The journal omits device names, raw IDs, prompts, logs and data. A derived key can still link observations. Keep this directory private. Use a separate private incident note for symptoms and precise downtime.

The journal has no background collector. Counts describe observations, without estimating uptime or success rates across gaps. A reported success means the check passed at that time. Re-run verification before relying on the files.

| Drill | What to observe | When to stop |
| --- | --- | --- |
| Close the TUI during work | Reopen the same home. Inspect `/alerts`, `/tracking` and `/activity` | A new attempt appeared without an approved retry |
| Sleep the laptop after remote acceptance | Check the original worker and original task after wake | The worker cannot confirm whether it accepted the attempt |
| Change Wi-Fi or switch to a private overlay | Inspect `/doctor`. If required, verify the route with `/route @arch HOST:PORT` | The identity or membership revision changed |
| Resolve a local file conflict | Preserve both files. Check `matrix status`, move the conflicting local file and resume the same run | The expected manifest differs or access has expired |
| Wait for approval while editing | Inspect another page, keep a draft, then return to the original request | Work started without the separate plan confirmation |

Repeat a drill only after resolving any unknown outcome. Use the [four-week plan](roadmap.md#one-month-on-two-machines) to vary the disruptions and the [acceptance criteria](roadmap.md#daily-acceptance) to compare observations and gaps. No script in this procedure runs on a schedule.
