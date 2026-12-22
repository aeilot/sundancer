# Strata in Sundancer

For the standalone library, Rust example and issue tracker, see [sundancer-strata](https://github.com/aeilot/sundancer-strata).

Strata pins files for direct tasks and repeatable experiments. It stores scripts and configuration by SHA-256, creates a private writable view for each attempt, and keeps external data in place. It has no network dependency. Runtime manages sharing and permissions. A controller can read selected copied objects through [MCP](../mcp.md#use-a-second-machine) with an explicit share.

## Create a snapshot

Run from the repository root. Replace `/data/weights.bin` with a readable local file. The example records an external binding to illustrate data placement. The [throughput script](../../examples/throughput.sh) itself uses synthetic inputs.

```sh
sundancer snapshot create --name baseline \
  --file bench.sh=examples/throughput.sh \
  --external data=/data/weights.bin --data-version data=v3
sundancer snapshot show baseline
sundancer snapshot verify baseline
sundancer snapshot list
```

`--file` accepts a regular file or a directory of ordinary files. File content is stored once under `strata/objects/<digest>`. Materialization uses the platform copy implementation, which may use copy-on-write when available. Each view is writable independently. The stored executable flag is applied to the copy.

`--external` records a local path and an optional declared version. By default, Strata checks availability without copying or scanning the data, and marks it unverified. Add `--verify-external` when creating a snapshot to hash each external regular file now and before materializing each new attempt. This costs a full read per file per check. `snapshot verify NAME --exact` requires all files to be pinned and matching. It cannot guarantee that an external file stays unchanged after verification.

External entries are symbolic links. They confer no write protection or isolation. A missing or changed pinned input blocks the attempt. Never point an external binding at sensitive data that the script should not access.

## Share with another device

On the source machine, review the file list and issue a read-only share for one paired device. The share expires after one hour by default.

```sh
sundancer snapshot share baseline --peer "$ARCH" --ttl 3600
sundancer snapshot shares
```

On the receiving workstation, assign the share's `id` to `SHARE`. Bind each external input to a location chosen on that workstation.

```sh
sundancer snapshot pull --from "$MAC" --share "$SHARE" --name baseline \
  --external data=/mnt/local/weights.bin
sundancer snapshot verify baseline
```

Use `--via HOST:PORT --no-mdns` when no route is cached and multicast is unavailable. Downloads resume from partial files and reuse verified cached objects. External locations are removed from the portable manifest. External bytes are never transferred by the snapshot service. Rebinding a different absolute path changes the device-local snapshot ID. Compare the portable `manifest` ID across devices.

The source owner can stop new reads with `sundancer snapshot revoke "$SHARE"`. Existing copies remain on the receiver. A share grants no execution rights. The receiving user must review the entry point and approve it separately. Use `--snapshot baseline --run bench.sh` with `--interpreter /bin/sh` in [the execution grant](../../crates/runtime/README.md#matrices-and-queues).

## Limits and integrity

Logical paths use ASCII letters, digits, underscores, hyphens, dots and slash separators. Hidden components, ambiguous casing, duplicates and file/directory collisions are rejected. A snapshot holds at most 10,000 entries and 1 GiB of copied inputs. The portable share manifest must fit within 192 KiB.

The snapshot ID derives from sorted entries. A label cannot move to different content. Strata checks the manifest and the materialized bytes, and publishes a new view only after all required inputs pass. See the [library tests](https://github.com/aeilot/sundancer-strata/blob/main/src/manifest.rs) and [two-node acceptance test](../../crates/cli/tests/snapshots.rs).
