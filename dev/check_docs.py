"""Check the repository's local Markdown links and first-run examples offline."""
from pathlib import Path
import json
import re
import sys
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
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
    fence = None
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        mark = FENCE.match(line)
        if fence:
            if mark and mark[1].startswith(fence) and not line[mark.end():].strip():
                fence = None
            continue
        if mark:
            fence = mark[1]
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

    def mcp_examples(name):
        text = (ROOT / name).read_text(encoding="utf-8")
        samples = re.findall(r"^```(jsonl?|sh|text)\n(.*?)^```$", text, re.M | re.S)
        for kind, body in samples:
            if kind not in ("json", "jsonl"):
                continue
            for request in body.splitlines() if kind == "jsonl" else [body]:
                try:
                    json.loads(request)
                except ValueError as error:
                    problems.append(f"{name} invalid {kind} example, {error}")
        return samples

    if mcp_examples("docs/mcp.md") != mcp_examples("docs/mcp.zh-CN.md"):
        problems.append("The English and Chinese MCP walkthroughs have different commands")
    # dev/m6/first_run.py runs these exact lines in two clean terminals.
    guide = blocks("docs/quick-start.md")
    source = "\n".join(guide).splitlines()
    for prefix in ("/grant compare @local ", "/grant compare @mac ", "/run compare "):
        if sum(line.startswith(prefix) for line in source) != 1:
            problems.append(f"docs/quick-start.md needs one first-run example starting with {prefix!r}")
    sweeps = [s for s in blocks("docs/experiments.md") if s.startswith("/send ")]
    if not sweeps or any(s not in guide for s in sweeps):
        problems.append("The sweep in docs/experiments.md is missing or differs from the archive guide")


def main():
    problems = []
    pages = {path: parse(path, problems) for path in sorted(guides())}
    count = 0
    for origin, (_, links) in pages.items():
        for line, raw in links:
            url = urlsplit(raw)
            if url.scheme in {"http", "https", "mailto"}:
                continue
            count += 1
            target = (origin.parent / unquote(url.path)).resolve() if url.path else origin
            location = f"{origin.relative_to(ROOT)}:{line}"
            if url.netloc or url.scheme or url.path.startswith("/") or not target.is_relative_to(ROOT):
                problems.append(f"{location}: use a repository-relative link for {raw}")
            elif not target.exists():
                problems.append(f"{location}: missing file or directory {raw}")
            elif url.fragment and target in pages and unquote(url.fragment) not in pages[target][0]:
                problems.append(f"{location}: missing heading {raw}")
    check_examples(problems)
    if problems:
        print("\n".join(problems), file=sys.stderr)
        return 1
    print(f"Checked {count} local links in {len(pages)} Markdown files and matched the first-run examples.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
