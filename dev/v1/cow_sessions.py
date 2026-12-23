"""Assign, message and resume a separate coding conversation on each of two real loopback workers.

Codex and Claude Code are protocol stand-ins on an isolated PATH, so this
checks Sundancer's behavior and never a model's. See coding_clients.py.
"""
import argparse
import concurrent.futures
import contextlib
import json
import os
from pathlib import Path
import shlex
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time

from pipeline import NATIVE, ROOT, Terminal, client, native, serve, serving_process, until

FIXTURES = ROOT / "crates/cli/tests/fixtures"
CLIENTS = Path(__file__).with_name("coding_clients.py")
BASE = "order = 'none'\nties = 'none'\n"
CHECK = """from pathlib import Path
text = Path("src/policy.py").read_text()
assert "fifo" in text and "stable" in text, text
"""


class Lab:
    """Two nodes with separate HOME directories and one reviewed project."""

    def __init__(self, root, legacy=None):
        self.root, self.legacy = root, legacy
        self.control = root / "control"
        self.control.mkdir()
        clients = root / "bin"
        clients.mkdir()
        for name in ("codex", "claude"):
            tool = clients / name
            tool.write_text("#!/usr/bin/env python3\n" + CLIENTS.read_text())
            tool.chmod(0o700)
        path = os.pathsep.join([str(clients), "/usr/bin", "/bin"])
        self.env, self.other = ({
            "HOME": str(root / name), "PATH": path, "TERM": "xterm-256color",
            "SUNDANCER_HOME": str(root / name / "node"), "STANDIN_CONTROL": str(self.control),
        } for name in ("mac", "arch"))
        for env in (self.env, self.other):
            Path(env["HOME"]).mkdir()
        self.project = root / "project"
        self.count = 0

    def create(self, name="lab", **options):
        project = self.root / name
        (project / "src").mkdir(parents=True)
        (project / "src/policy.py").write_text(BASE)
        (project / "check.py").write_text(CHECK)
        config = dict(version=1, name=name, on=["@local", "@arch"], files=["src", "check.py"],
                      test={"command": ["python3", "-B", "check.py"]}, outputs=["ci.json"],
                      max_runs=1, timeout_secs=60, ttl_secs=600, parallelism=2)
        config.update(options)
        (project / "sundancer.json").write_text(json.dumps(config))
        for args in (["init", "-q"], ["add", "src"], ["-c", "user.name=t", "-c", "user.email=t@t.invalid",
                                                    "commit", "-qm", "base"]):
            subprocess.run(["git", *args], cwd=project, check=True, env=self.env)
        self.project = project
        self.call("approvals", "allow", "--reviewer", self.local, "--controller", self.local,
                  "--mission", name, "--max-runs", "40", "--timeout", str(config["timeout_secs"]),
                  env=self.other)
        return project

    @contextlib.contextmanager
    def nodes(self, binary=NATIVE):
        with serving_process(self.other, binary) as (process, address), serve(self.env) as here:
            self.worker, self.here = process, here
            self.local, self.arch = (native(e, "node", "id") for e in (self.env, self.other))
            invitation = native(self.other, "fleet", "invite", "--for", self.local)
            native(self.env, "fleet", "join", "--via", address, "--no-mdns", data=invitation + "\n")
            native(self.other, "remote", "--to", self.local, "--via", here, "--no-mdns", "ping")
            self.rename("arch")
            yield

    def rename(self, name, device=None):
        path = Path(self.env["SUNDANCER_HOME"]) / "runtime/names.json"
        path.write_text(json.dumps({device or self.arch: name}))

    def call(self, *args, env=None, fail=False, data=None, binary=NATIVE):
        proc = subprocess.run([binary, *args], cwd=self.project, env=env or self.env, text=True,
                              input=data or "", capture_output=True, timeout=60)
        assert (proc.returncode != 0) == bool(fail), (args, proc.stdout[:2000], proc.stderr[:2000])
        if fail:
            assert "panicked" not in proc.stderr
            text = proc.stderr + proc.stdout
            assert fail is True or fail in text, (fail, text[:2000])
            return text
        return json.loads(proc.stdout)

    def cow(self, *args, **kw):
        return self.call("cow", *args, **kw)

    def run(self, *assignments, on="@local,@arch", previous=None, extra=(), **kw):
        args = ["run", "--mode", "agents", "--git", "--on", on, "--use-delegation", *extra]
        args += ["--from", previous] if previous else ["--edit", "src/policy.py"]
        for text in assignments:
            args += ["--assign", text]
        return self.cow(*args, **kw)

    def start(self, preview):
        status = self.cow("start", preview["workspace"], "--confirm", preview["confirmation"])
        assert status["state"] in ("pending", "running", "waiting"), status
        assert status.get("pipeline"), status
        return preview["workspace"]

    def status(self, workspace):
        # A completed but unsuccessful workspace also exits unsuccessfully.
        return json.loads(subprocess.run(
            [NATIVE, "cow", "status", workspace], cwd=self.project, env=self.env, text=True,
            capture_output=True, timeout=60).stdout)

    def row(self, workspace, alias):
        return next(w for w in self.status(workspace)["workers"] if w["alias"] == alias)

    def done(self, workspace, state="succeeded"):
        def ended():
            body = self.status(workspace)
            return body if body.get("terminal") else None
        body = until(ended, "workspace", timeout=60)
        assert body["state"] == state, json.dumps(body, indent=1)[:4000]
        return body

    def release(self, name):
        (self.control / name).touch()

    def reached(self, name, device):
        until(lambda: (self.control / f"at-{name}-{device}").exists(), f"{device} at {name}")

    def log(self, kind, device=None):
        lines = (self.control / "clients.log").read_text().splitlines()
        rows = [json.loads(line) for line in lines]
        return [r for r in rows if r["kind"] == kind and device in (None, r["device"])]

    def contains(self, where, text):
        """Search every private file, including databases and stored objects."""
        needle = text.encode()
        return [p for p in Path(where).rglob("*")
                if p.is_file() and not p.is_symlink() and needle in p.read_bytes()]


