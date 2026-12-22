"""Benchmark a native release on disposable loopback fleets. No live providers."""
import argparse
from collections import defaultdict
from decimal import Decimal, ROUND_HALF_UP
import hashlib
from itertools import product
import json
import math
import os
from pathlib import Path
import platform
from random import Random
from statistics import geometric_mean, median
import subprocess
import sys
import tempfile


SCHEMA = "sundancer-bench-v1"
ROOT = Path(__file__).resolve().parents[2]
EXPECTED = {"system": 2, "chat": 2, "leaves-first": 8, "chain-first": 8, "online": 8, "offline": 8, "local": 8}
SUITES = {"all": tuple(EXPECTED), "system": ("system",), "chat": ("chat",),
          "pipeline": ("leaves-first", "chain-first"), "matrix": ("online", "offline", "local")}
# Keep the seven-case index comparable with prior reports. Remote pipelines
# isolate transport reuse and have their own two-case score.
SUITES["remote"] = ("remote-leaves", "remote-chain")
SUITES["local"] = ("local",)
SUITES["snapshot"] = ("snapshot",)
SUITES["grants"] = ("local-grants", "remote-grants")
SUITES["layered"] = ("layered-25", "layered-250")
# Each entry gives total slots, (delay in ms, remaining grant uses)
# per worker after calibration, and the concurrency limit per device.
SHARED = {
    "shared": (2, {"limited": (200, 1), "regular": (200, 4), "slow": (380, 4)}, 1),
    "dispatch": (2, {"limited": (200, 1), "regular": (200, 1), "slow": (380, 1)}, 1),
    "three-slots": (3, {"long_a": (500, 1), "long_b": (500, 1), "long_c": (500, 1), "short": (100, 4)}, 1),
    "multi-slot": (3, {"short_a": (200, 1), "short_b": (200, 1), "long": (400, 2)}, 2),
}
SUITES.update({key: (key,) for key in SHARED})
EXPECTED.update(dict.fromkeys(SUITES["remote"], 8))
EXPECTED.update(dict.fromkeys(SUITES["grants"], 16))
EXPECTED.update(dict.fromkeys(SUITES["layered"], 24))
EXPECTED["dispatch"] = 3
EXPECTED["shared"] = 4
EXPECTED["three-slots"] = 7
EXPECTED["multi-slot"] = 4
EXPECTED["snapshot"] = 2
# Illustrative resource units. The fixed attempt charge also covers sub-ms jobs.
PRICES = {"attempt": 0.01, "worker_s": 1.0, "input_1k": 1.0, "cached_input_1k": 1.0,
          "cache_write_1k": 1.0, "output_1k": 1.0}
TOKEN_KINDS = ("input", "cached_input", "cache_write", "output")


def read_prices(path, *, chat_only=False, base=None):
    prices = PRICES.copy() if base is None else base.copy()
    if path:
        overrides = json.loads(path.read_text())
        if not isinstance(overrides, dict):
            raise ValueError("expected a JSON object of prices")
        prices.update(overrides)
    if prices.keys() != PRICES.keys() or not all(type(x) in (int, float) and 0 <= x < math.inf for x in prices.values()):
        raise ValueError("expected finite nonnegative prices with known keys")
    if not prices["attempt"] and not prices["worker_s"] and not chat_only:
        raise ValueError("a script workload needs a nonzero attempt or worker price")
    return prices


def trial_cost(row, prices):
    """Keep decimal prices through aggregation, including the two middle rows of an even sample."""
    def charge(metric, price):
        return Decimal(str(row[metric])) * Decimal(str(prices[price]))

    tokens = sum(charge(f"{k}_tokens", f"{k}_1k") for k in TOKEN_KINDS if f"{k}_tokens" in row)
    return charge("attempts", "attempt") + (charge("worker_ms", "worker_s") + tokens) / 1000


def cost(row, prices):
    return float(trial_cost(row, prices))


def totals(samples, prices):
    """Sum every validated trial, including tails. Warmups live outside samples."""
    rows = [row for group in samples.values() for row in group]
    ms = math.fsum(row["wall_ms"] for row in rows)
    units = float(sum(trial_cost(row, prices) for row in rows))
    verified = sum(row["verified"] for row in rows)
    return dict(trials=len(rows), verified=verified, attempts=sum(row["attempts"] for row in rows),
                model_calls=sum(row["model_calls"] for row in rows),
                total_tokens=sum(row.get("total_tokens", 0) for row in rows),
                worker_ms=math.fsum(row["worker_ms"] for row in rows), wall_ms=ms, cost=units,
                verified_per_s=verified * 1000 / ms, verified_per_unit=verified / units)


