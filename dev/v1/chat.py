"""One conversation, two workers, two provider fixtures and a terminal restart."""
import argparse
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile

from pipeline import NATIVE, ROOT, Terminal, native, serve, until

FIXTURES = ROOT / "crates/cli/tests/fixtures"
GOAL = "Run cpu 1 on @local and @studio for Project Atlas. Compare both."
FOLLOW_UP = "Which worker was faster?"


def provider():
    root = Path(sys.argv[2])
    prompt = sys.stdin.read()
    if sys.argv[1] == "analyst":
        (root / "analyst.prompt").write_text(prompt)
        assert "Project Atlas" not in prompt and "throughput" in prompt
        for line in (FIXTURES / "claude-success.jsonl").read_text().splitlines():
            msg = json.loads(line)
            if "structured_output" in msg:
                msg["structured_output"]["summary"] = "Both measurements received."
            print(json.dumps(msg))
        return

    with (root / "master.calls").open("a") as calls:
        calls.write("turn\n")
    ctx = json.loads(prompt.split("Record (JSON): ")[1].split("\nCurrent user request")[0])
    goal = json.loads(prompt.split("Current user request (JSON): ")[1])
    assert str(root) not in prompt and "sd1." not in prompt
    scripts = [v["index"] for v in ctx["catalog"] if "script" in v]
    agents = [v["index"] for v in ctx["catalog"] if "agent" in v]
    steps = [dict(needs=[], choices=[i], args=["1"], expect=["benchmark.json"], question="") for i in scripts]
    if goal == GOAL:
        assert len(steps) == 2 and len(agents) == 1
        steps.append(dict(needs=[0, 1], choices=agents, args=[], expect=[],
                          question="Compare both verified measurements."))
        answer = "Two CPU tasks and one analyst."
    elif goal == FOLLOW_UP:
        assert ctx["recent_conversation"][-1]["question"] == GOAL
        assert all(d["recent_attempts"] for d in ctx["devices"])
        assert all(d["recent_attempts"][0]["state"] == "succeeded" for d in ctx["devices"])
        result = ctx["recent_pipelines"][0]
        assert result["state"] == "succeeded" and len(result["stages"]) == 3
        a, b, analysis = result["stages"]
        assert a["benchmark"]["throughput"] > 0 and b["benchmark"]["throughput"] > 0
        assert analysis["answer"] == "Both measurements received."
        assert a["benchmark"]["unit"] == b["benchmark"]["unit"] == "MiB/s"
        assert a["benchmark"]["input"] == b["benchmark"]["input"]
        assert {a["device"], b["device"]} == {"local", "studio"}
        faster, slower = sorted((a, b), key=lambda row: -row["benchmark"]["throughput"])
        gain = faster["benchmark"]["throughput"] / slower["benchmark"]["throughput"] - 1
        comparison = (f"@{faster['device']} was {gain:.1%} faster." if gain >= 0.0005
                      else "The workers were within 0.05% of each other.")
        answer = f"Both checks passed. {comparison} Repeat the test before drawing a conclusion."
        steps = []
    elif goal == "Other mission":
        assert not ctx["recent_pipelines"] and not ctx["recent_conversation"]
        assert "Project Atlas" not in prompt and not steps and not agents
        assert not ctx["recent_matrices"] and not any(d["recent_attempts"] for d in ctx["devices"])
        answer = "No previous work."
    elif goal == "Invalid command":
        steps[0]["command"] = "/bin/sh"
        answer = "Reject this."
    elif goal == "Unknown grant":
        steps[0]["choices"] = [9999]
        answer = "Reject this."
    elif goal == "Wrong arguments":
        steps[0]["args"] = ["1000"]
        answer = "Reject this."
    else:
        assert goal == "Plan only" and not agents
        answer = "Proposed, not running."
    for line in (FIXTURES / "codex-success.jsonl").read_text().splitlines():
        msg = json.loads(line)
        if msg.get("item", {}).get("type") == "agent_message":
            msg["item"]["text"] = json.dumps(dict(answer=answer, stages=steps))
        print(json.dumps(msg))


