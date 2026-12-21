"""Independently check the two-device CPU grid, raw measurements and ratios."""
import hashlib
import json
import math
from pathlib import Path
import statistics
import sys


def verify(report, devices, repeats=5, root=None):
    if not __debug__:
        raise SystemExit("Run the verifier without -O")
    assert len(devices) == 2 and 1 <= repeats <= 5
    count = 2 * 10 * repeats
    assert report["verified"] == report["summary"]["attempts"] == count
    assert report["missing"] == 0 and len(report["groups"]) == 20
    script = hashlib.sha256(Path("examples/throughput.sh").read_bytes()).hexdigest()
    expected = {
        f"d{d}-c{i:03}-r{r}": (device, str(i + 1))
        for d, device in enumerate(devices, 1)
        for i in range(10)
        for r in range(1, repeats + 1)
    }
    fingerprints = {str(i): "sha256-" + hashlib.sha256(bytes(i * 1048576)).hexdigest()
                    for i in range(1, 11)}
    data = {}
    for sample in report["samples"]:
        task = sample["task"]
        device, n = expected.pop(task)
        assert sample["state"] == "valid" and sample["issue"] is None
        receipt = sample["receipt"]
        assert receipt["program"]["digest"] == script and receipt["device"] == device
        result = sample["benchmark"]
        assert result["task"] == task and result["attempt"] == sample["attempt"]
        assert result["args"] == [n] and result["input"] == fingerprints[n]
        assert result["hardware"].startswith(devices[device] + " ")
        assert result["backend"] == {"Linux": "sha256sum", "Darwin": "shasum"}[devices[device]]
        assert result["unit"] == "MiB/s" and result["elapsed_seconds"] >= 1
        assert result["throughput"] > 0
        proof, = receipt["artifacts"]
        assert proof["name"] == "benchmark.json"
        if root is not None:
            path = root / task / proof["name"]
            assert not path.is_symlink() and not path.parent.is_symlink()
            raw = path.read_bytes()
            assert len(raw) == proof["size"] and hashlib.sha256(raw).hexdigest() == proof["digest"]
            actual = json.loads(raw)
            assert all(math.isclose(actual[k], v) if isinstance(v, float) else actual[k] == v
                       for k, v in result.items())
            rate = int(n) * actual["iterations"] / actual["elapsed_seconds"]
            assert math.isclose(actual["throughput"], rate, abs_tol=0.000001)
        data[task] = (device, n, result["throughput"])
    assert not expected
    means = {}
    for group in report["groups"]:
        assert len(group["samples"]) == repeats and group["unit"] == "MiB/s"
        n, = group["args"]
        key = group["device"], n
        assert key not in means
        values = []
        for task in group["samples"]:
            device, size, throughput = data.pop(task)
            assert key == (device, size)
            values.append(throughput)
        mean = statistics.mean(values)
        assert math.isclose(mean, group["mean"])
        assert math.isclose(group["min"], min(values)) and math.isclose(group["max"], max(values))
        means[key] = mean
    assert not data
    assert [c["args"] for c in report["comparisons"]] == [[str(n)] for n in range(1, 11)]
    local, remote = devices
    for row in report["comparisons"]:
        assert row["baseline"] == local and row["device"] == remote
        assert row["samples_per_device"] == repeats
        n, = row["args"]
        assert math.isclose(row["ratio"], means[remote, n] / means[local, n])
    print(f"Verified {count} unique samples, {count // 2} per worker, 20 means, ranges and 10 matched ratios.")


if __name__ == "__main__":
    verify(json.load(sys.stdin), dict.fromkeys(sys.argv[1:], "Linux"))
