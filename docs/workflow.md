# Matrix workflows and recovery

A workflow saves a reproducible matrix definition on the controller. It keeps the original mission, parameters, target order, grants, repeats, attempt limits, execution mode, required output names and optional retest rule. Saving a workflow grants no new authority. Use a [pipeline](pipelines.md) for dependency-ordered tasks and a [direct task](mcp.md) for one authorized invocation.

## Resume or run again

| Need | Operation | Consequence |
| --- | --- | --- |
| Inspect an existing run | `/watch ID` and `/status` | Reads progress without changing identity. |
| Continue after controller loss | `/resume ID` | Keeps accepted work, selections and consumed attempts. A live controller keeps its lease. |
| Retrieve an output blocked by a local error | Resolve the conflict, then `sundancer matrix resume ID` | Reconciles the original attempt when marked `collect_existing`. |
| Repeat the procedure | `/run NAME` | Creates a new run under the same mission after review. Checks the current budget. |
| Change the approved source | Obtain a new grant and use `/run NAME --grant NEW` | Every original target must have the requested grant for that mission. |

Select a previous run called `trial`, save a template and preview a run with two repetitions.

```text
/watch trial
/save quick
/workflows
/run quick x2
```

Use a saved parameter's name to override its values. For example, `/run quick batch=4,8 x2 --attempts=2 --grant gpu-v2` changes one run. Check the expanded sample count and targets before confirming. Older revisions and outputs remain available.

The CLI provides `workflow save`, `list`, `show` and `run`. A CLI run starts work directly within existing grants. Choose a new ID and result directory. `--keep` saves the overrides as a new revision. Concurrency, routes and offline admission are run options. Request `--offline` again when needed. See [workflow commands](../crates/runtime/README.md#workflows-and-model-decisions).

## Count the work

`/run ffn batch=1..10 x5 @local @arch --each` creates 50 samples on each machine. Without `--each` the workers share 50 samples. The CLI equivalent of `--each` is `--each-target`. The full matrix is limited to 100,000 samples. The offline queue limit is 1,024 samples including retests.

A task has a stable combination and repetition number. A confirmed eligible failure can create another attempt up to the limit. Replaying a transport request with the same identity does not create another sample. A run with 99 first-pass successes and one successful retry of the remaining sample has 101 attempts and 100 valid samples. Runtime handles deterministic expansion, retry, monitoring and reporting without calling a model.

## Selection and retest

For an approved throughput script called `compare`, preview the following run.

```text
/run compare mib=1..10 x5 @local @arch --each --expect benchmark.json --top 2 --retest 3
```

1. The controller plans 100 first-pass measurements and 12 possible retest samples. Check that both workers can accept the full budget.
2. After all initial receipts and files verify, rank parameter combinations by descending mean throughput on the first target. Ties keep the original matrix order. A single target also works. A shared multi-device sweep lacks a comparable baseline.
3. Persist the two winners and second-stage tasks in one transaction. If evidence is incomplete or incompatible the report records why selection stopped.
4. Repeat each winner three times per device. Check each selected input against the first-pass hardware, backend, units and input identity for that worker. Keep incompatible files for inspection and exclude them from comparisons. Report retest groups separately.

A resume preserves the original choice. A workflow replay runs the selection rule again. Only one selection and retest pass is supported. The [end-to-end example](experiments.md) covers submission and interpretation.

## Collection recovery

On the original controller, inspect the problem and attempt before making a new submission.

```sh
sundancer matrix status "$RUN"
sundancer matrix report "$RUN"
```

If `problems[].recovery` is `collect_existing`, the worker reported a successful process, but local collection failed. Preserve an unrelated destination file by moving it aside, or fix the local space or permission issue. Keep the original inputs, worker output and receipt intact. Then run the following commands, waiting for collection to finish before verifying the report.

```sh
sundancer matrix resume "$RUN"
sundancer matrix status "$RUN"
sundancer matrix report "$RUN" --write
```

Check `resuming_collections`, the original attempt ID, unchanged attempt count and the verified files. The same transfer can complete with no remaining execution uses if the grant still permits the read. An altered manifest, uncertain outcome, missing authorization or revoked membership needs separate review. Do not infer that a script failed from a missing local copy. See [troubleshooting](troubleshooting.md).

## Reuse input versions

A worker grant pins reviewed script bytes or a [snapshot](vfs.md). Replaying a workflow resolves its grant references and checks them again. To change input content, review a new snapshot and grant. Changing only a permitted argument does not require another file transfer. Neither a template name nor a mission grants access to an upstream file.