def delivery(session, ident):
    return next(m for m in session["messages"] if m["id"] == ident)["state"]


def mixed(lab):
    """The acceptance flow through MCP, with a new server for every phase."""
    project = lab.create()
    source = project / "src/policy.py"
    index = (project / ".git/index").read_bytes()
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=project)
    goals = [dict(on="@local", agent="codex", goal="SECRET-MAC 实现 FIFO：a=b\nREMEMBER mac-7f1\n"
                  "WRITE src/policy.py order = 'fifo'\nHOLD first"),
             dict(on="@arch", agent="claude", goal="SECRET-ARCH 减少换入\nREMEMBER arch-2c9\n"
                  "WRITE src/policy.py order = 'experts'\nHOLD first")]
    request = dict(mode="agents", git=True, on=["@local", "@arch"], edit=["src/policy.py"],
                   assignments=goals, use_delegation=True)

    def rejected(call, tool, **args):
        try:
            call(tool, **args)
        except RuntimeError as error:
            return str(error)
        raise AssertionError(f"{tool} accepted {args}")

    for options in (dict(read_only=True), dict(cow_project=project), {}):
        with client(NATIVE, lab.env, **options) as call:
            rejected(call, "cow_tell", id="x", on="@arch", message_id="m", text="x")
            rejected(call, "cow_finish", id="x", on="@arch")
            rejected(call, "cow_preview", **request)
    connect = dict(cow_project=project, allow_agents=True, allow_approvals=True)
    with client(NATIVE, lab.env, **connect) as call:
        for bad in (dict(assignments=goals[:1]), dict(assignments=[]),
                    dict(assignments=goals + goals[:1]), dict(on=["@local"]),
                    dict(goal="shared", agent="codex"), dict(argv=["true"]),
                    dict(mode="central"),
                    dict(assignments=[goals[0], dict(goals[1], goal="  ")]),
                    dict(assignments=[goals[0], dict(goals[1], on="@missing")]),
                    dict(assignments=[goals[0], dict(goals[1], agent="gemini")]),
                    dict(assignments=[goals[0], dict(goals[1], session_id="native")])):
            rejected(call, "cow_preview", **dict(request, **bad))
        preview = call("cow_preview", **request)
        ws = preview["workspace"]
        assert [a["goal"] for a in preview["assignments"]] == [g["goal"] for g in goals]
        assert "16 more messages of 8 KiB" in preview["message_scope"] and preview["agent_warning"]
        assert "exactly this command: python3 -B check.py." in preview["test_access"], preview
        snapshots = {t["snapshot"] for t in preview["targets"]}
        assert len(snapshots) == 2 and preview["policy"]["snapshot"] not in snapshots
        assert not any("SECRET" in json.dumps(t["argv"]) for t in preview["targets"])
        rejected(call, "cow_tell", id=ws, on="@arch", message_id="early", text="x")
        rejected(call, "cow_start", id=ws, confirmation="0" * 64)
        started = call("cow_start", id=ws, confirmation=preview["confirmation"])
        assert started["delegated_reviews"] == {"@arch": "approved"}, started
        # Neither turn can end before both clients are running at once.
        for alias in ("@local", "@arch"):
            lab.reached("first", alias)
        first = call("cow_tell", id=ws, on="@arch", message_id="arch-tie-1", text="WRITE src/policy.py ties = 'stable'")
        assert first["state"] == "accepted" and first["device"] == lab.arch
        assert first["delivery"]["id"] == "arch-tie-1"
        call("cow_tell", id=ws, on="@arch", message_id="arch-tie-2", text="JOIN\nREMEMBER second")
        call("cow_tell", id=ws, on="@local", message_id="local-1", text="补测空输入\nREMEMBER empty")
        again = call("cow_tell", id=ws, on="@arch", message_id="arch-tie-1", text="WRITE src/policy.py ties = 'stable'")
        assert len(again["workers"][0]["session"]["messages"]) == 2
        assert "different text" in rejected(call, "cow_tell", id=ws, on="@arch", message_id="arch-tie-1", text="other")
        rejected(call, "cow_tell", id=ws, on="@missing", message_id="m", text="x")
        rejected(call, "cow_tell", id=ws, on="@arch", message_id="m", text="x" * 8193)
        state = call("cow_status", id=ws)
        assert [w["session"]["observed"] for w in state["workers"]] == ["live", "live"], state
        assert all(w["session"]["accepting"] for w in state["workers"])
        assert state["workers"][1]["sent"][0]["id"] == "arch-tie-1"
        # Finish applies to one device. The other can still be told more.
        call("cow_finish", id=ws, on="@arch")
        assert "no longer accepts" in rejected(
            call, "cow_tell", id=ws, on="@arch", message_id="late", text="x")
        call("cow_tell", id=ws, on="@local", message_id="local-2", text="still open")

    # The Master restarts and finds its work without being told an ID.
    with client(NATIVE, lab.env, **connect) as call:
        listed, = call("cow_list")["workspaces"]
        assert listed["workspace"] == ws and {d["agent"] for d in listed["devices"]} == {"codex", "claude"}
        lab.release("first")
        call("cow_finish", id=ws, on="@local")
        body = lab.done(ws)
        mac, arch = body["workers"]
        assert mac["session"]["observed"] == arch["session"]["observed"] == "verified"
        assert [m["state"] for m in arch["session"]["messages"]] == ["completed"] * 2
        assert [m["id"] for m in mac["session"]["messages"]] == ["local-1", "local-2"]
        assert mac["session"]["resumed_from"] is None
        conversations = {w["alias"]: w["session"]["conversation"] for w in body["workers"]}
        natives = {r["device"]: r["native"] for r in lab.log("open")}

        # Each worker holds only its own instructions, and no controller file
        # or response discloses a provider session ID.
        assert not lab.contains(lab.other["HOME"], "SECRET-MAC")
        assert lab.contains(lab.other["HOME"], "SECRET-ARCH")
        attempts = Path(lab.env["SUNDANCER_HOME"]) / "runtime/attempts"
        assert lab.contains(attempts, "SECRET-MAC") and not lab.contains(attempts, "SECRET-ARCH")
        assert not lab.contains(lab.env["SUNDANCER_HOME"], natives["@arch"])
        assert natives["@arch"] not in json.dumps(body) and natives["@local"] not in json.dumps(body)

        swapped_receipts(lab, ws)
        diff = call("cow_diff", id=ws)
        assert diff["state"] == "conflict", diff
        lab.cow("apply", ws, fail=True)
        call("cow_resolve", id=ws, path="src/policy.py", text="order = 'fifo'\nties = 'stable'\n")

        # Continue both conversations in the opposite device order.
        recall = [dict(on="@arch", agent="claude", goal="RECALL"),
                  dict(on="@local", agent="codex", goal="RECALL")]
        rejected(call, "cow_refine", id=ws, on=["@arch"], mode="agents",
                 assignments=[dict(on="@arch", agent="codex", goal="RECALL")])
        nxt = call("cow_refine", id=ws, on=["@arch", "@local"], mode="agents",
                   assignments=recall, use_delegation=True)
        assert all(a["from"] == ws for a in nxt["assignments"])
        call("cow_start", id=nxt["workspace"], confirmation=nxt["confirmation"])
        for alias in ("@arch", "@local"):
            def finished():
                try:
                    return call("cow_finish", id=nxt["workspace"], on=alias)
                except RuntimeError:
                    return None
            until(finished, f"{alias} finish")
        body = lab.done(nxt["workspace"])
    arch, mac = body["workers"]
    assert arch["alias"] == "@arch" and arch["session"]["reply"] == "done recalled arch-2c9,second"
    assert mac["session"]["reply"] == "done recalled mac-7f1,empty"
    for row in (arch, mac):
        assert row["session"]["conversation"] == conversations[row["alias"]]
        assert row["session"]["resumed"] and row["session"]["resumed_from"]
    opened = lab.log("open")
    assert [r["resume"] for r in opened] == [False, False, True, True]
    assert {r["native"] for r in opened} == set(natives.values())
    for marker in ("mac-7f1", "arch-2c9"):
        assert not any(marker in p.read_text() for p in (project / "src").iterdir())

    # Nothing reaches the original project before a passing test and a review.
    ws = nxt["workspace"]
    assert source.read_text() == BASE
    lab.cow("apply", ws, fail=True)
    test = lab.cow("test", ws, "--on", "@local,@arch", "--use-delegation")
    lab.start(test)
    lab.done(test["workspace"])
    lab.cow("tell", test["workspace"], "@arch", "x", fail="not prepared for messages")
    assert (project / ".git/index").read_bytes() == index and source.read_text() == BASE
    review = lab.cow("apply", ws)
    lab.cow("apply", ws, "--confirm", review["confirmation"])
    assert "stable" in source.read_text()
    assert subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=project) == head
    assert (project / ".git/index").read_bytes() == index


