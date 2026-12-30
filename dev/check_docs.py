"""Check documentation links, first-run examples and measured results offline."""
from pathlib import Path
import hashlib
import json
import re
import sys
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
# Installation examples and the downloadable guide target the latest
# published archive, even while Cargo builds an unreleased source version.
VERSION = re.search(r"^## \[(\d+\.\d+\.\d+)\]", (ROOT / "CHANGELOG.md").read_text(), re.M)[1]
DOC_PREFIX = f"/aeilot/sundancer/blob/v{VERSION}/"
TREE = f"/aeilot/sundancer/tree/v{VERSION}"
# Sundancer uses inline Markdown links, ATX headings and some HTML in READMEs.
LINK = re.compile(r"""\]\(([^)\s]+)|(?:href|src)=["']([^"']+)["']""")
HEADING = re.compile(r"^#{1,6}\s+(.+?)\s*$")
FENCE = re.compile(r"^ {0,3}(`{3,}|~{3,})")


def guides():
    yield from ROOT.glob("*.md")
    for name in ("docs", "crates", "examples", "dev", ".github"):
        yield from (ROOT / name).rglob("*.md")


def parse(path, problems):
    anchors, links = set(), []
    fence, language, body = None, "", []
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        mark = FENCE.match(line)
        if fence:
            if mark and mark[1].startswith(fence) and not line[mark.end():].strip():
                if language in ("json", "jsonl"):
                    samples = body if language == "jsonl" else ["\n".join(body)]
                    for offset, sample in enumerate(samples):
                        try:
                            json.loads(sample)
                        except json.JSONDecodeError as exc:
                            location = number - len(body) + offset + exc.lineno - 1
                            problems.append(f"{path.relative_to(ROOT)}:{location}: invalid {language} example, {exc}")
                fence = None
            else:
                body.append(line)
            continue
        if mark:
            fence, language, body = mark[1], line[mark.end():].strip(), []
            continue
        if heading := HEADING.match(line):
            slug = re.sub(r"[^\w\s-]", "", heading[1].lower()).replace(" ", "-")
            name, n = slug, 0
            while name in anchors:
                n += 1
                name = f"{slug}-{n}"
            anchors.add(name)
        for match in LINK.finditer(line):
            links.append((number, match[1] or match[2]))
    if fence:
        problems.append(f"{path.relative_to(ROOT)} has an unclosed code block")
    return anchors, links


def check_examples(problems):
    manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    source = re.search(r'^version = "([^"]+)"', manifest, re.M)[1]
    if tuple(map(int, source.split("."))) < tuple(map(int, VERSION.split("."))):
        problems.append("Workspace version is older than the latest changelog release")
    if not re.search(rf'^sundancer-runtime = .*version = "={re.escape(source)}"', manifest, re.M):
        problems.append("Pin sundancer-runtime to the workspace version")
    samples = ROOT / "examples"
    preview = json.loads((samples / "cluster-check.json").read_text(encoding="utf-8"))
    batch = json.loads((samples / "cluster.json").read_text(encoding="utf-8"))
    digest = hashlib.sha256((samples / "cluster.sh").read_bytes()).hexdigest()
    if preview["digest"] != digest or preview != dict(batch["program"], args=batch["samples"][0]):
        problems.append("Cluster preview must match the first batch sample and pinned script")

    def blocks(name):
        text = (ROOT / name).read_text(encoding="utf-8")
        return re.findall(r"^```(?:sh|text)\n(.*?)^```$", text, re.M | re.S)

    home = blocks("README.md")
    npm = f"npm install -g --ignore-scripts https://github.com/aeilot/sundancer/releases/download/v{VERSION}/sundancer-{VERSION}.tgz"
    installs = [npm, "cargo install --locked sundancer-cli",
                "brew install aeilot/tap/sundancer", "uv tool install sundancer"]
    for name in ("README.md", "README.zh-CN.md"):
        readme = (ROOT / name).read_text(encoding="utf-8")
        if any(f"`{cmd}`" not in readme for cmd in installs):
            problems.append(f"Keep the four installation commands in {name} in sync")
    if len(home) < 4 or home != blocks("README.zh-CN.md"):
        problems.append("Keep the shell and terminal examples identical in both READMEs")
    elif (home[0] != "curl -fsSL https://studio.aeilot.top/sundancer/install.sh | sh\n"
          or home[0] not in blocks("docs/distribution.md")):
        problems.append("Keep the curl installation command identical in both READMEs and the distribution guide")
    elif not home[1].endswith('python3 -B examples/agent.py "$(command -v sundancer)"\n'):
        problems.append("The first demo must run the isolated MCP example exercised by CI")
    elif not (home[2].startswith("sundancer snapshot create ")
              and home[3].startswith("/node\n/grant ci @local ") and home[3].endswith("/mcp\n")):
        problems.append("Keep the persistent MCP example in sync with dev/v1/terminal.py")

    # dev/m6/first_run.py runs these exact lines in two clean terminals.
    guide = blocks("docs/quick-start.md")
    source = "\n".join(guide).splitlines()
    for prefix in ("/grant compare @local ", "/grant compare @mac ", "/run compare "):
        if sum(line.startswith(prefix) for line in source) != 1:
            problems.append(f"docs/quick-start.md needs one first-run example starting with {prefix!r}")
    sweeps = [s for s in blocks("docs/experiments.md") if s.startswith("/send ")]
    if not sweeps or any(s not in guide for s in sweeps):
        problems.append("The sweep in docs/experiments.md is missing or differs from the archive guide")


