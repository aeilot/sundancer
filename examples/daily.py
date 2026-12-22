"""Print plans, check existing receipts and record interventions. Never start work."""
import argparse
from collections import Counter
from datetime import datetime, timezone
from hashlib import sha256
import json
import math
import os
from pathlib import Path
import re
import secrets
import stat
import tempfile
import subprocess
import sys
import time

HERE = Path(__file__).resolve().parent
REASONS = ("connection", "route", "approval", "budget", "restart", "collection",
           "retry", "manual-resume", "other")
INCIDENTS = ("duplicate-execution", "lost-result")
STATES = ("pending", "waiting", "running", "skipped", "cancelled", "failed", "needs_review", "succeeded")
JOBS = {"ci": ("ci.sh", "ci.json"), "retrieval": ("retrieval.py", "matches.json")}


def require(ok, why):
    if not ok:
        raise ValueError(why)


def pipeline(*args):
    exe = os.environ.get("SUNDANCER_BIN", "sundancer")
    return json.loads(subprocess.check_output([exe, "pipeline", *args], timeout=30))


def plan(options):
    kind = options.command
    runner, output = JOBS[kind]
    digest = sha256((HERE / runner).read_bytes()).hexdigest()
    require(re.fullmatch(r"s-[0-9a-f]{32}", options.snapshot), "Pass the full snapshot ID")
    require(re.fullmatch(r"[a-zA-Z0-9_-]{1,64}", options.id), "Invalid pipeline ID")

    def stage(name, device, arg, **requires):
        return dict(id=name, digest=digest, requires=dict(snapshot=options.snapshot, **requires),
                    targets=[dict(device=device, grant=options.grant or kind)],
                    max_attempts=1, args=[arg], expect=[output])

    if kind == "ci":
        require(options.peer != "@local", "CI needs a distinct second worker")
        stages = [stage("host", "@local", options.suite),
                  stage("worker", options.peer, options.suite, os=options.peer_os)]
    else:
        stages = [stage("search", options.peer, str(options.k), gpu=options.gpu, runtime="python")]
    return dict(id=options.id, mission=kind, parallelism=len(stages), stages=stages)


def inspect(run):
    value = pipeline("status", run)
    kind = value["spec"]["mission"]
    require(kind in JOBS and value["spec"]["id"] == run, "Unexpected run or mission")
    require(value["state"] in STATES, "Unknown pipeline state")
    # Match observations across restarts without putting a run or machine name in the journal.
    identity = json.dumps([kind, run, value["created_ms"]]).encode()
    event = dict(run_key=sha256(identity).hexdigest(), workload=kind, state=value["state"],
                 attempts=sum(len(stage["attempts"]) for stage in value["stages"].values()),
                 elapsed_ms=max(0, value["updated_ms"] - value["created_ms"]))
    return value, event


def observe(run, directory):
    _, event = inspect(run)
    key = sha256(json.dumps(event, sort_keys=True).encode()).hexdigest()
    record(directory, key, event)
    return event


def unique_object(pairs):
    result = dict(pairs)
    require(len(result) == len(pairs), "Duplicate JSON field")
    return result


def number(value):
    return type(value) is int or (type(value) is float and math.isfinite(value))


def check_rules(result, *, minimum=None, fields=(), ranges=(), samples=()):
    """Apply additional checks independently to each verified JSON artifact."""
    if minimum is not None:
        require(type(minimum) is int and minimum > 0, "Use a positive test threshold")
        count = result.get("tests_passed")
        require(type(count) is int and count >= minimum,
                f"Each worker must report at least {minimum} passing tests")
    for key in fields:
        require(result.get(key) is not None, f"Missing required field {key}")
    for key, lower, upper in ranges:
        low, high = float(lower), float(upper)
        require(math.isfinite(low) and math.isfinite(high) and low <= high, "Invalid numeric range")
        value = result.get(key)
        require(number(value) and low <= value <= high, f"Field {key} outside [{low}, {high}]")
    for key, expected in samples:
        count = int(expected)
        values = result.get(key)
        require(count >= 0 and isinstance(values, list) and len(values) == count,
                f"Expected {count} samples in {key}")


