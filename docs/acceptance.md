# Acceptance and failure drills

Use a disposable home per device and a new output directory per test. Keep production identities, model accounts and project files out of the lab. These instructions separate verified local behavior from field work. See the [release strategy](roadmap.md), [measurement method](benchmarks.md) and [earlier releases](v1.md).

## 1.7.0 local acceptance

The December 22, 2026 development run used disposable identities, test directories and provider fixtures. It used the same local build for the CLI and worker except during explicit upgrade checks. Native tests executed real programs. No test sent an inference request to a paid provider.

| Area | Observed result |
| --- | --- |
| Project workspaces | Two checkouts with the same name retained different chats. Renaming a peer preserved its pinned identity. A change between preview and confirmation started no work. Continuing a reviewed request used the approved revision after the working tree changed. |
| Incremental CI | A second capture and worker review reused every verified object with zero new payload bytes. A same-size edit with the original modification time transferred one changed object. |
| Dashboard | Altering a collected `ci.json` produced a failing CLI exit and a failed project row. The detail showed an invalid worker output. Restoring the original bytes returned both workers to verified status without another attempt. The two-terminal test passed five consecutive runs. |
| Recovery | Two simultaneous passes started one replacement controller. The [interruption drill](../dev/v1/continuity.py) counted six original worker executions and six charges. Paused work and a substituted output directory resisted automatic resume. Disabling recovery removed the tracking receipts. |
| Team planning | Insufficient grants prevented a provider call. The [team drill](../dev/v1/team.py) synchronized two concurrent analysts and checked local synthesis. Interrupting the controller during analysis required explicit resume and reused both existing answers. |
| Storage | [Cleanup and worker restart](../crates/cli/tests/storage.rs) preserved the original result and spent use on replay. [Retention tests](../crates/runtime/src/storage/tests.rs) covered clocks, recent files, links, active transfers, unknown outcomes and inconsistent ledgers. |
| Services | A disposable Linux guest kept a busy 1.6.0 worker alive, upgraded it when idle and recovered the same output with no remaining uses on the original script grant. The service stopped its own idle worker and preserved a pre-existing one. |
| Notifications | A temporary Linux helper received a generic message once across restarts. A missing helper recorded failure. Tests used stand-in service managers and checked the launchd definition with `plutil`. No login item or desktop preference was changed on the host. |

### Release candidate with Pilot 1.5.1

After the session changes, the macOS ARM64 build linked the published Pilot 1.5.1 crate. It passed 267 regular Rust tests, all 22 command and terminal groups below, formatting, Clippy with warnings denied and Rust documentation checks.

Two of the controller regressions cover concurrent status probes and compatibility with an existing controller lock. Both passed 51 consecutive runs on macOS. In eight isolated CLI recovery trials, four concurrent readers made 1,128 status calls in total while a controller resumed a running stage. Each trial retained the original task ID, one script execution and one grant charge.

Eight loopback pairing trials alternated the simulated clipboard flow and manual approvals. Both terminals confirmed membership, both rosters contained the same two identities and neither side gained an execution grant.

The [session lab](../dev/v1/sessions.py) used two terminals, independent controller homes and two same-named directories. It verified fresh prompts, explicit resume, private history and a fresh send review after a change in reasoning effort. The [streaming lab](../dev/v1/streaming.py) used recorded event shapes to check public summaries, hidden thinking blocks, provisional answers and the final recorded response. These fixtures test the adapters without asserting what a live account will return.

### Build and package evidence

The table records the earlier 1.7 development build, before the change to fresh sessions and the Pilot 1.5.1 update. The tagged workflow repeats package and upgrade checks on the release commit.

