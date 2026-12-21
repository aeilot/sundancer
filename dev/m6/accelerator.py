"""Exercise the local half of the accelerator acceptance plan via Sundancer."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
BIN = Path(os.environ.get("SUNDANCER_BIN", ROOT / "target/debug/sundancer")).absolute()
SCRIPT = ROOT / "examples/accelerator.py"


def verify(report, destination, paired=False):
    if not __debug__:
        raise SystemExit("Run the verifier without -O")
    assert report["missing"] == 0 and report["summary"]["valid"] == report["verified"]
    assert report["summary"]["attempts"] == report["verified"]
    script = hashlib.sha256(SCRIPT.read_bytes()).hexdigest()
    by_device = {}
    versions = {}
    fingerprints = {}
    tasks = set()
    for s in report["samples"]:
        r, m = s["receipt"], s["benchmark"]
        task = s["task"]
        assert task == m["task"] and task not in tasks and s["attempt"] == m["attempt"]
        tasks.add(task)
        assert task.isascii() and task.replace("-", "").isalnum()
        evidence, = r["artifacts"]
        assert evidence["name"] == "benchmark.json"
        path = destination / task / "benchmark.json"
        assert not path.is_symlink() and not path.parent.is_symlink()
        raw = path.read_bytes()
        assert len(raw) == evidence["size"] and hashlib.sha256(raw).hexdigest() == evidence["digest"]
        actual = json.loads(raw)
        assert actual["checked_against_cpu"] and actual["workload"] == "linear-relu-linear-fp32-v1"
        assert all(actual[k] == v if not isinstance(v, float) else math.isclose(actual[k], v)
                   for k, v in m.items())
        assert r["program"]["digest"] == script and m["throughput"] > 0
        device = r["device"]
        key = tuple(s["args"])
        assert s["issue"] is None and m["args"] == s["args"]
        assert fingerprints.setdefault(key, m["input"]) == m["input"], "different input bytes"
        label = m["backend"], m["hardware"], m["unit"]
        assert versions.setdefault(device, label) == label, "hardware or unit changed"
        by_device.setdefault(device, {}).setdefault(key, []).append(m["throughput"])
    if paired and len(by_device) != 2:
        raise SystemExit("Paired verification requires two devices, one Metal and one CUDA")
    assert len(by_device) in (1, 2)
    assert len(tasks) == report["verified"] == 50 * len(by_device)
    assert len(fingerprints) == 10
    assert sum(len(groups) for groups in by_device.values()) == len(report["groups"])
    for device, groups in by_device.items():
        assert len(groups) == 10 and all(len(values) == 5 for values in groups.values())
        print(device[:8], *versions[device])
        for i in range(1, 11):
            key = (str(i),)
            mean = statistics.mean(groups[key])
            g, = (g for g in report["groups"] if g["device"] == device and tuple(g["args"]) == key)
            assert math.isclose(mean, g["mean"])
            if "min" in g:
                assert math.isclose(g["min"], min(groups[key])) and math.isclose(g["max"], max(groups[key]))
            print(f"batch {i:2}   mean {mean:12.2f}   n=5")
    if len(by_device) == 2:
        assert {v[0] for v in versions.values()} == {"Metal", "CUDA"}
        assert [c["args"] for c in report["comparisons"]] == [[str(n)] for n in range(1, 11)]
        for c in report["comparisons"]:
            assert c["baseline"] != c["device"] and c["samples_per_device"] == 5
            key = tuple(c["args"])
            ratio = statistics.mean(by_device[c["device"]][key]) / statistics.mean(by_device[c["baseline"]][key])
            assert math.isclose(ratio, c["ratio"])
    print(f"Verified {report['verified']} accelerator samples, {len(fingerprints)} input fingerprints.")


def run(destination):
    destination.mkdir(parents=True, exist_ok=False)
    with tempfile.TemporaryDirectory(prefix="sundancer-gpu-") as folder:
        env = dict(os.environ, SUNDANCER_HOME=folder)

        def sd(*args, timeout=30):
            return subprocess.check_output([BIN, *args], text=True, env=env, timeout=timeout).strip()

        owner = sd("node", "id")
        sd("grant", "add", "--peer", owner, "--mission", "ffn", "--id", "gpu", "--script", SCRIPT,
           "--interpreter", sys.executable, "--arg", "1..10", "--timeout", "120",
           "--output", "benchmark.json", "--max-runs", "50")
        node = subprocess.Popen([BIN, "node", "serve", "--bind", "127.0.0.1:0", "--no-mdns",
                                 "--slots", "default=1"], env=env, text=True, stdout=subprocess.PIPE)
        try:
            assert json.loads(node.stdout.readline())["endpoint"] == owner
            args = ["matrix", "run", "--mission", "ffn", "--id", "device-check",
                    "--target", owner + ":gpu", "--each-target", "--param", "batch=1..10",
                    "--repeats", "5", "--max-attempts", "1", "--expect", "benchmark.json",
                    "--into", destination, "--concurrency", "1", "--no-mdns"]
            plan = json.loads(sd(*args, "--plan"))
            assert plan["samples"] == 50 and plan["model_calls"] == 0
            print("Running 50 sequential batches. Results in", destination, flush=True)
            print(sd(*args, timeout=1800))
            usage = json.loads(sd("quota", "show"))
            assert usage["turns"] == usage["requests"]["attempts"] == 0
            verify(json.loads(sd("matrix", "report", "device-check")), destination)
        finally:
            node.terminate()
            node.wait(timeout=5)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument("--verify", type=Path, help="check an existing one- or two-device report.json")
    action.add_argument("--into", type=Path, help="run the local 50 samples in a new directory")
    parser.add_argument("--paired", action="store_true", help="require both Metal and CUDA in the same report")
    options = parser.parse_args()
    if options.paired and not options.verify:
        parser.error("--paired requires --verify")
    if options.verify:
        verify(json.loads(options.verify.read_text()), options.verify.parent, options.paired)
    else:
        run(options.into.absolute())