def swapped_receipts(lab, workspace):
    """Exchange the two workers' complete receipts in the controller record."""
    path = Path(lab.env["SUNDANCER_HOME"]) / "runtime/pipelines/index.db"
    with contextlib.closing(sqlite3.connect(path)) as db:
        ident = lab.status(workspace)["pipeline"]
        original, = db.execute("SELECT checkpoint FROM pipelines WHERE id=?", [ident]).fetchone()
        state = json.loads(original)
        a, b = (state["stages"][f"worker-{i}"]["attempts"][-1] for i in (1, 2))
        a["receipt"], b["receipt"] = b["receipt"], a["receipt"]
        db.execute("UPDATE pipelines SET checkpoint=? WHERE id=?", [json.dumps(state), ident])
        db.commit()
        try:
            lab.cow("diff", workspace, fail=True)
        finally:
            db.execute("UPDATE pipelines SET checkpoint=? WHERE id=?", [original, ident])
            db.commit()


def twins(lab):
    """Two Codex conversations, one device at a time, renames and lost replies."""
    lab.create()
    listed = json.dumps([dict(on="@arch", agent="codex", goal="REMEMBER arch-A\nHOLD go"),
                         dict(on="@local", agent="codex", goal="REMEMBER mac-B\nHOLD go")])
    preview = lab.run(extra=["--assignments", "-"], data=listed)
    first = lab.start(preview)
    for alias in ("@local", "@arch"):
        lab.reached("go", alias)
    # A refused steer waits for this turn and then starts the next one.
    lab.cow("tell", first, "@arch", "REFUSE\nREMEMBER after", "--message-id", "refused")
    until(lambda: lab.row(first, "@arch")["session"]["messages"][0]["detail"], "refused steer")
    assert delivery(lab.row(first, "@arch")["session"], "refused") == "queued"

    # The alias now names another device. The old one is found by its new name.
    lab.rename("lab-box")
    lab.cow("tell", first, "@arch", "x", "--message-id", "alias", fail=True)
    lab.rename("arch", device=lab.local)
    lab.cow("tell", first, "@arch", "MAC-ONLY", "--message-id", "alias")
    assert delivery(lab.row(first, "@local")["session"], "alias")
    lab.rename("arch")

    # The worker's node disappears while its client keeps working.
    lab.worker.kill()
    lab.worker.wait()
    lost = lab.cow("tell", first, "@arch", "REMEMBER offline", "--message-id", "lost", fail="unconfirmed")
    assert json.loads(lost[lost.index("{"):lost.rindex("}") + 1])["message_id"] == "lost"
    row = lab.row(first, "@arch")
    assert row["session"]["observed"] == "saved" and row["session_note"], row
    assert not next(m for m in row["sent"] if m["id"] == "lost")["stored"]
    assert lab.row(first, "@local")["session"]["observed"] == "live"
    with serving_process(lab.other) as (process, address):
        native(lab.env, "remote", "--to", lab.arch, "--via", address, "--no-mdns", "ping")
        for _ in range(2):
            reply = until(lambda: retry(lab, first, "@arch", "REMEMBER offline", "lost"), "reconnect")
            assert reply["state"] == "accepted"
        assert [m["id"] for m in lab.row(first, "@arch")["session"]["messages"]] == ["refused", "lost"]
        lab.release("go")
        lab.cow("finish", first, "@local")
        lab.cow("finish", first, "@arch")
        lab.done(first)
        texts = [r["text"] for r in lab.log("message", "@arch")]
        assert texts.count("REMEMBER offline") == 1 and "MAC-ONLY" not in texts
        assert texts[1:] == ["REFUSE\nREMEMBER after", "REMEMBER offline"]

        # Continue only Arch, then only the Mac. Its conversation is still known.
        second = lab.start(lab.run("@arch=codex:REMEMBER arch-C", on="@arch", previous=first))
        close_race(lab, second)
        lab.done(second)
        third = lab.run("@local=codex:RECALL", on="@local", previous=second)
        assert third["assignments"][0]["from"] == first
        third = lab.start(third)
        finish(lab, third, "@local")
        assert lab.done(third)["workers"][0]["session"]["reply"] == "done recalled mac-B"
        both = lab.start(lab.run("@local=codex:RECALL", "@arch=codex:RECALL", previous=third))
        for alias in ("@arch", "@local"):
            finish(lab, both, alias)
        mac, arch = lab.done(both)["workers"]
        assert mac["session"]["reply"] == "done recalled mac-B"
        assert arch["session"]["reply"].startswith("done recalled arch-A,after,offline,arch-C")

        # An older branch cannot write to a conversation that has moved on.
        stale = lab.run("@arch=codex:RECALL", on="@arch", previous=first)
        lab.cow("start", stale["workspace"], "--confirm", stale["confirmation"], fail="nothing was started")
        fresh = lab.run("@arch=codex:RECALL", on="@arch", previous=first, extra=["--new-session", "@arch"])
        assert "from" not in fresh["assignments"][0]
        fresh = lab.start(fresh)
        finish(lab, fresh, "@arch")
        assert lab.done(fresh)["workers"][0]["session"]["reply"] == "done recalled"