def attempt_ms(prices):
    """Express the fixed price in worker milliseconds for matrix --roi."""
    if not prices["worker_s"]:
        raise ValueError("ROI scheduling needs a positive worker_s price")
    value = Decimal(str(prices["attempt"])) * 1000 / Decimal(str(prices["worker_s"]))
    if not 0 <= value <= 2**32 - 1:
        raise ValueError("attempt price outside the scheduler's range")
    return int(value.to_integral_value(rounding=ROUND_HALF_UP))


def ideal_matrix(label, scale, prices, tasks=8, slots=1):
    """Exhaust the synthetic sleep-only model, ignoring all coordination overhead."""
    if label == "local":
        splits = [(math.ceil(tasks / (2 * slots)) * 25 * scale, tasks * 25 * scale)]
    else:
        splits = [(max(math.ceil(n / slots) * 100, math.ceil((tasks - n) / slots) * 400) * scale,
                   (n * 100 + (tasks - n) * 400) * scale) for n in range(tasks + 1)]
    return min(t for t, _ in splits), min(
        t * cost(dict(attempts=tasks, worker_ms=work), prices) for t, work in splits)


def ideal_shared(label, prices):
    """Enumerate legal launch orders independently of the controller."""
    width, workers, per_device = SHARED[label]
    durations, limits = zip(*workers.values())
    tasks = EXPECTED[label]
    candidates = []
    for order in product(range(len(workers)), repeat=tasks):
        if any(order.count(i) > n for i, n in enumerate(limits)):
            continue
        free = [[0] * per_device for _ in workers]
        slots = [0] * width
        for i in order:
            slot = min(range(width), key=slots.__getitem__)
            lane = min(range(per_device), key=free[i].__getitem__)
            free[i][lane] = slots[slot] = max(slots[slot], free[i][lane]) + durations[i]
        work = sum(durations[i] for i in order)
        candidates.append((max(slots), cost(dict(attempts=tasks, worker_ms=work), prices)))
    return min(t for t, _ in candidates), min(t * c for t, c in candidates)


