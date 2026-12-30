# Contributing to Sundancer

A small reproduction, an improvement to a confusing command or a test of a failure path is a useful contribution. Issues and pull requests may be written in English or Chinese. Please follow the [code of conduct](CODE_OF_CONDUCT.md). Send potential vulnerabilities through [private reporting](SECURITY.md).

## Choose a starting point

[Search the issue tracker](https://github.com/aeilot/sundancer/issues) for related work. For a change to the network protocol, database schema, permissions or execution semantics, describe the user-visible problem and compatibility impact before investing in a large patch. A small fix can go straight to a pull request.

| If you are changing | Start with |
| --- | --- |
| Terminal, CLI commands, MCP, controller launch | [CLI](crates/cli/README.md) and [integration tests](crates/cli/tests) |
| Native Mac app and personal device trust | [Mac guide](docs/personal.md), [SwiftUI project](apps/macos/Sundancer.xcodeproj/project.pbxproj) and [personal access tests](crates/cli/tests/personal.rs) |
| Direct tasks, shared files or client access | [Tool catalog](crates/cli/src/mcp/catalog.rs), [runtime](crates/runtime/src/harness.rs) and [harness tests](crates/cli/tests/harness.rs) |
| Discovery, pairing, roster and direct transport | [Beacon](https://github.com/aeilot/sundancer-beacon) |
| Local jobs, supervisors, progress and logs | [Ignition](https://github.com/aeilot/sundancer-ignition) |
| Grants, sweeps, queues, consensus, reports and recovery | [Runtime](crates/runtime/README.md) |
| Snapshots, file identity and local data bindings | [Strata](https://github.com/aeilot/sundancer-strata) |
| Agent adapters, usage and handoff | [Pilot](https://github.com/aeilot/sundancer-pilot) and [sanitized fixtures](crates/cli/tests/fixtures/README.md) |

Beacon, Ignition, Strata and Pilot each have their own repository. Send library changes there. To test a local checkout without changing the committed registry pin, use a temporary patch and review any lockfile changes before committing.

```sh
cargo test --workspace --config 'patch.crates-io.sundancer-strata.path="../sundancer-strata"'
```

The local version must satisfy the exact constraint in [Cargo.toml](Cargo.toml). Keep integration tests and CLI fixtures here. Update the pinned dependency only after its release is available.

See [how a run travels through the system](docs/concepts.md) for the boundaries between these components.

## Set up a checkout

Use macOS or Linux with a current stable Rust toolchain, a C compiler, Git and Python 3.9 or later for the documentation checks. The standard Rust suite uses real local processes, temporary directories and loopback sockets. It needs no GPU, Docker daemon or paid account.

```sh
git clone https://github.com/aeilot/sundancer.git
cd sundancer
cargo build --locked -p sundancer-cli
./target/debug/sundancer --demo
```

If using rustup, install the format and lint tools with `rustup component add rustfmt clippy`. Create a topic branch. Keep unrelated formatting and dependency refreshes out of the patch.

For manual testing, isolate your workspace from personal jobs. Run the following in one shell. Use a different directory for every simulated device.

```sh
export SUNDANCER_HOME="$(mktemp -d)"
./target/debug/sundancer node id
./target/debug/sundancer node serve --bind 127.0.0.1:0 --no-mdns
```

This starts a foreground node on loopback. For a second terminal, set `SUNDANCER_HOME` to that same directory if it should control the same device. Stop the foreground node with Ctrl+C after the test. Check for active jobs before discarding the directory.

## Verify your change

For documentation, run `python3 -B dev/check_docs.py`. If you change a command, try it on a fresh workspace. The first-run lab reads the manual grant and run commands directly from [the guide included with downloads](docs/quick-start.md).

For Rust changes, run the relevant tests during development, for example `cargo test --locked -p sundancer-cli --test offline`. Before submitting a code change, run the workspace checks from the repository root.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --locked --no-deps
cargo test --workspace --locked
cargo build --locked -p sundancer-cli
python3 -B examples/agent.py ./target/debug/sundancer
python3 -B dev/m6/terminal.py
python3 -B dev/v1/terminal.py
python3 -B dev/v1/pipeline.py
python3 -B dev/v1/chat.py
python3 -B dev/v1/recovery.py
python3 -B dev/v1/daily.py
python3 -B dev/v1/workspace.py
python3 -B dev/v1/discussion.py
```

On macOS, run `python3 -B dev/v1/macos.py` after building the CLI to exercise the Swift workspace with disposable worker identities and a Codex fixture. The [Mac guide](docs/personal.md#build) covers building the app bundle.

The terminal tests drive real processes through pseudo-terminals. Model responses come from fixtures. The MCP example uses two real loopback workers and no model. For a native controller and Linux worker, build the static Linux binary from the [development lab](crates/runtime/README.md#development-lab) and run `python3 -B dev/v1/mcp.py`. This optional Compose lab replays the [documented requests](docs/mcp.md#follow-one-task) and checks that CLI replay starts no second job. Record which checks used a fixture, container or physical machine.

The [pipeline](dev/v1/pipeline.py) and [mission chat](dev/v1/chat.py) checks use temporary homes, two local workers and real script outputs. With the Linux lab running, add `--linux` to the pipeline check and run `python3 -B dev/v1/nearby.py` for two-party discovery and approval. On a Mac with both client CLIs installed, use `python3 -B dev/v1/agents.py` to verify registration and removal in disposable configurations. `python3 -B dev/v1/clients.py` and `python3 -B dev/m6/cli.py` run the clients against loopback model fixtures. No provider account is required.

## Preserve the execution contract

- **Recovery.** Replaying an accepted attempt must find its existing record. Test the interruption between saving a decision and receiving its acknowledgement. Treat an unknown exit state as unresolved.
- **Authority.** A peer can request a review. The worker owns the grant. Test refusal as well as success, including stale membership or changes to the reviewed scope.
- **Persistence.** Include an upgrade test for schema changes. Preserve prior results and authorization limits. Document which versions can reopen the resulting data.
- **Evidence.** Verify the artifact bytes and grouping conditions. Account for retries separately from valid measurements. Keep first-round and retest samples separate.
- **Privacy.** Use synthetic inputs and disposable homes. Never commit invitation text, real identity material, raw agent transcripts or another person's results.

## Open a pull request

Explain the user-visible behavior, link any related issue and give a reviewer the shortest verification path. For terminal changes include a redacted screenshot or a reproducible terminal test. For changed behavior update the [documentation index](docs/README.md) if needed and add a concise entry under `Unreleased` in the [changelog](CHANGELOG.md). Create the section if the last release closed it.

Keep commands in both READMEs in sync. Use relative links between files. Put design proposals in a clearly labeled section separate from currently supported behavior. Describe new dependencies, migration risks and permission changes explicitly.

By contributing, you agree to provide your original contributions under the project's [MIT license](LICENSE).
