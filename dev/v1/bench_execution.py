"""Compare verified local matrix batches on one explicitly selected execution backend."""
import argparse
from contextlib import ExitStack, contextmanager
import hashlib
import json
import math
import os
from pathlib import Path
import platform
from statistics import median
import subprocess
import tempfile
from time import perf_counter

from bench import cost, read_prices, trial_cost


@contextmanager
def temporary_container(host, image, lifetime):
    # The Alpine timeout watchdog can outlive the script. PID 1 must reap
    # orphaned children or the container eventually exhausts its PID budget.
    def docker(*args):
        return subprocess.check_output(["docker", "--host", host, *args], text=True, timeout=20).strip()

    container = docker("run", "--pull=never", "--init", "-d", "--rm", "--network=none",
                       "--cap-drop=ALL", "--security-opt=no-new-privileges", "--read-only",
                       "--memory=128m", "--pids-limit=64", "--tmpfs", "/tmp:rw,nosuid,nodev,size=32m,mode=1777",
                       "--entrypoint=/bin/sh", image, "-c", 'exec sleep "$1"', "bench", str(lifetime))
    try:
        yield container
    finally:
        docker("stop", "-t", "1", container)


def measure(args, root):
    from bench_policy import verified_samples
    from pipeline import native, serve

    env = dict(PATH=os.environ["PATH"], HOME=str(root), SUNDANCER_HOME=str(root / "node"))
    target, backend, setup_ms = [], "native", 0
    with ExitStack() as stack:
        if args.docker_container or args.docker_image:
            host = os.environ.get("DOCKER_HOST") if not os.environ.get("DOCKER_CONTEXT") else None
            host = host or subprocess.check_output(
                ["docker", "context", "inspect", "--format", "{{.Endpoints.docker.Host}}"],
                text=True, timeout=15).strip()
            if not host.startswith("unix:///"):
                raise ValueError("use a local Unix socket")
            env["DOCKER_HOST"] = host
            if args.docker_container:
                # Never attach to a regular container. The fixture creates a
                # disposable offline container and cleans it up on exit.
                start = perf_counter()
                lifetime = max(240, (args.repeats + 1) * math.ceil(args.tasks / args.slots) * 5)
                name = stack.enter_context(temporary_container(host, args.docker_container, lifetime))
                target = ["--docker-container", name]
                setup_ms = 1000 * (perf_counter() - start)
                backend = "docker-container"
            else:
                target, backend = ["--docker-image", args.docker_image], "docker-image"
        elif args.microvm:
            target, backend = ["--microvm", args.microvm.resolve(strict=True)], "boxlite"
        script = root / "delay.sh"
        script.write_text(f'set -eu\nsleep {args.delay_ms / 1000:.3f}\n'
                          'printf "%s\\n" "$1" > "$SUNDANCER_OUTPUT_DIR/value.txt"\n')
        owner = native(env, "node", "id")
        stack.enter_context(serve(env))
        start = perf_counter()
        grant = json.loads(native(env, "grant", "add", "--peer", owner, "--mission", "lab", "--id", "delay",
                                  "--script", script, "--interpreter", "/bin/sh", "--arg", f"1..{args.tasks}",
                                  "--output", "value.txt", "--max-runs", str((args.repeats + 1) * args.tasks),
                                  "--timeout", "30", *target))
        grant_ms = 1000 * (perf_counter() - start)
        rows = []
        for i in range(args.repeats + 1):
            name = f"run-{i}"
            dest = root / name
            start = perf_counter()
            summary = json.loads(native(env, "matrix", "run", "--id", name, "--mission=lab",
                                        "--target", f"{owner}:delay", f"--param=i=1..{args.tasks}",
                                        f"--concurrency={args.slots}", f"--per-device={args.slots}",
                                        "--expect=value.txt", "--max-attempts=1", "--no-mdns", "--into", dest,
                                        timeout=60 + 35 * args.tasks))
            wall_ms = (perf_counter() - start) * 1000
            samples = verified_samples(summary, dest, args.tasks, grant["digest"])
            for sample in samples:
                r = sample["receipt"]
                assert r["device"] == owner and r["program"]["backend"].split("/")[0] == backend
            calls = json.loads(native(env, "quota", "show"))["requests"]["attempts"]
            assert not calls
            row = dict(wall_ms=wall_ms, worker_ms=sum(s["receipt"]["elapsed_ms"] for s in samples),
                       verified=len(samples), attempts=summary["attempts"], model_calls=calls)
            rows.append(row)
            print(backend, "cold" if not i else i, f'{wall_ms:.1f} ms, {cost(row, args.prices):.3f} units', flush=True)
        times = sorted(r["wall_ms"] for r in rows[1:])
        units = float(median(trial_cost(r, args.prices) for r in rows[1:]))
        if not 0 < units < math.inf:
            raise ValueError("a script workload needs a positive finite cost")
        return dict(backend=backend, container_setup_ms=setup_ms, grant_ms=grant_ms,
                    cold=rows[0], samples=rows[1:], prices=args.prices,
                    tasks=args.tasks, slots=args.slots, delay_ms=args.delay_ms, median_ms=median(times),
                    p95_ms=times[math.ceil(.95 * args.repeats) - 1] if args.repeats >= 20 else None,
                    cost=units, verified_per_unit=args.tasks / units, verified_per_s=1000 * args.tasks / median(times))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("target/release/sundancer"))
    parser.add_argument("--tasks", type=int, default=4)
    parser.add_argument("--slots", type=int, default=2)
    parser.add_argument("--delay-ms", type=int, choices=[25, 250, 1000], default=25)
    parser.add_argument("--repeats", type=int, default=5)
    parser.add_argument("--prices", type=Path, help="same JSON price overrides as bench.py")
    parser.add_argument("--out", type=Path, required=True)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--native", action="store_true")
    mode.add_argument("--docker-image", metavar="LOCAL_IMAGE")
    mode.add_argument("--docker-container", metavar="LOCAL_IMAGE", help="create a temporary container from this image")
    mode.add_argument("--microvm", type=Path, metavar="LOCAL_OCI_LAYOUT")
    args = parser.parse_args()
    if not __debug__ or not 1 <= args.slots <= args.tasks <= 64 or not 1 <= args.repeats <= 100:
        parser.error("enable assertions and specify 1–64 tasks, 1–tasks slots and 1–100 repeats")
    binary = args.binary.resolve(strict=True)
    if args.docker_image or args.docker_container:
        if (args.docker_image or args.docker_container).startswith("-"):
            parser.error("supply the name of a local image")
    if not args.native and not any([args.docker_image, args.docker_container, args.microvm]):
        parser.error("supply a local image or layout")
    if args.out.resolve() in (binary, args.prices and args.prices.resolve()):
        parser.error("choose a separate output file")
    try:
        args.prices = read_prices(args.prices)
    except ValueError as error:
        parser.error(str(error))
    os.environ["SUNDANCER_NATIVE_BIN"] = str(binary)
    with tempfile.TemporaryDirectory(prefix="sd-exec-") as tmp:
        report = measure(args, Path(tmp))
    report.update(binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),
                  version=subprocess.check_output([binary, "--version"], text=True).strip(),
                  host=dict(os=platform.system(), arch=platform.machine(), cpus=os.cpu_count()))
    args.out.write_text(json.dumps(report, allow_nan=False, indent=2) + "\n")


if __name__ == "__main__":
    main()
