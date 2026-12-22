# Script execution environments

The owner of the **worker** chooses how an approved program runs. Pairing, selecting a device, trusting a project directory and authorizing an agent are separate decisions. The submitter names a grant and supplies permitted arguments. The submitter cannot select the worker's interpreter, container, host path or virtual machine.

| Grant target | Runs in | Shared resources | Best fit |
| --- | --- | --- | --- |
| Native, the default | A supervised local process | Worker account, file access, environment and network | Reviewed code, private snapshots, local toolchains and GPU access |
| Docker image | A fresh Linux container from a local image ID | Docker host kernel, image contents and a temporary file system | Repeated single-file scripts with a known toolchain |
| Docker container | A process in a running, non-privileged Linux container | Existing processes, mounts, file system, network and resource limits | A trusted persistent toolchain already maintained by the owner |
| BoxLite, experimental | A fresh Linux microVM per attempt | Local hypervisor and a verified OCI root file system | Testing short, self-contained jobs behind a guest kernel boundary |

Trust the approved script, image and runtime. A guest image provides the commands that bootstrap the job. Running Docker or BoxLite also gives the host CLI access to its own daemon or virtualization facilities. Review the [trust boundaries](permissions.md) before exposing a worker to peers.

## Bind a target to a new grant

Start `/node` on the worker. Inspect `sundancer docker` or `sundancer microvm` on that machine. The terminal offers the following choices for new local script approvals.

```text
/docker
/docker image alpine:3.23
/docker container my-runner
/docker native
/microvm /absolute/path/to/oci-layout
/microvm off
```

Select one at a time. Inspect the execution line when reviewing a local grant. The selection cannot rewrite an existing grant. To change one, stop any unwanted work, revoke its authorization and issue a new grant ID after review. A missing or changed target causes failure. There is no automatic native fallback.

The following shell example assumes the owner has already installed Docker, loaded a trusted Alpine image locally and reviewed [squares.sh](../examples/squares.sh). It authorizes only the same device for one attempt. Run it in an unused workspace or change the grant and task IDs.

```sh
sundancer docker
sundancer grant add --id odd-image --mission demo --peer "$(sundancer node id)" \
  --script examples/squares.sh --interpreter /bin/sh --arg odd \
  --output squares-odd.csv --max-runs 1 --ttl 900 --timeout 60 \
  --docker-image alpine:3.23
sundancer task --device @local start --mission demo --grant odd-image --id try-odd -- odd
sundancer task --device @local status --mission demo try-odd
```

Once the task succeeds, read the verified result with `sundancer task --device @local read-result --mission demo try-odd squares-odd.csv`. For another backend, replace the final grant option with `--docker-container my-runner` or `--microvm /absolute/path/to/oci-layout` and use distinct IDs. These three flags are mutually exclusive.

## Guest contract

* Use a single reviewed script, up to 16 MiB, with an absolute interpreter path **inside** the Linux environment. Guest grants require at least one permitted output name. Snapshot grants run natively in 1.5.
* Provide `/usr/bin/env`, `/bin/sh`, `setsid`, `timeout` with `-k`, `mktemp`, `mkdir`, `wc`, `cat`, `head`, `tail`, `rm` and a writable `/tmp`. Sundancer invokes the guest as UID and GID 65534. The runner uses an empty environment with a fixed path, execution IDs and a private scratch directory.
* The guest receives the script through stdin. No project directory is bind-mounted by Sundancer. The runner invokes the selected interpreter with positional arguments. Write approved outputs at the top level of `SUNDANCER_OUTPUT_DIR`. Guest progress files are local to the guest.
* The guest stream contains up to the last 1 MiB of standard output and the declared regular files, with a combined limit of 256 MiB. The controller separately enforces collection limits. Standard error goes to the supervisor log. Framing, sizes and names are checked before installation. A missing required file prevents a verified stage result.
* The guest timeout defaults to 3,600 seconds and cannot exceed 86,400. Timeout and disconnect handling target the invocation's process group. A process can escape a process group or leave external effects. Check the actual worker before repeating uncertain work.

The implementation is in [execution.rs](../crates/runtime/src/execution.rs) and the [guest runner](../crates/runtime/src/execution/run.sh).

## Docker

The worker resolves a local Unix socket, inspects the specified Linux target and saves its ID. A retagged image or a replacement container cannot replace that ID. Ensure the worker service can reach the same socket as your shell. A remote Docker TCP endpoint is rejected.

**Fresh image** uses `docker run --pull=never --rm`. Networking is disabled. The root file system is read-only. The process drops all capabilities and uses `no-new-privileges`. The limits are two CPUs, 512 MiB of memory, 128 processes and a 256 MiB private `/tmp` mounted with `noexec,nosuid,nodev`. Use an interpreter installed in the image.

**Running container** uses `docker exec` against its original ID. A stopped, paused, privileged or replaced container cannot be used. Existing mounts and network access may expose host data, secrets and other workloads. Inspect them first. New-container resource and network settings do not apply to this mode. Sundancer does not stop or remove the shared container on cancellation.

Run [the Docker checks](../dev/v1/containers.py) with `python3 -B dev/v1/containers.py --image alpine:3.23` after installing that image. The test creates a disposable container and checks both execution paths. See the upstream [run](https://docs.docker.com/reference/cli/docker/container/run/) and [exec](https://docs.docker.com/reference/cli/docker/container/exec/) references for Docker's own flags.

## Experimental BoxLite microVM

Install the [BoxLite CLI](https://docs.boxlite.ai/getting-started/installation) on Apple silicon or a Linux x86-64 or Arm64 host with hardware virtualization. Linux needs read and write access to `/dev/kvm`. The worker must be able to locate the CLI. Check the actual host and image before issuing a grant.

```sh
sundancer microvm
sundancer microvm /absolute/path/to/oci-layout
```

Supply a trusted local OCI layout directory with `oci-layout` version 1.0.0, `index.json` and `blobs/sha256/`. The index must select one image manifest for the host architecture and Linux. Nested indexes are rejected. Metadata documents are limited to 4 MiB each. A manifest has 1–128 layers with at most 1 GiB of layer data. Check the source and uncompressed footprint yourself. The grant pins a manifest digest. The launcher validates the available image before use.

A launch requests one vCPU, 256 MiB of RAM, a fresh guest, disabled networking, enabled BoxLite security controls, dropped capabilities and automatic removal. Concurrent invocations use separate leased runtime directories under `runtime/boxlite`. An image cache or runtime directory can outlive the guest. Review disk usage with `/diagnostics`.

The [BoxLite acceptance script](../dev/v1/microvm.py) checks boot IDs, exit codes, cancellation and image changes. A successful run on one host does not establish support for nested virtualization, GPU passthrough or another OS.
