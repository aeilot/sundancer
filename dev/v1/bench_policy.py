"""Paired controller trials against the selected native Sundancer executable."""
from contextlib import ExitStack
import hashlib
import json
import math
import os
from pathlib import Path
from time import perf_counter

from pipeline import native, serve


def _env(root, name):
    if not __debug__:
        raise RuntimeError("Run with Python assertions enabled")
    return dict(HOME=str(root), PATH=os.environ["PATH"], SUNDANCER_HOME=str(root / name))


def _pairs(labels, repeats):
    # Warm up both paths, then alternate which one runs first.
    for trial in range(repeats + 1):
        for label in labels[::-1] if trial % 2 else labels:
            yield label, trial


def _calls(*homes):
    count = sum(json.loads(native(home, "quota", "show"))["requests"]["attempts"] for home in homes)
    assert count == 0
    return count


def _batches(attempts):
    # The controller checkpoints an entire batch before the first worker job
    # can start. Both timestamps are local. Stage timestamps alone can differ
    # by a millisecond even within a single scheduling pass.
    batches = 0
    first_start = -1
    for attempt in sorted(attempts, key=lambda a: a["created_ms"]):
        if attempt["created_ms"] > first_start:
            batches += 1
            first_start = attempt["receipt"]["created_ms"]
        else:
            first_start = min(first_start, attempt["receipt"]["created_ms"])
    return batches


def pipeline_trials(root: Path, repeats: int, remote=False):
    """Execute one four-stage chain plus four independent tasks in two slots."""
    env = _env(root, "local")
    script = root / "write.sh"
    script.write_text('echo private-data > "$SUNDANCER_OUTPUT_DIR/data.txt"\n')
    with serve(env), ExitStack() as stack:
        ctl = native(env, "node", "id")
        worker, target = env, ctl
        labels = ("leaves-first", "chain-first")
        if remote:
            worker = _env(root, "remote")
            target = native(worker, "node", "id")
            address = stack.enter_context(serve(worker))
            invite = native(worker, "fleet", "invite", "--for", ctl)
            native(env, "fleet", "join", "--via", address, "--no-mdns", data=invite + "\n")
            labels = ("remote-leaves", "remote-chain")
        grant = json.loads(native(worker, "grant", "add", "--peer", ctl, "--mission", "lab",
                                  "--id", "write", "--script", script, "--interpreter", "/bin/sh",
                                  "--output", "data.txt", "--max-runs", str(16 * (repeats + 1))))
        stage = dict(targets=[dict(device=target if remote else "@local", grant="write")],
                     digest=grant["digest"], expect=["data.txt"])
        leaves = [dict(stage, id=f"leaf{i}", needs=[]) for i in range(4)]
        chain = [dict(stage, id=f"chain{i}", needs=[f"chain{i-1}"] if i else []) for i in range(4)]
        for label, trial in _pairs(labels, repeats):
            order = leaves + chain if label == labels[0] else chain + leaves
            spec = dict(id=f"{label}-{trial}", mission="lab", parallelism=2, stages=order)
            launch = json.loads(native(env, "pipeline", "start", "-", data=json.dumps(spec)))
            native(env, "job", "wait", launch["job"])
            result = json.loads(native(env, "pipeline", "status", spec["id"]))
            assert result["state"] == "succeeded", result
            progress = result["stages"]
            attempts = []
            for item in order:
                attempt, = progress[item["id"]]["attempts"]
                assert attempt["target"]["device"] == target
                receipt = attempt["receipt"]
                assert receipt["verified"] and receipt["artifacts"][0]["name"] == "data.txt"
                assert receipt["artifacts"][0]["digest"] == hashlib.sha256(b"private-data\n").hexdigest()
                assert receipt["program_digest"] == grant["digest"]
                for dep in item["needs"]:
                    assert attempt["created_ms"] >= progress[dep]["attempts"][0]["receipt"]["updated_ms"]
                attempts.append(attempt)
            assert len({a["id"] for a in attempts}) == len(progress) == 8
            calls = _calls(env, worker) if remote else _calls(env)
            start = result["created_ms"]
            yield label, dict(wall_ms=result["updated_ms"] - start, batches=_batches(attempts),
                              worker_ms=sum(a["receipt"]["metrics"]["elapsed_ms"] for a in attempts),
                              chain_start_ms=progress["chain0"]["attempts"][0]["created_ms"] - start,
                              attempts=len(attempts), verified=len(progress), model_calls=calls)


