# Installing and upgrading Sundancer

The Mac build targets Apple Silicon. The Linux kits are static musl binaries for x86-64 and ARM64. Each device runs its own binary and keeps a separate workspace. Choose one installation method per device. Check `command -v sundancer` and `sundancer --version` after installing, especially if you previously used `~/.local/bin`.

Use [Sundancer 2.0.0](https://github.com/aeilot/sundancer/releases/tag/v2.0.0) on every participating device. Try the [two-worker demo](cluster.md#try-it-on-one-computer) without touching an existing workspace. New installations can start with the [shell installer](#shell-installer) or [Sundancer for Mac](personal.md).

## Upgrade from 1.7.4

1. Stop new submissions. Check running tasks and resolve unknown attempts before changing versions. Stop controllers, login services, MCP clients and workers. On each machine, back up the complete `SUNDANCER_HOME` (default `~/.sundancer`), including SQLite companion files and the private identity. Keep the matching executable, external inputs and collected outputs. Store these backups privately.
2. Upgrade with the [original installation method](#upgrade-from-14). Check `command -v sundancer`, `sundancer --version` and `sundancer node status` on each device. Start workers with their original accounts, homes, slot limits and options. For a separate in-place CLI update, `sundancer restart` can replace an idle default managed worker. It refuses busy, foreground and unrecognized processes. Manage those with the original terminal or service. On macOS, the CLI can also identify a managed 1.7.4 worker launched through a Homebrew or uv `bin/sundancer` link. It checks the running process and the original job even if the link has since changed.
3. Register the [updated MCP tools](mcp.md#codex-and-claude-code) with the same permissions and workspace. Existing pairings do not authorize personal commands. Enable [personal access](personal.md) only for a controller you trust to run native commands as the worker account.
4. Check `sundancer pool` and review grants and inputs. A 1.7.4 worker still reports existing grants but slot usage is unknown. Upgrade all voters and participating workers before submitting a replicated batch. The first submission checks every voter. Test a new mission with a small batch, verify the results, then resume normal work.

For failover, configure a [replicated mission](cluster.md) **before submitting**. Existing local cluster jobs prevent converting that mission. Use a separate mission for a new voting group. Matrix, Pipeline and direct tasks keep their original owners and recovery rules. To tolerate losing any one host, put three votes on three independent machines. Keep sufficient authorized workers and inputs available.

### Roll back a replicated mission

Once a cluster log entry or snapshot reaches a voter, its mission database uses schema 2. Version 1.7.4 refuses to open it. Never edit the schema version by hand.

Stop all writers and isolate the group before restoring anything. Preserve the newer ledgers, receipts and external results for reconciliation. Restore each device's **own** coordinated pre-upgrade backup and matching executable at the original paths. Keep the workers offline. Check attempt IDs, external side effects, revocations and consumed grants against the preserved evidence. Run `sundancer grant revoke GRANT_ID` on the worker for any stale authorization. Reissue only the verified remaining allowance. If an attempt is uncertain, investigate it before allowing another execution. Reconnect only after all devices agree on the recovery point.

In the [upgrade regression](../dev/v1/cluster_upgrade.py), eight successful samples spend the entire grant. The old backup still shows eight unused runs. The test revokes the stale grant offline before any worker can accept more work.

For older versions, also review the changes for [1.7.3](#upgrade-from-173), [1.7.2](#upgrade-from-172), [1.7.1](#upgrade-from-171), [1.7.0](#upgrade-from-170), [1.6](#upgrade-from-16), [1.5](#upgrade-from-15) or [1.4](#upgrade-from-14).

## Shell installer

The [shell script](../install.sh) installs the latest stable release for Apple Silicon or Linux x86-64 and ARM64. It needs a POSIX shell, curl, tar, standard system utilities and either `sha256sum` or `shasum`. Run it as your own user.

```sh
curl -fsSL https://studio.aeilot.top/sundancer/install.sh | sh
```

The script reads the release manifest once, downloads the matching archive from its exact tag, verifies SHA-256 and checks the staged binary's version. This checks download integrity. You still trust the script host and the project's GitHub release. For independent verification, use the archive instructions below with a checksum you already trust.

The default destination is `~/.local/bin/sundancer`. The installer leaves your shell configuration, services and workspace alone. If necessary, run `export PATH="$HOME/.local/bin:$PATH"` in the current shell. Run `sundancer --version` to check which version it finds.

To inspect the script before running it, download it into a fresh directory. This example pins the binary and installs it separately from your current copy.

```sh
curl -fsSL https://raw.githubusercontent.com/aeilot/sundancer/main/install.sh -o install.sh
less install.sh
sh install.sh --version 2.0.0 --prefix "$HOME/sundancer-2.0"
"$HOME/sundancer-2.0/bin/sundancer" --version
```

If another package manager already provides `sundancer`, use that manager to upgrade or specify a separate absolute `--prefix`. A second install of the same binary leaves it in place. To replace an older standalone binary, finish active work, stop workers and close controllers first. Review the script, then run `sh install.sh --replace`. The installer refuses to replace symbolic links and special files.

## Try 2.0 alongside 1.7

In each extracted archive, run the following. For a source build substitute `./target/debug/sundancer` after `cargo build --locked -p sundancer-cli`.

```sh
export SUNDANCER_HOME="$HOME/.sundancer-test-2.0"
./sundancer --version
./sundancer
```

Keep the test home consistent **on each device**. Each machine creates a new identity. Use `/pair` on both devices for [nearby pairing](quick-start.md#pair-once). Check `sundancer node status` in the intended home. If an older managed worker is still running, review `/restart` or use `sundancer restart` on that device. Stop and relaunch custom workers with their original options. Never point an older binary at state already opened by a newer version.

## npm and Cargo

Use npm with the exact [GitHub release tarball](https://github.com/aeilot/sundancer/releases/tag/v2.0.0) to install 2.0.0 even when the registry lags. The package includes all three native executables and selects one at launch. Installation does not run a project script or download additional binaries.

```sh
npm install -g --ignore-scripts https://github.com/aeilot/sundancer/releases/download/v2.0.0/sundancer-2.0.0.tgz
sundancer --version
```

With current stable Rust and a C toolchain, use [Cargo](https://crates.io/crates/sundancer-cli) to build locally. The crate is named `sundancer-cli` and installs the command `sundancer`.

```sh
cargo install --locked sundancer-cli
sundancer --version
```

To pin this release with Cargo, use `cargo install --locked --version 2.0.0 sundancer-cli`. Stop your workers and controllers before [upgrading](#upgrade-from-174).

## Homebrew

The [project tap](https://github.com/aeilot/homebrew-tap) installs a checksummed archive from [GitHub Releases](https://github.com/aeilot/sundancer/releases). It supports Apple Silicon and Linux on x86-64 or ARM64.

```sh
brew install aeilot/tap/sundancer
brew test aeilot/tap/sundancer
sundancer --version
```

For a later release, run `brew update` and `brew upgrade aeilot/tap/sundancer`. Find the bundled examples with `brew --prefix aeilot/tap/sundancer` under `share/sundancer/examples`.

## Linux packages

Download one package and `PACKAGES.sha256` from [v2.0.0](https://github.com/aeilot/sundancer/releases/tag/v2.0.0). Run `uname -m` to choose a column. These are local package installs. They do not add a repository, start a worker or create a workspace.

| System | x86_64 | aarch64 |
| --- | --- | --- |
| Arch Linux | `sundancer-2.0.0-1-x86_64.pkg.tar.zst` | `sundancer-2.0.0-1-aarch64.pkg.tar.zst` |
| Debian or Ubuntu | `sundancer_2.0.0-1_amd64.deb` | `sundancer_2.0.0-1_arm64.deb` |
| Fedora or RHEL | `sundancer-2.0.0-1.x86_64.rpm` | `sundancer-2.0.0-1.aarch64.rpm` |

In a fresh directory with just the manifest and your package, check `sha256sum --ignore-missing --check PACKAGES.sha256`. Confirm the chosen filename reports `OK`. Use the matching command below, substituting the ARM64 filename when needed.

| System | Install on x86_64 |
| --- | --- |
| Arch Linux | `sudo pacman -U ./sundancer-2.0.0-1-x86_64.pkg.tar.zst` |
| Debian or Ubuntu | `sudo apt install ./sundancer_2.0.0-1_amd64.deb` |
| Fedora or RHEL | `sudo dnf install ./sundancer-2.0.0-1.x86_64.rpm` |

Run `sundancer` as your regular user. The binary installs in `/usr/bin`. Commands in the [quick start](quick-start.md) use `./sundancer` from an extracted archive. With a package installation, substitute `sundancer`.

Arch users who prefer to build a local package can download and review `PKGBUILD` instead. Check it against `PACKAGES.sha256`, put it in an empty directory and run `makepkg -si` as an ordinary user with `base-devel` installed. The recipe checks the archive for your architecture and produces `sundancer-bin`, which conflicts with the `sundancer` package above.

## npm and Python tools

For an isolated installation from [PyPI](https://pypi.org/project/sundancer/), run `uv tool install sundancer`. Check `sundancer --version` and use `uv tool upgrade sundancer` for updates.

For an offline installation, download the file you need from [GitHub Releases](https://github.com/aeilot/sundancer/releases/tag/v2.0.0) and verify its SHA-256 against `PACKAGES.sha256`. Both routes install the same native executable. They do not require a running server, an extra model client or a post-install download.

- **npm** ships all three binaries together. Run `npm install --global --ignore-scripts ./sundancer-2.0.0.tgz`. Its launcher selects the current platform and replaces itself with Sundancer.
- **uv** installs one wheel with `uv tool install --no-index ./FILENAME.whl`. Substitute the filename below. To replace a previous version installed with uv, add `--force`.

| Platform | Wheel |
| --- | --- |
| Apple Silicon | `sundancer-2.0.0-py3-none-macosx_11_0_arm64.whl` |
| Linux x86-64 | `sundancer-2.0.0-py3-none-manylinux_2_17_x86_64.musllinux_1_2_x86_64.whl` |
| Linux ARM64 | `sundancer-2.0.0-py3-none-manylinux_2_17_aarch64.musllinux_1_2_aarch64.whl` |

## Build from source

Use current stable Rust and a C toolchain on macOS or Linux. To install the tagged CLI directly, run `cargo install --locked --git https://github.com/aeilot/sundancer.git --tag v2.0.0 sundancer-cli`.

To try this checkout without installing, run these commands from the repository root.

```sh
cargo build --locked --release -p sundancer-cli
./target/release/sundancer --version
python3 -B examples/agent.py ./target/release/sundancer
```

The optional Python 3.9+ demo uses two temporary workers and leaves existing workspaces alone. Run `./target/release/sundancer` to open the [interactive workspace](quick-start.md). To install a verified local archive, follow the steps below. A GitHub release or a Homebrew tap is not required for a local build.

## Local installation

Get the appropriate archive, `install.py` and a trusted `SHA256SUMS` from [the release](https://github.com/aeilot/sundancer/releases/tag/v2.0.0). Verify the installer and the archive against the distributor's checksums before running anything. A checksum obtained from the same untrusted source as the archive cannot establish who built it. With all three archives, the installer and the formula in the current directory, check them together.

```sh
shasum -a 256 -c SHA256SUMS
python3 install.py sundancer-2.0.0-macos-arm64.tar.gz
"$HOME/.local/bin/sundancer" --version
```

On Linux, use `sha256sum -c SHA256SUMS` and substitute `sundancer-2.0.0-linux-x86_64.tar.gz` or `sundancer-2.0.0-linux-arm64.tar.gz`. If you only have one archive, verify its individual checksum. You can supply that digest with `--sha256` or select a trusted manifest with `--checksums PATH`.

The installer puts the executable in `~/.local/bin`. Change the destination with `--prefix DIRECTORY`. It checks the platform, validates a private copy, stages the binary, verifies the version, and refuses to overwrite an existing file without `--replace`. It never follows an existing executable symlink.

The installer copies only the executable. Unpack a verified archive for the [walkthrough and MCP demo](quick-start.md#try-the-harness), the [MIT license](../LICENSE), sample scripts and an optional accelerator verifier. You can run `./sundancer` directly in the extracted directory. Python is optional for the built-in CPU test.

## Upgrade from 1.7.3

For the Claude Code project test added in 1.7.4, upgrading the controller alone is sufficient. For 2.0 cluster jobs and personal commands, follow the [fleet upgrade](#upgrade-from-174). Prepare a new workspace, or continue one with `--from`, to let Claude Code run the project's test. A workspace prepared by 1.7.3 keeps its confirmation and its original permissions. The database formats are unchanged. Older versions may be unable to open a workspace created by 1.7.4.

## Upgrade from 1.7.2

Finish active workspaces, back up the private home with its writers stopped and replace the CLI on every device. Run `sundancer restart` for an idle managed worker and check `sundancer node status`. The database formats are unchanged. Workspaces prepared by 1.7.2 keep their confirmation, and a finished one can be reviewed, tested and applied.

Assigned agents and `cow tell` need the new version on the controller and on every selected worker. A run that includes an older worker stops before any device starts. Earlier `--agent` runs have no saved conversation to continue.

## Upgrade from 1.7.1

Finish active runs, stop writers and back up the private home. Upgrade the CLI, run `sundancer restart` for an idle managed worker and check `sundancer node status`. Restart a custom worker from its own terminal. Existing grants stay scoped to the original request. A new COW run sends a new immutable snapshot for review.

[Private workspaces](coding-workspaces.md) need Python 3.9+ on the controller and editing workers. Install Git 2.29+ on the controller for three-way file merges and on every editing worker if using `--git`. The controller keeps each private Git repository under its own Sundancer home. An upgrade never stages project files, creates a delegation or enables editing in an existing MCP configuration.

## Upgrade from 1.7.0

Finish active work and back up each private home with its writers stopped. Replace the CLI on each device and restart idle managed workers with `sundancer restart`. Restart custom workers in their original terminals. Check `sundancer node status` on each host before using fixed commands or [delegated approvals](approvals.md). No delegation is created on upgrade. Existing projects keep their original runner until they opt into [locked Python libraries](projects.md#locked-python-libraries).

## Upgrade from 1.6

**Startup changes in 1.7.** Running `sundancer` starts a new conversation. On the original controller, run `sundancer resume` to select an older conversation or `sundancer resume NAME` to open a known one. Then use `sundancer resume --last` in the same directory. Existing tasks and grants stay in place. For a saved matrix use `/runs` or `/watch ID`. See [conversation controls](tui.md#start-a-conversation).

Sundancer 1.7.0 adds local project, recovery, notification, service and retention records. To test privately, use a separate prefix, an empty `SUNDANCER_HOME` and a separate login service configuration. Do not run a copy of a live device identity alongside its original.

1. Check `type -a sundancer` and `sundancer node status`. Finish active jobs and controllers, then back up the complete private home with writers stopped. If a 1.7 development service was installed, run `sundancer service uninstall` from that installation first.
2. Replace the CLI using the same installation channel or a verified archive. Check `sundancer --version`. Run `sundancer restart` to replace an idle managed worker. A foreground or custom worker remains under its owner's control. Stop it in its original terminal and relaunch it with the intended options.
3. Verify the worker version and device ID. Check `sundancer grant list` and `sundancer ci status` in an existing project. Inspect `sundancer recovery status`. Earlier controller launches have no tracking receipt. Inspect the original run before resuming it.
4. The new CLI recognizes known 1.6 npm launcher paths on macOS, including global and project installs under a different prefix. If ownership is unclear, inspect `node status` and `job list` before stopping anything. A process name alone cannot establish ownership.

Use `sundancer update` for offline channel guidance. [Update checks](operations.md#check-for-an-upgrade), desktop delivery, login registration and storage retention require an explicit action. Automatic tracking of newly launched detached controllers is enabled by default. Use `sundancer recovery disable` for manual operation.

## Upgrade from 1.5

Sundancer 1.6 and 1.7 use worker ledger schema 12 and run schema 7. Use the same version on all participating devices. The [installation commands](#upgrade-from-14) below apply to both 1.4 and 1.5.

1. Finish outstanding work and stop the controllers and workers. Make a private backup of the **whole home** on each device, including SQLite sidecars. Preserve any external inputs and collected outputs.
2. Start the replacement build using the original home. Verify the device ID, an existing grant and its remaining uses, then inspect an old receipt. A managed restart refuses to replace a busy worker.
3. Reissue grants only where new [file permissions](pipeline-inputs.md) are needed. Existing grants acquire no export or import rights. Older workers cannot handle these new requests.

To roll back, stop all writers and restore the matching backup and executable together. Reconcile any intervening execution and spent permissions before accepting requests. Never open a migrated home with an older binary.

## Upgrade from 1.4

Finish active tasks and stop workers, controllers and MCP clients. Back up each complete `SUNDANCER_HOME`, including SQLite companion files. Upgrade each machine with the same method you used to install it.

| Installed with | Upgrade to 2.0.0 |
| --- | --- |
| npm | `npm install -g --ignore-scripts https://github.com/aeilot/sundancer/releases/download/v2.0.0/sundancer-2.0.0.tgz` |
| Cargo | `cargo install --locked --version 2.0.0 sundancer-cli` |
| Homebrew | `brew update && brew upgrade aeilot/tap/sundancer` |
| uv | `uv tool upgrade sundancer` |
| Standalone archive or Linux package | [Verify the new download](#local-installation) and use `install.py --replace` with the original prefix, or install the matching [Linux package](#linux-packages). |

Check `command -v sundancer` and `sundancer --version` on each device. Use the original `SUNDANCER_HOME`. Run `sundancer node status` to compare the local CLI and worker. If a managed worker is still on an older version, use [`sundancer restart`](troubleshooting.md#restart-a-worker-after-an-upgrade). Restart custom workers with their original arguments. Reopen the terminal and MCP clients.

If an existing managed worker still has active or queued work, the restart command refuses to stop it. It checks its original ledger format and leaves the worker able to finish. Wait until the original tasks have settled and check the status again. A custom worker must be restarted with its original arguments.

The runtime ledger advances from schema 10 to 12. The run database advances from 6 to 7. Grants, usage counters, task identities, prior files and conversations stay in the original home. Existing grants remain native. Verify `sundancer grant list` on the worker, reopen a known report and check the original attempt count. For a previously successful script with a local collection error, follow [collection recovery](troubleshooting.md#recover-existing-results).

Keep the pre-upgrade backup until validation is complete. To roll back, stop writers and restore a consistent pre-upgrade copy on its original device. Reconcile executions and consumed grants after the backup point before reconnecting. A stale copy of a ledger must never reauthorize work.

## Upgrade from 1.3

Follow the [1.4 procedure](#upgrade-from-14). Version 1.4 introduced private mission conversations, pipeline state and optional nearby pairing tables. A 1.3 worker knows the manual invitation flow only. Update both workers before using nearby pairing. Use `/runs` to revisit earlier matrix results.

## Upgrade from 1.2

Follow the [1.3 upgrade steps](#upgrade-from-13). To check local agents, open [`/setup`](quick-start.md#set-up-local-agents) on the machine that will run the agent. Other workers can run approved scripts without an agent CLI.

## Upgrade from 1.1

1. Finish any active work. Stop controllers, workers and MCP clients. Back up each complete `SUNDANCER_HOME` (default `~/.sundancer`) including SQLite companion files. Keep backups private.
2. Install 2.0.0 on each device. If you installed 1.1.0 with `install.py`, pass `--replace` and use the same prefix. If changing install methods, check `type -a sundancer` for older executables on your path.
3. Check `sundancer --version`, `sundancer node id` and `sundancer grant list` with the original home. Opening the stores [migrates the ledger and run schemas](#upgrade-from-14) to 12 and 7. Identities, grants, spent attempts and results carry over.
4. Restart your workers and clients. Check the executable path in `/mcp`. Open `/runs` to revisit an analysis or use `sundancer history RUN_ID --full` locally. Reading an answer makes no model request.

## Upgrade from 1.0

Stop old workers and controllers, back up each workspace and install the same 2.0 build throughout the fleet. Opening the stores [migrates the ledger and run schemas](#upgrade-from-14) to 12 and 7. Device IDs, existing grants and consumed budgets carry over. Verify them with `sundancer node id` and `sundancer grant list` before restarting workers.

Restart MCP clients as well. Check `/mcp` for the correct executable and home. A 1.0 worker lacks `task.list`. Use `sundancer task programs` with the local node running and check for `task_list` under `capabilities`. Previous experiment runs remain accessible through `/runs` and `run_status`.

## Upgrade a 0.1.0 workspace

1. Let active work finish and collect the results on the controller. Close the terminals and stop the old workers before changing versions. For a worker started by the TUI, locate its `node-…` job with `sundancer job list` and stop that job with `sundancer job cancel JOB_ID`. For foreground workers, stop the serving process.
2. Back up each entire Sundancer home, including identities and SQLite companion files. The default is `~/.sundancer`. Keep backups private. Back up external results and input directories at their original locations as well.
3. Verify the new kit. Run the installation command with `--replace` for the same prefix on each device. The installation only replaces the program. Opening existing state migrates the relevant database transactionally.
4. Check `sundancer node id` and `sundancer grant list`. Start the workers again with the original bind addresses, pool limits and discovery settings. Check `sundancer doctor` and reopen the previous experiment with `/watch ID`. The controller can verify existing results with `/report`.
5. Use the same version across the fleet. To roll back, stop the new processes and restore the matching old binaries and complete backups together. An old binary cannot read the newer database versions. A restored backup predates any later results, revocations or budget usage. Reconcile those before resuming.

## Assemble a local release candidate

From an Apple Silicon checkout with Rust, the two musl targets and their C cross-compilers, choose two new output directories. Get the version from the checkout. The command below uses Python 3.11 or later.

```sh
version="$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["workspace"]["package"]["version"])')"
python3 dev/package.py --target native --target aarch64-unknown-linux-musl \
  --target x86_64-unknown-linux-musl --out "target/kits-$version"
python3 dev/release.py --input "target/kits-$version" --tag "v$version" --out "target/release-$version"
(cd "target/release-$version" && shasum -a 256 -c SHA256SUMS && ruby -c sundancer.rb)
```

The macOS job also runs [the app packager](../dev/package_macos.py) with the executable from the verified native kit. It checks the signature of the extracted app, compares its helper byte for byte with that kit and runs the Swift workflow against the extracted helper. Attach `Sundancer-macos-arm64.zip` and `MACOS.sha256` separately from the CLI manifest. The app uses an ad hoc signature and has no Developer ID notarization.

The assembly step requires exactly one archive per target, each beside its manifest. It checks file lists, executable modes, embedded guides and examples, and local build paths. It generates a versioned Homebrew formula, copies the installer and computes the final checksums. The formula points to the matching GitHub release assets. It becomes usable through a Homebrew tap after those exact binaries are published. A local candidate alone creates no release or tap.

### Package manager assets

Run the [distribution script](../dev/distribute.py) from a clean checkout of the exact tag that produced the six CI files. It validates the archives and formula against that checkout, then builds the Debian, RPM, Arch, npm and wheel packages from those executables. It also fills in the checksums for the Arch recipe. Use [nFPM](https://github.com/goreleaser/nfpm) 2.49.2, npm and [wheel](https://wheel.readthedocs.io/en/stable/reference/wheel_pack.html) 0.48.0 on the path.

```sh
python3 -B dev/distribute.py --input "target/release-$version" --tag "v$version" --out "target/packages-$version"
(cd "target/packages-$version" && shasum -a 256 -c PACKAGES.sha256)
```

Test each package in a clean installation prefix or container and compare the installed binary with its input archive. Upload the resulting files alongside the six original assets. After publication, copy the release's `sundancer.rb` to `Formula/sundancer.rb` in the project tap. Check that a fresh Homebrew install passes `brew test aeilot/tap/sundancer`. The two checksum lists cover separate files so the original CI manifest stays intact.

Check the registry packages from a clean tagged checkout before publishing. Update `workspace.package.version` and the exact `sundancer-runtime` requirement together. Publish the runtime before the CLI. The four [standalone libraries](architecture.md#crates-and-dependencies) keep their own versions. Release library changes in the respective repositories first, then update the affected registry pins and review Cargo.lock in this checkout.

```sh
cargo publish --workspace --locked --dry-run
npm publish --ignore-scripts --dry-run --access public "target/packages-$version/sundancer-$version.tgz"
uv publish --dry-run "target/packages-$version"/*.whl
```

For the AUR, review the generated `PKGBUILD`, run `makepkg --printsrcinfo > .SRCINFO` and test `makepkg` in a clean Arch environment. Keep the source archive and built package out of the recipe repository.

### Upgrade checks

To verify an upgrade path, supply the previous and current directories of native archives and checksums. The checks use temporary homes and private installation prefixes.

```sh
python3 dev/v1/upgrade.py target/packages "target/release-$version"
for previous in 1.0.0 1.1.0 1.2.0 1.3.0 1.4.0 1.5.0 1.6.0 1.7.0 1.7.1 1.7.2 1.7.3 1.7.4
do
  if [ "$previous" != "$version" ]; then
    python3 dev/v1/upgrade.py "target/release-$previous" "target/release-$version"
  fi
done
```

The packaging workflow downloads the matching 1.4.0, 1.5.0, 1.6.0, 1.7.0, 1.7.1, 1.7.2, 1.7.3 and 1.7.4 archives for each host and uses the [pinned archive checksums](../dev/v1/upgrade-baseline.sha256). The [upgrade test](../dev/v1/upgrade.py) checks a rejected replacement, a managed worker restart, unchanged identity and grants, existing history, new results and a previously interrupted collection with no uses left. The [restart test](../dev/v1/restart.py) also holds a real previous-version job open, refuses a restart, then finishes and reads its result across the upgrade. The installer verifies bytes before replacing a binary. The application performs storage migrations when opening its stores.

## Release controls

[CI](../.github/workflows/ci.yml) checks documentation links and examples, formatting, Clippy, Rust API documentation, and Rust and terminal tests on macOS and Linux. A version tag or manual run adds three builds, archive installation checks and assembly. Only a manual run on the matching tag with `draft` selected asks GitHub to create a draft. Publishing is a separate maintainer action.

Default builds have no Developer ID notarization. To create a signed distribution on a Mac, use a configured Developer ID Application identity and Keychain notary profile. Pass both `--signing-identity` and `--notary-profile` to `dev/package.py`. This explicit option signs a staged copy with a timestamp and hardened runtime, submits a ZIP of that copy to Apple, waits for acceptance and runs a local Gatekeeper assessment. Keep the submission ID with the release evidence and verify the downloaded archive on a clean Mac with the network available. If the Mac archive changes, regenerate the whole final manifest and formula before distributing it.