def measurement_table(report, *, control=False, candidate_label="Development build"):
    """Rebuild a comparison from measured trials, ignoring stored summaries."""
    sys.path.insert(0, str(ROOT / "dev/v1"))
    try:
        from bench import roi_interval, summarize
        from bench_replay import replay
    finally:
        sys.path.pop(0)

    cases = {"system": "System and MCP", "chat": "Conversation with fixed replies",
             "leaves-first": "Independent stages first", "chain-first": "Dependency chain first",
             "online": "Two workers online", "offline": "Two workers planned offline",
             "local": "Two local slots"}
    results = replay(report)
    reference = report["reference"]
    expected = "1.5.0" if control else "1.4.0"
    if (report["version"] != "sundancer 1.5.0" or reference["version"] != f"sundancer {expected}"
            or set(results["summary"]) != set(cases) or results["verified_per_arm"] != 880
            or [block["n"] for block in results["blocks"]] != [5] * 4):
        raise ValueError(f"Expected four paired blocks of the {expected} and 1.5.0 comparison")
    rows = ["| Workload | Median ms | P95 ms | Median cost | Throughput | ROI with 95% interval |",
            "| --- | ---: | ---: | ---: | ---: | ---: |"]
    for key, label in cases.items():
        before = reference["samples"][key]
        old = summarize(key, before, results["prices"], scale=report["matrix_scale"],
                        tasks=report["matrix_tasks"], slots=report["matrix_slots"])
        new = results["summary"][key]
        lo, hi = roi_interval(report["samples"][key], before, results["prices"])
        rows.append(f"| {label} | {old['median']['wall_ms']:.1f} → {new['median']['wall_ms']:.1f} | "
                    f"{old['p95_ms']:.1f} → {new['p95_ms']:.1f} | {old['cost']:.4f} → {new['cost']:.4f} | "
                    f"{new['speedup']:.2f}× | {new['roi']:.1f} ({lo:.1f}–{hi:.1f}) |")
    if control:
        return "\n".join(rows)
    rows.extend(["", f"| All measured trials | 1.4.0 | {candidate_label} |", "| --- | ---: | ---: |"])
    totals = results["totals"]
    for field, name, fmt in (("trials", "Trials", "d"), ("verified", "Verified outputs", "d"),
                             ("attempts", "Attempts", "d"), ("model_calls", "Simulated calls", "d"),
                             ("total_tokens", "Reported fixture tokens", ",d"), ("wall_ms", "Timed seconds", ".2f"),
                             ("worker_ms", "Worker seconds", ".3f"), ("cost", "Modeled cost", ".3f"),
                             ("verified_per_s", "Outputs per second", ".2f"),
                             ("verified_per_unit", "Outputs per cost unit", ".2f")):
        values = [totals[arm][field] for arm in ("reference", "candidate")]
        if field.endswith("_ms"):
            values = [value / 1000 for value in values]
        rows.append(f"| {name} | {values[0]:{fmt}} | {values[1]:{fmt}} |")
    return "\n".join(rows)


