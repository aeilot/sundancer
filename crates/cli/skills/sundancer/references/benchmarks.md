# Benchmarks and workflows

Use `status` to find existing runs and saved workflows. For an existing run, check `run_status` with its `run` ID before launching anything. For a requested rerun of a saved workflow, use `start_workflow` with its `name`, a new `run` and a fresh absolute `into` directory. Existing grants still apply.

## Choose a workload

Call `list_devices` once and `list_programs` on each requested worker. Match the script digest to the reviewed workload. The installed skill includes both [example programs](https://github.com/aeilot/sundancer/tree/main/examples) under `scripts/` next to `SKILL.md`. Installing the skill grants no execution rights.

| Program | Argument | Measurement |
| --- | --- | --- |
| `scripts/throughput.sh` | `mib` from 1 to 10 | SHA-256 command throughput in MiB/s, including process startup and I/O |
| `scripts/accelerator.py` | `batch` from 1 to 10 | FP32 feed-forward positions/s on Metal or CUDA, using Python with NumPy and PyTorch |

For a new local CPU test, the worker operator can review the script and issue this six-use grant from the installed skill directory in the same workspace as the MCP server. Use the executable and workspace from the MCP configuration if they differ from your shell defaults. A running node is required for dispatch. For local-only use, a separate shell can run `sundancer node serve --bind 127.0.0.1:0 --no-mdns` if no node is active.

```sh
sundancer grant add --peer "$(sundancer node id)" --mission compare --id cpu \
  --script scripts/throughput.sh --interpreter /bin/sh --arg 1..3 \
  --output benchmark.json --max-runs 6 --timeout 30
```

For the accelerator test, use the absolute Python executable from the worker’s PyTorch environment, preserving any virtual environment symlink. A full sweep uses `batch` values `"1"` through `"10"` and five repeats. Budget 50 runs with one attempt per sample. Run serially on each worker, measure FFN positions/s and report Metal or CUDA separately.

## Compare two machines once

After both workers have granted the same reviewed CPU script to the controller, use these `preview_pipeline` arguments. Replace the worker IDs, digest and pipeline ID. Use each device's matching grant ID. Keep the same spec for the approved start.

```json
{
  "spec": {
    "id": "compare-once", "mission": "compare", "parallelism": 2,
    "stages": [
      {"id":"mac", "targets":[{"device":"MAC_ID","grant":"cpu"}], "digest":"SHA256", "args":["1"], "expect":["benchmark.json"]},
      {"id":"arch", "targets":[{"device":"ARCH_ID","grant":"cpu"}], "digest":"SHA256", "args":["1"], "expect":["benchmark.json"]}
    ]
  }
}
```

Compare the two verified receipts in the current conversation. Match script digest, input, arguments and units. Report both values and the ratio only for a nonzero denominator. One sample per platform is a smoke test. For repeatable estimates use the matrix below. No additional model call on a worker is needed for this comparison.

## Submit a matrix

The following `start_matrix` arguments run three sizes twice, serially. Replace `WORKER_ID` with the **full** device ID from `list_devices` (matrix targets reject aliases). Replace `RESULTS_DIR` with a fresh absolute directory on the controller. Use a unique run ID of 1–24 ASCII letters, digits, `-` or `_`. Keep the request and directory for recovery.

```json
{
  "run": "cpu-six",
  "mission": "compare",
  "targets": [{"device": "WORKER_ID", "grant": "cpu"}],
  "params": [{"name": "mib", "values": ["1", "2", "3"]}],
  "repeats": 2,
  "max_attempts": 1,
  "each_target": true,
  "concurrency": 1,
  "per_device": 1,
  "expect": ["benchmark.json"],
  "into": "RESULTS_DIR"
}
```

- Parameters map to positional arguments in array order. With `each_target: true`, each worker runs every combination × repeats. Otherwise workers split the grid. Multiply by `max_attempts` for the execution ceiling. Check each worker's budget before submission.
- Retests require `benchmark.json` in `expect` and `each_target: true` for multiple workers. Budget `top × repeats` extra samples per worker. Adding `"retest":{"top":1,"repeats":2}` to this grid needs eight runs per worker, exceeding the example grant. The first target ranks the initial means. Compare retest samples separately.
- For `offline: true`, allocate at least one concurrency slot per target. Only received work can keep running without the controller. Check `summary.offline.received` against the current stage. The controller must return to select winners and dispatch retests.

## Recover and verify

1. Poll `run_status` with `{"run":"cpu-six"}`. If the controller stopped, resume with the original `start_matrix` request or `sundancer matrix resume cpu-six` in the same workspace. Check `summary.problems` for blocked or failed samples. Zero pending alone does not imply success.
2. Call `run_results` with the original absolute `into` path. It returns sample files with a shared 128 KiB inline budget and up to 512 entries. Missing inline content can mean the budget was reached.
3. For aggregate results, inspect the controller's `report.md` and `report.json` in that directory, or use `sundancer matrix report cpu-six` to recheck files. Verify `verified` matches `summary.tasks` and `missing` is zero before claiming a complete run. Surface issues and incomplete groups.
4. Give the run ID, hardware, backend, units, sample counts and measured means with ranges. Compare like inputs, scripts, stages and units. A local loopback test measures one host. The accelerator example measures a single neural network block.