def summarize(label, rows, prices, budget=None, deadline=None, scale=1, tasks=8, slots=1):
    if not rows:
        raise ValueError(f"missing samples for {label}")
    expected = tasks if label in SUITES["matrix"] else EXPECTED[label]
    # Earlier paired reports predate the optional CPU work counters.
    measure_work = label == "chat" and any("work_mib" in r or "work_mib_per_s" in r for r in rows)
    costs = []
    for row in rows:
        if (row["verified"] != expected or row["attempts"] != row["verified"]
                or row["model_calls"] != (3 if label == "chat" else 0)):
            raise ValueError(f"{label} has missing results or unexpected attempts")
        if label in SHARED:
            _, names, _ = SHARED[label]
            counts = [row.get(k) for k in names]
            times = [row.get(f"{k}_ms") for k in names]
            if (row.get("calibration") != 2 * len(names) or row.get("calibration_ms", 0) <= 0
                    or any(type(x) is not int or x < 0 for x in counts)
                    or sum(counts) != expected
                    or any(n > cap for n, (_, cap) in zip(counts, names.values()))
                    or any(type(x) is not int or x <= 0 for x in times)
                    or not 0 <= row.get("calibration_worker_ms", 0) - 2 * sum(times) <= len(times)):
                raise ValueError("incompatible shared-slot workload")
            if label == "three-slots":
                if type(row.get("initial_short")) is not int or row["initial_short"] not in (0, 1):
                    raise ValueError("inconsistent placement in the first three slots")
            elif label == "multi-slot":
                if type(row.get("initial_long")) is not int or row["initial_long"] not in (1, 2):
                    raise ValueError("inconsistent long-worker count in the first three positions")
            elif label == "dispatch" or any(k in row for k in ("first_regular", "first_slow", "initial_slow")):
                regular, slow = row.get("first_regular"), row.get("first_slow")
                if (regular not in (0, 1) or slow not in (0, 1) or regular + slow > 1
                        or regular > counts[1] or slow > counts[2] or 1 - regular - slow > counts[0]):
                    raise ValueError("inconsistent placement for the first task")
                if "initial_slow" in row:
                    initial = row["initial_slow"]
                    if (type(initial) is not int or not slow <= initial <= min(1 + slow, counts[2])
                            or counts[2] - initial > expected - 2):
                        raise ValueError("inconsistent placement for the first two tasks")
        if label == "snapshot" and (row.get("input_files"), row.get("input_bytes"),
                                    row.get("verified_objects")) != (64, 1048576, 65):
            raise ValueError("incompatible snapshot workload")
        if label in SUITES["grants"]:
            preview, run = row.get("preview_ms", 0), row.get("run_ms", 0)
            if (row.get("grants") != expected or min(preview, run) <= 0
                    or not math.isclose(preview + run, row["wall_ms"])):
                raise ValueError("incompatible multi-grant workload")
        if label in SUITES["layered"]:
            if (row.get("slots") != 6 or row.get("edges") != 96 or row.get("delay_ms") != int(label.split("-")[1])
                    or not 0 <= row.get("first_leaf_ms", -1) <= row["wall_ms"]):
                raise ValueError("incompatible layered pipeline")
        if label == "chat" and (row["reported_calls"] != row["model_calls"] or row["total_tokens"] != 4500
                                or [row[f"{k}_tokens"] for k in TOKEN_KINDS] != [2800, 1000, 0, 700]):
            raise ValueError("inconsistent provider usage")
        if label != "chat" and (row.get("total_tokens", 0) or any(row.get(f"{k}_tokens", 0) for k in TOKEN_KINDS)):
            raise ValueError("unexpected model tokens in a script-only workload")
        if any(type(v) not in (int, float) or not math.isfinite(v) or v < 0 for v in row.values()):
            raise ValueError(f"{label} needs finite nonnegative metrics")
        charge = trial_cost(row, prices)
        if not row["wall_ms"] or not 0 < float(charge) < math.inf:
            raise ValueError(f"{label} needs finite metrics, positive time and positive cost")
        costs.append(charge)
        if measure_work and (type(row.get("work_mib")) is not int or row["work_mib"] < expected
                             or not math.isclose(row.get("work_mib_per_s", 0), row["work_mib"] * 1000 / row["wall_ms"])):
            raise ValueError("inconsistent CPU work counters")
    times = sorted(r["wall_ms"] for r in rows)
    ms, units = median(times), float(median(costs))
    result = dict(n=len(rows), median={k: median(r[k] for r in rows) for k in rows[0]},
                  min_ms=times[0], max_ms=times[-1],
                  p95_ms=times[math.ceil(len(times) * .95) - 1] if len(times) >= 20 else None,
                  cost=units, max_cost=float(max(costs)),
                  within_budget=budget is None or max(costs) <= Decimal(str(budget)),
                  within_deadline=deadline is None or max(times) <= deadline,
                  verified_per_s=expected * 1000 / ms, verified_per_unit=expected / units)
    if measure_work:
        result["work_mib_per_unit"] = median(r["work_mib"] / float(c) for r, c in zip(rows, costs))
    if label in SUITES["matrix"]:
        floor, best_product = ideal_matrix(label, scale, prices, tasks, slots)
        if any(r["ideal_ms"] != floor for r in rows):
            raise ValueError("incompatible matrix workload")
    elif label in SHARED:
        floor, best_product = ideal_shared(label, prices)
        # Add calibration within each trial before taking the median.
        inclusive = [trial_cost(dict(attempts=r["attempts"] + r["calibration"],
                                     worker_ms=r["worker_ms"] + r["calibration_worker_ms"]), prices) for r in rows]
        result["with_calibration"] = dict(attempts=expected + rows[0]["calibration"], cost=float(median(inclusive)),
                                          wall_ms=median(r["wall_ms"] + r["calibration_ms"] for r in rows))
    elif label in SUITES["layered"]:
        delay = rows[0]["delay_ms"]
        floor = 4 * delay
        best_product = floor * cost(dict(attempts=expected, worker_ms=expected * delay), prices)
    else:
        return result
    result["ideal_throughput_fraction"] = floor / ms
    result["ideal_roi_fraction"] = math.sqrt(best_product / (ms * units))
    return result


