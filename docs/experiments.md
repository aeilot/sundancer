# Run a sweep and retest the best inputs

Suppose you want to know which input sizes achieve the highest throughput on your Mac, then see how those same inputs perform on a Linux machine. Run one sweep, rank its inputs on the Mac and repeat the best two on **both** machines. No model or GPU is needed.

## Set up the comparison

[Pair the devices](quick-start.md#pair-once) and name the Linux worker `@arch` on the Mac. Start Sundancer from the source checkout or extracted archive so `examples/throughput.sh` is available. Confirm both devices are reachable with `/doctor`.

Review the [benchmark](../examples/throughput.sh). It hashes blocks of zeros using the system hash utility. The reported rate includes process startup and I/O. Different utilities, hardware and virtualization can all affect the result.

In the terminal UI on the Mac, enter this single command.

```text
/send score @local @arch mib=1..10 x5 --script examples/throughput.sh --output benchmark.json --timeout 30 --top 2 --retest 3
```

| Stage | Per device | Across two devices |
| --- | ---: | ---: |
| Initial sweep | 10 sizes × 5 repeats = 50 | 100 |
| Retest | 2 selected sizes × 3 fresh repeats = 6 | 12 |
| Total | 56 | 112 |

The command requests 56 attempts per device with a 30-second timeout per attempt. If you intend to save **and replay** the whole experiment once, append `--copies 2` before sharing. Check that the larger grant is intentional. The second copy increases the available budget without starting another run.

## Approve and start

1. On the Mac, check the device list, source, output and limits. Scroll to the end and press **Y** to approve local execution and send the review request.
2. On Linux, use `/review`. If several requests are pending, find the ID with `/inbox` and enter `/review ID`. Check the Mac's identity and script before approving. A worker without an interactive UI can [review in the shell](../crates/runtime/README.md#review-a-script-on-a-headless-worker).
3. On the Mac, confirm the plan for 112 samples. The first target, `@local`, determines which inputs win. Switching the target order changes the question the experiment answers.

The workers can finish received work while the controller is offline. Keep the controller available between stages so it can collect the first 100 results and select the winners. Receipt of the first stage does not mean that the 12 retest samples are queued. If you stop the controller, `/resume ID` on the original computer continues the existing run.

## Read the report

Use `/report`. For a complete run expect 112 verified samples, 24 measurement groups and 12 ratios. The report ranks the ten first-stage means on the baseline device from highest to lowest. Equal means keep their original matrix order. The three new measurements for a winning input form a separate group on each device.

A ratio is the other device's mean divided by the baseline mean for the same stage and input. For example, 150 MiB/s on Linux and 100 MiB/s on the Mac give **1.5×** for that input. This example illustrates the calculation. It makes no performance claim about either system.

Look in `$SUNDANCER_HOME/results/RUN_ID/`, or `~/.sundancer/results/RUN_ID/` by default.

| File | What to inspect |
| --- | --- |
| `report.md` | Winners, ratios, means, ranges and problems |
| `report.json` | Group membership, attempt IDs, device IDs, receipt digests and raw-file references |
| `TASK_ID/benchmark.json` | One returned measurement from the script |

A ratio needs complete groups, a positive baseline mean and matching script, input identifier, arguments and unit. A changed backend or hardware label on one worker can split a group or block the retest. See [missing comparisons](troubleshooting.md#verified-files-but-no-ratio).

## Reuse the experiment

`/save score-test` saves the parameter grid and retest rule. `/run score-test --offline` previews a new run under the same mission. It computes new winners and needs sufficient remaining grant budget. Resuming the old run instead preserves its decisions. See [workflow overrides](../crates/runtime/README.md#workflows-and-model-decisions) for replacement grants.

## Write your own measurement

For simple output collection, request an ordinary top-level filename with `--output`. For automatic ranking, write `benchmark.json` in the directory given by `SUNDANCER_OUTPUT_DIR`. The [measurement reader](../crates/runtime/src/report.rs) checks these fields.

| Fields | Requirement |
| --- | --- |
| `schema` | `sundancer.benchmark.v1` |
| `task` and `attempt` | The exact values of `SUNDANCER_TASK_ID` and `SUNDANCER_ATTEMPT_ID` |
| `args` | An ordered JSON array of the positional argument strings, excluding the program name |
| `hardware`, `backend`, `unit`, `input` | Each label is 1–256 UTF-8 bytes, with no control characters. Identify the actual input data consistently on both machines. |
| `throughput` and `elapsed_seconds` | Finite numbers with throughput ≥ 0 and elapsed time > 0. Higher throughput wins. |

The [accelerator example](../examples/accelerator.py) shows a second producer of this format. The [cross-system test](../dev/v1/portable.py) independently verifies the returned files, group selection and ratios.
