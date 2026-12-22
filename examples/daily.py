"""Print plans, check existing receipts and record interventions. Never start work."""
import argparse
from collections import Counter
from datetime import datetime, timezone
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import secrets
import stat
import tempfile
import subprocess
import sys

HERE = Path(__file__).resolve().parent
REASONS = ("connection", "route", "approval", "budget", "restart", "collection",
           "retry", "manual-resume", "other")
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


def verify(run):
    record, event = inspect(run)
    kind = event["workload"]
    require(record["state"] == "succeeded", "Run has not succeeded. Inspect pipeline status first.")
    runner, name = JOBS[kind]
    digest = sha256((HERE / runner).read_bytes()).hexdigest()
    expected = {"host", "worker"} if kind == "ci" else {"search"}
    require(set(record["stages"]) == expected, "Unexpected stage list")
    devices, snapshots, attempts, platforms = set(), set(), [], []
    for spec in record["spec"]["stages"]:
        key = spec["id"]
        entries = record["stages"][key]["attempts"]
        require(len(entries) == 1 and spec["max_attempts"] == 1, "Expected one attempt per stage")
        attempt, = entries
        target, = spec["targets"]
        receipt = attempt["receipt"]
        snapshot = spec["requires"]["snapshot"]
        require(snapshot and receipt["program_snapshot"] == snapshot, "Input snapshot changed")
        require(receipt["program_digest"] == spec["digest"] == digest, "Unexpected script version")
        require(receipt["verified"] and receipt["state"] == "succeeded" and receipt["exit_code"] == 0,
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
        result = json.loads(raw)
        if kind == "ci":
            require(result["passed"] is True and [result["suite"]] == spec["args"]
                    and result["os"] in ("macos", "linux") and result["arch"] in ("x86_64", "aarch64"),
                    "Invalid CI report")
            if spec["requires"].get("os"):
                require(result["os"] == spec["requires"]["os"], "Wrong worker OS")
            platforms.append(result["os"] + "-" + result["arch"])
        else:
            backend = {"apple": "mps", "nvidia": "cuda"}[spec["requires"]["gpu"]]
            require(result["backend"] == backend and [str(result["k"])] == spec["args"]
                    and result["matches"] and all(len(row) == result["k"] for row in result["matches"]),
                    "Unexpected accelerator or match count")
            platforms.append(backend)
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


def summary(directory):
    days, runs, fixes = set(), Counter(), Counter()
    observed, checked, affected = {}, set(), set()
    unlinked = 0
    require(directory.is_dir() and not directory.is_symlink(), "No journal directory")
    for path in directory.glob("daily-*.json"):
        event = entry(path)
        days.add(event["day"])
        reason = event.get("intervention")
        if reason is not None:
            require(reason in REASONS, "Unknown intervention")
            fixes[reason] += 1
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
    return dict(days_with_records=len(days), observed_runs=len(observed), verified=runs,
                unverified_by_last_state=unverified, attempts_observed=sum(v["attempts"] for _, v in observed.values()),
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
    status = commands.add_parser("observe", help="Record the current state without verifying or starting work")
    status.add_argument("id")
    status.add_argument("--journal", type=Path, required=True)
    note = commands.add_parser("note", help="Count a manual intervention")
    note.add_argument("journal", type=Path)
    note.add_argument("reason", choices=REASONS)
    note.add_argument("--run", help="Link the intervention to an existing daily pipeline")
    commands.add_parser("summary", help="Count observed days, runs and interventions").add_argument("journal", type=Path)
    opts = parser.parse_args()
    if opts.command in JOBS:
        result = plan(opts)
    elif opts.command == "verify":
        token, result = verify(opts.id)
        if opts.journal:
            record(opts.journal, token, result)
    elif opts.command == "observe":
        result = observe(opts.id, opts.journal)
    elif opts.command == "note":
        result = inspect(opts.run)[1] if opts.run else {}
        result["intervention"] = opts.reason
        record(opts.journal, secrets.token_hex(16), result)
    else:
        result = summary(opts.journal)
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    try:
        main()
    except (KeyError, TypeError, ValueError, OSError, subprocess.SubprocessError) as error:
        sys.exit(f"Check failed. {error}")