def relative(current, reference):
    """Equally weight verified throughput and verified output per cost unit."""
    return 100 * math.sqrt((current["verified_per_s"] / reference["verified_per_s"])
                           * (current["verified_per_unit"] / reference["verified_per_unit"]))


def roi_interval(rows, reference, prices):
    """Resample complete trials so cost and latency within a trial stay paired."""
    if min(len(rows), len(reference)) < 20:
        return None
    rng = Random(0)
    current, baseline = ([(r["wall_ms"], trial_cost(r, prices)) for r in group] for group in (rows, reference))

    def product(group):
        times, units = zip(*rng.choices(group, k=len(group)))
        return median(times) * float(median(units))

    scores = sorted(100 * math.sqrt(product(baseline) / product(current)) for _ in range(1000))
    return [scores[24], scores[974]]


def compare(summary, reference, max_cost_ratio=None, min_speedup=None):
    # Equal verified work cancels out. Dividing two rounded rates can miss an inclusive limit.
    summary.pop("roi", None)
    summary["speedup"] = float(Decimal(str(reference["median"]["wall_ms"])) /
                               Decimal(str(summary["median"]["wall_ms"])))
    summary["cost_ratio"] = float(Decimal(str(summary["cost"])) / Decimal(str(reference["cost"])))
    if max_cost_ratio is not None and summary["cost_ratio"] > max_cost_ratio:
        summary["within_budget"] = False
    if min_speedup is not None and summary["speedup"] < min_speedup:
        summary["within_deadline"] = False
    if summary["within_budget"] and summary["within_deadline"]:
        summary["roi"] = relative(summary, reference)


def trials(suite, repeats, scale, roi=None, tasks=8, slots=1):
    from bench_chat import measure_chat
    from bench_policy import grant_trials, layered_trials, matrix_trials, pipeline_trials, shared_trials
    from bench_system import measure_system

    for label, run in [("system", measure_system), ("chat", measure_chat)]:
        if suite in ("all", label):
            for _ in range(repeats + 1):
                with tempfile.TemporaryDirectory(prefix="sd-bench-") as tmp:
                    yield label, run(Path(tmp))
    if suite == "snapshot":
        for _ in range(repeats + 1):
            with tempfile.TemporaryDirectory(prefix="sd-bench-") as tmp:
                yield "snapshot", measure_system(Path(tmp), many_files=True)
    if suite in ("all", "pipeline", "remote"):
        with tempfile.TemporaryDirectory(prefix="sd-bench-") as tmp:
            yield from pipeline_trials(Path(tmp), repeats, remote=suite == "remote")
    if suite == "grants":
        with tempfile.TemporaryDirectory(prefix="sd-bench-") as tmp:
            yield from grant_trials(Path(tmp), repeats)
    if suite in SHARED:
        with tempfile.TemporaryDirectory(prefix="sd-bench-") as tmp:
            yield from shared_trials(Path(tmp), repeats, roi, suite, EXPECTED[suite], *SHARED[suite])
    if suite == "layered":
        with tempfile.TemporaryDirectory(prefix="sd-bench-") as tmp:
            yield from layered_trials(Path(tmp), repeats)
    if suite in ("all", "matrix", "local"):
        with tempfile.TemporaryDirectory(prefix="sd-bench-") as tmp:
            yield from matrix_trials(Path(tmp), repeats, scale, roi, tasks, slots, local_only=suite == "local")


def blocks(repeats, size):
    """Alternate AB and BA. Each block has fresh workers and one warm-up."""
    for block, start in enumerate(range(0, repeats, size)):
        for side in (("reference", "current") if block % 2 == 0 else ("current", "reference")):
            yield block, side, min(size, repeats - start)


