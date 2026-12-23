"""Exercise session boundaries over PTYs using only local synthetic model events."""
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile

from pipeline import NATIVE, Terminal, native, serve
from recovery import environment
from backends import reply


def respond(root, agent):
    prompt = sys.stdin.read()
    data = json.loads(prompt.split("Record (JSON): ")[1].split("\nCurrent user request")[0])
    question = json.loads(prompt.split("Current user request (JSON): ")[1])
    args = sys.argv[3:]
    levels = [arg.split('=')[1].strip('"') for arg in args if arg.startswith("model_reasoning_effort=")]
    with (root / "calls").open("a") as log:
        log.write(json.dumps([question, [t["question"] for t in data["recent_conversation"]], levels]) + "\n")
    if agent == "claude":
        print(json.dumps(dict(type="result", is_error=True, result="Failed to authenticate: PRIVATE_TEXT\x1b[2J")))
        return
    reply(agent, dict(answer="Received " + question))


def exercise(root):
    env = environment(root, "home")
    for agent in ("codex", "claude"):
        exe = root / agent
        args = [sys.executable, "-B", str(Path(__file__).resolve()), str(root), agent]
        exe.write_text('#!/bin/sh\nexec ' + shlex.join(args) + ' "$@"\n')
        exe.chmod(0o700)
        env[f"SUNDANCER_{agent.upper()}_BIN"] = str(exe)

    def get(*args):
        return json.loads(native(env, *args))

    def rejected(*args):
        proc = subprocess.run([NATIVE, *args], env=env, text=True, capture_output=True, timeout=12)
        assert proc.returncode, args
        return proc.stderr

    def calls():
        return [json.loads(line) for line in (root / "calls").read_text().splitlines()]

    def send(ui, text, key="y", effort="CLI default"):
        ui.send(text + "\r")
        ui.expect("Ask the master agent?")
        ui.expect("Reasoning effort")
        ui.expect(effort)
        ui.send(key)
        ui.expect("Received " + text)
        ui.expect("Master answered")

    first, second = root / "a/sample", root / "b/sample"
    for path in [first, second]:
        (path / "tests").mkdir(parents=True)
        (path / "tests/test.sh").write_text("exit 0\n")
        get("init", "--project", path)
    os.chdir(first)
    with serve(env):
        assert not get("chat", "list")
        assert "cannot be used" in rejected("resume", "abc", "--last")
        with Terminal(env, command=[NATIVE]) as a, Terminal(env, command=[NATIVE]) as b:
            for ui in (a, b):
                ui.expect("What would you like to run?")
                ui.send("/model codex default\r")
                ui.expect("Model saved")
            send(a, "Alpha", "a")
            one = get("project", "status")["chat"]
            assert one.startswith("chat-")
            send(b, "Beta", "o")
            b.send("Review again\r")
            b.expect("Ask the master agent?")
            b.close_sheet()
            two = get("project", "status")["chat"]
            assert one != two and "Alpha" not in b.screen()
            # A saved effort change in another process must invalidate auto-send.
            assert get("effort", "codex", "high")[0]["effort"] == "high"
            send(a, "Again", "a", "high")
            assert get("project", "status")["chat"] == one
            a.send("/new\r")
            a.expect("What would you like to run?")
            a.expect("New conversation")
            a.settle()
            assert "Alpha" not in a.screen() and "Again" not in a.screen(), a.screen()
            send(a, "Gamma", effort="high")
            third = get("project", "status")["chat"]
            assert third not in (one, two)
            a.send(f"/open {second}\r")
            a.expect("Working directory")
            a.close_sheet()
            a.expect("What would you like to run?")
            assert "Gamma" not in a.screen()
            send(a, "Other", effort="high")
            assert get("project", "status", second)["chat"] != third
            a.exit_twice()
            b.exit_twice()
        assert calls() == [
            ["Alpha", [], []], ["Beta", [], []], ["Again", ["Alpha"], ["high"]],
            ["Gamma", [], ["high"]], ["Other", [], ["high"]],
        ], calls()
        with Terminal(env, command=[NATIVE]) as ui:
            ui.expect("What would you like to run?")
            assert "Other" not in ui.screen() and "Gamma" not in ui.screen()
            ui.send("Unsent\r")
            ui.expect("Ask the master agent?")
            ui.close_sheet()
            ui.send("/new\r")
            ui.expect("What would you like to run?")
            ui.exit_twice()
        assert len(get("chat", "list")) == 4
        for option, answer in [("--last", "Gamma"), (one, "Alpha")]:
            with Terminal(env, command=[NATIVE, "resume", option]) as ui:
                ui.expect("Received " + answer)
                assert "Other" not in ui.screen()
                ui.exit_twice()
        with Terminal(env, command=[NATIVE, "resume"]) as ui:
            ui.expect("Mission chats")
            assert "Gamma" not in ui.screen() and "Alpha" not in ui.screen()
            ui.close_sheet()
            ui.exit_twice()
        os.chdir(second)
        with Terminal(env, command=[NATIVE, "resume", "--last"]) as ui:
            ui.expect("Received Other")
            assert "Gamma" not in ui.screen()
            ui.exit_twice()
        assert len(calls()) == 5 and not get("pipeline", "list")
        assert not json.loads(native(environment(root, "peer"), "chat", "list"))
        ask = ["chat", "ask", "named", "Idempotent", "--agent", "codex", "--mode", "chat",
               "--request", "once"]
        assert get(*ask, "--effort", "low")["effort"] == "low"
        assert get(*ask, "--effort", "low")["answer"] == "Received Idempotent"
        assert "request key" in rejected(*ask, "--effort", "high")
        assert get("effort", "codex")[0]["effort"] == "high"
        assert get("effort", "codex", "default")[0]["effort"] == "default"
        rejected("chat", "ask", "named", "Unknown", "--agent", "gemini", "--effort", "high")
        rejected("chat", "ask", "named", "Invalid", "--agent", "codex", "--effort", "high --bad")
        assert len(calls()) == 6 and calls()[-1][2] == ["low"]
        msg = rejected("chat", "ask", "signin", "Login", "--agent", "claude")
        assert "claude auth status" in msg and "PRIVATE_TEXT" not in msg and "skipped none" not in msg, msg
        failed, = get("chat", "history", "signin")["turns"]
        assert failed["state"] == "failed" and "claude auth status" in failed["answer"]
        assert failed["decision"] in msg and "PRIVATE_TEXT" not in json.dumps(failed)
        assert len(calls()) == 7
    print("Fresh starts, concurrent terminals, workspace resume, scope, effort, replay and redaction passed.")


if __name__ == "__main__":
    if len(sys.argv) > 1:
        respond(Path(sys.argv[1]), sys.argv[2])
    else:
        cwd = Path.cwd()
        with tempfile.TemporaryDirectory(prefix="session-") as tmp:
            try:
                exercise(Path(tmp))
            finally:
                os.chdir(cwd)
