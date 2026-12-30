# Sundancer for Mac 1.0

[简体中文](personal.zh-CN.md) · [Permissions](permissions.md) · [Networking](network.md)

Start in **Tasks**. Leave the device menu on **Auto-select**, enter “Check the shell scripts on this Mac for syntax errors” and press Return. Proposals, questions, progress and results appear in one continuous conversation. Scroll up to read earlier turns. A conversation that starts with a task shows the device once at the top. An arrow shows the direction of work if that first task runs remotely. Each later result identifies the device by name. A percentage appears only when a program reports progress.

Press ⌘1 for Tasks, ⌘2 for Devices and ⌘3 for Sessions. ⌘F searches the current list. Escape returns to the composer. ⌘N starts a fresh task context without deleting earlier turns. ⌘, opens Settings.

## Install

Download `Sundancer-macos-arm64.zip` and `MACOS.sha256` from [the 2.0.0 release](https://github.com/aeilot/sundancer/releases/tag/v2.0.0). On an Apple Silicon Mac with macOS 14 or later, run `shasum -a 256 -c MACOS.sha256` in the download directory before extracting the ZIP. The app is ad hoc signed and has no Developer ID notarization. macOS may block a downloaded build. You can build it locally from the matching tag.

## Build

Use macOS 14 or later, Xcode with Swift 6, and a stable Rust toolchain. Open the Sundancer scheme in [the macOS project](../apps/macos/Sundancer.xcodeproj/project.pbxproj) or run these commands at the repository root.

```sh
xcodebuild -project apps/macos/Sundancer.xcodeproj -scheme Sundancer -configuration Release -destination 'platform=macOS' -derivedDataPath target/mac build
open target/mac/Build/Products/Release/Sundancer.app
```

The app embeds the 2.0 CLI and uses the existing Sundancer identity. Upgrade the worker to 2.0 for remote personal commands. Existing restricted programs still work on compatible older workers. Read the [upgrade and rollback guide](distribution.md#upgrade-from-174) first.

## Run a task

* In the bottom bar, choose **Codex** or **Claude**. Sign in to the corresponding local CLI before sending. A model request can incur charges. The planner can select an available program such as `ci/syntax` or propose a command on this Mac or a trusted worker. Pick **+ → Working directory** if the command needs project files. A remote path belongs to the worker.
* **Manual** lets you inspect the target, directory, command and outputs before clicking Run. Enable **Auto-run** from the separate control on the left or **Settings → Execution**. The opt-in applies to one agent, device and trust relationship. It includes generated shell commands. You have three seconds to pause. Overriding a pinned device, changing a program, retrying a proposal or using a session requires review. Use manual review for untrusted inputs.
* **Command** runs literal `/bin/sh` input immediately when you submit. Try `uname -msr`. With no directory selected the command starts in its private output directory. **Approved programs** lists grants that need no arguments or imported files. Their limits and environment still apply. Both modes work without a model.

The app can start a local worker on demand. It uses the existing identity and leaves an active worker in place.

## One request across devices

Try “Use Linux to generate the squares from 1 through 100, one per line. Send that file to macOS to count the lines and sum them.” The expected result is 100 lines and 338350. For independent work, try “Report the kernel version on this Mac and @arch.”

* **Auto-select** offers the agent this Mac and online peers that currently trust this controller. By default the agent picks the smallest suitable group. Choose a specific device in the menu for a single target. A folder, session or quoted output stays on its device. You can still use a restricted program by selecting its device directly.
* The proposal shows one route. An arrow means a later step waits for success. A plus sign groups independent steps. Click a step to inspect its exact program or command and pause the countdown. The moving mark shows observed activity. Reduce Motion disables the movement.
* A plan has up to eight steps. One **Run** approves the plan. To auto-run, every participant must already allow it for this agent and trust relationship. The app checks trust and program digests again at submission. No worker can substitute another machine.
* A dependency transfers only the named files shown in the plan. Sundancer checks the successful receipt, file size and digest before exposing data under `$SUNDANCER_INPUT_DIR`. The Mac accepts 64 MiB per step. For compatibility with personal workers, sending data to a remote step requires manual review and accepts at most 16 KiB total within the 32 KiB script limit. Encoded bytes are part of the remote command record. Keep secrets out of these transfers. Registered programs can run in parallel or in sequence. For their file transfers, use a Pipeline with explicit file rules.
* The supervisor runs on this Mac after the window closes. Keep the Mac awake and connected for handoffs. If a step fails, its dependants are blocked. Stop prevents new work and requests cancellation for active steps. Open the route to inspect each receipt. Reconnect checks the original task IDs. It never replays an uncertain submission on another machine.

Use `sundancer personal flow status FLOW_ID` to inspect a plan locally. Use `personal flow resume FLOW_ID` after the supervisor stops, or `personal flow cancel FLOW_ID` to stop the group. These owner actions are outside the model tool catalog.

## Settings and terminal tools

**Settings → Models** shows Codex CLI and Claude Code. Configure each model, custom model ID and reasoning effort separately. Model and effort settings are shared with the Sundancer terminal. The selector in Settings chooses which agent to configure. The task bar chooses which agent receives the next request. Existing sessions retain their agent and device. The app records usage reported by the adapters.

Type `/` for local actions. Use the arrow keys and Return to select one.

| Action | Where it goes |
| --- | --- |
| `/activity` or ⇧⌘A | Search recent terminal activity, inspect direct tasks and review Matrix and Pipeline runs. |
| `/fleet`, `/doctor` | Open Devices or check the selected device’s connection, load and capabilities. |
| `/files`, `/open` | Browse a snapshot by share ID or choose a working directory. Shared files up to 128 KiB can be previewed and saved. |
| `/model`, `/effort`, `/usage` | Inspect and adjust the agent’s settings. |
| `/service`, `/storage`, `/diagnostics` | Check the local worker, storage and diagnostics. |
| `/settings`, `/language`, `/theme`, `/notifications` | Configure the app’s language, appearance and completion notices. |
| `/new` | Start a conversation. |

Click the picture beside a device to choose one of 12 icons. Click its name to inspect the device. Icons are local to this Mac and follow the full device ID through renames and reconnects. A remote device starts with a neutral processor symbol.

## Connect once

1. On the fleet owner's Mac, open **Devices → Connect device**. The pairing window lasts up to five minutes.
2. On the other computer, use the command displayed on the Mac. Check the full worker identity before accepting the request on the Mac. If these devices are already members, simply run the trust command on the worker.
3. Select the paired computer in the composer, or address its local `@alias` in a task prompt.

Run the relevant command **on the worker** using the full controller ID.

```sh
sundancer personal connect MAC_DEVICE_ID --trust
sundancer personal list
sundancer personal revoke MAC_DEVICE_ID
```

Omit `--trust` for membership only. Add `--via IP:PORT` when local discovery is unavailable. Check `sundancer node status` before restarting an idle managed worker with the updated `sundancer node restart`. Restart a manually served worker in its original terminal.

**Trust permits arbitrary native commands as the worker account**, including file and network access. It applies to the named controller identity, including other software with access to that identity. Only enable it between computers you control. Trust is directional. Allowing another computer to control this Mac is a separate decision. Existing pairings stay restricted by default. Cancel running work before revoking if you need confirmation of cancellation. Revocation invalidates access to personal tasks and may leave running processes alive.

### Upgrade a paired Linux x86_64 worker

Copy the matching development archive and its matching `SHA256SUMS` to the Linux device. Use the existing account and `SUNDANCER_HOME`. Keep the extracted directory in a persistent location. These commands leave the installed binary in place.

```sh
sha256sum --check --ignore-missing SHA256SUMS
tar -xzf sundancer-2.0.0-linux-x86_64.tar.gz
cd sundancer-2.0.0-linux-x86_64
./sundancer node status
```

For an idle managed worker run `./sundancer node restart`, then use `./sundancer` to run the connect command shown in the Mac device details. Press ⌘R to refresh the Mac. For a system service, update the executable path and restart through the original service manager.

## Recovery and output

The worker keeps accepted tasks running after the app closes. Reopen the app to reconnect. A sleeping local computer cannot continue computing. If a submission lost its reply, check status first. Retry the original request using the saved ID. Sending the prompt again creates a different task.

Click the device name above a result to see the duration and exit code, or copy the command or task ID. Details show the command if it differs from your input. On local or personally trusted workers you can also see up to 16 KiB per log stream. The app skips output already visible above the disclosure. Standard error stays separate. Personal commands capture the last 128 KiB of stdout as `stdout.txt`. Use **… → Download all results** to keep important files. Remote access to personal receipts and artifacts lasts up to 30 days. Turn on completion notices in **Settings → General** to be notified when the app observes completion.

## Data and compatibility

Local history in `~/Library/Application Support/Sundancer/<controller>.json` includes prompts, scripts, directories, receipts, conversations and auto-run settings. Keep secrets out of these fields. The app caches up to 64 recent short personal command outputs (8 KiB each) in `~/Library/Caches/top.aeilot.sundancer/Previews/`. It verifies each against its receipt before displaying it offline. Revoking remote access leaves existing local data intact.

The selected agent receives the request, the eligible devices’ aliases, platforms and capabilities, candidate program and output names and any selected directory. Routing uses temporary target keys. Full device IDs and trust tokens stay local. Tasks can include up to ten recent messages from the same agent, target scope and working directory in the current run of the app. These can include prior requests, replies, task status and output names. Restarting the app restores the visible timeline and starts a fresh planning context. Saved sessions use their own recent messages.

**… → Quote output** attaches up to 2,000 characters of visible text to the composer for one message. You can remove it before sending. Proposals based on a quote require manual review. Logs and output are never attached automatically. **… → Open in Sessions** opens the discussion linked to that task. Sessions keep their own proposals and results in place. Use the toolbar back button or press ⌘[ to return to the session list. Viewing results, changing settings and checking status make no inference requests.

Personal access adds optional `personal_controllers` and `personal_commands` tables in the version 12 ledger on first use. Existing grants and limits are preserved. The 1.7.4 runtime can still open that ledger but does not implement the personal RPCs. It can display internal one-use grants as ordinary programs. A command pins its exact arguments, output policy and deadline. Replaying the same identity and task ID reuses the existing attempt. Changing the request or replaying it under a different trust epoch fails. Removing either membership voids that trust once the worker learns the new roster.

## Test

These tests use isolated devices, real worker processes and local response fixtures for Codex and Claude Code.

```sh
cargo test --locked -p sundancer-cli --test personal
cargo build --locked -p sundancer-cli
python3 -B dev/v1/macos.py
```