def retry(lab, workspace, alias, text, ident):
    proc = subprocess.run([NATIVE, "cow", "tell", workspace, alias, text, "--message-id", ident],
                          cwd=lab.project, env=lab.env, capture_output=True, text=True, timeout=60)
    return json.loads(proc.stdout) if proc.returncode == 0 else None


def finish(lab, workspace, alias):
    until(lambda: subprocess.run([NATIVE, "cow", "finish", workspace, alias], cwd=lab.project,
                                 env=lab.env, capture_output=True, timeout=60).returncode == 0,
          f"{alias} finish")


def close_race(lab, workspace):
    """Messages race one finish. Everything acknowledged is in the receipt."""
    until(lambda: lab.row(workspace, "@arch").get("session"), "session")

    def send(i):
        return i if retry(lab, workspace, "@arch", f"REMEMBER r{i}", f"r{i}") else None

    with concurrent.futures.ThreadPoolExecutor(6) as pool:
        sends = [pool.submit(send, i) for i in range(6)]
        pool.submit(finish, lab, workspace, "@arch").result()
        accepted = {f"r{s.result()}" for s in sends if s.result() is not None}
    session = lab.done(workspace)["workers"][0]["session"]
    assert {m["id"] for m in session["messages"]} == accepted
    assert all(m["state"] == "completed" for m in session["messages"])


