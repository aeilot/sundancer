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


def _run_pipeline(env, spec, device, outputs):
    launch = json.loads(native(env, "pipeline", "start", "-", data=json.dumps(spec)))
    native(env, "job", "wait", launch["job"])
    result = json.loads(native(env, "pipeline", "status", spec["id"]))
    assert result["state"] == "succeeded", result
    progress = result["stages"]
    assert outputs.keys() == progress.keys()
    attempts = {}
    for item in spec["stages"]:
        key = item["id"]
        attempt, = progress[key]["attempts"]
        assert attempt["target"]["device"] == device
        assert attempt["target"]["grant"] == item["targets"][0]["grant"]
        receipt = attempt["receipt"]
        artifact, = receipt["artifacts"]
        assert receipt["verified"] and artifact["name"] == "data.txt"
        assert artifact["digest"] == hashlib.sha256(outputs[key]).hexdigest()
        assert receipt["program_digest"] == item["digest"]
        for dep in item["needs"]:
            assert attempt["created_ms"] >= progress[dep]["attempts"][0]["receipt"]["updated_ms"]
        attempts[key] = attempt
    assert len({a["id"] for a in attempts.values()}) == len(progress) == len(spec["stages"])
    start = result["created_ms"]
    sample = dict(wall_ms=result["updated_ms"] - start, batches=_batches(attempts.values()),
                  worker_ms=sum(a["receipt"]["metrics"]["elapsed_ms"] for a in attempts.values()),
                  attempts=len(attempts), verified=len(progress))
    return {k: a["created_ms"] - start for k, a in attempts.items()}, sample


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
            outputs = {item["id"]: b"private-data\n" for item in order}
            starts, sample = _run_pipeline(env, spec, target, outputs)
            calls = _calls(env, worker) if remote else _calls(env)
            yield label, dict(sample, chain_start_ms=starts["chain0"], model_calls=calls)


def _layered_stages(grant, digest):
    # Match overlapping_windows(6, 0) in the Rust scheduler tests.
    parents = [[] for _ in range(16)]
    parents.extend([[(6 + i + j) % 16 for j in range(12)] for i in range(6)])
    parents.extend([list(range(12)), list(range(12))])
    return [dict(id=f"s{i}", args=[str(i + 1)], needs=[f"s{j}" for j in sorted(deps)],
                 targets=[dict(device="@local", grant=grant)], digest=digest, expect=["data.txt"])
            for i, deps in enumerate(parents)]


def layered_trials(root: Path, repeats: int):
    """Run a four-wave graph with two different ratios of work to startup time."""
    env = _env(root, "local")
    outputs = {f"s{i}": f"{i + 1}\n".encode() for i in range(24)}
    layouts = {}
    with serve(env):
        owner = native(env, "node", "id")
        for delay in (25, 250):
            label = f"layered-{delay}"
            script = root / f"{label}.sh"
            script.write_text(f'set -eu\nsleep {delay / 1000:.3f}\n'
                              'printf "%s\\n" "$1" > "$SUNDANCER_OUTPUT_DIR/data.txt"\n')
            grant = json.loads(native(env, "grant", "add", "--peer", owner, "--mission", "lab",
                                      "--id", label, "--script", script, "--interpreter", "/bin/sh",
                                      "--arg", "1..24", "--output", "data.txt",
                                      "--max-runs", str(24 * (repeats + 1))))
            assert grant["digest"] == hashlib.sha256(script.read_bytes()).hexdigest()
            layouts[label] = delay, _layered_stages(label, grant["digest"])
        for label, trial in _pairs(tuple(layouts), repeats):
            delay, stages = layouts[label]
            spec = dict(id=f"{label}-{trial}", mission="lab", parallelism=6, stages=stages)
            starts, sample = _run_pipeline(env, spec, owner, outputs)
            yield label, dict(sample, delay_ms=delay, slots=spec["parallelism"],
                              edges=sum(len(s["needs"]) for s in stages),
                              first_leaf_ms=min(starts[s["id"]] for s in stages if s["needs"]),
                              model_calls=_calls(env))


