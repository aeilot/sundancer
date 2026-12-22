"""Drive the real TUI through a PTY. Only the two model CLIs are fixtures."""
import argparse
import codecs
import contextlib
import unicodedata
import fcntl
import json
import os
from pathlib import Path
from xml.sax.saxutils import escape
import pty
import re
import select
import struct
import subprocess
import tempfile
import termios
import time

BIN = Path(os.environ.get("SUNDANCER_BIN", "target/debug/sundancer")).resolve()


def checked(env, *args, data=None):
    return subprocess.check_output([BIN, *args], env=env, input=data, text=True, timeout=20).strip()


@contextlib.contextmanager
def node(env):
    child = subprocess.Popen([BIN, "node", "serve", "--bind", "127.0.0.1:0", "--no-mdns"],
                             env=env, stdout=subprocess.PIPE, text=True)
    try:
        addr = json.loads(child.stdout.readline())["addresses"][0]
        yield addr
    finally:
        child.terminate()
        child.wait(timeout=5)


def indexed_color(index):
    """The extended palette is shared by xterm-compatible terminals."""
    if 232 <= index <= 255:
        return "#" + ("%02x" % (8 + 10 * (index - 232))) * 3
    if 16 <= index < 232:
        level = (0, 95, 135, 175, 215, 255)
        value = index - 16
        return "#%02x%02x%02x" % (level[value // 36], level[value // 6 % 6], level[value % 6])
    raise AssertionError(f"unexpected indexed color {index}")


class Terminal:
    def __init__(self, env=None, *, command=None):
        self.color, self.background, self.bold = None, None, False
        self.master, slave = pty.openpty()
        self.resize(120, 34)

        def session():
            os.setsid()
            fcntl.ioctl(0, termios.TIOCSCTTY, 0)

        self.child = subprocess.Popen(command or [BIN], env=env, stdin=slave, stdout=slave,
                                      stderr=slave, preexec_fn=session)
        os.close(slave)
        self.buf = ""
        self.decoder = codecs.getincrementaldecoder("utf8")()

    def resize(self, width, height):
        self.cols, self.rows = width, height
        self.clear()
        fcntl.ioctl(self.master, termios.TIOCSWINSZ, struct.pack("HHHH", height, width, 0, 0))

    def clear(self):
        self.x, self.y = 0, 0
        self.cells = [[" "] * self.cols for _ in range(self.rows)]
        self.styles = [[(None, None, False)] * self.cols for _ in range(self.rows)]

    def style(self, arg):
        codes = [int(n or "0") for n in arg.replace(":", ";").split(";")]
        while codes:
            code = codes.pop(0)
            if code == 0:
                self.color, self.background, self.bold = None, None, False
            elif code in (1, 22):
                self.bold = code == 1
            elif code == 39:
                self.color = None
            elif code == 49:
                self.background = None
            elif code in (38, 48) and codes:
                if len(codes) >= 4 and codes[0] == 2:
                    color = "#%02x%02x%02x" % tuple(codes[1:4])
                    del codes[:4]
                elif len(codes) >= 2 and codes[0] == 5:
                    color = indexed_color(codes[1])
                    del codes[:2]
                else:
                    continue
                if code == 38:
                    self.color = color
                else:
                    self.background = color

    def capture(self, path):
        """Export only the current test terminal cells, excluding any PTY history."""
        screen = self.screen()
        preview = "Appearance   /   Preview" in screen
        # Only the verified public example is eligible for a results capture.
        sample = ("squares-odd.csv" in screen and "6 records" in screen
                  and "8fcd23d50c81d4a887624eedf916f1378175228b53c0ef1d30fc3b7bb129c667" in screen)
        assert "sd1." not in screen and ("Mission Control" in screen or preview or sample)
        title = "Sundancer theme preview" if preview else "Sundancer terminal after a real two-worker test"
        if sample:
            title = "Verified CSV from the Sundancer squares example"
        width, height = 10 * self.cols, 22 * self.rows + 14
        canvas = self.styles[0][0][1] or "#10141b"
        lines = [
            f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
            f'viewBox="0 0 {width} {height}" role="img" aria-labelledby="title">',
            f'<title id="title">{title}</title>',
            f'<rect width="{width}" height="{height}" rx="14" fill="{canvas}"/>',
        ]
        for y, styles in enumerate(self.styles):
            x = 0
            while x < self.cols:
                bg = styles[x][1]
                end = x + 1
                while end < self.cols and styles[end][1] == bg:
                    end += 1
                if bg and bg != canvas:
                    lines.append(f'<rect x="{10*x}" y="{22*y}" width="{10*(end-x)}" height="22" fill="{bg}"/>')
                x = end
        lines.append('<g font-family="Menlo,PingFang SC,monospace" font-size="16" fill="#e8ebf0" xml:space="preserve">')
        for y, row in enumerate(self.cells):
            x = 0
            while x < self.cols:
                style = self.styles[y][x]
                end = x + 1
                while end < self.cols and self.styles[y][end] == style:
                    end += 1
                text = "".join(row[x:end]).rstrip()
                if text:
                    color, _, bold = style
                    attrs = f' fill="{color}"' if color else ""
                    attrs += ' font-weight="bold"' if bold else ""
                    lines.append(f'<text x="{10*x+3}" y="{22*y+17}"{attrs}>{escape(text)}</text>')
                x = end
        lines.append("</g></svg>")
        path.write_text("\n".join(lines) + "\n")

    def draw(self, raw):
        # Ratatui sends diffs using cursor movement and SGR. Reconstruct
        # cells instead of searching byte sequences split by style changes.
        self.buf += self.decoder.decode(raw)
        i = 0
        while i < len(self.buf):
            ch = self.buf[i]
            if ch == "\x1b":
                seq = re.match(r"\x1b\[([0-9;?<>:]*)([@-~])", self.buf[i:])
                if not seq:
                    if len(self.buf) - i < 2 or self.buf[i+1] == "[":
                        break
                    i += 2
                    continue
                i += seq.end()
                arg, event = seq.groups()
                if event == "m":
                    self.style(arg)
                elif event in ("H", "f"):
                    values = (arg or "1;1").split(";")
                    self.y, self.x = int(values[0]) - 1, int(values[-1]) - 1
                elif event == "J" and arg == "2":
                    self.clear()
                elif event == "K" and self.y < self.rows:
                    for x in range(max(self.x, 0), self.cols):
                        self.cells[self.y][x] = " "
                        self.styles[self.y][x] = self.color, self.background, self.bold
                elif event == "G":
                    self.x = int(arg or "1") - 1
                elif event == "C":
                    self.x += int(arg or "1")
                elif event == "D":
                    self.x -= int(arg or "1")
                elif event == "A":
                    self.y -= int(arg or "1")
                elif event == "B":
                    self.y += int(arg or "1")
                continue
            i += 1
            if ch == "\r":
                self.x = 0
            elif ch == "\n":
                self.y += 1
            elif ch >= " ":
                size = 2 if unicodedata.east_asian_width(ch) in ("W", "F") else 1
                if 0 <= self.x < self.cols and 0 <= self.y < self.rows:
                    # Overwriting either half of a wide glyph clears the
                    # other half. A two-column replacement can overlap the
                    # first half of another glyph one cell to its right.
                    if self.x and self.cells[self.y][self.x] == "":
                        self.cells[self.y][self.x - 1] = " "
                    after = self.x + size
                    if after < self.cols and self.cells[self.y][after] == "":
                        self.cells[self.y][after] = " "
                    self.cells[self.y][self.x] = ch
                    self.styles[self.y][self.x] = self.color, self.background, self.bold
                    # A wide glyph also overwrites the previous cell to its right.
                    if size == 2 and self.x + 1 < self.cols:
                        self.cells[self.y][self.x + 1] = ""
                        self.styles[self.y][self.x + 1] = self.color, self.background, self.bold
                self.x += size
        self.buf = self.buf[i:]

    def screen(self):
        return "\n".join("".join(line).rstrip() for line in self.cells)

    def send(self, keys):
        os.write(self.master, keys.encode())

    def expect(self, message, seconds=12):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            if message in self.screen():
                return
            if select.select([self.master], [], [], 0.1)[0]:
                data = os.read(self.master, 65536)
                if not data:
                    break
                self.draw(data)
        screen = self.screen()
        if "Pair device" in screen or "sd1." in screen:
            screen = "[private pairing screen]"
        raise AssertionError(f"expected {message!r}, screen\n{screen}")

    def settle(self, seconds=0.22):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            if select.select([self.master], [], [], 0.02)[0]:
                self.draw(os.read(self.master, 65536))

    def close_sheet(self):
        self.send("\x1b")
        self.settle()

    def __enter__(self):
        try:
            self.expect("Sundancer")
            return self
        except BaseException:
            self.__exit__()
            raise

    def __exit__(self, *exc):
        os.close(self.master)
        if self.child.poll() is None:
            self.child.kill()
            self.child.wait(timeout=5)

    def exit_twice(self, prompt="again to exit"):
        self.send("\x03")
        self.expect(prompt)
        assert self.child.poll() is None
        self.send("\x03")
        deadline = time.monotonic() + 5
        while self.child.poll() is None and time.monotonic() < deadline:
            if select.select([self.master], [], [], 0.05)[0]:
                try:
                    data = os.read(self.master, 65536)
                except OSError:
                    break
                if not data:
                    break
                self.draw(data)
        assert self.child.poll() is not None or self.child.wait(timeout=1) == 0, self.screen()
        assert self.child.returncode == 0


def pair_in_terminals(mac, arch, arch_id=None, terminal=Terminal, via=None, copy_invitation=None):
    with terminal(mac) as owner, terminal(arch) as guest:
        owner.send("/pair\r")
        owner.expect("Pair device")
        owner.expect("C Copy invitation")
        owner.send("m")
        owner.expect("Single use")
        owner.expect("V Show text")
        owner.settle()
        assert "sd1." not in owner.screen()
        owner.send("v")
        owner.expect("sd1.")
        owner.settle()
        part = owner.screen().split("sd1.", 1)[1].split("Check the full", 1)[0]
        invitation = "sd1." + "".join(part.split())
        assert re.fullmatch(r"sd1\.[0-9A-Za-z_-]+", invitation), "Selection includes text from the UI"
        if copy_invitation:
            copied = copy_invitation(owner)
            assert copied == invitation, "Clipboard must contain only the original invitation"
            invitation = copied
        if via:
            guest.send(f"/join --via {via}")
            guest.expect(f"/join --via {via}")
        guest.send("\x1b[200~" + invitation + "\x1b[201~")
        guest.expect(f"/join --via {via} •" if via else "/join •")
        assert invitation[:12] not in guest.screen() and invitation[-12:] not in guest.screen()
        guest.send("\r")
        guest.expect("Join this fleet?")
        guest.expect("Your ID")
        if via:
            guest.expect("no multicast lookup")
        guest.settle()
        identity = re.search(r"Your ID\s+([a-f0-9]{64})", guest.screen())
        assert identity, guest.screen()
        if arch_id:
            assert identity.group(1) == arch_id
        arch_id = identity.group(1)
        guest.send("y")
        owner.expect("Request received")
        if copy_invitation:
            owner.send("r")
            owner.expect("Review pairing request")
            owner.expect(arch_id)
            owner.expect("Y Approve")
            owner.send("y")
        else:
            owner.close_sheet()
            owner.send("/fleet\r")
            owner.expect(arch_id)
            owner.close_sheet()
            owner.send("/approve " + arch_id[:8] + "\r")
        # Drain the owner's PTY while it submits the approval. The initial
        # approval can precede the guest's final authenticated handshake.
        owner.expect("Approved.")
        guest.expect("Paired with")
        owner.expect("Approved. Device paired.")
        owner.send("/fleet\r")
        owner.expect("·   paired")
        owner.close_sheet()
        owner.send("/name @" + arch_id[:8] + " arch\r")
        owner.expect("Device name updated")
        owner.exit_twice()
        guest.exit_twice()
    print("Paired through two real terminals, masked the invitation, approved one identity.")


def handoff(root, mac, arch, mac_id):
    checked(arch, "agent", "allow", "--agent", "claude", "--peer", mac_id,
            "--mission", "compare", "--calls", "1")
    fixture = root / "agent"
    events = Path(__file__).resolve().parents[2] / "crates/cli/tests/fixtures"
    fixture.write_text(
        "#!/bin/sh\n"
        "echo called >> \"$HOME/calls\"\n"
        "if [ \"$1\" = exec ]; then\n"
        "  cat > \"$HOME/codex.txt\"\n"
        f'  cat "{events}/codex-usage-limit.jsonl"\n'
        "else\n"
        "  cat > \"$HOME/claude.txt\"\n"
        f'  cat "{events}/claude-success.jsonl"\n'
        "fi\n"
    )
    with Terminal(mac) as ui:
        ui.send("/watch live\r")
        ui.expect("Complete   compare / live")
        ui.send("/analyze @cod\t@arch/cla\tAre all samples ready?\r")
        ui.expect("Ask Pilot about this run?")
        ui.expect("No raw files.")
        assert len((root / "calls").read_text().splitlines()) == 1
        ui.send("y")
        ui.expect("1 handoff")
        ui.expect("exhausted")
        ui.expect("completed")
        ui.close_sheet()
        ui.send("/usage\r")
        ui.expect("2375 recorded tokens")
        ui.expect("3 agent requests")
        ui.expect("1 without usage")
        ui.expect("Cost is unknown.")
        ui.exit_twice()
    assert len((root / "calls").read_text().splitlines()) == 3
    assert "sample.txt" not in (root / "claude.txt").read_text()
    assert json.loads(checked(arch, "agent", "list"))[0]["remaining"] == 0
    assert json.loads(checked(mac, "matrix", "status", "live"))["attempts"] == 6
    print("Simulated Codex refusal and remote Claude handoff, 2375 tokens incl. planning.")


def remote_plan(root, mac, arch, mac_id, proposal):
    question = "@arch/cla\t@mission-com\tcompare the two devices with sample.txt\r"
    calls = (root / "calls").read_bytes()
    before = json.loads(checked(mac, "matrix", "status", "live"))
    # An available analysis grant cannot be spent on planning.
    checked(arch, "agent", "allow", "--agent", "claude", "--peer", mac_id,
            "--mission", "compare", "--calls", "1")
    with Terminal(mac) as ui:
        ui.send(question.rstrip("\r"))
        ui.expect("@arch/claude @mission-compare compare")
        ui.send("\r")
        ui.expect("Remote planning needs its own grant")
        ui.send("y")
        ui.expect("DENIED")
        ui.exit_twice()
    assert (root / "calls").read_bytes() == calls
    result = dict(type="result", subtype="success", is_error=False, structured_output=proposal,
                  uuid="remote-plan-1", session_id="remote", usage=dict(input_tokens=80, output_tokens=20))
    events = Path(__file__).resolve().parents[2] / "crates/cli/tests/fixtures"
    (root / "agent").write_text(
        "#!/bin/sh\necho called >> \"$HOME/calls\"\n"
        "if [ \"$1\" = exec ]; then\n"
        "  cat > \"$HOME/plan-codex.txt\"\n"
        f'  cat "{events}/codex-usage-limit.jsonl"\n'
        "else\n"
        "  cat > \"$HOME/plan.txt\"\n"
        "  cat <<'END'\n" + json.dumps(result) + "\nEND\nfi\n")
    planner = dict(mac, SUNDANCER_CODEX_POOL="plan-codex")
    checked(planner, "quota", "record", "--pool", "plan-codex", "--window", "five_hour",
            "--state", "allowed", "--used-pct", "33",
            "--resets-ms", str(time.time_ns() // 1_000_000 + 60_000))
    checked(arch, "agent", "allow", "--agent", "claude", "--peer", mac_id,
            "--mission", "compare", "--calls", "1", "--scope", "plan")
    with Terminal(planner) as ui:
        ui.send("/watch live\r")
        ui.expect("Complete   compare / live")
        ui.send("@cod\t" + question)
        ui.expect("Ask Pilot for a plan?")
        ui.expect("Remote planning needs its own grant")
        assert (root / "calls").read_bytes() == calls
        ui.send("y")
        ui.expect("Review plan")
        ui.expect("4 samples")
        ui.expect("Planner   @arch/claude")
        ui.expect("1 handoff")
        ui.close_sheet()
        ui.expect("Complete")
        ui.exit_twice()
    assert (root / "calls").read_bytes() == calls + b"called\ncalled\n"
    assert "Grant catalogue" in (root / "plan-codex.txt").read_text()
    prompt = (root / "plan.txt").read_text()
    assert "Grant catalogue" in prompt and "compare" in prompt
    assert str(root) not in prompt and mac_id not in prompt and "credential" not in prompt
    after = json.loads(checked(mac, "matrix", "status", "live"))
    assert before["attempts"] == after["attempts"] == 6
    grants = json.loads(checked(arch, "agent", "list"))
    active = {g["scope"]: g["remaining"] for g in grants if g["active"]}
    assert active == {"plan": 0, "analysis": 1}, grants
    print("Remote planner required its own grant. Cancel left six samples and the analysis budget intact.")


def parallel_missions(root, mac, arch, mac_id):
    """Pausing one mission must not stop other work or spend a model turn."""
    for worker, mission, limit in [(mac, "alpha", 3), (arch, "beta", 1)]:
        checked(worker, "grant", "add", "--id", mission, "--mission", mission,
                "--peer", mac_id, "--script", root / "sample.sh", "--interpreter", "/bin/sh",
                "--arg", "1..3", "--max-runs", str(limit), "--output", "sample.txt")

    def status(run):
        return json.loads(checked(mac, "matrix", "status", run))

    def complete(run, samples):
        deadline = time.monotonic() + 15
        while (s := status(run))["pending"] and time.monotonic() < deadline:
            time.sleep(0.2)
        assert s["valid"] == s["attempts"] == samples, s

    calls = (root / "calls").read_bytes()
    with Terminal(mac) as ui:
        ui.send("/run alpha n=1..3 @local --id hold --expect sample.txt\r")
        ui.expect("Review plan")
        ui.send("y")
        ui.expect("matrix-hold")
        ui.send("/pause hold\r")
        ui.expect("hold paused")
        ui.send("/run beta n=1 @arch --id finish --expect sample.txt\r")
        ui.expect("Review plan")
        ui.send("y")
        ui.expect("matrix-finish")
        complete("finish", 1)
        hold = status("hold")
        assert hold["paused"] and hold["pending"] > 0 and hold["attempts"] <= 1, hold
        ui.send("/watch @mission-al\t\r")
        ui.expect("Paused")
        ui.send("/resume\r")
        ui.expect("Scheduling enabled.")
        complete("hold", 3)
        ui.expect("Complete")
        assert status("finish")["attempts"] == 1
        ui.send("/save rerun\r")
        ui.expect("Saved rerun")
        checked(mac, "grant", "add", "--id", "fresh", "--mission", "alpha",
                "--peer", mac_id, "--script", root / "sample.sh", "--interpreter", "/bin/sh",
                "--arg", "1..3", "--max-runs", "6", "--output", "sample.txt")
        ui.send("/run rerun --id again --grant fresh --attempts=2\r")
        ui.expect("Review plan")
        ui.expect("6 executions")
        ui.expect("fresh")
        ui.close_sheet()
        assert not (root / "mac/results/again").exists()
        saved = json.loads(checked(mac, "workflow", "show", "rerun"))
        assert saved["spec"]["targets"][0]["grant"] == "alpha"
        ui.exit_twice()
    assert (root / "calls").read_bytes() == calls
    print("Two missions shared a terminal. Pause, switch and resume spent zero model turns.")


def draft_once(root, mac):
    """One opt-in decision produces an ordinary local file. Replays spend no tokens."""
    source = 'set -eu\necho "$1" > "$SUNDANCER_OUTPUT_DIR/value.txt"\n'
    result = dict(type="result", subtype="success", is_error=False, uuid="draft-one",
                  structured_output=dict(source=source, summary="Write a number using sh.",
                                         parameters=["n"], outputs=["value.txt"]),
                  session_id="draft", usage=dict(input_tokens=20, output_tokens=10))
    (root / "agent").write_text(
        "#!/bin/sh\ncat > \"$HOME/draft-prompt\"\necho called >> \"$HOME/calls\"\n"
        "cat <<'END'\n" + json.dumps(result) + "\nEND\n")
    calls = (root / "calls").read_bytes()
    grants = checked(mac, "grant", "list")
    command = "/draft sh @cla\tWrite a number to value.txt\r"
    with Terminal(mac) as ui:
        ui.send(command)
        ui.expect("Ask Pilot to draft a script?")
        ui.close_sheet()
        assert (root / "calls").read_bytes() == calls
        assert not (root / "mac/drafts").exists()
        ui.send(command)
        ui.expect("Ask Pilot to draft a script?")
        ui.send("y")
        ui.expect("Script draft")
        ui.expect("Saved without execution")
        ui.expect("SUNDANCER_OUTPUT_DIR")
        path, = (root / "mac/drafts").glob("d-*/experiment.sh")
        assert path.read_text() == source and not (path.stat().st_mode & 0o111)
        assert checked(mac, "grant", "list") == grants
        prompt = (root / "draft-prompt").read_text()
        assert str(root) not in prompt and "Grant catalogue" not in prompt
        assert "Write a number to value.txt" in prompt
        ui.close_sheet()
        ui.exit_twice()
    with Terminal(mac) as ui:
        ui.send("/drafts\r")
        ui.expect("Local drafts")
        ui.expect(path.parent.name)
        ui.close_sheet()
        ui.send(f"/drafts {path.parent.name}\r")
        ui.expect("Script draft")
        ui.expect("SUNDANCER_OUTPUT_DIR")
        ui.close_sheet()
        path.write_text(source + "echo changed\n")
        ui.send(f"/drafts {path.parent.name}\r")
        ui.expect("source changed since generation")
        path.write_text(source)
        ui.send(f"/grant script @local --id generated --draft {path.parent.name} "
                "--interpreter /bin/sh --arg 1..2 --output value.txt --max-runs 4\r")
        ui.expect("Allow a script on this device?")
        ui.send("y")
        ui.expect("Granted generated")
        for run, options in [("written", "script n=1..2 @local --expect value.txt"),
                             ("recheck", "prepared")]:
            ui.send(f"/run {options} --id {run}\r")
            ui.expect("Review plan")
            ui.send("y")
            ui.expect(f"matrix-{run}")
            ui.expect("Complete")
            status = json.loads(checked(mac, "matrix", "status", run))
            assert status["valid"] == status["attempts"] == 2, status
            values = sorted(p.read_text() for p in (root / f"mac/results/{run}").glob("*/value.txt"))
            assert values == ["1\n", "2\n"], values
            if run == "written":
                ui.send("/save prepared\r")
                ui.expect("Saved prepared")
        ui.exit_twice()
    assert (root / "calls").read_bytes() == calls + b"called\n"
    usage = json.loads(checked(mac, "quota", "show"))
    assert usage["requests"] == dict(attempts=6, reported=4, unreported=2, unresolved=0), usage
    print("One draft, reviewed after restart. Four real executions across two runs. No model on replay.")


def test(root, capture=None):
    calls = root / "calls"
    fixture = root / "agent"
    proposal = dict(selections=[0, 1], params=[dict(name="batch", values=["1", "2"])],
                    repeats=1, each_target=True, expect=["sample.txt"])
    events = [
        dict(type="thread.started", thread_id="fixture"),
        dict(type="item.completed", item=dict(type="agent_message", text=json.dumps(proposal))),
        dict(type="turn.completed", usage=dict(input_tokens=64, output_tokens=11)),
    ]
    fixture.write_text("#!/bin/sh\ncat > \"$HOME/prompt\"\necho called >> \"$HOME/calls\"\n"
                       "cat <<'EOF'\n" + "\n".join(map(json.dumps, events)) + "\nEOF\n")
    fixture.chmod(0o700)
    env = dict(HOME=str(root), PATH=os.environ["PATH"], TERM="xterm-256color",
               SUNDANCER_CLAUDE_BIN=str(fixture), SUNDANCER_CODEX_BIN=str(fixture))
    mac = dict(env, SUNDANCER_HOME=str(root / "mac"))
    arch = dict(env, SUNDANCER_HOME=str(root / "arch"))
    m = checked(mac, "node", "id")
    a = checked(arch, "node", "id")
    script = root / "sample.sh"
    script.write_text('set -eu\nsleep 1\necho "$1" > "$SUNDANCER_OUTPUT_DIR/sample.txt"\n')
    with node(mac) as ma:
        with node(arch) as aa:
            pair_in_terminals(mac, arch, a, via=ma)
            with Terminal(mac) as ui:
                ui.send(f"/route @arch {aa}\r")
                ui.expect("Address verified for @arch")
                ui.exit_twice()
            assert json.loads(checked(mac, "remote", "--to", a, "--no-mdns", "ping"))["endpoint"] == a
            with Terminal(mac) as ui:
                ui.expect("online", 15)
                ui.send("keep my draft")
                ui.expect("› keep my draft")
                for worker in (mac, arch):
                    checked(worker, "grant", "add", "--id", "demo", "--mission", "compare",
                            "--peer", m, "--script", script, "--interpreter", "/bin/sh", "--arg", "1..3")
                ui.expect("New grant", 28)
                ui.expect("compare / demo")
                assert "› keep my draft" in ui.screen() and not calls.exists()
                ui.send("\x15\x1b[B")
                ui.expect("View new grants")
                ui.send("\r")
                ui.expect("Approved programs")
                ui.close_sheet()
                assert "New grant" not in ui.screen()
                ui.exit_twice()
            print("New grant visible without replacing the draft or starting work.")
            command = "/run compare batch=1..3 --each --id live --expect sample.txt\r"
            with Terminal(mac) as ui:
                ui.expect("What would you like")
                ui.send(command)
                ui.expect("Review plan")
                ui.expect("6 samples")
                ui.close_sheet()
                ui.expect("What would you like")
                assert not (root / "mac/results/live").exists()
                ui.send(command)
                ui.expect("Review plan")
                ui.send("y")
                ui.expect("matrix-live")
                ui.exit_twice()
            status = lambda: json.loads(checked(mac, "matrix", "status", "live"))
            first = status()
            assert first["pending"] > 0 and first["controller"] == "matrix-live"
            print("Plan rejected once, then approved once. TUI exited during execution.")
            with Terminal(mac) as ui:
                ui.expect("What would you like to run?")
                ui.send("/watch live\r")
                ui.expect("compare / live")
                ui.expect("Mission Control")
                ui.resize(76, 24)
                ui.expect("Tab Panel")
                ui.settle()
                assert "Mission Control" not in ui.screen()
                ui.send("\t")
                ui.expect("Mission Control")
                ui.send("\t")
                ui.expect("Tab Panel")
                ui.resize(120, 34)
                ui.settle()
                ui.expect("Mission Control")
                ui.expect("Complete")
                ui.expect("PER DEVICE")
                ui.settle()
                assert ui.screen().count("3/3") == 2, ui.screen()
                if capture:
                    ui.resize(108, 26)
                    ui.settle()
                    ui.expect("Controller   succeeded")
                    ui.send("/analyze @cod\t@arch/cla\tCompare both devices")
                    ui.expect("Compare both devices")
                    ui.settle()
                    ui.capture(capture)
                    ui.send("\x15")
                    ui.settle()
                ui.send("/report\r")
                ui.expect("6 / 6 verified")
                ui.close_sheet()
                ui.expect("Complete")
                ui.send("/save quick\r")
                ui.expect("Saved quick")
                ui.exit_twice()
            s = status()
            assert s["valid"] == s["attempts"] == 6
            assert not calls.exists()
            print("Reopened, verified six samples, saved workflow. No model CLI started.")
            with Terminal(mac) as ui:
                ui.send("/watch live\r")
                ui.expect("Complete   compare / live")
                ui.send("/run quick x2\r")
                ui.expect("12 samples")
                ui.close_sheet()
                ui.expect("Complete")
                assert not calls.exists()
                ui.send("/matrix @codex compare both devices with sample.txt\r")
                ui.expect("Ask Pilot")
                assert not calls.exists()
                ui.send("y")
                ui.expect("Review plan")
                ui.expect("4 samples")
                ui.close_sheet()
                ui.expect("Complete")
                ui.send("/usage\r")
                ui.expect("75 recorded tokens")
                ui.exit_twice()
            assert calls.read_text().splitlines() == ["called"]
            assert s["attempts"] == status()["attempts"]
            assert str(root) not in (root / "prompt").read_text()
            print("Workflow preview used no model. One opt-in planning turn, no implicit jobs.")
            handoff(root, mac, arch, m)
            remote_plan(root, mac, arch, m, proposal)
            parallel_missions(root, mac, arch, m)
            draft_once(root, mac)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run acceptance checks without Python optimizations")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--capture", type=Path, help="Write a live Mission Control frame as SVG")
    with tempfile.TemporaryDirectory(prefix="sundancer-ui-") as folder:
        test(Path(folder), parser.parse_args().capture)
    print("M6 terminal acceptance passed.")