def master():
    """A fixed reply for each request, as the local Codex client would print it."""
    prompt = sys.stdin.read()
    ctx = json.loads(prompt.split("Record (JSON): ")[1].split("\nCurrent user request")[0])
    goal = json.loads(prompt.split("Current user request (JSON): ")[1])
    with open(os.environ["STANDIN_CONTROL"] + "/master.log", "a") as file:
        file.write(json.dumps(dict(goal=goal, mode=ctx["mode"], work=ctx.get("coding_workspace"))) + "\n")
    act = dict(messages=[], finish=[], assignments=[], edit=[], open="")
    work = ctx.get("coding_workspace")

    def both(first, second):
        return [dict(on="local", agent="codex", goal=first, new_session=False),
                dict(on="arch", agent="claude", goal=second, new_session=False)]

    if goal.startswith("分工"):
        assert work["workspace"] is None and "src/policy.py" in work["project_files"]
        assert all(d["coding_agents"] == dict(codex=True, claude=True) for d in ctx["devices"])
        act.update(edit=["src/policy.py"], assignments=both(
            "REMEMBER ui-mac\nWRITE src/policy.py fifo stable\nHOLD ui",
            "REMEMBER ui-arch\nWRITE src/policy.py fifo stable\nHOLD ui"))
    elif goal.startswith("只让 Arch"):
        by = {d["name"]: d for d in work["devices"]}
        assert by["arch"]["accepting"] and by["local"]["accepting"], work
        act["messages"] = [dict(on="arch", text="补测平分\nREMEMBER tie")]
    elif goal.startswith("越界"):
        act["messages"] = [dict(on="local", text="injected")]
    elif goal.startswith("都收尾"):
        act["finish"] = ["local", "arch"]
    elif goal.startswith("继续"):
        assert work["can_assign"] and work["previous_agents"] == dict(local="codex", arch="claude")
        act["assignments"] = both("RECALL", "RECALL")
    elif goal.startswith("复测"):
        act["open"] = "test"
    elif goal.startswith("只聊"):
        assert "coding" not in ctx and not work
        act["messages"] = [dict(on="arch", text="from chat")]
    answer = dict(answer="好的。", coding=act)
    for line in (FIXTURES / "codex-success.jsonl").read_text().splitlines():
        msg = json.loads(line)
        if msg.get("item", {}).get("type") == "agent_message":
            msg["item"]["text"] = json.dumps(answer)
        print(json.dumps(msg))