def grant_trials(root: Path, repeats: int):
    """Time preview and execution for sixteen independently authorized programs."""
    env, peer = _env(root, "local"), _env(root, "remote")
    with serve(env), serve(peer) as address:
        owner, remote = (native(home, "node", "id") for home in (env, peer))
        invite = native(peer, "fleet", "invite", "--for", owner)
        native(env, "fleet", "join", "--via", address, "--no-mdns", data=invite + "\n")
        programs, outputs = {}, {}
        for i in range(16):
            key = f"write{i}"
            script = root / f"{key}.sh"
            script.write_text(f'echo result-{i} > "$SUNDANCER_OUTPUT_DIR/data.txt"\n')
            programs[key] = hashlib.sha256(script.read_bytes()).hexdigest()
            outputs[key] = hashlib.sha256(f"result-{i}\n".encode()).hexdigest()
            for worker in (env, peer):
                grant = json.loads(native(worker, "grant", "add", "--peer", owner, "--mission", "lab",
                                          "--id", key, "--script", script, "--interpreter", "/bin/sh",
                                          "--output", "data.txt", "--max-runs", str(repeats + 1)))
                assert grant["digest"] == programs[key]
        for label, trial in _pairs(("local-grants", "remote-grants"), repeats):
            target = owner if label == "local-grants" else remote
            stages = [dict(id=key, targets=[dict(device=target, grant=key)],
                           digest=digest, expect=["data.txt"]) for key, digest in programs.items()]
            run = f"{label}-{trial}"
            plan = json.dumps(dict(id=run, mission="lab", parallelism=4, stages=stages))
            start = perf_counter()
            preview = json.loads(native(env, "pipeline", "preview", "-", data=plan))
            ready = perf_counter()
            launch = json.loads(native(env, "pipeline", "start", "-", data=plan))
            native(env, "job", "wait", launch["job"])
            end = perf_counter()
            result = json.loads(native(env, "pipeline", "status", run))
            assert preview["started"] is False and result["state"] == "succeeded", result
            assert programs.keys() == result["stages"].keys() == preview["stages"].keys()
            attempts = set()
            worker_ms = 0
            last_exit = 0
            for key, digest in programs.items():
                choice = preview["stages"][key]["preferred"]
                attempt, = result["stages"][key]["attempts"]
                assert choice["device"] == target and choice["grant"] == key and attempt["target"] == choice
                receipt = attempt["receipt"]
                artifact, = receipt["artifacts"]
                assert receipt["verified"] and receipt["program_digest"] == digest
                assert artifact["name"] == "data.txt" and artifact["digest"] == outputs[key]
                attempts.add(attempt["id"])
                worker_ms += receipt["metrics"]["elapsed_ms"]
                last_exit = max(last_exit, receipt["updated_ms"])
            assert len(attempts) == len(programs)
            # Both loopback workers share the controller's wall clock.
            yield label, dict(wall_ms=(end - start) * 1000, preview_ms=(ready - start) * 1000,
                              run_ms=(end - ready) * 1000, worker_ms=worker_ms,
                              finalize_ms=result["updated_ms"] - last_exit,
                              attempts=len(attempts), verified=len(outputs), grants=len(programs),
                              model_calls=_calls(env, peer))


def verified_samples(summary, into, tasks, digest):
    report = json.loads((into / "report.json").read_text())
    assert summary["tasks"] == summary["valid"] == summary["attempts"] == report["verified"] == tasks
    assert summary["retried"] == report["missing"] == 0
    samples = report["samples"]
    assert len({s["attempt"] for s in samples}) == len({s["task"] for s in samples}) == len(samples) == tasks
    assert {tuple(s["args"]) for s in samples} == {(str(i),) for i in range(1, tasks + 1)}
    for sample in samples:
        receipt = sample["receipt"]
        assert receipt["program"]["digest"] == digest
        assert type(receipt["elapsed_ms"]) is int and receipt["elapsed_ms"] >= 0
        artifact, = receipt["artifacts"]
        expected = (sample["args"][0] + "\n").encode()
        assert (into / sample["task"] / "value.txt").read_bytes() == expected
        assert artifact["name"] == "value.txt" and artifact["digest"] == hashlib.sha256(expected).hexdigest()
    return samples


def matrix_trials(root: Path, repeats: int, scale: int, roi=None, tasks=8, slots=1, local_only=False):
    """Compare local execution with the same slot count on two unequal workers."""
    env = dict(_env(root, "ctl"), SUNDANCER_BENCH_DELAY=f"{0.025 * scale:.3f}")
    script = root / "delay.sh"
    script.write_text('set -eu\nsleep "$SUNDANCER_BENCH_DELAY"\necho "$1" > "$SUNDANCER_OUTPUT_DIR/value.txt"\n')
    ctl = native(env, "node", "id")
    with serve(env) as address, ExitStack() as stack:
        targets, workers, devices, digests = [], [], {}, set()
        peers = [] if local_only else [("fast", 0.10), ("slow", 0.40)]
        for name, delay in peers:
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
        grant = json.loads(native(env, "grant", "add", "--id=delay", "--mission=policy", "--peer", ctl,
                                  "--script", script, "--interpreter=/bin/sh", f"--arg=1..{tasks}",
                                  "--output=value.txt", "--timeout=10"))
        digests.add(grant["digest"])
        assert len(digests) == 1
        devices[ctl] = "local"
        labels = ("local",) if local_only else ("online", "offline", "local")
        for label, trial in _pairs(labels, repeats):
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
            samples = verified_samples(summary, into, tasks, grant["digest"])
            counts = {devices[d["device"]]: d["valid"] for d in summary["devices"]}
            assert sum(counts.values()) == tasks
            work = {name: 0 for name in counts}
            observed = {name: 0 for name in counts}
            for sample in samples:
                receipt = sample["receipt"]
                name = devices[receipt["device"]]
                assert (name == "local") == (label == "local")
                observed[name] += 1
                work[name] += receipt["elapsed_ms"]
            assert observed == counts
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
                              attempts=summary["attempts"], verified=len(samples), model_calls=calls,
                              ideal_ms=floor * scale, **counts)


