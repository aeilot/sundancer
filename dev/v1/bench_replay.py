"""Reprice completed paired trials without starting any workers or rerouting work."""
import argparse
import json
import math
from pathlib import Path
from statistics import geometric_mean, median

from bench import SCHEMA, SUITES, compare, read_prices, summarize, totals, trial_cost


LIMITS = ("max_cost", "max_ms", "max_cost_ratio", "min_speedup")


def paired_cases(report):
    ref = report["reference"]
    if (report["schema"] != SCHEMA or report["baseline_sha256"] != ref["binary_sha256"]
            or any(report[k] != ref[k] for k in
                   ("schema", "host", "prices", "matrix_scale", "matrix_tasks", "matrix_slots"))):
        raise ValueError("incompatible paired reports")
    keys = report["samples"].keys()
    cases = next((cases for cases in SUITES.values() if set(cases) == keys), None)
    sizes = [b["n"] for b in report["blocks"]]
    if not cases or not sizes or any(type(n) is not int or n <= 0 for n in sizes):
        raise ValueError("expected a complete suite and positive block sizes")
    trials = sum(sizes)
    for side, first in ((ref, True), (report, False)):
        if (side["samples"].keys() != keys or len(side["blocks"]) != len(sizes)
                or any(len(rows) != trials for rows in side["samples"].values())):
            raise ValueError("missing or extra trials")
        for size, block in zip(sizes, side["blocks"]):
            if block["n"] != size or block["warmup"].keys() != keys or block["first"] is not first:
                raise ValueError("inconsistent paired block")
            first = not first
    return cases, sizes


def replay(report, overrides=None, **limits):
    cases, sizes = paired_cases(report)
    prices = read_prices(overrides, base=report["prices"], chat_only=cases == SUITES["chat"])
    for key in LIMITS:
        value = limits.get(key)
        if value is None:
            value = report.get(key)
        if value is not None and (type(value) not in (int, float) or not 0 < value < math.inf):
            raise ValueError("limits must be positive and finite")
        limits[key] = value
    ref = report["reference"]
    settings = dict(scale=report["matrix_scale"], tasks=report["matrix_tasks"], slots=report["matrix_slots"])
    if (not 2 <= settings["tasks"] <= 1024 or not 1 <= settings["slots"] <= 128
            or settings["scale"] not in (1, 5, 10)):
        raise ValueError("invalid matrix workload")
    # Ignore saved summaries. Both arms must independently pass receipt and usage checks.
    summary = {}
    for label in cases:
        old = summarize(label, ref["samples"][label], prices, **settings)
        new = summarize(label, report["samples"][label], prices, limits["max_cost"], limits["max_ms"], **settings)
        compare(new, old, limits["max_cost_ratio"], limits["min_speedup"])
        summary[label] = dict(reference_ms=old["median"]["wall_ms"], reference_cost=old["cost"], **new)
    measured = totals(report["samples"], prices)
    result = dict(binary_sha256=report["binary_sha256"], baseline_sha256=ref["binary_sha256"],
                  recorded_roi_attempt_ms=report.get("roi_attempt_ms"), prices=prices, limits=limits, summary=summary,
                  verified_per_arm=measured["verified"],
                  totals=dict(reference=totals(ref["samples"], prices), candidate=measured),
                  speedup=geometric_mean(s["speedup"] for s in summary.values()),
                  output_per_unit_ratio=geometric_mean(1 / s["cost_ratio"] for s in summary.values()))
    if not all("roi" in s for s in summary.values()):
        return result
    result["roi"] = geometric_mean(s["roi"] for s in summary.values())

    # Keep each AB or BA pair together. Dropping one matched block tests
    # sensitivity to machine load without treating warmups as observations.
    def subset_score(start, end, omit):
        def product(side, label):
            rows = side["samples"][label]
            subset = rows[:start] + rows[end:] if omit else rows[start:end]
            return median(r["wall_ms"] for r in subset) * float(median(trial_cost(r, prices) for r in subset))

        return 100 * math.sqrt(geometric_mean(product(ref, k) / product(report, k) for k in cases))

    result["blocks"] = []
    start = 0
    for size in sizes:
        end = start + size
        block = dict(n=size, roi=subset_score(start, end, False))
        if len(sizes) > 1:
            block["roi_without_block"] = subset_score(start, end, True)
        result["blocks"].append(block)
        start = end
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path, help="JSON produced by bench.py --reference-binary")
    parser.add_argument("--prices", type=Path, help="override selected recorded unit prices")
    for name in LIMITS:
        parser.add_argument("--" + name.replace("_", "-"), type=float, help="override the recorded limit")
    args = parser.parse_args()
    try:
        result = replay(json.loads(args.report.read_text()), args.prices,
                        **{key: getattr(args, key) for key in LIMITS})
    except (OSError, ValueError, KeyError, TypeError, AttributeError, OverflowError) as error:
        parser.error(f"invalid benchmark input ({error})")
    print(json.dumps(result, indent=2, allow_nan=False))
    if "roi" not in result:
        raise SystemExit("Cost or time limit exceeded")


if __name__ == "__main__":
    main()
