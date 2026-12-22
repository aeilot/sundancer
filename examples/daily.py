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
import subprocess
import sys

HERE = Path(__file__).resolve().parent
REASONS = ("connection", "route", "approval", "budget", "restart", "collection",
           "retry", "manual-resume", "other")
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


def verify(run):
    record = pipeline("status", run)
    kind = record["spec"]["mission"]
    require(kind in JOBS and record["spec"]["id"] == run, "Unexpected run or mission")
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
    token = sha256(json.dumps(sorted(attempts)).encode()).hexdigest()
    return token, dict(verified=kind, attempts=len(attempts), workers=len(devices), platforms=sorted(platforms))


def record(directory, token, event):
    directory.mkdir(mode=0o700, parents=True, exist_ok=True)
    require(directory.is_dir() and not directory.is_symlink(), "Expected a private journal directory")
    target = directory / ("daily-" + token + ".json")
    try:
        fd = os.open(target, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    except FileExistsError:
        require(target.is_file() and not target.is_symlink(), "Invalid journal entry")
        previous = json.loads(target.read_text())
        require(all(previous.get(k) == v for k, v in event.items()), "Conflicting journal entry")
        return
    with os.fdopen(fd, "w") as out:
        json.dump(dict(day=datetime.now(timezone.utc).date().isoformat(), **event), out)
        out.write("\n")


def summary(directory):
    days, runs, fixes = set(), Counter(), Counter()
    require(directory.is_dir(), "No journal directory")
    for path in directory.glob("daily-*.json"):
        require(path.is_file() and not path.is_symlink() and path.stat().st_size < 4096,
                "Invalid journal entry")
        event = json.loads(path.read_text())
        days.add(event["day"])
        if event.get("verified") in JOBS:
            runs[event["verified"]] += 1
        elif event.get("intervention") in REASONS:
            fixes[event["intervention"]] += 1
        else:
            raise ValueError("Unknown journal event")
    return dict(days_with_records=len(days), verified=runs, interventions=fixes)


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
    note = commands.add_parser("note", help="Count a manual intervention")
    note.add_argument("journal", type=Path)
    note.add_argument("reason", choices=REASONS)
    commands.add_parser("summary", help="Count observed days, runs and interventions").add_argument("journal", type=Path)
    opts = parser.parse_args()
    if opts.command in JOBS:
        result = plan(opts)
    elif opts.command == "verify":
        token, result = verify(opts.id)
        if opts.journal:
            record(opts.journal, token, result)
    elif opts.command == "note":
        result = dict(intervention=opts.reason)
        record(opts.journal, secrets.token_hex(16), result)
    else:
        result = summary(opts.journal)
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    try:
        main()
    except (KeyError, TypeError, ValueError, OSError, subprocess.SubprocessError) as error:
        sys.exit(f"Check failed. {error}")