def shared_trials(root: Path, repeats: int, roi: int, label: str, tasks: int, slots: int,
                  workers: dict, per_device: int = 1):
    """Measure placement with verified timing history and fresh worker limits."""
    env = _env(root, "ctl")
    script = root / "delay.sh"
    script.write_text('set -eu\nsleep "$SUNDANCER_BENCH_DELAY"\necho "$1" > "$SUNDANCER_OUTPUT_DIR/value.txt"\n')
    ctl = native(env, "node", "id")
    with serve(env) as address, ExitStack() as stack:
        peers = {}
        for name, (delay, _) in workers.items():
            worker = dict(_env(root, name), SUNDANCER_BENCH_DELAY=f"{delay / 1000:.3f}")
            peer = native(worker, "node", "id")
            invite = native(env, "fleet", "invite", "--for", peer)
            native(worker, "fleet", "join", "--via", address, "--no-mdns", data=invite + "\n")
            peers[peer] = (name, worker, stack.enter_context(serve(worker)))
        assert len(peers) == len(workers)
        for i in range(repeats + 1):
            grant_id = f"share-{i}"
            targets, history, digests = [], {}, set()
            calibration_ms = 0
            calibration_worker_ms = 0
            # Reserve two uses for the same calibration inputs on each worker.
            for peer, (name, worker, route) in peers.items():
                limit = 2 + workers[name][1]
                grant = json.loads(native(worker, "grant", "add", "--id", grant_id, "--mission=policy", "--peer", ctl,
                                          "--script", script, "--interpreter=/bin/sh", f"--arg=1..{tasks}",
                                          "--output=value.txt", "--timeout=10", f"--max-runs={limit}"))
                digests.add(grant["digest"])
                target = [f"--target={peer}:{grant_id}", f"--route={peer}={route}"]
                targets.extend(target)
                run = f"learn-{i}-{name}"
                dest = root / run
                start = perf_counter()
                calibration = json.loads(native(env, "matrix", "run", "--id", run, "--mission=policy",
                                                "--param=n=1..2", "--expect=value.txt", "--concurrency=1",
                                                "--per-device=1", "--max-attempts=1", "--no-mdns",
                                                "--into", dest, *target))
                calibration_ms += 1000 * (perf_counter() - start)
                samples = verified_samples(calibration, dest, 2, grant["digest"])
                assert all(s["receipt"]["device"] == peer and s["receipt"]["program"]["grant"] == grant_id
                           for s in samples)
                worker_ms = sum(s["receipt"]["elapsed_ms"] for s in samples)
                calibration_worker_ms += worker_ms
                history[f"{name}_ms"] = worker_ms // 2
            digest, = digests
            run = f"share-{i}"
            dest = root / run
            started = perf_counter()
            summary = json.loads(native(env, "matrix", "run", "--id", run, "--mission=policy", f"--param=n=1..{tasks}",
                                        "--expect=value.txt", f"--concurrency={slots}", f"--per-device={per_device}",
                                        f"--roi={roi}",
                                        "--max-attempts=1", "--no-mdns", "--into", dest, *targets))
            elapsed = 1000 * (perf_counter() - started)
            samples = verified_samples(summary, dest, tasks, digest)
            counts = {name: 0 for name, _, _ in peers.values()}
            tracked = "long" if label == "multi-slot" else "short" if slots == 3 else "slow"
            history[f"initial_{tracked}"] = 0
            for s in samples:
                r = s["receipt"]
                assert r["program"]["grant"] == grant_id
                name = peers[r["device"]][0]
                counts[name] += 1
                if name == tracked and int(s["args"][0]) <= slots:
                    history[f"initial_{tracked}"] += 1
                if slots == 2 and s["args"] == ["1"]:
                    history["first_slow"] = int(name == "slow")
                    history["first_regular"] = int(name == "regular")
            assert all(counts[name] <= workers[name][1] for name in workers)
            yield label, dict(wall_ms=elapsed, worker_ms=sum(s["receipt"]["elapsed_ms"] for s in samples),
                              attempts=summary["attempts"], verified=len(samples), calibration=2 * len(workers),
                              calibration_ms=calibration_ms, calibration_worker_ms=calibration_worker_ms,
                              model_calls=_calls(env, *(w for _, w, _ in peers.values())), **counts, **history)
