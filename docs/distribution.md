# Installing and upgrading Sundancer 1.1

The Mac build targets Apple Silicon. The Linux kits are static musl binaries for x86-64 and ARM64. Each device runs its own binary and keeps a separate workspace. No system service, root account or hosted controller is required.

## Build from source

This checkout builds Sundancer 1.1.0. Use current stable Rust and a C toolchain on macOS or Linux. Run these commands from the repository root.

```sh
cargo build --locked --release -p sundancer-cli
./target/release/sundancer --version
python3 -B examples/agent.py ./target/release/sundancer
```

The optional Python 3.9+ demo uses two temporary workers and leaves existing workspaces alone. Run `./target/release/sundancer` to open the [interactive workspace](quick-start.md). To install a verified local archive, follow the steps below. A GitHub release or a Homebrew tap is not required for a local build.

## Local installation

Get the appropriate archive, `install.py` and a trusted `SHA256SUMS`. Verify the installer and the archive against the distributor's checksums before running anything. A checksum obtained from the same untrusted source as the archive cannot establish who built it. With all five release assets in the current directory, check them together.

```sh
shasum -a 256 -c SHA256SUMS
python3 install.py sundancer-1.1.0-macos-arm64.tar.gz
"$HOME/.local/bin/sundancer" --version
```

On Linux, use `sha256sum -c SHA256SUMS` and substitute `sundancer-1.1.0-linux-x86_64.tar.gz` or `sundancer-1.1.0-linux-arm64.tar.gz`. If you only have one archive, verify its individual checksum. You can supply that digest with `--sha256` or select a trusted manifest with `--checksums PATH`.

The installer puts the executable in `~/.local/bin`. Change the destination with `--prefix DIRECTORY`. It checks the platform, validates a private copy, stages the binary, verifies the version, and refuses to overwrite an existing file without `--replace`. It never follows an existing executable symlink.

The installer copies only the executable. Unpack a verified archive for the [walkthrough and MCP demo](quick-start.md#try-the-harness), the [MIT license](../LICENSE), sample scripts and an optional accelerator verifier. You can run `./sundancer` directly in the extracted directory. Python is optional for the built-in CPU test.

## Upgrade from 1.0

Stop old workers and controllers, back up each workspace and install the same 1.1 build throughout the fleet. The runtime ledger stays at schema 10 and the run database stays at schema 6. Device IDs, existing grants and consumed budgets carry over. Verify them with `sundancer node id` and `sundancer grant list` before restarting workers.

Restart MCP clients as well. Check `/mcp` for the correct executable and home. A 1.0 worker lacks `task.list`. Use `sundancer task programs` with the local node running and check for `task_list` under `capabilities`. Previous experiment runs remain accessible through `/runs` and `run_status`.

## Upgrade a 0.1.0 workspace

1. Let active work finish and collect the results on the controller. Close the terminals and stop the old workers before changing versions. For a worker started by the TUI, locate its `node-…` job with `sundancer job list` and stop that job with `sundancer job cancel JOB_ID`. For foreground workers, stop the serving process.
2. Back up each entire Sundancer home, including identities and SQLite companion files. The default is `~/.sundancer`. Keep backups private. Back up external results and input directories at their original locations as well.
3. Verify the new kit. Run the installation command with `--replace` for the same prefix on each device. The installation only replaces the program. Opening existing state migrates the relevant database transactionally.
4. Check `sundancer node id` and `sundancer grant list`. Start the workers again with the original bind addresses, pool limits and discovery settings. Check `sundancer doctor` and reopen the previous experiment with `/watch ID`. The controller can verify existing results with `/report`.
5. Use the same version across the fleet. To roll back, stop the new processes and restore the matching old binaries and complete backups together. An old binary cannot read the newer database versions. A restored backup predates any later results, revocations or budget usage. Reconcile those before resuming.

## Assemble a local release candidate

From an Apple Silicon checkout with Rust, the two musl targets and their C cross-compilers, choose two new output directories.

```sh
python3 dev/package.py --target native --target aarch64-unknown-linux-musl \
  --target x86_64-unknown-linux-musl --out target/kits-1.1.0
python3 dev/release.py --input target/kits-1.1.0 --tag v1.1.0 --out target/release-1.1.0
(cd target/release-1.1.0 && shasum -a 256 -c SHA256SUMS && ruby -c sundancer.rb)
```

The assembly step requires exactly one archive per target, each beside its manifest. It checks file lists, executable modes, embedded guides and examples, and local build paths. It generates a versioned Homebrew formula, copies the installer and computes the final checksums. The formula points to the matching GitHub release assets. It becomes usable through a Homebrew tap after those exact binaries are published. A local candidate alone creates no release or tap.

To verify either upgrade path, supply the previous and current directories of native archives and checksums. The checks use temporary homes and private installation prefixes.

```sh
python3 dev/v1/upgrade.py target/packages target/release-1.1.0
python3 dev/v1/upgrade.py target/release-1.0.0 target/release-1.1.0
```

## Release controls

[CI](../.github/workflows/ci.yml) checks documentation links and examples, formatting, Clippy, Rust API documentation, and Rust and terminal tests on macOS and Linux. A version tag or manual run adds three builds, archive installation checks and assembly. Only a manual run on the matching tag with `draft` selected asks GitHub to create a draft. Publishing is a separate maintainer action.

Default builds have no Developer ID notarization. To create a signed distribution on a Mac, use a configured Developer ID Application identity and Keychain notary profile. Pass both `--signing-identity` and `--notary-profile` to `dev/package.py`. This explicit option signs a staged copy with a timestamp and hardened runtime, submits a ZIP of that copy to Apple, waits for acceptance and runs a local Gatekeeper assessment. Keep the submission ID with the release evidence and verify the downloaded archive on a clean Mac with the network available. If the Mac archive changes, regenerate the whole final manifest and formula before distributing it.