| Local environment | Result |
| --- | --- |
| macOS ARM64 | All 264 regular Rust tests passed. All 16 opt-in scheduling tests passed in a separate optimized run. Formatting, Clippy with warnings denied, Rust API docs and Markdown checks passed. |
| Mac command and terminal labs | All 21 groups in the build procedure passed. The installed local archive also passed the two-worker MCP demo, project UI, team, continuity, project CI and terminal labs. |
| Linux ARM64 guest | The release build passed 104 runtime tests, 71 CLI tests and the storage restart integration test. Ten end-to-end groups covered project UI, teams, continuity, restart, tracking, chat, pipelines, discussion, language and shell output. |
| Linux x86-64 guest | The x86-64 executable from the archive passed the isolated QEMU smoke test described below. |
| Upgrades | The Mac exercised published 1.4.0, 1.5.0 and 1.6.0 archives and the 1.6.0 npm launcher across global and project prefixes. Each preserved identity, grant state and results. The ARM64 guest also upgraded a 1.6.0 worker. |
| Distribution | Three native archives passed checksum checks. The npm package, three Python wheels and both architectures of the Debian, RPM and Arch packages contained identical executable bytes to their matching archives. The Mac installed npm globally and per project and installed the wheel with uv, all under disposable prefixes. The Homebrew formula passed Ruby syntax validation. |

`cargo package --workspace --locked --allow-dirty` succeeded with an isolated Cargo home and access to the public dependency index. In strict offline mode Cargo's temporary workspace registry reported a missing runtime checksum. An independent offline build verified the runtime archive against the CLI package's original lock file, checked 460 registry records and built the extracted CLI with `--locked`. Both routes produced byte-identical crate archives. The independently built CLI passed the two-worker demo and team tests.

These local builds were used only for verification. The release workflow builds the distribution archives from the version tag.

### Test boundaries

The Mac and the Linux guests shared one physical machine. The ARM64 guest used a Debian image in BoxLite. The x86-64 smoke test used software emulation in QEMU with networking disabled and exercised a local service, project CI, storage cleanup, result recovery and shutdown. These results exclude physical Arch Linux, independent long-running hosts, actual sleep and network handoff, real GPU jobs, a graphical desktop's delivery policy and a real user login cycle. The [field procedure](roadmap.md#one-month-on-two-machines) covers the remaining device tests.

## 1.6 project and file transfer checks

The [project drill](../dev/v1/project.py) used two loopback workers on one Mac with separate identities. The first run waited for worker approval. Replaying the confirmation preserved both task IDs and counters. The next run used one more attempt per worker. A changed source required a new review. A decline, a bad confirmation and an exhausted budget started no jobs. Editing a collected report failed status verification. Stopping a controller after admission and editing the working file still recovered the original task with one spent use.

Four real offline Cargo projects exercised empty, ignored-only, passing and failing suites. Only the passing suite qualified. Separate tests covered Python counts, a literal custom argument, JSON fields and bounds, and a failing shell process.

The [file transfer cases](../crates/cli/tests/pipeline/inputs.rs) cover the three-stage packaged example, explicit grants, retries, transfer limits, a missing reverse route, partial files, revocation, expiry, cancellation followed by late delivery, altered bytes, links and snapshot collisions. These local checks do not establish field reliability on two physical machines.

## 1.5 development verification

Local checks on December 22, 2026 used an Apple M4 host. Linux nodes in this table are processes inside isolated Docker networks on the same host. Model fixtures simulate provider responses.

