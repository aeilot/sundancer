"""One master conversation, reviewed split and two disjoint, verified CPU tasks."""
import csv
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile

from pipeline import NATIVE, ROOT, Terminal, native, serve, until

TOPIC = "用两台设备分工计算一到一百万的平方，先讨论分工。"
DRAFT = "按刚才说的用两台设备，各算一半，导出 CSV"
SCRIPT = """import csv, os, sys
part = int(sys.argv[1])
start = part * 500000 + 1
with open(os.path.join(os.environ["SUNDANCER_OUTPUT_DIR"], "squares.csv"), "w", newline="") as f:
    csv.writer(f).writerows((n, n*n) for n in range(start, start+500000))
"""


def provider():
    prompt = sys.stdin.read()
    root = Path(sys.argv[1])
    ctx = json.loads(prompt.split("Record (JSON): ")[1].split("\nCurrent user request")[0])
    goal = json.loads(prompt.split("Current user request (JSON): ")[1])
    assert "用两台设备分工" in prompt and "split" in prompt and "@all" in prompt
    assert {d["name"] for d in ctx["devices"]} == {"local", "arch"}
    names = ["local", "arch"]
    if "@" + "all" in goal:
        assert ctx["selected_devices"] == names
    else:
        assert ctx["selected_devices"] == []
    script = dict(language="python", source=SCRIPT, summary="Two independent ranges.",
                  params=[dict(name="partition", values=["0", "1"])], outputs=["squares.csv"], repeats=1)
    result = dict(answer="Two disjoint partitions.", experiment=dict(devices=names,
                  requested_count=2, distribution="split", script=script))
    if TOPIC in goal:
        assert ctx["mode"] == "chat"
        # The host must suppress an unsolicited experiment in conversation mode.
        result["answer"] = "One half per machine. Shall I prepare a draft?"
    elif DRAFT in goal:
        assert ctx["mode"] == "design"
        assert TOPIC in ctx["recent_conversation"][-1]["question"]
    elif "missing" in goal:
        result["experiment"].update(devices=["local"], requested_count=1, distribution="each")
    elif "count" in goal:
        result["experiment"].update(requested_count=3)
    elif "duplicate" in goal:
        result["experiment"].update(devices=["local", "local"])
    elif "repeat" in goal:
        script["params"][0]["values"] = ["0", "0"]
    elif "all" not in goal:
        raise AssertionError(goal)
    with (root / "calls").open("a") as calls:
        calls.write(ctx["mode"] + "\n")
    for line in (ROOT / "crates/cli/tests/fixtures/codex-success.jsonl").read_text().splitlines():
        msg = json.loads(line)
        if msg.get("item", {}).get("type") == "agent_message":
            msg["item"]["text"] = json.dumps(result)
        print(json.dumps(msg))


