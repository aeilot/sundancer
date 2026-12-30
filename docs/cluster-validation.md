# Personal Cluster 2.0 validation

[Operator guide](cluster.md) · [中文指南](cluster.zh-CN.md) · [Two physical hosts](cluster-physical.zh-CN.md) · [Implementation plan](plans/2.0-personal-cluster.md)

The original local exercises below used an Apple Silicon Mac and an ARM64 Debian Bookworm VM. Each simulated device had a separate endpoint identity, home, node process, SQLite state and grant ledger. The subsequent [physical fleet exercise](#two-host-fleet-acceptance) used that Mac and a separate x86-64 Linux machine over a LAN. A physical eight-machine network, power loss and accelerator isolation remain untested.

The original macOS workspace suite passed 318 tests. All 18 normally ignored tests also passed in separate runs, comprising 16 optimized scheduler comparisons and stress tests and two 1,000-sample exercises. In the Linux guest, 14 cluster, three handoff and nine harness tests passed, including both scale exercises. The guest results repeat a subset of the macOS tests.

## Results from individual runs

| Exercise | macOS arm64 | Linux arm64 guest |
| --- | --- | --- |
| First launch observed after isolating the submitting leader | 3.397 s | 2.580 s |
| Peak simultaneous cluster samples | 8 | 8 |
| Majority snapshot before healing | 184,730 bytes | 165,296 bytes |
| Cluster execution through 1,000 successes | 56.73 s | 19.98 s |
| Cluster submission through 1,000 verified downloads | 64.73 s | 21.20 s |
| Starts / unique samples / verified outputs | 1,000 / 1,000 / 1,000 | 1,000 / 1,000 / 1,000 |
| Duplicate starts / manual resubmissions | 0 / 0 | 0 / 0 |
| Separate Matrix handoff, 1,000 samples verified | 25.49 s | 2.98 s |

The Mac used a Cargo test build with debug information disabled and other test or build processes running. The VM used an optimized musl build with four virtual CPUs and 3 GiB RAM. Different builds, timing, storage and host load make these observations unsuitable for comparing platforms or predicting workload throughput.

### What the tests measure

- [Replicated queue](../crates/cli/tests/cluster.rs) uses three voters and eight independent workers. The submitter is the initial leader. Three MCP sessions submit 334, 333 and 333 samples and exit. An execution gate holds the first eight scripts. The test isolates the submitter in both directions and releases the scripts. Two voters continue without it. The old leader has no completions before healing. After at least 850 successes the test restores connectivity and verifies all 1,000 outputs from the original workspace.
- A per-worker directory guard rejects overlapping processes even if aggregate concurrency stays below eight. A separate append-only start/end log detects duplicate starts. The reported failover interval runs from isolating the submitter to the first additional start observed after a new leader is visible. It includes test polling.
- [Matrix handoff](../crates/cli/tests/handoff.rs) uses 125 argument values on each of eight workers. The first MCP process exits before the gate opens. An independent read-only client recovers the reference and verifies two result pages of 512 and 488 files. The script start IDs match the 1,000 verified task IDs. The original Matrix controller stays online.
- [Resource probes](../crates/cli/tests/harness.rs) cover eight and nine endpoints. An ARM64 guest run took 0.014 s for eight reachable devices and 3.012 s for seven reachable and one offline. All seven successful samples remained visible. The `gpu` tests use configured concurrency limits and shell programs. They require no physical GPU.
- [Cross-platform](../dev/v1/cluster_platforms.py) uses the VM as both submitter and worker. It pairs with a macOS worker over the host-only virtual network and matches one script digest on both systems. The Linux endpoint verified eight named outputs in eight attempts, five executed on Linux and three on macOS. The runtime chooses the split.
- [Mixed versions](../dev/v1/cluster_upgrade.py) paired 1.7.4 and 2.0. The old grant passed a read-only program check, occupancy stayed unknown, and mixed voters refused to activate the replicated queue. After upgrade the original grant ran eight samples. The old executable refused the upgraded mission database.
- [Managed worker upgrade](../dev/v1/restart.py) refused to restart a busy 1.7.4 worker. After the original task finished, an explicit restart upgraded it to 2.0.0 and preserved the identity, grant and readable result. An unrelated local job stayed running.

The 2.0 release checks use the original 1.7.4 archive and its [pinned digest](../dev/v1/upgrade-baseline.sha256). On macOS, the inline upgrade and cross-prefix restart both passed, including launches under `/tmp` and `/private/tmp`. A separate test retired a package manager link while the old worker was running. The CLI still matched the managed launch and refused a worker started with custom options under the same path. The [two-voter recovery check](../dev/v1/cluster_upgrade.py) restores both complete homes offline. All eight completed attempts predate the restore but postdate the backup, so the test revokes the restored grant before reconnecting. See [rollback](distribution.md#roll-back-a-replicated-mission).

### Local preview archives

All three optimized 2.0.0 archives passed the [release checks](../dev/release.py) for CPU architecture, executable permissions, file list, source contents, build paths and SHA-256. They were built locally without publishing, Apple distribution signing or notarization.

| Target | Runtime checks |
| --- | --- |
| macOS arm64 | All nine [installer tests](../dev/v1/test_installer.py), both bundled MCP examples, upgrade and mixed-platform batch passed. |
| Linux arm64 | The tested binary matched the archive. The Linux controller and Mac worker repeated the eight-sample batch using the extracted binaries. |
| Linux x86-64 | The extracted executable ran on Arch Linux as a voter, leader, independent result reader and worker in the [physical exercise](cluster-physical.zh-CN.md). |

The [archive upgrade test](../dev/v1/upgrade.py) used the existing local 1.7.4 executable in a temporary archive. It exercised both installation and replacement under a disposable prefix. Refused overwrite and checksum failure preserved the old executable. After upgrading the running worker, its identity, grant and analysis history matched the original records. All three existing outputs and all three new workflow outputs verified. The offline analysis fixture made no provider calls.

### Failure coverage

| Fault | Observed invariant |
| --- | --- |
| Two voters lose contact | Existing execution can finish. Further assignments pause until quorum returns. |
| Unrelated mission, inconsistent snapshot chunks or corrupt history | The receiver rejects the transfer or installation. The committed queue stays intact. |
| First client exits or the node restarts | Jobs retain their identity, attempt limits, priority and turn order. |
| Worker acknowledgement disappears | The test restores the temporary controller's recorded phase to assigned while leaving the real process running. The controller finds the same attempt. |
| Cancellation during disconnection and election | The successor keeps the committed cancellation and reconciles the original attempt. Remaining samples never start. |
| Offline candidate, expired grant or missing snapshot input | Other work proceeds. The blocked job remains attributable and cannot spend an unapproved use. |
| Two owners reuse an ID on a one-slot worker | They compete for the same capacity and see only their authorized job. |
| Missing output, altered bytes or a conflicting destination | Missing output is flagged separately. Corrupt bytes do not install a file. Existing files are preserved. There is no automatic rerun. |
| Stopped Matrix controller | CLI `matrix status --details` and read-only MCP `run_status` agree and leave the lease untouched. One explicit resume continues the original run. |
| Changed Matrix output after completion | The run retains six valid executions. A new file check reports five verified and one missing or invalid. |

## Reproduce

Use a disposable development environment. The scale tests are ignored by default because each launches 1,000 actual shell processes. Avoid replacing the CLI binary during a run.

```sh
cargo test --locked --workspace
cargo test --locked --release -p sundancer-runtime --lib -- --ignored --nocapture
cargo test --locked -p sundancer-cli --test cluster thousand_samples_survive_a_minority_partition -- --ignored --nocapture
cargo test --locked -p sundancer-cli --test handoff a_new_session_verifies_a_thousand_matrix_samples_across_two_pages -- --ignored --nocapture
cargo build --locked -p sundancer-cli
python3 -B examples/cluster.py ./target/debug/sundancer
```

The next checks are optional. Set `OLD_BIN` to a local 1.7.4 executable and `ARM_BIN` to a 2.0 Linux arm64 binary. The cross-platform test needs BoxLite and a Debian Bookworm slim image on an Apple Silicon Mac. The VM's egress allowlist contains only the virtual host address. Only temporary files and the staged guest executable are mounted.

```sh
python3 -B dev/v1/cluster_upgrade.py "$OLD_BIN" ./target/debug/sundancer
python3 -B dev/v1/restart.py --legacy-bin "$OLD_BIN"
python3 -B dev/v1/cluster_platforms.py ./target/debug/sundancer "$ARM_BIN"
```

To exercise a local archive upgrade, point `OLD_KIT` and `NEW_KIT` at separate directories containing the archive for the host platform and its trusted `SHA256SUMS`. The test installs only under its own temporary directory.

```sh
python3 -B dev/v1/upgrade.py "$OLD_KIT" "$NEW_KIT"
```

## Two-host fleet acceptance

The [two-host runner](../dev/v1/cluster_fleet.py) starts one voter and four one-slot workers on macOS, with two voters and four one-slot workers on Arch Linux. Every process uses a disposable identity and database. An existing Personal grant starts the [test peer](../dev/v1/cluster_fleet_peer.py). The tests leave both operating systems and installed services running. Losing the host with two votes removes the majority.

The original archives completed 1,000 samples with the Mac voter down twice. Both trials failed bulk result collection after rejoin. A one-entry MCP cache repeatedly evicted live transports without draining QUIC connections. The [regression](../crates/cli/tests/harness.rs) failed on round 65 before the fix. With just the read-only client replaced, the original nodes delivered all 1,000 verified results across 999 source switches without a retry. See [the measurements, fault boundaries and commands](cluster-physical.zh-CN.md) for the full exercise.

The rebuilt archives [verified 2,168 outputs across six scenarios](measurements/cluster-fleet-2.0.json) with no duplicate starts, overlapping launches on a one-slot worker, manual resubmissions or read retries. In the main trial both surviving voters identified the new leader after 2.486 s. Further launches were observed after 4.854 s. All 1,000 samples completed before the former leader returned. A separate voter RPC partition healed while 880 samples were still queued. With one vote left, the minority dispatched no new work over a 7.344 s observation window.

After the connection fix, a macOS workspace run with an isolated `CODEX_HOME` passed 324 tests. The [cluster scale test](../crates/cli/tests/cluster.rs) now reads every output in one real read-only MCP process. It verified all 1,000 results from eight loopback workers, with eight concurrent launches at peak and no duplicates. The separate Matrix handoff test also verified all 1,000 results without duplicate launches. Both ran alongside optimized builds. These regression runs check correctness and do not replace the original timing table.

### Release candidate rerun

The macOS workspace at `a9eb713` passed 325 default tests and both 1,000-sample tests. The Linux arm64 guest also passed the offline restore from the official 1.7.4 release. Its Debian package and wheel installed the same executable as the arm64 CLI archive.

The locally built candidate [repeated all six physical scenarios](measurements/cluster-fleet-2.0-rc.json). The independent run verified 2,168 results with zero duplicate starts, slot overlaps or read retries. In the 1,000-sample leader exit test the two surviving voters agreed on a successor after 2.419 s. The first further launch was observed after 4.844 s. These times include polling. The separate partition test healed with 866 samples still queued.

### Repeating with independent hosts

Use separate test homes on the devices and a harmless script with an observable start ID and a gate that can hold the first wave. Follow the [operator guide](cluster.md) to configure a three-voter mission before submitting. Grant one slot per worker and give a second voter separate result access. Record device versions, slot limits, the pool snapshot and the private-input acknowledgements for each job.

Repeat the 334/333/333 split and close the clients. Disconnect the submitting leader while samples remain queued. Record the first new launch on the majority, observe the original attempts from the authorized reader, reconnect the old leader and fetch all files. Compare the per-worker start and end logs with committed attempt IDs and verified files. A clean run requires 1,000 unique starts, 1,000 verified results, no extra submissions and no overlapping launches on a one-slot worker. Record a real power interruption separately from a network disconnect. Any unconfirmed attempt must stay attributable to the original worker.