def check_result(kind, spec, result):
    require(isinstance(result, dict), "Expected a JSON object")
    if kind == "ci":
        suite = result["suite"]
        require(result["passed"] is True and suite in ("shell", "cargo", "python")
                and [suite] == spec["args"] and result["os"] in ("macos", "linux")
                and result["arch"] in ("x86_64", "aarch64"), "Invalid CI report")
        if suite != "shell":
            check_rules(result, minimum=1)
        if spec["requires"].get("os"):
            require(result["os"] == spec["requires"]["os"], "Wrong worker OS")
        return result["os"] + "-" + result["arch"]

    backend = {"apple": "mps", "nvidia": "cuda"}[spec["requires"]["gpu"]]
    k, rows, dimensions = result["k"], result["corpus_rows"], result["dimensions"]
    require(result["backend"] == backend and [str(k)] == spec["args"]
            and type(k) is int and type(rows) is int and 1 <= k <= min(10, rows)
            and rows <= 1_000_000 and type(dimensions) is int and 1 <= dimensions <= 4096,
            "Unexpected accelerator or vector dimensions")
    require(isinstance(result["matches"], list) and 1 <= len(result["matches"]) <= 256,
            "Unexpected query count")
    for hits in result["matches"]:
        require(isinstance(hits, list) and len(hits) == k, "Unexpected match count")
        seen, previous = set(), None
        for hit in hits:
            index, score = hit["row"], hit["cosine"]
            require(type(index) is int and 0 <= index < rows and index not in seen, "Invalid match row")
            # Allow small round-off errors from a float32 dot product.
            require(number(score) and abs(score) <= 1.0001 and (previous is None or score <= previous),
                    "Invalid or unsorted cosine score")
            seen.add(index)
            previous = score
    return backend


def verify(run, **rules):
    record, event = inspect(run)
    kind = event["workload"]
    require(record["state"] == "succeeded", "Run has not succeeded. Inspect pipeline status first.")
    runner, name = JOBS[kind]
    digest = sha256((HERE / runner).read_bytes()).hexdigest()
    expected = {"host", "worker"} if kind == "ci" else {"search"}
    specs = record["spec"]["stages"]
    require(set(record["stages"]) == expected and len(specs) == len(expected)
            and {s["id"] for s in specs} == expected, "Unexpected stage list")
    if kind == "ci":
        require(specs[0]["args"] == specs[1]["args"], "CI workers ran different suites")
    devices, snapshots, attempts, platforms = set(), set(), [], []
    for spec in specs:
        key = spec["id"]
        entries = record["stages"][key]["attempts"]
        require(len(entries) == 1 and spec["max_attempts"] == 1, "Expected one attempt per stage")
        attempt, = entries
        target, = spec["targets"]
        receipt = attempt["receipt"]
        snapshot = spec["requires"]["snapshot"]
        require(snapshot and receipt["program_snapshot"] == snapshot, "Input snapshot changed")
        require(receipt["program_digest"] == spec["digest"] == digest, "Unexpected script version")
        require(receipt["verified"] is True and receipt["state"] == "succeeded"
                and type(receipt["exit_code"]) is int and receipt["exit_code"] == 0,
                "Missing success receipt")
        require(receipt["device"] == target["device"] and receipt["grant"] == target["grant"]
                and receipt["task"] == attempt["id"] and receipt["args"] == spec["args"],
                "Unexpected worker, grant or attempt")
        item, = receipt["artifacts"]
        data = pipeline("read", run, key, name)
        raw = data["content"].encode()
        require(item["name"] == name and item["size"] == len(raw)
                and sha256(raw).hexdigest() == data["digest"] == item["digest"],
                "Output integrity check failed")
        try:
            result = json.loads(raw, object_pairs_hook=unique_object)
            platforms.append(check_result(kind, spec, result))
            check_rules(result, **rules)
        except (KeyError, TypeError, ValueError) as error:
            raise ValueError(f"{key}/{name} failed validation. {error}") from error
        snapshots.add(snapshot)
        devices.add(receipt["device"])
        attempts.append(attempt["id"])
    require(len(snapshots) == 1 and len(set(attempts)) == len(devices) == len(expected),
            "Expected distinct attempts and workers with identical inputs")
    token = sha256(json.dumps([event["run_key"], sorted(attempts)]).encode()).hexdigest()
    return token, dict(event, verified=kind, workers=len(devices), platforms=sorted(platforms))