def exercise(root, capture=None):
    def fixture(name):
        runner = root / name
        args = [sys.executable, "-B", str(Path(__file__).resolve()), name, str(root)]
        runner.write_text("#!/bin/sh\nexec " + shlex.join(args) + "\n")
        runner.chmod(0o700)
        return str(runner)

    env = dict(HOME=str(root), PATH=os.environ["PATH"], TERM="xterm-256color",
               SUNDANCER_HOME=str(root / "controller"), SUNDANCER_CODEX_BIN=fixture("master"),
               SUNDANCER_CLAUDE_BIN=str(root / "no-claude"))
    if capture:
        env["COLORTERM"] = "truecolor"
    peer = dict(env, SUNDANCER_HOME=str(root / "peer"), SUNDANCER_CLAUDE_BIN=fixture("analyst"))

    def get(*args):
        return json.loads(native(env, *args))

    def denied(*args):
        result = subprocess.run([NATIVE, *args], env=env, capture_output=True, timeout=25)
        assert result.returncode, (args, result.stdout)

    def history():
        return get("chat", "history", "bench")["turns"]

    def calls():
        return (root / "master.calls").read_text().count("turn")

    def ask(mission, goal, key):
        return ["chat", "ask", mission, goal, "--agent", "codex", "--request", key]

    with serve(peer) as address, serve(env):
        ctl = native(env, "node", "id")
        worker = native(peer, "node", "id")
        invite = native(peer, "fleet", "invite", "--for", ctl)
        native(env, "fleet", "join", "--via", address, "--no-mdns", data=invite + "\n")
        for host in (env, peer):
            native(host, "grant", "add", "--mission", "bench", "--id", "cpu",
                   "--script", str(ROOT / "examples/throughput.sh"), "--interpreter", "/bin/sh",
                   "--arg", "1..2", "--peer", ctl, "--max-runs", "4", "--output", "benchmark.json")
        native(peer, "agent", "allow", "--peer", ctl, "--mission", "bench", "--agent", "claude", "--calls", "1")
        offers = get("task", "--device", worker, "programs", "--mission", "bench")["analysis"]
        assert len(offers) == 1 and offers[0]["remaining"] == 1
        with Terminal(env, command=[NATIVE]) as ui:
            ui.send(f"/name @{worker[:8]} studio\r")
            ui.expect("Device name updated.")
            ui.send("/chat bench\r")
            ui.expect("Ask your master agent")
            ui.send("\x1b[Z")
            ui.expect("Describe or refine your plan")
            ui.send(GOAL + "\r")
            ui.expect("Ask the master agent?")
            assert not (root / "master.calls").exists()
            ui.send("y")
            ui.expect("Draft ready", 25)
            ui.expect("Awaiting approval")
            assert "Review master plan" not in ui.screen()
            ui.send("/plan\r")
            ui.expect("Review master plan", 25)
            ui.expect("2 task attempts and 1 agent call")
            assert not get("pipeline", "list") and calls() == 1
            ui.close_sheet()
            ui.expect("Awaiting approval")
            ui.exit_twice()
        turn, = history()
        key = turn["id"]
        assert turn["state"] == "review"
        summary, = get("chat", "list")
        assert summary["mission"] == "bench" and summary["turns"] == summary["pending"] == 1
        assert "Project Atlas" not in json.dumps(summary)
        denied("chat", "approve", "bench", key)
        denied("chat", "approve", "other", key, "--allow-agents")
        assert not get("pipeline", "list") and not (root / "analyst.prompt").exists()
        with Terminal(env, command=[NATIVE]) as ui:
            ui.send("/chats\r")
            ui.expect("Mission chats")
            ui.expect("1 to review")
            assert "Project Atlas" not in ui.screen()
            ui.send("\r")
            ui.expect("Two CPU tasks and one analyst.")
            ui.send("/plan\r")
            ui.expect("Review master plan")
            ui.send("\x1b[F")
            ui.expect("Y Start")
            ui.send("y")
            ui.expect("Plan accepted")
            ui.exit_twice()
        progress = until(lambda: history()[0]["progress"] if history()[0].get("progress", {}).get("state")
                         == "succeeded" else None, "master pipeline", timeout=45)
        assert {s["device"] for s in progress["stages"]} == {worker, ctl}
        assert progress["stages"][2]["answer"]["summary"] == "Both measurements received."
        assert get("chat", "approve", "bench", key, "--allow-agents")["state"] == "succeeded"
        assert calls() == 1
        denied("chat", "decline", "bench", key)
        print("Reviewed once, resumed twice, two real CPU receipts and one scoped remote analysis.")
        with Terminal(env, command=[NATIVE]) as ui:
            ui.send("/chat bench\r")
            ui.expect("Both measurements received.")
            ui.send(FOLLOW_UP + "\r")
            ui.expect("Ask the master agent?")
            ui.send("y")
            ui.expect("Both checks passed.", 25)
            # The streaming preview can contain the entire reply before the
            # final turn is committed. /chat off requires an idle agent.
            ui.expect("Master answered", 25)
            if capture:
                ui.settle()
                assert str(root) not in ui.screen()
                ui.capture(capture)
            ui.send("/chat off\r")
            ui.expect("Mission chat closed")
            ui.exit_twice()
        assert calls() == 2
        usage = get("quota", "show")
        assert usage["requests"]["attempts"] == usage["requests"]["reported"] == 3
        assert usage["requests"]["unresolved"] == get("chat", "list")[0]["pending"] == 0
        assert not get(*ask("other", "Other mission", "x"))["plan"]
        assert [c["mission"] for c in get("chat", "list")] == ["other", "bench"]
        plan = get(*ask("bench", "Plan only", "same"))
        assert plan == get(*ask("bench", "Plan only", "same"))
        assert calls() == 4
        denied(*ask("bench", FOLLOW_UP, "same"))
        assert calls() == 4
        assert get("chat", "decline", "bench", plan["id"])["state"] == "declined"
        denied("chat", "approve", "bench", plan["id"])
        for n, bad in enumerate(["Invalid command", "Unknown grant", "Wrong arguments"]):
            denied(*ask("bench", bad, f"bad{n}"))
            assert history()[-1]["state"] == "failed"
        assert len(get("pipeline", "list")) == 1 and calls() == 7
        print("Follow-up context, mission separation, request replay, rejection and malformed plans passed.")

        # A different launch can spend a grant after a proposal was saved.
        # Approval must remain pending if a fresh preflight can prove a gap.
        pending = get(*ask("bench", "Plan only", "before-other-run"))
        assert pending["state"] == "review"
        other = dict(id="other-run", mission="bench", stages=[
            dict(id=f"task{i}", targets=[dict(device="@local", grant="cpu")],
                 args=["1"], expect=["benchmark.json"]) for i in range(3)])
        native(env, "pipeline", "start", "-", data=json.dumps(other))
        until(lambda: get("pipeline", "status", "other-run")["state"] == "succeeded",
              "consume local allowance", timeout=30)
        denied("chat", "approve", "bench", pending["id"])
        assert history()[-1]["state"] == "review"
        assert len(get("pipeline", "list")) == 2
        with Terminal(env, command=[NATIVE]) as ui:
            ui.send("/chat bench\r")
            ui.expect("Awaiting approval")
            ui.send("/plan\r")
            ui.expect("Insufficient grant budget")
            ui.send("\x1b[Fy")
            ui.settle()
            assert history()[-1]["state"] == "review"
            ui.close_sheet()
            ui.exit_twice()
        assert calls() == 8
        print("CLI and terminal leave a blocked proposal pending after an external grant spend.")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run with Python assertions enabled")
    if sys.argv[1:2] in (["master"], ["analyst"]):
        provider()
    else:
        parser = argparse.ArgumentParser(description=__doc__)
        parser.add_argument("--capture", type=Path, help="Save the final terminal view as an SVG")
        args = parser.parse_args()
        with tempfile.TemporaryDirectory() as directory:
            exercise(Path(directory), args.capture)
