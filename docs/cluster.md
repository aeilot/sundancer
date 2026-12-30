# Sundancer 2.0 Personal Cluster

[简体中文](cluster.zh-CN.md) · [Validation](cluster-validation.md) · [Two physical hosts](cluster-validation.md#two-host-fleet-acceptance) · [MCP client handoff](mcp.md#personal-cluster-and-session-handoff)

Submit a batch of independent script calls under one job ID. Paired workers take samples according to their grants, capabilities and available slots. The existing node keeps scheduling when a chat client closes. To turn off the submitting machine, configure a voting group **before the first submission**.

## Try it on one computer

From the extracted [2.0.0 archive](distribution.md#local-installation), run the following commands. In a source checkout, first build with `cargo build --locked -p sundancer-cli` and substitute `./target/debug/sundancer` for `./sundancer`.

```sh
./sundancer --version
python3 -B examples/cluster.py ./sundancer
```

[The demo](../examples/cluster.py) creates two temporary identities on loopback. It grants a reviewed shell script, checks both workers, submits eight samples, closes the first MCP session and verifies the original results in a second, read-only session. Expect `8 verified results`, `8 attempts` and `0 model calls`. Placement depends on current capacity. The [partition exercise](cluster-validation.md) separately tests losing the submitting node.

## Prepare your fleet

Install [Sundancer 2.0](distribution.md#upgrade-from-174) on participating devices. Check `sundancer --version`. Give each machine a private `SUNDANCER_HOME` and [pair the devices](quick-start.md#pair-once) into the same roster. Use fresh homes for a trial.

1. Run `sundancer node id` on the submitting device. Set `OWNER` to its full ID on each worker.
2. Keep one `sundancer node serve --slots cpu=1` process running on each participating device. Each worker can launch one process in this pool across all missions.
3. On each worker you want to use, review [cluster.sh](../examples/cluster.sh). Native scripts have the privileges of that operating system account. From the checkout, grant the same script name and bytes to the same owner.

```sh
sundancer grant add --id bench --mission lab --peer "$OWNER" \
  --script "$PWD/examples/cluster.sh" --interpreter /bin/sh \
  --pool cpu --arg '1..1024' --output report.txt --max-runs 8 --timeout 30
```

On the submitting device, try these read-only queries. If discovery is unavailable, set `WORKER` to the worker ID and `ADDR` to its reachable `HOST:PORT`. Verify the direct route first with `sundancer task --device "$WORKER" --via "$ADDR" programs`. Voters and workers also need routes to each other.

```sh
sundancer pool
sundancer pool check --file examples/cluster-check.json
sundancer pool --json
```

The inventory reads capabilities. The check also looks up the named grant for one complete sample, including its actual arguments. Neither reserves a slot or spends a use. `preferred` is an observation. An older worker can match a direct program. Cluster scheduling requires `cluster_protocol: 1`. Missing telemetry stays unknown. GPU hints count hosts by reported vendor. Slot limits are operator settings and do not measure physical cards or available memory.

## Decide what must survive

| Interruption | Required setup |
| --- | --- |
| Close Claude Code, Codex or the MCP server | Keep the submitting node running. Reconnect using the same `SUNDANCER_HOME`. |
| Restart the submitting node | Restart it with the same home. The local SQLite queue reconciles existing attempts. |
| Shut down the submitting machine | First create a replicated mission. Keep a majority connected and at least one worker with the request, live grant and inputs. |
| Interrupt a Matrix or Pipeline | Use its [existing recovery path](workflow.md#resume-or-run-again). Those runs keep their original controllers. |

For a local queue, skip to submission. For replication, run `sundancer mission allow --mission lab --peer "$OWNER"` on each of two additional voters. On the submitting node, set `A` and `B` to their full IDs, and `A_ADDR` and `B_ADDR` to their reachable addresses. The submitting node is the third voter.

```sh
sundancer mission create --id lab \
  --member "$A" --route "$A=$A_ADDR" \
  --member "$B" --route "$B=$B_ADDR"
sundancer mission status lab
```

All voters must be online and support the cluster protocol on the first submission. Later decisions need a majority. Losing one of two votes stops new decisions. Already running work can finish. A mission with local cluster jobs cannot become a replicated queue in place. Use a new mission and corresponding grants.

For a second voter to inspect a job, include its full ID in the top-level `readers` array before submission. To retrieve its files, also run `sundancer cluster allow-read --grant bench --reader "$A"` on each source worker. Use `revoke-read` there to withdraw access. Voting alone grants neither execution nor file access. Choose trusted voters because they hold scheduling metadata.

## Submit, inspect and collect

```sh
sundancer cluster submit --id nightly-42 --file examples/cluster.json
sundancer cluster list --mission lab
sundancer cluster inspect nightly-42 --mission lab
sundancer cluster fetch nightly-42 --mission lab --sample 0 --name report.txt
mkdir -p results/0
sundancer cluster fetch nightly-42 --mission lab --sample 0 --name report.txt --into results/0
```

- Save `ref`, which includes the mission, original submitting device `by` and ID. After an interrupted submission, inspect the original job first. A repeat with the same ID and identical spec is safe. Different content returns `CONFLICT`. On a delegated voter add `--by "$OWNER"` to inspect or fetch.
- Before taking the owner offline, check `pinned_remote_workers` on the submission receipt. These remote workers acknowledged the private inputs during this submission. Confirm they can actually take work. Workers missed during provisioning need the original owner online to receive their request later.
- Samples are zero-based. `succeeded` counts worker-confirmed successes. `attempts` includes retries. Inspect returns up to 50 samples. Pass `next_offset` as `--offset` for the next page. `scheduler` reflects local knowledge. An isolated replica can lag.
- Fetch rechecks access at the source, byte length and SHA-256. Inline reads are limited to 128 KiB. Use an existing directory with `--into`. Existing files are preserved. Use a separate directory per sample for repeated names. `receipt_recorded` tells you if a successful save was recorded. `collected_count` and `verified_ms` describe verification at save time. Local files can change afterwards. Inline reads leave the delivery record untouched.
- Use `sundancer cluster cancel nightly-42 --mission lab` on the owner to stop new dispatches. Unconfirmed cancellations remain `cancelling`. Revocation, cancellation and disconnection are separate events.

## Job format

Compare the [single-sample check](../examples/cluster-check.json) with the [batch](../examples/cluster.json). Both commands accept `--file -`. Review script changes and obtain the digest from `task programs` or `list_programs` before changing the spec.

| Field | Meaning |
| --- | --- |
| `program` | Required `mission`, `grant` and `digest`. Optional common `args`, expected output names `expect` and `requires`. |
| `requires` | `os`, `arch`, `min_cpus`, `min_memory_mib`, `gpu`, `runtime`, `max_load_per_cpu` and a pre-existing `snapshot`. Use a Pipeline for upstream file dependencies. |
| `samples` | Append each array of strings to the common arguments. One invocation by default, at most 1,024. The normalized spec is limited to 128 KiB. |
| `priority`, `max_parallel`, `max_attempts` | Defaults 0, 1 and 1. Higher priority first, round robin among equals. Up to 32 in flight and three attempts per sample. Only confirmed execution failure or a worker-enforced timeout can trigger a retry. |
| `workers`, `readers` | Full device IDs. An omitted or empty `workers` freezes all current members including this device, up to 64. Additional readers must be voters in the same group. |

Candidate workers with a matching program and grant receive the complete batch arguments. Set `workers` explicitly to restrict the recipients. The private spec lives in the participating workspaces. The replicated log contains a request fingerprint and scheduling metadata. Keep secrets out of arguments, IDs and output names.

## Diagnose a wait

| Observation | Next check |
| --- | --- |
| `capacity` or `no_match` | Check one full sample against slot occupancy, argument rules, script digest and resource requirements. |
| `permission` or `inputs` | Check current membership, grant expiry, remaining uses, snapshot and external files. |
| `unreachable` or `unsupported` | Check the route, source and protocol version. Uncertain attempts retain their in-flight allowance. |
| `quorum`, `quorum_unconfirmed` or `electing` | Inspect `mission status lab` and restore majority connectivity. |
| `needs_review` | Check the original attempt and exit evidence. `missing_output` means a successful exit lacked a required file. Elapsed time alone cannot justify a new execution. |
| Collection error | Restore the source, authorization or destination and fetch the same sample again. Investigate changed source bytes on a digest mismatch. |