def terminal(lab):
    """Direct both agents in plain language from the built-in Master."""
    project = lab.create()
    runner = lab.root / "master"
    runner.write_text("#!/bin/sh\nexec " + shlex.join([sys.executable, "-B", str(Path(__file__).resolve()),
                                                       "--master"]) + "\n")
    runner.chmod(0o700)
    # Only the terminal's own planner uses this binary. Workers use PATH.
    env = dict(lab.env, SUNDANCER_CODEX_BIN=str(runner), SUNDANCER_CLAUDE_BIN=str(lab.root / "missing"),
               SUNDANCER_LANG="en")

    def ui():
        return Terminal(env, command=["/bin/sh", "-c", f"cd {shlex.quote(str(project))} && exec {shlex.quote(str(NATIVE))}"])

    def workspaces():
        return [w for w in lab.cow("list")["workspaces"] if w["state"] != "preview"]

    with ui() as t:
        t.send("/cow use new\r")
        t.expect("Direct your coding agents")
        t.send("分工：两台都写策略\r")
        t.expect("Ask the master agent?")
        t.expect("delivered at once")
        t.send("y")
        t.expect("Share these inputs", 25)
        t.expect("16 more messages")
        assert not workspaces(), "work started before it was reviewed"
        t.send("G")
        t.expect("next   sundancer cow start")
        t.settle()
        t.send("y")
        for alias in ("@local", "@arch"):
            lab.reached("ui", alias)
        t.expect("worker-1", 25)
        t.close_sheet()
        first, = (w["workspace"] for w in workspaces())
        t.expect("Direct your coding agents")
        t.send("只让 Arch 补测平分\r")
        t.expect("Messages to coding agents", 25)
        t.expect("@arch   c-")
        t.close_sheet()
        t.exit_twice()
    session = lab.row(first, "@arch")["session"]
    sent, = session["messages"]
    assert sent["id"].startswith("c-") and sent["id"].endswith("-1")
    assert lab.row(first, "@local")["session"]["messages"] == []

    # Reopening the chat finds the running workspace. Chat still cannot act.
    with ui() as t:
        t.send("/chats\r")
        t.expect("Mission chats")
        t.send("\r")
        t.expect("Coding workspace " + first[:12])
        t.send("只聊一聊\r")
        t.expect("Ask the master agent?")
        t.send("y")
        t.expect("no work started", 25)
        t.send("\x1b[Z\x1b[Z")
        t.expect("Direct your coding agents")
        # An explicit device limits what a misled Master can address.
        t.send("越界 @arch \r")
        t.expect("Ask the master agent?")
        t.send("y")
        t.expect("outside the request", 25)
        t.send("\x15都收尾\r")
        t.expect("Messages to coding agents", 25)
        t.close_sheet()
        lab.release("ui")
        lab.done(first)
        assert [m["id"] for m in lab.row(first, "@arch")["session"]["messages"]] == [sent["id"]]
        assert lab.row(first, "@local")["session"]["messages"] == []
        t.send("继续各自的对话\r")
        t.expect("Share these inputs", 25)
        t.expect("continues " + first[:12])
        t.send("G")
        t.expect("next   sundancer cow start")
        t.settle()
        t.send("y")
        second = until(lambda: next((w["workspace"] for w in workspaces()
                                     if w["workspace"] != first), None), "second round")
        for alias in ("@local", "@arch"):
            finish(lab, second, alias)
        body = lab.done(second)
        assert [w["session"]["reply"] for w in body["workers"]] == [
            "done recalled ui-mac", "done recalled ui-arch,tie"]
        t.expect("worker-1", 25)
        t.close_sheet()
        t.send("复测\r")
        t.expect("Share these inputs", 25)
        t.close_sheet()
        t.exit_twice()
    log = [json.loads(line) for line in (lab.control / "master.log").read_text().splitlines()]
    assert [r["mode"] for r in log] == ["code", "code", "chat", "code", "code", "code", "code"], log
    texts = [r["text"] for r in lab.log("message")]
    assert "injected" not in texts and "from chat" not in texts
    assert (project / "src/policy.py").read_text() == BASE