def entry(path):
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb") as source:
        metadata = os.fstat(source.fileno())
        require(stat.S_ISREG(metadata.st_mode) and metadata.st_size < 4096, "Invalid journal entry")
        event = json.loads(source.read(4096))
        require(isinstance(event, dict) and isinstance(event.get("day"), str), "Invalid journal entry")
        return event


def record(directory, token, event):
    directory.mkdir(mode=0o700, parents=True, exist_ok=True)
    require(directory.is_dir() and not directory.is_symlink(), "Expected a private journal directory")
    target = directory / ("daily-" + token + ".json")
    # Publish only a complete record. Concurrent writers cannot replace one another.
    with tempfile.NamedTemporaryFile(mode="w", dir=directory) as out:
        json.dump(dict(day=datetime.now(timezone.utc).date().isoformat(), **event), out)
        out.write("\n")
        out.flush()
        os.fsync(out.fileno())
        try:
            os.link(out.name, target)
        except FileExistsError:
            previous = entry(target)
            require(all(previous.get(k) == v for k, v in event.items()), "Conflicting journal entry")


def sample(directory):
    exe = os.environ.get("SUNDANCER_BIN", "sundancer")
    report = json.loads(subprocess.check_output([exe, "diagnostics"], timeout=30))
    require(report["schema"] == "sundancer.diagnostics.v1", "Unexpected diagnostics format")
    storage = report["storage"]
    event = dict(sample_ms=time.time_ns() // 1_000_000,
                 complete=storage["partial"] is False and storage["skipped"] == 0,
                 bytes=storage["bytes"], allocated_bytes=storage["allocated_bytes"])
    record(directory, secrets.token_hex(16), event)
    return event


