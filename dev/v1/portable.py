"""Run the v1 terminal across host and Linux, including loss of the controller."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import re
import shutil
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "dev/m6"))
from host import COMPOSE, NATIVE, linux
from lab import docker, until
from verify import verify

# The m6 terminal module takes SUNDANCER_BIN from the environment. Use the
# host binary there and restore the Linux path for the Compose volume.
worker_binary = Path(os.environ.get("SUNDANCER_BIN", ROOT / "target/aarch64-unknown-linux-musl/debug/sundancer")).resolve()
os.environ["SUNDANCER_BIN"] = str(NATIVE)
from terminal import Terminal, checked, node
os.environ["SUNDANCER_BIN"] = str(worker_binary)


def jobs(run):
    return [j for j in json.loads(run("job", "list", "--json")) if j["id"].startswith("r-")]


def completed(run, expected):
    found = jobs(run)
    assert len(found) <= expected
    assert len([j for j in found if j["state"] in ("running", "starting")]) <= 1
    assert all(j["state"] in ("starting", "running", "succeeded") for j in found)
    return len(found) == expected and all(j["state"] == "succeeded" for j in found)


def verify_stages(dest, controller, worker):
    report = json.loads((dest / "report.json").read_text())
    summary = report["summary"]
    assert summary["offline"] == {"ready": True, "received": 112}
    assert summary["valid"] == summary["attempts"] == report["verified"] == 112
    assert summary["retest"]["initial"] == 100 and not summary["retest"]["issue"]
    initial = {k: [x for x in report[k] if x["stage"] == 1]
               for k in ("samples", "groups", "comparisons")}
    assert len(initial["samples"]) == 100 and len(report["samples"]) == 112
    assert summary["retried"] == report["missing"] == 0
    verify(dict(initial, missing=0, verified=len(initial["samples"]), summary={"attempts": 100}),
           {controller: platform.system(), worker: "Linux"}, root=dest)
    groups = [g for g in initial["groups"] if g["device"] == controller]
    winners = sorted(groups, key=lambda g: (-g["mean"], int(g["args"][0])))[:2]
    assert summary["retest"]["baseline"] == controller
    selected = summary["retest"]["winners"]
    assert len(selected) == len(winners) == 2
    for choice, group in zip(selected, winners):
        assert choice["args"] == group["args"] and choice["unit"] == group["unit"]
        # The stored selection makes an extra JSON round trip. Compare the
        # last bit of its mean numerically, while keeping rank and IDs exact.
        assert math.isclose(choice["mean"], group["mean"], rel_tol=2**-51)
    expected = {
        f"top{rank}-r{repeat}-d{index}": (device, winner["args"][0])
        for rank, winner in enumerate(winners, 1)
        for repeat in range(1, 4)
        for index, device in enumerate([controller, worker], 1)
    }
    original = {(g["device"], g["args"][0]): g for g in initial["groups"]}
    scored = {}
    for sample in report["samples"]:
        if sample["stage"] == 1:
            continue
        assert sample["stage"] == 2 and sample["state"] == "valid" and sample["issue"] is None
        key = expected.pop(sample["task"])
        reference = original[key]
        receipt = sample["receipt"]
        assert receipt["device"] == key[0] and receipt["program"]["digest"] == reference["script"]
        raw = (dest / sample["task"] / "benchmark.json").read_bytes()
        proof, = receipt["artifacts"]
        assert proof["name"] == "benchmark.json"
        assert hashlib.sha256(raw).hexdigest() == proof["digest"] and len(raw) == proof["size"]
        result = json.loads(raw)
        assert result["task"] == sample["task"] and result["attempt"] == sample["attempt"]
        assert all(result[k] == reference[k] for k in ("args", "input", "unit", "hardware", "backend"))
        assert sample["args"] == result["args"] and result["elapsed_seconds"] >= 1
        actual = int(key[1]) * result["iterations"] / result["elapsed_seconds"]
        assert math.isclose(result["throughput"], actual, abs_tol=1e-6)
        assert math.isclose(sample["benchmark"]["throughput"], result["throughput"])
        scored.setdefault(key, {})[sample["task"]] = result["throughput"]
    assert not expected and len(scored) == 4
    remaining = set(scored)
    for group in (g for g in report["groups"] if g["stage"] == 2):
        key = group["device"], group["args"][0]
        remaining.remove(key)
        rates = scored[key]
        assert len(group["samples"]) == 3 and set(group["samples"]) == set(rates)
        assert math.isclose(group["mean"], sum(rates.values()) / 3)
        assert math.isclose(group["min"], min(rates.values()))
        assert math.isclose(group["max"], max(rates.values()))
    assert not remaining and len(report["groups"]) == 24
    ratios = [r for r in report["comparisons"] if r["stage"] == 2]
    assert len(report["comparisons"]) == 12 and len(ratios) == 2
    assert {r["args"][0] for r in ratios} == {w["args"][0] for w in winners}
    for ratio in ratios:
        n, = ratio["args"]
        assert ratio["samples_per_device"] == 3 and ratio["baseline"] == controller
        assert ratio["device"] == worker
        assert math.isclose(ratio["ratio"], sum(scored[worker, n].values()) / sum(scored[controller, n].values()))
    print("Verified selection, 12 retest scores and both fresh ratios against the original bytes.")


def test(home, dest, capture):
    env = dict(HOME=str(home), SUNDANCER_HOME=str(home), PATH=os.environ["PATH"], TERM="xterm-256color")

    def native(*args, data=None):
        return checked(env, *args, data=data)

    docker(*COMPOSE, "up", "-d", "--wait", "arch")
    address = docker(*COMPOSE, "port", "--protocol", "udp", "arch", "7400").stdout.strip()
    assert re.fullmatch(r"127\.0\.0\.1:\d+", address)
    worker, owner = linux("node", "id"), native("node", "id")
    docker(*COMPOSE, "exec", "-d", "arch", "sh", "-c",
           "exec sundancer node serve --bind 0.0.0.0:7400 --no-mdns >/tmp/worker.log 2>&1")
    until(lambda: docker(*COMPOSE, "exec", "-T", "arch", "test", "-s",
                         "/tmp/node/runtime/control.json", check=False).returncode == 0, "worker")
    invite = linux("fleet", "invite", "--for", owner)
    native("fleet", "join", "--via", address, "--no-mdns", data=invite + "\n")
    with node(env):
        check = json.loads(native("doctor", "--no-mdns"))["devices"]
        assert len(check) == 2 and all(d["ready_for_review"] for d in check)
        print("Workers", [(d["capabilities"]["os"], d["capabilities"]["arch"]) for d in check])
        with Terminal(env) as ctl:
            ctl.send(f"/name @{worker[:8]} arch\r")
            ctl.expect("Device name updated")
            ctl.send("/send score @local @arch mib=1..10 x5 --script examples/throughput.sh "
                     "--output benchmark.json --timeout 30 --top 2 --retest 3\r")
            ctl.expect("56 samples per device", 25)
            ctl.settle()
            key = re.search(r"Request\s+(p-[a-f0-9]{16})", ctl.screen()).group(1)
            ctl.send("\x1b[F")
            ctl.expect("End of source")
            ctl.send("y")
            ctl.expect("Waiting for @arch", 25)
            preview = json.loads(linux("review", "show", key))
            assert preview["grant"]["peer"] == owner and preview["grant"]["max_runs"] == 56
            assert preview["offer"]["recipe"]["source"] == (ROOT / "examples/throughput.sh").read_text()
            assert not jobs(linux) and not jobs(native)
            linux("review", "approve", key, "--confirmation", preview["confirmation"])
            ctl.expect("Review plan", 25)
            ctl.expect("112 samples")
            # The inline plan can exceed the space left by the device panel.
            # Confirm only once both target identities are visible at the end.
            ctl.send("\x1b[F")
            ctl.expect("Comparison baseline")
            ctl.expect(owner)
            ctl.expect(worker)
            ctl.expect("Y Start")
            ctl.send("y")
            ctl.expect("matrix-" + key)
            ctl.exit_twice()

        def status():
            return json.loads(native("matrix", "status", key))

        until(lambda: status()["offline"]["received"] == 100, "first stage durable on both workers", 55)
        current = status()
        assert not current["offline"]["ready"] and current["valid"] < 100
        native("job", "cancel", current["controller"])
        native("job", "wait", current["controller"])
        print("Stopped the controller after both workers received all 100 initial samples.")
        deadline = time.monotonic() + 160
        while not (completed(linux, 50) and completed(native, 50)):
            assert time.monotonic() < deadline, status()
            time.sleep(1)
        assert not status()["retest"]["winners"]
        print("Each worker finished 50 serial jobs independently. Selection is still pending.")
        native("matrix", "resume", key)
        until(lambda: status()["pending"] == 0, "controller to collect and retest", 120)
        assert completed(linux, 56) and completed(native, 56)
        assert all(json.loads(call("quota", "show"))["requests"]["attempts"] == 0 for call in [linux, native])
        native("matrix", "report", key, "--write")
        shutil.copytree(home / "results" / key, dest)
        verify_stages(dest, owner, worker)
        with Terminal(env) as ctl:
            ctl.send("/watch " + key + "\r")
            ctl.expect("Complete   score / " + key)
            ctl.expect("Mission Control")
            ctl.expect("CURRENT RUN")
            ctl.expect("Retest")
            if capture:
                ctl.settle()
                assert str(home) not in ctl.screen()
                ctl.capture(capture)
            ctl.send("/report\r")
            ctl.expect("112 / 112 verified")
            ctl.exit_twice()
        print("PASS  Two systems, one terminal, 112 attempts, 112 verified samples, zero model calls.")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run with assertions enabled")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--into", type=Path, required=True)
    parser.add_argument("--capture", type=Path, help="Optional SVG of the terminal after recovery")
    args = parser.parse_args()
    if args.into.exists() or (args.capture and args.capture.exists()):
        parser.error("Choose new output paths")
    with tempfile.TemporaryDirectory(prefix="sundancer-v1-portable-") as directory:
        try:
            test(Path(directory), args.into.resolve(), args.capture)
        finally:
            docker(*COMPOSE, "down", "--timeout", "1")