def failures(lab):
    """One device's problem is named, bounded and never becomes a second run."""
    lab.create()
    # A crash after delivery leaves that message for review.
    ws = lab.start(lab.run("@local=codex:HOLD crash", "@arch=claude:HOLD crash"))
    for alias in ("@local", "@arch"):
        lab.reached("crash", alias)
    lab.cow("tell", ws, "@arch", "JOIN\nCRASH", "--message-id", "boom")
    lab.cow("finish", ws, "@local")
    lab.release("crash")
    body = lab.done(ws, "failed")
    mac, arch = body["workers"]
    assert mac["state"] == "succeeded" and arch["state"] != "succeeded"
    assert delivery(arch["session"], "boom") == "needs_review", arch
    assert "client stopped" in arch["session"]["error"] and not arch["session"]["accepting"]
    assert len(lab.log("open", "@arch")) == 1, "an uncertain run was repeated"
    assert "No changes were applied" in body["next"]
    lab.cow("diff", ws, fail=True)
    lab.cow("tell", ws, "@arch", "x", fail="no longer accepts")

    # Revoking access withdraws one device's messages. The other continues.
    ws = lab.start(lab.run("@local=claude:HOLD revoke", "@arch=codex:HOLD revoke"))
    for alias in ("@local", "@arch"):
        lab.reached("revoke", alias)
    grant = lab.status(ws)["request"]
    lab.call("grant", "revoke", grant, env=lab.other)
    lab.cow("tell", ws, "@arch", "x", fail="revoked")
    lab.cow("tell", ws, "@local", "REMEMBER ok", "--message-id", "ok")
    lab.release("revoke")
    finish(lab, ws, "@local")
    until(lambda: lab.row(ws, "@local")["state"] == "succeeded", "unaffected device")

    # A lost provider history and a lost worker record both say so.
    good = lab.start(lab.run("@arch=claude:REMEMBER x", on="@arch"))
    finish(lab, good, "@arch")
    lab.done(good)
    histories = Path(lab.other["HOME"]) / "standin"
    histories.rename(histories.with_name("away"))
    ws = lab.start(lab.run("@arch=claude:RECALL", on="@arch", previous=good))
    row, = lab.done(ws, "failed")["workers"]
    assert "could not finish" in row["session"]["error"], row
    lost = lab.log("open", "@arch")[-1]["native"]
    assert lost not in json.dumps(row), "the client's error disclosed its session ID"
    assert not lab.contains(lab.env["SUNDANCER_HOME"], lost)
    histories.with_name("away").rename(histories)
    # The failed attempt did not advance the conversation. It can be retried.
    ws = lab.start(lab.run("@arch=claude:RECALL", on="@arch", previous=good))
    finish(lab, ws, "@arch")
    assert lab.done(ws)["workers"][0]["session"]["reply"] == "done recalled x"
    shutil.rmtree(Path(lab.other["SUNDANCER_HOME"]) / "runtime/sessions")
    before = len(lab.log("open"))
    ws = lab.run("@arch=claude:RECALL", "@local=claude:RECALL", previous=ws)
    lab.cow("start", ws["workspace"], "--confirm", ws["confirmation"], fail="@arch: this device no longer has")
    assert lab.cow("status", ws["workspace"])["state"] == "preview" and len(lab.log("open")) == before

    # Quiet sessions close themselves. A stuck one reports before its limit.
    lab.create("short", timeout_secs=20)
    ws = lab.start(lab.run("@local=codex:HOLD never", "@arch=claude:WRITE src/policy.py idle"))
    began = time.monotonic()
    body = lab.done(ws, "failed")
    assert time.monotonic() - began < 30
    mac, arch = body["workers"]
    assert arch["state"] == "succeeded" and arch["session"]["turns"] == 1
    assert "time ran out" in mac["session"]["error"], mac