def policy_table(candidate, reports):
    """Rebuild each policy comparison and enforce the specified builds and prices."""
    sys.path.insert(0, str(ROOT / "dev/v1"))
    try:
        from bench import PRICES, attempt_ms, roi_interval, summarize
        from bench_replay import replay
    finally:
        sys.path.pop(0)
    rows = ["| Seven workloads | ROI | Throughput | Output per cost unit | Range omitting one block | Matched 95% interval | Strict passes |",
            "| --- | ---: | ---: | ---: | ---: | ---: | ---: |"]
    control = reports["control"]
    if (control["baseline_sha256"] != reports["dispatch"]["baseline_sha256"]
            or control["roi_attempt_ms"] is not None or control["reference"]["roi_attempt_ms"] is not None):
        raise ValueError("Use the same default 1.5 reference as the three-worker trials")
    for label, report in [("Original baseline", candidate), ("1.5 baseline", control)]:
        result = replay(report, matched_blocks=True)
        if (result["verified_per_arm"] != 880 or report["samples"].keys() != candidate["samples"].keys()
                or report["matrix_scale"] != 1 or [b["n"] for b in result["blocks"]] != [5] * 4
                or report["roi_attempt_ms"] is not None or report["reference"]["roi_attempt_ms"] is not None
                or (report is not candidate and report["baseline_sha256"] != control["baseline_sha256"])
                or any(report[key] != candidate[key] for key in ("binary_sha256", "host", "prices", "matrix_slots", "matrix_tasks"))):
            raise ValueError(f"Inconsistent comparison with {label}")
        matched = result["matched_blocks"]
        low, high = matched["roi_interval_95"]
        estimates = [block["roi_without_block"] for block in result["blocks"]]
        rows.append(f"| {label} | {result['roi']:.2f} | {result['speedup']:.3f}× | "
                    f"{result['output_per_unit_ratio']:.3f}× | {min(estimates):.2f}–{max(estimates):.2f} | "
                    f"{low:.2f}–{high:.2f} | {matched['strict_passes']:,}/{matched['draws']:,} |")
    rows.extend(["", "| Comparison | Median ms | P95 ms | Median cost | ROI (95% interval) | Share of ideal throughput | Share of ideal ROI |",
                 "| --- | ---: | ---: | ---: | ---: | ---: | ---: |"])
    workloads = {
        "grants": {"local-grants": "16 local grants", "remote-grants": "16 loopback grants"},
        "wide": {"local": "64 local jobs"},
        "repeat-grants": {"local-grants": "16 local grants, repeat", "remote-grants": "16 loopback grants, repeat"},
        "repeat-wide": {"local": "64 local jobs, repeat"},
        "dispatch": {"dispatch": "Fixed counts"},
        "shared": {"shared": "Flexible counts"},
        "high": {"shared": "Flexible, high fee"},
        "three-slots": {"three-slots": "Four workers, three slots"},
        "multi-slot": {"multi-slot": "Two slots per worker"},
        "roi-short": {"online": "Short, online", "offline": "Short, offline", "local": "Short, local control"},
        "roi-long": {"online": "Long, online", "offline": "Long, offline", "local": "Long, local control"},
        "layered": {"layered-25": "DAG, 25 ms", "layered-250": "DAG, 250 ms"},
    }
    if (candidate["prices"] != PRICES or candidate["matrix_scale"] != 1
            or candidate["matrix_slots"] != 1 or candidate["matrix_tasks"] != 8
            or candidate["roi_attempt_ms"] is not None or candidate["reference"]["roi_attempt_ms"] is not None):
        raise ValueError("Expected default pricing, scale and policies in the seven-case comparison")
    for name, cases in workloads.items():
        report = reports[name]
        result = replay(report)
        old = report["reference"]
        scale = 10 if name == "roi-long" else 1
        prices = PRICES | {"attempt": 2} if name == "high" else PRICES
        workload = name.removeprefix("repeat-")
        blocks = 12 if name != workload else 4
        tasks, slots = (64, 4) if workload == "wide" else (8, 1)
        if (report["prices"] != prices or report["binary_sha256"] != candidate["binary_sha256"]
                or report["host"] != candidate["host"] or (report["matrix_tasks"], report["matrix_slots"]) != (tasks, slots)
                or report["matrix_scale"] != scale or set(cases) != result["summary"].keys()
                or [b["n"] for b in result["blocks"]] != [5] * blocks):
            raise ValueError(f"Inconsistent scheduler comparison for {name}")
        if name.startswith("roi-") and (old["binary_sha256"] != report["binary_sha256"]
                                        or old["roi_attempt_ms"] is not None
                                        or report["roi_attempt_ms"] != attempt_ms(report["prices"])):
            raise ValueError(f"Expected a same-build policy comparison for {name}")
        if workload in ("wide", "grants") and (
                old["binary_sha256"] != control["baseline_sha256"]
                or old["roi_attempt_ms"] is not None or report["roi_attempt_ms"] is not None):
            raise ValueError(f"Expected the default 1.5 comparison for {name}")
        if name == "layered" and (old["binary_sha256"] != candidate["baseline_sha256"]
                                  or old["roi_attempt_ms"] is not None or report["roi_attempt_ms"] is not None):
            raise ValueError("Expected the same default builds in both pipeline comparisons")
        if name in ("shared", "dispatch", "high", "three-slots", "multi-slot") and (
                old["binary_sha256"] != control["baseline_sha256"]
                or old["binary_sha256"] in (candidate["binary_sha256"], candidate["baseline_sha256"])):
            raise ValueError("Expected a common 1.5 reference for the shared-slot comparisons")
        for key, label in cases.items():
            ref = summarize(key, old["samples"][key], result["prices"], scale=scale, tasks=tasks, slots=slots)
            new = result["summary"][key]
            lo, hi = roi_interval(report["samples"][key], old["samples"][key], prices)

            def share(metric):
                return "—" if workload == "grants" else f"{ref[metric]:.1%} → {new[metric]:.1%}"

            rows.append(f"| {label} | {ref['median']['wall_ms']:.1f} → {new['median']['wall_ms']:.1f} | "
                        f"{ref['p95_ms']:.1f} → {new['p95_ms']:.1f} | {ref['cost']:.4f} → {new['cost']:.4f} | "
                        f"{new['roi']:.1f} ({lo:.1f}–{hi:.1f}) | {share('ideal_throughput_fraction')} | "
                        f"{share('ideal_roi_fraction')} |")
    return "\n".join(rows)