def paired(args, report):
    reference = None
    report["blocks"] = []
    with tempfile.TemporaryDirectory(prefix="sd-compare-") as tmp:
        path = Path(tmp) / "batch.json"
        for block, side, count in blocks(args.repeats, args.block_size):
            old = side == "reference"
            print(f"Block {block + 1} {side}, {count} trials per case", flush=True)
            # The fleet fixtures import a single executable path on startup.
            # Use a fresh process so neither binary ever joins the other's fleet.
            cmd = [sys.executable, "-B", __file__, "--binary", str(args.reference_binary if old else args.binary),
                   "--suite", args.suite, "--matrix-scale", str(args.matrix_scale),
                   "--matrix-tasks", str(args.matrix_tasks), "--matrix-slots", str(args.matrix_slots),
                   "--repeats", str(count), "--out", str(path)]
            if args.prices:
                cmd += ["--prices", str(args.prices)]
            if not old and args.optimize_roi:
                cmd.append("--optimize-roi")
            subprocess.run(cmd, check=True)
            batch = json.loads(path.read_text())
            if reference is None:
                reference = dict(batch, warmup={}, blocks=[], samples=defaultdict(list), summary={})
            target = reference if old else report
            for key in ("schema", "host", "binary_sha256", "prices", "roi_attempt_ms",
                        "matrix_scale", "matrix_tasks", "matrix_slots"):
                if batch[key] != target[key] or (key == "prices" and batch[key] != report[key]):
                    raise ValueError(f"{key} changed between benchmark blocks")
            if block == 0:
                target["warmup"] = batch["warmup"]
            target["blocks"].append(dict(n=count, first=old == (block % 2 == 0), warmup=batch["warmup"]))
            for label, rows in batch["samples"].items():
                target["samples"][label].extend(rows)
    for label in SUITES[args.suite]:
        reference["summary"][label] = summarize(
            label, reference["samples"][label], report["prices"], scale=args.matrix_scale,
            tasks=args.matrix_tasks, slots=args.matrix_slots)
    reference["totals"] = totals(reference["samples"], report["prices"])
    return reference


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/sundancer")
    parser.add_argument("--suite", choices=SUITES, default="all")
    parser.add_argument("--repeats", type=int, default=5, help="measured runs per case after one warm-up")
    parser.add_argument("--matrix-scale", type=int, choices=[1, 5, 10], default=1, help="multiply matrix job durations")
    parser.add_argument("--matrix-tasks", type=int, default=8, help="2 to 1024 distinct matrix inputs")
    parser.add_argument("--matrix-slots", type=int, default=1, help="1 to 128 slots per remote, double for local")
    parser.add_argument("--out", type=Path, help="write aggregate metrics and individual samples as JSON")
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--baseline", type=Path, help="score against matching samples from an earlier JSON report")
    source.add_argument("--reference-binary", type=Path, help="alternate old/new blocks and embed the reference report")
    parser.add_argument("--block-size", type=int, default=5, help="trials per block with --reference-binary")
    parser.add_argument("--prices", type=Path, help=f"JSON cost overrides, defaults {PRICES}")
    parser.add_argument("--optimize-roi", action="store_true",
                        help="pass the effective fixed attempt price to the shared matrix scheduler")
    parser.add_argument("--max-cost", type=float, help="fail if any measured run exceeds this many cost units")
    parser.add_argument("--max-ms", type=float, help="fail if any measured run exceeds this duration")
    parser.add_argument("--max-cost-ratio", type=float, help="limit each median cost relative to the baseline")
    parser.add_argument("--min-speedup", type=float, help="require this throughput ratio in every case")
    args = parser.parse_args()
    if not __debug__ or args.repeats < 1 or args.block_size < 1:
        parser.error("enable Python assertions and specify positive repeats")
    if not 2 <= args.matrix_tasks <= 1024 or not 1 <= args.matrix_slots <= 128:
        parser.error("choose 2–1024 matrix tasks and 1–128 slots per worker")
    if any(v is not None and not 0 < v < math.inf for v in
           (args.max_cost, args.max_ms, args.max_cost_ratio, args.min_speedup)):
        parser.error("limits must be positive and finite")
    if not (args.baseline or args.reference_binary) and (args.max_cost_ratio or args.min_speedup):
        parser.error("relative limits require --baseline or --reference-binary")
    if args.optimize_roi and args.suite not in ("all", "matrix"):
        parser.error("--optimize-roi requires the matrix suite")
    try:
        prices = read_prices(args.prices, chat_only=args.suite == "chat")
        roi = attempt_ms(prices) if args.optimize_roi or args.suite in SHARED else None
    except ValueError as error:
        parser.error(str(error))
    binary = args.binary.resolve(strict=True)
    if args.out and args.out.resolve() in (binary, args.reference_binary and args.reference_binary.resolve(),
                                            args.prices and args.prices.resolve()):
        parser.error("choose an output path separate from the inputs")
    os.environ["SUNDANCER_NATIVE_BIN"] = str(binary)
    host = dict(os=platform.system(), arch=platform.machine(), cpus=os.cpu_count())
    report = dict(schema=SCHEMA, host=host, binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),
                  version=subprocess.check_output([binary, "--version"], text=True).strip(),
                  matrix_scale=args.matrix_scale, matrix_tasks=args.matrix_tasks, matrix_slots=args.matrix_slots,
                  roi_attempt_ms=roi, prices=prices, max_cost=args.max_cost, max_ms=args.max_ms,
                  max_cost_ratio=args.max_cost_ratio, min_speedup=args.min_speedup,
                  warmup={}, samples=defaultdict(list), summary={})
    references = {}
    if args.baseline or args.reference_binary:
        if args.reference_binary:
            report["reference"] = baseline = paired(args, report)
        else:
            baseline = json.loads(args.baseline.read_text())
        if (baseline.get("schema") != SCHEMA or baseline.get("host") != host
                or baseline.get("matrix_scale") != args.matrix_scale
                or baseline.get("matrix_tasks", 8) != args.matrix_tasks
                or baseline.get("matrix_slots", 1) != args.matrix_slots
                or not set(SUITES[args.suite]).issubset(baseline.get("samples", {}))):
            parser.error("incompatible baseline workload or host")
        if args.suite in SHARED and baseline.get("roi_attempt_ms") != roi:
            parser.error("shared trials require the same scheduler attempt price")
        if args.out and args.baseline and args.out.resolve() == args.baseline.resolve():
            parser.error("choose a different path for the new report")
        report["baseline_sha256"] = baseline["binary_sha256"]
        for label in SUITES[args.suite]:
            references[label] = summarize(label, baseline["samples"][label], prices, scale=args.matrix_scale,
                                          tasks=args.matrix_tasks, slots=args.matrix_slots)
    workload = trials(args.suite, args.repeats, args.matrix_scale, roi, args.matrix_tasks, args.matrix_slots)
    for label, row in (() if args.reference_binary else workload):
        if label not in report["warmup"]:
            report["warmup"][label] = row
            continue
        report["samples"][label].append(row)
        print(f"{label:13} {len(report['samples'][label]):2}  {row['wall_ms']:8.1f} ms  "
              f"{row['verified']} verified  {cost(row, prices):.3f} units", flush=True)
    print("case           median ms   cost    verified/s   verified/unit    ROI")
    for label in SUITES[args.suite]:
        rows = report["samples"][label]
        assert len(rows) == args.repeats
        s = report["summary"][label] = summarize(label, rows, prices, args.max_cost, args.max_ms,
                                                 args.matrix_scale, args.matrix_tasks, args.matrix_slots)
        if references:
            compare(s, references[label], args.max_cost_ratio, args.min_speedup)
        score = "-"
        if not s["within_budget"]:
            score = "OVER BUDGET"
        elif not s["within_deadline"]:
            score = "OVER TIME"
        elif references:
            s["roi_interval_95"] = roi_interval(rows, baseline["samples"][label], prices)
            score = f"{s['roi']:.1f}"
        print(f"{label:13} {s['median']['wall_ms']:9.1f} {s['cost']:7.3f} "
              f"{s['verified_per_s']:11.2f} {s['verified_per_unit']:15.2f}   {score}")
    report["totals"] = totals(report["samples"], prices)
    for name, arm in (("Reference", report.get("reference")), ("Current", report)):
        if arm:
            t = arm["totals"]
            print(f"{name} total  {t['trials']} trials  {t['verified']} verified  "
                  f"{t['wall_ms'] / 1000:.3f} timed s  {t['cost']:.4f} units  "
                  f"{t['verified_per_s']:.2f}/s  {t['verified_per_unit']:.2f}/unit")
    passed = all(s["within_budget"] and s["within_deadline"] for s in report["summary"].values())
    if passed and references:
        report["roi"] = geometric_mean(s["roi"] for s in report["summary"].values())
        print(f"Geometric mean ROI {report['roi']:.1f} (reference 100)")
    if args.out:
        args.out.write_text(json.dumps(report, indent=2, allow_nan=False) + "\n")
    if not passed:
        raise SystemExit("Cost or time limit exceeded")


if __name__ == "__main__":
    main()