def test(root):
    runner = root / "codex"
    runner.write_text("#!/bin/sh\nexec " + shlex.join([sys.executable, "-B", str(Path(__file__).resolve()),
                                                       str(root)]) + "\n")
    runner.chmod(0o700)
    env = dict(HOME=str(root), PATH=os.environ["PATH"], TERM="xterm-256color",
               SUNDANCER_HOME=str(root / "owner"), SUNDANCER_CODEX_BIN=str(runner),
               SUNDANCER_CLAUDE_BIN=str(root / "none"))
    peer = dict(env, SUNDANCER_HOME=str(root / "worker"))

    def get(*args):
        return json.loads(native(env, *args))

    def denied(*args):
        proc = subprocess.run([NATIVE, *args], env=env, text=True, capture_output=True, timeout=30)
        assert proc.returncode, args
        return proc.stderr

    def history():
        return get("chat", "history", "numeric")["turns"]

    def accept(panel, text):
        panel.send("\x1b[F")
        panel.expect(text)
        panel.send("y")

    def ask(prompt, key):
        return ("chat", "ask", "checks", prompt, "--agent", "codex", "--mode", "design", "--request", key)

    with serve(env):
        with serve(peer) as address:
            ctl = native(env, "node", "id")
            worker = native(peer, "node", "id")
            invite = native(peer, "fleet", "invite", "--for", ctl)
            native(env, "fleet", "join", "--via", address, "--no-mdns", data=invite + "\n")
            with Terminal(env, command=[NATIVE]) as ui:
                ui.send(f"/name @{worker[:8]} arch\r")
                ui.expect("Device name updated.")
                ui.send("/chat numeric\r")
                ui.expect("Ask your master agent")
                ui.send(TOPIC + "\r")
                ui.expect("Ask the master agent?")
                ui.send("y")
                ui.expect("Master answered", 25)
                ui.expect("One half per machine.")
                first, = history()
                assert first["state"] == "answered" and not first.get("experiment") and not first.get("plan")
                ui.send("/design @codex " + DRAFT + "\r")
                # Same master and data scope as Chat. No second send review.
                ui.expect("Draft ready", 25)
                assert "Review experiment" not in ui.screen()
                first, turn = history()
                assert turn["state"] == "review" and turn["experiment"]["distribution"] == "split", turn
                assert [t[0] for t in turn["experiment"]["targets"]] == [ctl, worker]
                assert not get("grant", "list") and not json.loads(native(peer, "review", "list"))
                denied("chat", "approve", "numeric", turn["id"])
                ui.send("/plan\r")
                ui.expect("Split across 2 devices")
                ui.expect('@local   partition = "0"')
                ui.expect('@arch   partition = "1"')
                ui.send("\x1b[F")
                ui.expect("End of source")
                ui.send("s")
                ui.settle()
                assert not get("grant", "list") and not json.loads(native(peer, "review", "list"))
                accept(ui, "End of source")
                ui.expect("Waiting for @arch", 20)
                key = turn["experiment"]["id"]
                remote = json.loads(native(peer, "review", "show", key))
                assert remote["offer"]["recipe"]["params"] == [["partition", ["1"]]]
                native(peer, "review", "approve", key, "--confirmation", remote["confirmation"])
                ui.expect("All partitions approved", 30)
                assert not get("pipeline", "list")
                for host, part in [(env, "0"), (peer, "1")]:
                    approved, = json.loads(native(host, "grant", "list"))
                    assert approved["max_runs"] == 1
                    assert '"'+part+'"' in json.dumps(approved["args"])
                    assert '"'+str(1-int(part))+'"' not in json.dumps(approved["args"])
                ui.send("/plan\r")
                ui.expect("Review master plan", 25)
                ui.expect("2 task attempts")
                accept(ui, "Y Start")
                ui.expect("Plan accepted", 25)
                ui.exit_twice()
            assert (root / "calls").read_text().splitlines() == ["chat", "design"]

            def completed():
                progress = next(t.get("progress") for t in history() if t["id"] == key)
                if progress and progress["state"] in ("failed", "review", "cancelled"):
                    raise AssertionError(progress)
                return progress if progress and progress["state"] == "succeeded" else None

            progress = until(completed, "partition pipeline", timeout=60)
            assert [s["device"] for s in progress["stages"]] == [ctl, worker]
            files = list((root / "owner").glob("**/squares.csv"))
            by_first = {}
            for f in files:
                with f.open() as data:
                    start, _ = map(int, next(csv.reader(data)))
                by_first[start] = f
            assert sorted(by_first) == [1, 500001], files
            number = 0
            for start, f in sorted(by_first.items()):
                assert start == number + 1
                with f.open() as data:
                    for n, square in csv.reader(data):
                        number += 1
                        assert int(n) == number and int(square) == number * number
            assert number == 1000000
            print("Reviewed two disjoint grants and verified 1,000,000 rows from two real workers.")
            valid = get(*ask("@all，分片", "every"))
            assert valid["state"] == "review"
            for bad in ["missing", "count", "duplicate", "repeat"]:
                denied(*ask("@all " + bad, bad))
            assert "use @all by itself" in denied(*ask("@all @arch all", "conflict"))
        assert "cannot review scripts" in denied(*ask("@all offline", "offline"))
        print("@all preserved membership. Partial, repeated, mismatched and unavailable targets were rejected.")


if __name__ == "__main__":
    if len(sys.argv) > 1:
        provider()
    else:
        with tempfile.TemporaryDirectory(prefix="sundancer-discussion-") as directory:
            test(Path(directory))
