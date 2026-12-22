"""Check documentation links, first-run examples and measured results offline."""
from pathlib import Path
import json
import re
import sys
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
# The archive guide uses absolute links so it also works outside a checkout.
VERSION = re.search(r'^version = "([^"]+)"', (ROOT / "Cargo.toml").read_text(), re.M)[1]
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
    def blocks(name):
        text = (ROOT / name).read_text(encoding="utf-8")
        return re.findall(r"^```(?:sh|text)\n(.*?)^```$", text, re.M | re.S)

    home = blocks("README.md")
    installs = ["npm install -g sundancer", "cargo install --locked sundancer-cli",
                "brew install aeilot/tap/sundancer", "uv tool install sundancer"]
    for name in ("README.md", "README.zh-CN.md"):
        readme = (ROOT / name).read_text(encoding="utf-8")
        if any(f"`{cmd}`" not in readme for cmd in installs):
            problems.append(f"Keep the four installation commands in {name} in sync")
    if len(home) < 3 or home != blocks("README.zh-CN.md"):
        problems.append("Keep the shell and terminal examples identical in both READMEs")
    elif not home[0].endswith('python3 -B examples/agent.py "$(command -v sundancer)"\n'):
        problems.append("The first example must run the isolated MCP demo exercised by CI")
    elif not (home[1].startswith("sundancer snapshot create ")
              and home[2].startswith("/node\n/grant ci @local ") and home[2].endswith("/mcp\n")):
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


def measurement_table(report):
    """Rebuild the release table from measured trials, ignoring stored summaries."""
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
    if (report["version"] != "sundancer 1.5.0" or reference["version"] != "sundancer 1.4.0"
            or set(results["summary"]) != set(cases) or results["verified_per_arm"] != 880
            or [block["n"] for block in results["blocks"]] != [5] * 4):
        raise ValueError("Expected four paired blocks of the 1.4.0 and 1.5.0 comparison")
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
    rows.extend(["", "| All measured trials | 1.4.0 | 1.5.0 |", "| --- | ---: | ---: |"])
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


def check_measurements(problems):
    path = ROOT / "docs/measurements/1.5.0-macos-arm64.json"
    try:
        table = measurement_table(json.loads(path.read_text(encoding="utf-8")))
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
    if problems:
        print("\n".join(problems), file=sys.stderr)
        return 1
    print(f"Checked {count} links in {len(pages)} Markdown files, JSON samples, first-run examples and the 1.5 measurement table.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
