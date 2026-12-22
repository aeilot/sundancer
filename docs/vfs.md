# Snapshots and data placement

[Sundancer Strata](components/strata.md) records the inputs available to an attempt. A snapshot describes files. It cannot restore a running process, an open file descriptor or a model session. It requires no FUSE mount. The [runtime](../crates/runtime/src/sharing.rs) controls access over the network.

## Choose what to copy

| Input | At creation | At each new attempt |
| --- | --- | --- |
| `--file logical=path` | Store bytes by SHA-256 and record the executable flag. Reuse duplicate objects. | Materialize a private writable copy. Changes to the original file have no effect. |
| `--external logical=path` | Record a worker-local binding and an optional declared `--data-version`. Skip reading the whole dataset. | Check availability. The data remains unverified even if it has a version label. |
| External regular file with `--verify-external` | Read the entire file and pin its digest. | Re-read the file. Stop if missing or different from the pinned bytes. |

Keep producers idle while capturing multiple inputs. External entries are symbolic links to the original data on the worker. A native script can change their targets after verification. Use managed copies for small mutable files. Use a separately protected data store for large inputs that must remain immutable.

## Reproduce an input on another worker

1. Follow the [creation example](components/strata.md#create-a-snapshot) and inspect `sundancer snapshot show baseline`. A name cannot be rebound to different content.
2. Check the recipient's identity and issue a [time-limited share](components/strata.md#share-with-another-device). A share is scoped to that peer and membership revision for 1 to 86,400 seconds.
3. On the receiver, use `snapshot pull` with the full source device ID, the share ID and local paths for any external data. The receiver fetches the portable manifest and up to four missing objects concurrently. It reuses verified objects and resumes partial downloads. External paths and external bytes stay on the source.
4. Compare the portable `manifest` identifiers. Different local bindings can produce different local snapshot IDs. Run `sundancer snapshot verify baseline --exact` on the execution host to require digests for every input. Use that host's local ID when [pinning a pipeline stage](pipelines.md).
5. Review the interpreter, entry point, inputs and output list. Sign off on the execution grant separately. The [daily CI procedure](daily.md#run-the-same-tests-on-two-machines) demonstrates matching source on two machines. Each attempt starts from a fresh materialization.

A snapshot accepts up to 10,000 entries and 1 GiB of copied data. The serialized portable share manifest is limited to 192 KiB. Logical names use ASCII letters, digits, `_`, `-`, `.` and `/`. Hidden components, case collisions, duplicate names and file/directory conflicts fail validation. See [manifest validation](https://github.com/aeilot/sundancer-strata/blob/main/src/manifest.rs) and [transfer tests](../crates/cli/tests/snapshots.rs).

## Read a single shared object

An [MCP client](mcp.md#use-a-second-machine) can call `list_files` and `read_file` with a share. Inline reads are limited to 128 KiB per copied object. They verify the object without importing the snapshot. External bindings are excluded. Use `read_result` and the original receipt for a direct task's output.

Revoking a share stops further authorized reads. It cannot erase copies previously received. Revoking a program, cancelling work and managing local copies are separate operations. A pipeline dependency does not implicitly forward outputs to the next worker. See [permissions](permissions.md) and [recovery](workflow.md).