def old_versions(lab):
    """A 1.7.2 worker is refused before any device starts. A workspace that
    1.7.2 prepared and approved still verifies and runs."""
    lab.create()
    ws = lab.run("@local=codex:SECRET", "@arch=claude:SECRET")
    lab.cow("start", ws["workspace"], "--confirm", ws["confirmation"], fail="@arch: update Sundancer")
    assert not (lab.control / "clients.log").exists()
    assert not lab.call("ci", "pending", env=lab.other)["requests"]
    edit = "from pathlib import Path; Path('src/policy.py').write_text('fifo stable')"
    old = lab.cow("run", "--git", "--mode", "agents", "--on", "@local", "--edit", "src/policy.py",
                  "--", "python3", "-c", edit, binary=lab.legacy)
    assert lab.cow("status", old["workspace"])["confirmation"] == old["confirmation"]
    lab.start(old)
    body = lab.done(old["workspace"])
    assert "session" not in body["workers"][0]
    assert lab.cow("diff", old["workspace"])["state"] == "merged"
    lab.cow("tell", old["workspace"], "@local", "x", fail="not prepared for messages")
    # The old client reads the same history after a downgrade.
    assert lab.cow("status", old["workspace"], binary=lab.legacy)["state"] == "succeeded"


SCENARIOS = dict(mixed=mixed, twins=twins, terminal=terminal, failures=failures)

if __name__ == "__main__":
    if sys.argv[1:2] == ["--master"]:
        master()
        sys.exit()
    parser = argparse.ArgumentParser()
    parser.add_argument("--only", choices=[*SCENARIOS, "old"], action="append")
    parser.add_argument("--legacy-bin", type=Path, help="a 1.7.2 binary for compatibility checks")
    args = parser.parse_args()
    chosen = args.only or [*SCENARIOS, *(["old"] if args.legacy_bin else [])]
    for name in chosen:
        with tempfile.TemporaryDirectory(prefix="sundancer-cow-sessions-") as temp:
            lab = Lab(Path(temp).resolve(), args.legacy_bin)
            with lab.nodes(args.legacy_bin if name == "old" else NATIVE):
                (old_versions if name == "old" else SCENARIOS[name])(lab)
        print(f"PASS  {name}", flush=True)