def summary(directory):
    days, runs, fixes = set(), Counter(), Counter()
    observed, checked, affected = {}, set(), set()
    incidents, recovery_ms, samples = Counter(), [], []
    incomplete_samples = 0
    unlinked = 0
    require(directory.is_dir() and not directory.is_symlink(), "No journal directory")
    for path in directory.glob("daily-*.json"):
        event = entry(path)
        days.add(event["day"])
        if "sample_ms" in event:
            require(all(type(event[k]) is int and event[k] >= 0 for k in ("sample_ms", "bytes", "allocated_bytes"))
                    and type(event["complete"]) is bool, "Invalid storage sample")
            if event["complete"]:
                samples.append(event)
            else:
                incomplete_samples += 1
            continue
        if "incident" in event:
            require(event["incident"] in INCIDENTS, "Unknown incident")
            incidents[event["incident"]] += 1
            if "run_key" not in event:
                continue
        reason = event.get("intervention")
        if reason is not None:
            require(reason in REASONS, "Unknown intervention")
            fixes[reason] += 1
            if "recovery_ms" in event:
                duration = event["recovery_ms"]
                require(type(duration) is int and duration >= 0, "Invalid recovery time")
                recovery_ms.append(duration)
            if "run_key" not in event:
                unlinked += 1
                continue
        key = event["run_key"]
        require(re.fullmatch("[0-9a-f]{64}", key) and event["state"] in STATES
                and event["workload"] in JOBS and type(event["elapsed_ms"]) is int
                and type(event["attempts"]) is int and min(event["elapsed_ms"], event["attempts"]) >= 0,
                "Invalid run observation")
        if reason is not None:
            affected.add(key)
        if "verified" in event:
            require(event["verified"] == event["workload"] and event["state"] == "succeeded",
                    "Invalid verification")
            if key not in checked:
                runs[event["workload"]] += 1
                checked.add(key)
        # Observing a success alone is never sufficient to mark its files verified.
        rank = (event["elapsed_ms"], STATES.index(event["state"]), event["attempts"])
        if key not in observed or rank > observed[key][0]:
            observed[key] = (rank, event)
    unverified = Counter(value["state"] for key, (_, value) in observed.items() if key not in checked)
    samples.sort(key=lambda event: event["sample_ms"])
    storage = dict(complete_samples=len(samples), incomplete_samples=incomplete_samples)
    if samples and samples[0]["sample_ms"] < samples[-1]["sample_ms"]:
        for key in ("bytes", "allocated_bytes"):
            storage[key + "_change"] = samples[-1][key] - samples[0][key]
    return dict(days_with_records=len(days), observed_runs=len(observed), verified=runs,
                unverified_by_last_state=unverified, attempts_observed=sum(v["attempts"] for _, v in observed.values()),
                reported_incidents=incidents, storage=storage,
                observed_recoveries=len(recovery_ms), total_recovery_ms=sum(recovery_ms) if recovery_ms else None,
                interventions=fixes, runs_with_interventions=len(affected), unlinked_interventions=unlinked)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    for kind in JOBS:
        p = commands.add_parser(kind, help="Print a plan for review")
        p.add_argument("id")
        p.add_argument("snapshot")
        p.add_argument("--peer", default="@arch")
        p.add_argument("--grant")
        if kind == "ci":
            p.add_argument("--suite", choices=("python", "cargo", "shell"), default="python")
            p.add_argument("--peer-os", choices=("linux", "macos"), default="linux")
        else:
            p.add_argument("--gpu", choices=("apple", "nvidia"), default="nvidia")
            p.add_argument("--k", choices=range(1, 11), type=int, default=5)
    check = commands.add_parser("verify", help="Check an existing run and optionally record it once")
    check.add_argument("id")
    check.add_argument("--journal", type=Path)
    check.add_argument("--min-passed", type=int, metavar="N", help="Minimum passing tests on each worker")
    check.add_argument("--require", action="append", default=[], metavar="FIELD", help="Require a non-null field")
    check.add_argument("--range", dest="ranges", nargs=3, action="append", default=[],
                       metavar=("FIELD", "MIN", "MAX"), help="Inclusive numeric bounds")
    check.add_argument("--samples", nargs=2, action="append", default=[],
                       metavar=("FIELD", "N"), help="Require an array of exactly N items")
    status = commands.add_parser("observe", help="Record the current state without verifying or starting work")
    status.add_argument("id")
    status.add_argument("--journal", type=Path, required=True)
    note = commands.add_parser("note", help="Count a manual intervention")
    note.add_argument("journal", type=Path)
    note.add_argument("reason", choices=REASONS)
    note.add_argument("--run", help="Link the intervention to an existing daily pipeline")
    note.add_argument("--recovery-ms", type=int, help="Observed delay to the first verified status in milliseconds")
    incident = commands.add_parser("incident", help="Count a confirmed duplicate execution or lost result")
    incident.add_argument("journal", type=Path)
    incident.add_argument("kind", choices=INCIDENTS)
    incident.add_argument("--run", help="Link the incident to a daily pipeline")
    commands.add_parser("sample", help="Record local storage totals").add_argument("journal", type=Path)
    commands.add_parser("summary", help="Count observed days, runs and interventions").add_argument("journal", type=Path)
    opts = parser.parse_args()
    if opts.command in JOBS:
        result = plan(opts)
    elif opts.command == "verify":
        token, result = verify(opts.id, minimum=opts.min_passed, fields=opts.require,
                               ranges=opts.ranges, samples=opts.samples)
        if opts.journal:
            record(opts.journal, token, result)
    elif opts.command == "observe":
        result = observe(opts.id, opts.journal)
    elif opts.command == "sample":
        result = sample(opts.journal)
    elif opts.command in ("note", "incident"):
        result = inspect(opts.run)[1] if opts.run else {}
        if opts.command == "incident":
            result["incident"] = opts.kind
        else:
            result["intervention"] = opts.reason
            if opts.recovery_ms is not None:
                require(opts.recovery_ms >= 0, "Invalid recovery time")
                result["recovery_ms"] = opts.recovery_ms
        record(opts.journal, secrets.token_hex(16), result)
    else:
        result = summary(opts.journal)
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    try:
        main()
    except (KeyError, TypeError, ValueError, OSError, subprocess.SubprocessError) as error:
        sys.exit(f"Check failed. {error}")