def matrix_trials(root: Path, repeats: int, scale: int, roi=None, tasks=8, slots=1):
    """Compare local execution with the same slot count on two unequal workers."""
    env = dict(_env(root, "ctl"), SUNDANCER_BENCH_DELAY=f"{0.025 * scale:.3f}")
    script = root / "delay.sh"
    script.write_text('set -eu\nsleep "$SUNDANCER_BENCH_DELAY"\necho "$1" > "$SUNDANCER_OUTPUT_DIR/value.txt"\n')
    ctl = native(env, "node", "id")
    with serve(env) as address, ExitStack() as stack:
        targets, workers, devices, digests = [], [], {}, set()
        for name, delay in [("fast", 0.10), ("slow", 0.40)]:
            worker = dict(_env(root, name), SUNDANCER_BENCH_DELAY=f"{delay * scale:.3f}")
            peer = native(worker, "node", "id")
            invite = native(env, "fleet", "invite", "--for", peer)
            native(worker, "fleet", "join", "--via", address, "--no-mdns", data=invite + "\n")
            route = stack.enter_context(serve(worker))
            grant = json.loads(native(worker, "grant", "add", "--id=delay", "--mission=policy", "--peer", ctl,
                                      "--script", script, "--interpreter=/bin/sh", f"--arg=1..{tasks}",
                                      "--output=value.txt", "--timeout=10"))
            digests.add(grant["digest"])
            targets.extend([f"--target={peer}:delay", f"--route={peer}={route}"])
            workers.append(worker)
            devices[peer] = name
        assert len(digests) == 1
        native(env, "grant", "add", "--id=delay", "--mission=policy", "--peer", ctl,
               "--script", script, "--interpreter=/bin/sh", f"--arg=1..{tasks}", "--output=value.txt", "--timeout=10")
        devices[ctl] = "local"
        for label, trial in _pairs(("online", "offline", "local"), repeats):
            run = f"{label}-{trial}"
            into = root / run
            args = ["matrix", "run", "--id", run, "--mission=policy", f"--param=n=1..{tasks}", "--expect=value.txt",
                    f"--concurrency={2 * slots}", "--max-attempts=1", "--no-mdns", "--into", into]
            if label == "local":
                args.extend([f"--per-device={2 * slots}", f"--target={ctl}:delay"])
            else:
                args.extend([f"--per-device={slots}", *targets])
                if roi is not None:
                    args.append(f"--roi={roi}")
            if label == "offline":
                args.append("--offline")
            start = perf_counter()
            summary = json.loads(native(env, *args, timeout=30 + tasks * (1 + 0.4 * scale)))
            wall = (perf_counter() - start) * 1000
            report = json.loads((into / "report.json").read_text())
            assert summary["tasks"] == summary["valid"] == summary["attempts"] == report["verified"] == tasks
            assert summary["retried"] == report["missing"] == 0
            counts = {devices[d["device"]]: d["valid"] for d in summary["devices"]}
            assert sum(counts.values()) == tasks
            samples = report["samples"]
            assert len({s["attempt"] for s in samples}) == len(samples) == tasks
            assert all(s["receipt"]["program"]["digest"] in digests for s in samples)
            assert sorted(int(s["args"][0]) for s in samples) == list(range(1, tasks + 1))
            work = {name: 0 for name in counts}
            for sample in samples:
                assert (into / sample["task"] / "value.txt").read_text() == sample["args"][0] + "\n"
                receipt = sample["receipt"]
                work[devices[receipt["device"]]] += receipt["elapsed_ms"]
            calls = _calls(env, *workers)
            if label == "local":
                floor = math.ceil(tasks / (2 * slots)) * 25
            else:
                floor = min(max(math.ceil(n / slots) * 100, math.ceil((tasks - n) / slots) * 400)
                            for n in range(tasks + 1))
            measured_floor = max(max(work.values()) / (2 * slots if label == "local" else slots),
                                 max(s["receipt"]["elapsed_ms"] for s in samples))
            yield label, dict(wall_ms=wall, worker_ms=sum(work.values()),
                              measured_floor_ms=measured_floor, service_fraction=measured_floor / wall,
                              attempts=summary["attempts"], verified=report["verified"], model_calls=calls,
                              ideal_ms=floor * scale, **counts)