| Boundary | Observed evidence |
| --- | --- |
| Rust workspace | 236 regular tests and nine separate scheduler checks passed. Formatting, Clippy and the Rust documentation build passed. The 24 benchmark-accounting tests passed on Python 3.9, 3.12, 3.13, 3.14 and 3.15. |
| Cost limits | Two different pairs of middle observations at the same median price passed the inclusive limit. Across seven price settings, 12,824 equal-work comparisons agreed with an independent fraction calculation. Adding a millisecond to one of the two trials failed the unchanged cost limit in every case. |
| Scheduler stress | Four extended graph sweeps reached their constructed round bounds for 650,000 joined graphs, 200,000 gated graphs, 80,000 wide graphs and 200,000 layered graphs. The regular suite includes 56 deterministic wide cases. These fixed-duration sets overlap other checks. See [model bounds](benchmarks.md#model-bounds). |
| First-attempt capacity | Two dependent stages with one remaining use are rejected before launch with the use intact. With two uses both succeed. Four competing stages retain the previewed A, C, B, D assignment with no stranded use. |
| Grant reassignment | A five-stage swap used five distinct grants, leaving the sixth untouched. For the same graph, 288 preference orders and seven capacity profiles produced 2,016 matches against an independent exhaustive search. For two chains and a busy worker, all 2,401 combinations of permitted targets preserved the maximum feasible assignment after accounting for transient load. |
| Repeated fault drills | In 20 runs per build, 1.4.0 spent the last use before failing the two-stage chain, and left the conflicting copy in review after the destination was cleared. Its four-stage graph finished in these trials but differed from preview every time. In all 20 runs of the 1.5 release candidate, preflight preserved the last use, dispatch matched the four choices and collection recovered the original file. The two-use chain and clean-copy controls passed with both builds. |
| Pipeline receipts | Compared with 1.4.0 on loopback, both builds verified all 160 measured outputs across two layered workloads, both stage declaration orders locally and both on a peer. Every layered trial checked 24 distinct files and 96 dependency edges. Warm-ups were excluded. |
| Input consistency | A matching script with a different pinned input is ineligible. The queued and terminal receipts of a compatible stage identify the expected input. |
| Missing supervisor outcome | A test fixture with a recorded `unknown` state and a partial file returned zero visible artifacts. Both direct and low-level downloads failed. With the 1.4.0 worker the stale index remained on that device. The new client withheld the same file. Both workers retained the original use. |
| Collection | Single-slot and two-slot runs recovered a conflicting local destination without overwriting it or adding an attempt. The four-sample batch retained the other three valid results. |
| Continuity | On macOS and x86_64 Linux, a paused worker resumed on the same route. The terminal reconnected without a command, then followed the same attempt after a second outage and a route update. The pending review survived `/doctor`, `/activity` and an unfinished draft. Reopening the terminal recovered a completion and a separate approval. The history test found a direct task below 52 pipeline children. |
| Terminal | The terminal, pipeline, chat, discussion, backend, script, workspace, recovery, daily, language, streaming, restart and CLI output labs passed. Checks include six interface languages, review guards, file trust and saved choices. |
| Cross-system | A native Mac controller and an x86_64 Arch Linux container ran CI on the same snapshot, verified three CPU measurements and replayed a documented MCP request as a single job. Two Linux terminals verified discovery and both pairing decisions. First run and workflow replay yielded 24 checked samples. |
| Manual CI procedure | The nine [shell examples](daily.md#prepare-the-devices) ran on two isolated macOS homes, with the peer OS set to macOS and the route supplied explicitly on loopback. The controller shared the snapshot, the second worker pulled it, both checked the same input and the controller verified both results. |
| Project CI | Using [Sundancer as the project](daily.md#test-sundancer-itself), a native macOS controller and an x86_64 Linux container verified the same 14 files before starting. Each worker passed all 24 accounting tests on one attempt. Verifying the two results twice produced one journal entry and no new attempt. |
| Repeated CI | Over four short rounds, the same native Mac controller and x86_64 Linux container retained their identities across controller restarts. Each worker spent four uses on the same 14-file input. Replaying earlier requests preserved the eight attempt IDs and receipts. The fifth plan reported a shortfall of two. A separate test that exited with code 7 remained visible on every review. |
| Controller loss | After 100 acknowledgements the harness stopped the controller. Workers completed 50 jobs each. The original controller resumed, selected two inputs and verified 12 retests. Final totals were 112 attempts, 112 verified samples and zero model calls. |
| Network partition | Three x86_64 Linux containers elected a new leader after disconnecting the original one. The minority refused new work. The original leader caught up after reconnection. Replaying the request left exactly two committed attempts and two jobs. |
| Version compatibility | A local 1.5 controller and released 1.4.0 worker used separate identities, verified the same snapshot and completed one CI stage per worker. |
| Live upgrade | On macOS with released 1.3.0 and 1.4.0 workers, a passive terminal check and refused restart preserved ledger 10 and run history 6. The original task finished, then an idle restart moved the worker to 1.5. The 1.4.0 busy restart drill also passed on x86_64 Linux. A 1.3 peer exchanged manual invitations in both directions on the isolated network. |
| Execution environments | Native, Docker image, a running disposable container and experimental BoxLite returned verified files. Guest checks covered exit status, cancellation and refusal after an environment changed. Two concurrent VMs had different boot IDs. |
| GPU | Real M4 Metal execution. Three queries over 5,137 existing embeddings returned the same top-five rows and scores as the NumPy CPU reference within the test tolerances. |
| Agent integrations | Installed Codex, Claude Code, Gemini CLI and OpenCode clients received local simulated responses. Codex and Claude Code also issued read-only MCP calls. In temporary homes with networking disabled, both clients registered and removed the Skill and MCP server in all three access modes. No live subscription inference was needed for these checks. |
| Field journal | An intentionally failing shell test stayed visible. Repeated checks counted one run. Two manual notes counted two actions on one affected run. |

This evidence does not establish sustained operation on two physical computers, actual CUDA execution, Wi-Fi or overlay changes across independent machines, real sleep and wake, production provider quality or month-long availability. Record those separately using the [field procedure](daily.md#field-procedure).

## Build and test

Run from the repository root with a stable Rust toolchain supporting edition 2024, a C compiler, Python 3.9 or newer and access to loopback sockets and pseudo-terminals. Use an empty test home. Keep assertions enabled.

```sh
python3 -B dev/check_docs.py
python3 -B dev/v1/test_bench.py
cargo fmt --all -- --check
cargo clippy --workspace --locked --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --locked --no-deps
cargo test --workspace --locked
cargo test --locked -p sundancer-runtime --lib bench_ -- --ignored --nocapture --test-threads=1
cargo test --locked --release -p sundancer-runtime --lib stress_ -- --ignored --nocapture --test-threads=1
cargo build --locked -p sundancer-cli
export SUNDANCER_BIN="$PWD/target/debug/sundancer"
export SUNDANCER_NATIVE_BIN="$SUNDANCER_BIN"
python3 -B examples/agent.py "$SUNDANCER_BIN"
python3 -B dev/m6/terminal.py
for test in terminal pipeline chat sessions team discussion backends scripts workspace recovery continuity test_daily daily project projects_ui language streaming restart output
do
  python3 -B "dev/v1/$test.py" || exit 1
done
```

The [CI workflow](../.github/workflows/ci.yml) builds and tests on macOS and Ubuntu. Tagged packaging also installs archives, exercises an [upgrade from the preceding stable release](distribution.md#upgrade-checks), runs a previous-version worker against the current client and checks the bundled examples. Keep release build results separate from source-tree checks.

## Regressions to preserve

| Failure injection | Expected invariant | Test |
| --- | --- | --- |
| Reuse the last grant across a dependency, or change target order with limited grants | Full preflight detects a proven deficit. The first dispatch preserves a feasible full assignment. | [Pipeline CLI](../crates/cli/tests/pipeline.rs), [assignment checks](../crates/runtime/src/pipeline/schedule/bench.rs) |
| Change a file beside an identical test entry point | Refuse a mismatched pinned snapshot. Never accept a terminal receipt missing the pin. | [Pipeline execution](../crates/runtime/src/pipeline/execute.rs) |
| Interrupt the database update after inserting output metadata | A partial output index and a premature change of admission state both roll back. | [Worker ledger](../crates/runtime/src/ledger.rs) |
| Lose the supervisor outcome with a file present | The use stays spent. An unconfirmed file stays local, including when an older worker has already indexed it. | [Recovery](../dev/v1/recovery.py), [worker ledger](../crates/runtime/src/ledger.rs) |
| Put an unrelated file at the download destination | Preserve user bytes, report `collect_existing` and recover the same attempt after the conflict is resolved. | [Experiment CLI](../crates/cli/tests/experiment.rs) |
| Restart an endpoint at a new address or open another terminal view while awaiting approval | Reconcile the same identity and restore the outstanding decision without submitting work. | [Recovery](../dev/v1/recovery.py) |
| Fill the first task page with pipeline children | Activity still lists the older authorized direct task. | [Activity](../crates/runtime/src/activity.rs), [pipeline CLI](../crates/cli/tests/pipeline.rs) |
| Discover only skipped or zero tests on a platform | Python and Cargo produce no passing CI file. A passing Cargo target followed by a failure preserves the error. Mixed passing and skipped cases report the actual passes. | [Daily CI](../dev/v1/daily.py), [runner](../examples/ci.sh) |
| A file passes its digest check but violates a result rule | Reject insufficient passing tests on either worker, invalid match indices, non-finite scores and unexpected counts. Exclude partial scans from storage growth. | [Result and journal tests](../dev/v1/test_daily.py) |
| Reach a worker queue and pool limit simultaneously | Enforce both limits. Cancellation of waiting work creates no launched process. | [Admission tests](../crates/cli/tests/offline.rs) |
| Request diagnostics with private names or linked files in the workspace | Produce bounded counts without private file contents or device names. Never replace an existing report. | [Diagnostics CLI](../crates/cli/tests/diagnostics.rs) |

## Cross-system laboratory

Build a Linux binary for the selected image architecture or extract it from a verified release. Set `SUNDANCER_NATIVE_BIN` to the host executable and `SUNDANCER_BIN` to the absolute path to the Linux executable. This example uses a locally prepared amd64 Arch Linux image. On arm64, Docker needs support for running amd64 guests.

```sh
export SUNDANCER_NATIVE_BIN="$PWD/target/debug/sundancer"
export SUNDANCER_TARGET=x86_64-unknown-linux-musl
export SUNDANCER_BIN="$PWD/target/$SUNDANCER_TARGET/release/sundancer"
export SUNDANCER_TEST_IMAGE=archlinux:base-devel
export DOCKER_DEFAULT_PLATFORM=linux/amd64
test -x "$SUNDANCER_NATIVE_BIN" && test -x "$SUNDANCER_BIN"
python3 -B dev/v1/nearby.py
python3 -B dev/m6/first_run.py
python3 -B dev/m6/partition.py
python3 -B dev/v1/mcp.py
python3 -B dev/v1/daily.py --linux
python3 -B dev/v1/pipeline.py --linux
python3 -B dev/v1/portable.py --into "$(mktemp -d)/receipts"
```

The [Compose pairing lab](../dev/m2/compose.yaml) has an internal network and no published ports. The [partition drill](../dev/m6/partition.py) adds a third voter, disables multicast and disconnects the original leader. Cross-host fixtures expose only a loopback port to the native controller. `portable.py` stops the test controller after worker acknowledgements and independently checks the original measurements. Give each invocation a new results directory.

For a same-OS compatibility check use the current executable as `SUNDANCER_NATIVE_BIN` and run `python3 -B dev/v1/daily.py --peer-bin /absolute/path/to/previous/sundancer`. The two processes use separate homes. Never point an old worker at a migrated home.

## Long-running work

[The endurance lab](../dev/m6/endurance.py) runs a single low-load job on two isolated Linux containers with a one-use grant. Use the Linux variables from the cross-system laboratory. Choose a fresh directory per trial. The default duration is 60 seconds with a progress update every five seconds. For 20 hours, append `--seconds 72000` to the start command. That mode updates every five minutes.

```sh
LAB="$(mktemp -d)/offline"
python3 -B dev/m6/endurance.py start --dir "$LAB"
python3 -B dev/m6/endurance.py offline --dir "$LAB"
python3 -B dev/m6/endurance.py check --dir "$LAB"
python3 -B dev/m6/endurance.py collect --dir "$LAB"
```

`offline` stops the lab's detached controller and disconnects its worker from the internal test network. The worker remains alive. `collect` waits on the worker's completion lock, records local completion before reconnecting, then restores the network and resumes the original controller. Alternatively use `online` to reconnect earlier and `finish` after the result becomes valid.

Verify one job identity, a consistent PID while running, monotonic progress and cursors, elapsed time, one attempt, one verified result and zero recorded model requests on both nodes. Keep `observations.jsonl`, `timing.json`, `report.json` and `passed.json` private. A successful collection removes the lab. For an abandoned test, inspect the records before using `python3 -B dev/m6/endurance.py down --dir "$LAB"`. This removes that lab's ephemeral worker state.

A separate Rust test advances a virtual clock through 20 hours of progress and reconnection events. Report it as simulated time. For a real-time run, record host sleep, Docker restarts, interruptions and missing intervals.

## Mac and Arch Linux field test

Use separate homes on two physical machines. Confirm `sundancer --version` and the running worker version on both. Keep the same home across each recovery drill. Do not copy a device key between machines.

1. Start `/node` on each machine. Run `sundancer node discover --seconds 5` on both to test multicast independently of cached routes. Compare authenticated full IDs, then [pair once](quick-start.md#pair-once). Name the workstation `arch` on the Mac and the laptop `mac` on Arch. Check `/doctor @arch` and `/doctor @mac`.
2. On the Mac, enter `/chat lab` and `/request @arch`. Choose `examples/squares.sh`, output `squares-odd.csv`, argument `odd` and 120 seconds. Review the worker, source and one-use limit before sending.
3. On Arch use `/review` and inspect the request. Check the interpreter and the entire source before authorizing. Verify that no job starts on approval alone.
4. On the Mac reopen `/plan` if necessary. Check the destination and authorize launch. Leave the worker running, close the terminal and return to the same home. Inspect `/alerts` and `/results`. Use **V** for raw text and **D** for a reviewed download.
5. Check the header and five rows ending in `9,81`. Run `shasum -a 256 squares-odd.csv` in the download directory. The expected digest for this exact example is `8fcd23d50c81d4a887624eedf916f1378175228b53c0ef1d30fc3b7bb129c667`.
6. Run the [CI comparison](daily.md#run-the-same-tests-on-two-machines). Repeat the field procedure after a network change and after sleep, one change at a time. Record required actions and verify the original IDs before any retry.

`python3 -B dev/v1/workspace.py --linux` exercises the CSV flow in the cross-system lab. For GPU hardware follow the [paired accelerator check](quick-start.md#optional-gpu-check). Use separate data to distinguish device selection from numerical agreement.

### Optional quorum drill

For an experiment that requires a fixed two-voter group, first review the `ffn` grants on the Mac and Arch as described in the [GPU example](quick-start.md#optional-gpu-check). Give the workstation the Mac's authenticated peer ID. Set `ARCH` to its complete worker ID and `ARCH_ADDR` to its reachable address. Only on the Mac, create the group once, before dispatching work.

```sh
sundancer mission create --id ffn --member "$ARCH" --route "$ARCH=$ARCH_ADDR"
sundancer mission status ffn
```

Confirm both voters. New assignments require both. An acknowledged offline queue can progress while the controller is away. Quorum is required again for retries or a second stage. Do not create this group for a direct-task or pipeline test. See [partition checks](state.md#partition-checks).

## Execution environments and installed clients

Reset both binary variables to a native executable. Use dedicated local images and a host with the required guest runtimes. Do not point the container fixture at an existing work container.

```sh
export SUNDANCER_BIN="$PWD/target/debug/sundancer"
export SUNDANCER_NATIVE_BIN="$SUNDANCER_BIN"
python3 -B dev/v1/containers.py --image alpine:3.23
python3 -B dev/v1/microvm.py /absolute/path/to/alpine-oci
```

Check two independent guest launches, the output allowlist, a nonzero exit, cancellation, removal of test instances and failure when a selected runtime or approved image becomes unavailable. See [guest requirements](execution.md).

For an optional GPU test activate a Python environment with NumPy and PyTorch and the intended accelerator. `dev/v1/daily.py --gpu` verifies top matches and scores against NumPy. `dev/v1/pipeline.py --gpu` checks placement and a measurement on a real backend. A platform hint alone is insufficient.

On macOS the following fixtures exercise installed clients in throwaway homes. Ensure the required CLI binaries are on the test path. Provider fixtures use a local responder and restrict network access. If the required test isolation is unavailable, record that limitation separately. Never substitute a personal account for a fixture.

```sh
python3 -B dev/v1/agents.py
python3 -B dev/v1/clients.py
python3 -B dev/m6/cli.py
python3 -B dev/v1/providers.py
```

Check tool registration, user scope, read-only access, safe removal, actual MCP tool calls and provider-specific output accounting. For provider-backed field work use separate permission and billing decisions. Log provider and client versions, elapsed time and counted calls without retaining secrets or private prompts.
