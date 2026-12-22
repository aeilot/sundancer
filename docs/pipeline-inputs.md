# Pass a file to another stage

Sundancer 1.6 can send a named result directly from one worker to another. A dependency in `needs` orders execution. An entry in `inputs` requests specific bytes. Both workers must authorize the transfer. The controller records and checks the same bytes before it dispatches the consumer.

## Run a round trip

The [example graph](../examples/file-flow.json) prepares three numbers on the laptop, squares them on a second device and checks the total on the laptop. It uses the [same small shell script](../examples/file-flow.sh) with a different fixed argument on each grant. Read the script on both machines before you approve it. This example uses native processes with the worker account's privileges.

Use 1.6 on both machines. [Pair the devices](quick-start.md#pair-once), start both workers and name the workstation `@arch` on the laptop. In the two shells set `MAC` to the laptop's full ID. Set `ARCH` to the workstation's full ID. Get each value from `sundancer node id` on that device. Make sure each machine can [reach the other](network.md). If discovery is disabled, run `sundancer remote --to "$ARCH" --via HOST:PORT --no-mdns ping` from the laptop. Do the reverse from the workstation with `"$MAC"` and the laptop's listening address.

On the laptop, approve preparation for one recipient and the final report for a specific source.

```sh
sundancer grant add --mission files --peer "$MAC" --id prepare \
  --script examples/file-flow.sh --interpreter /bin/sh --arg prepare \
  --output numbers.txt --export "numbers.txt=$ARCH" --max-runs 1 --timeout 30
sundancer grant add --mission files --peer "$MAC" --id report \
  --script examples/file-flow.sh --interpreter /bin/sh --arg report \
  --input "values.txt=$ARCH/square/squares.txt/1024" \
  --output report.txt --max-runs 1 --timeout 30
```

On the workstation, approve the calculation. Only the laptop controller may submit it.

```sh
sundancer grant add --mission files --peer "$MAC" --id square \
  --script examples/file-flow.sh --interpreter /bin/sh --arg square \
  --input "source.txt=$MAC/prepare/numbers.txt/1024" \
  --output squares.txt --export "squares.txt=$MAC" --max-runs 1 --timeout 30
```

On the laptop, check the plan's preferred devices, grant IDs and budget. Start the reviewed graph. After `status` reports `succeeded`, read the final report. Its content should be `squares = 50` followed by a newline.

```sh
sundancer pipeline preview examples/file-flow.json
sundancer pipeline start examples/file-flow.json
sundancer pipeline status first-flow
sundancer pipeline read first-flow report report.txt
```

To try this on a single machine, set both shell variables to the local device ID, issue all three grants there and change `@arch` in a copy of the graph to `@local`. Local transfers enforce the same permissions. Choose new grant IDs or a fresh, private home for a separate test.

## What each side approves

| Field | Scope |
| --- | --- |
| `needs` | The source must be a direct dependency that completed successfully. |
| `from` | Source stage ID in this graph. |
| `artifact` | A flat file name in the source stage's `expect` and its grant's explicit `--output` list. |
| `as` | Unique flat name under the consumer's `SUNDANCER_INPUT_DIR`. Names are compared case-insensitively for collisions. No hidden names, separators, links or overlaps with snapshot entries. |
| `--export OUTPUT=DEVICE` | The producer permits the named paired device to fetch that output. Membership revision, controller, mission, result identity and current grant validity are checked again during the transfer. |
| `--input AS=DEVICE/GRANT/OUTPUT/MAX_BYTES` | The worker requires the exact source device, source grant, output and local alias. The final field is a positive byte limit. Repeat for each input. Alternative producers may share an alias if each has a separate rule. |

Use full IDs or local device names in the file rules. The receiving grant requires every declared alias. A bare task or matrix cannot run it without these inputs. Specify at most 16 files and 64 MiB in total per stage. Each candidate must cover the stated alternatives on the other side of an edge. Use narrower target lists to avoid authorizing unnecessary recipients. A snapshot may provide the script and additional files. Input consumers currently require native execution. Analysis steps continue to use bounded summaries.

## Recover the original transfer

The controller saves the selected device, task, attempt, artifact ID, SHA-256, length and alias before dispatch. A failed producer retry can supply no input. Only the final successful attempt with a verified receipt can supply a file. A receiver stages private partial files, validates the bytes and publishes a complete file atomically. It checks the source permission even for a complete cache hit. A task edits a separate working copy.

* For a missing route, restore connectivity from the **receiving** worker to the producer. The active controller retries the original ID. After a controller interruption, use `sundancer pipeline resume first-flow`.
* If a stored file changed, inspect the original receipt and recover the exact bytes before resuming. An explicit resume can recheck a blocked transfer. A different digest cannot replace the original. An unconfirmed task outcome requires investigation.
* If a grant expired, was revoked or lacks the required scope, obtain owner approval and review a new graph with the appropriate grant IDs. Replaying the old graph cannot extend a grant.
* Use `sundancer pipeline cancel first-flow` to stop a pending transfer. A cancellation accepted before admission prevents late delivery from starting the consumer. If the worker already admitted it, check the ordinary task receipt for the outcome.
* Transfer failure before worker admission spends no consumer use. After admission the recorded attempt consumes a use, even if a queued launch is later blocked. The producing attempt retains its own receipt and cost.

The [integration tests](../crates/cli/tests/pipeline/inputs.rs) exercise two independent loopback workers, including a producer retry, a missing reverse route, a partial file, a cache hit after revocation, input corruption and recovery.
