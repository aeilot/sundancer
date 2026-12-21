"""Check the repository's local Markdown links and first-run examples offline."""
from pathlib import Path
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

    home = blocks("README.md")[:2]
    if len(home) != 2 or home != blocks("README.zh-CN.md")[:2]:
        problems.append("The shell and single-device examples differ between the two READMEs")
    elif home[1].splitlines() != ["/node", "/start @local"]:
        problems.append("The single-device example must start a local worker and run /start @local")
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