def preview_table(data, comparison):
    """Check paired offline plans and summarize each controller's 40 timed previews."""
    from math import isfinite
    from statistics import median

    expected = {"reference": comparison["baseline_sha256"], "candidate": comparison["binary_sha256"]}
    if (data["binaries"] != expected or data["workers"] != [1, 2, 4, 8] or data["tasks"] != 8
            or not data["offline"] or not data["same_plans"] or data["negative_checks"] != 8
            or data["runtime_jobs"] or data["model_calls"] or len(data["blocks"]) != 8 or data["block_size"] != 5):
        raise ValueError("Expected eight blocks of offline plan comparisons with the 1.5 controller")
    rows = ["| Workers | Median ms | P95 ms | Speedup | Faster blocks |",
            "| ---: | ---: | ---: | ---: | ---: |"]
    for count in data["workers"]:
        samples = {"reference": [], "candidate": []}
        faster = 0
        for i, block in enumerate(data["blocks"]):
            order = data["workers"][::-1] if i // 2 % 2 else data["workers"]
            if list(block) != (["candidate", "reference"] if i % 2 else ["reference", "candidate"]):
                raise ValueError("Expected alternating controller order")
            for arm, trials in block.items():
                case = trials[str(count)]
                times = case["samples"]
                if (list(map(int, trials)) != order or len(times) != 5
                        or any(not isfinite(t) or t <= 0 for t in (case["warmup"], *times))):
                    raise ValueError("Invalid preview trial order, count or duration")
                samples[arm].extend(times)
            faster += median(samples["candidate"][-5:]) < median(samples["reference"][-5:])
        a, b = samples.values()
        rows.append(f"| {count} | {median(a):.1f} → {median(b):.1f} | "
                    f"{sorted(a)[37]:.1f} → {sorted(b)[37]:.1f} | "
                    f"{median(a) / median(b):.2f}× | {faster}/8 |")
    return "\n".join(rows)


def check_scheduler(problems):
    directory = ROOT / "docs/measurements"

    def load(name):
        return json.loads((directory / f"{name}-macos-arm64.json").read_text(encoding="utf-8"))

    try:
        report = load("scheduler")
        suites = {k: load(k) for k in (
            "control", "grants", "wide", "repeat-grants", "repeat-wide",
            "dispatch", "shared", "high", "three-slots", "multi-slot", "roi-short", "roi-long", "layered"
        )}
        page = (ROOT / "docs/benchmark-validation.md").read_text(encoding="utf-8")
        if (measurement_table(report) not in page or measurement_table(suites["control"], control=True) not in page
                or policy_table(report, suites) not in page
                or preview_table(load("preview"), suites["control"]) not in page):
            problems.append("Scheduler tables differ from the paired trials in docs/measurements")
        for digest in (report["binary_sha256"], report["baseline_sha256"], suites["control"]["baseline_sha256"]):
            if f"`{digest}`" not in page:
                problems.append("Scheduler build digest missing from the measurement guide")
    except (OSError, ValueError, KeyError, TypeError, AttributeError, OverflowError) as error:
        problems.append(f"Cannot replay scheduler measurements ({error})")


def check_measurements(problems):
    path = ROOT / "docs/measurements/1.5.0-macos-arm64.json"
    try:
        table = measurement_table(json.loads(path.read_text(encoding="utf-8")), candidate_label="1.5.0")
        if table not in (ROOT / "docs/benchmark-results.md").read_text(encoding="utf-8"):
            problems.append("The 1.5 table in docs/benchmark-results.md differs from the recorded trials")
    except (OSError, ValueError, KeyError, TypeError, AttributeError, OverflowError) as error:
        problems.append(f"{path.relative_to(ROOT)}: cannot replay the release trials ({error})")


def main():
    problems = []
    pages = {path: parse(path, problems) for path in sorted(guides())}
    count = 0
    for origin, (_, links) in pages.items():
        for line, raw in links:
            url = urlsplit(raw)
            base = origin.parent
            if url.netloc == "github.com" and (
                url.path == TREE or url.path.startswith((DOC_PREFIX, TREE + "/"))
            ):
                # Check the matching tag's target and anchor in this checkout.
                relative = url.path.removeprefix(DOC_PREFIX).removeprefix(TREE).lstrip("/")
                base = ROOT
                if (base / relative).is_dir():
                    relative = str(Path(relative) / "README.md")
                url = url._replace(scheme="", netloc="", path=relative)
            elif url.scheme in {"http", "https", "mailto"}:
                continue
            count += 1
            target = (base / unquote(url.path)).resolve() if url.path else origin
            location = f"{origin.relative_to(ROOT)}:{line}"
            if url.netloc or url.scheme or url.path.startswith("/") or not target.is_relative_to(ROOT):
                problems.append(f"{location}: use a repository-relative link for {raw}")
            elif not target.exists():
                problems.append(f"{location}: missing file or directory {raw}")
            elif url.fragment and target in pages and unquote(url.fragment) not in pages[target][0]:
                problems.append(f"{location}: missing heading {raw}")
    check_examples(problems)
    check_measurements(problems)
    check_scheduler(problems)
    if problems:
        print("\n".join(problems), file=sys.stderr)
        return 1
    print(f"Checked {count} links in {len(pages)} Markdown files, JSON samples, first-run examples and benchmark tables.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
