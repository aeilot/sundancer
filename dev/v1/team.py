"""One reviewed goal, parallel local or paired analysts, one local conclusion."""
import json
import os
from pathlib import Path
import shlex
import signal
import subprocess
import sys
import tempfile

from pipeline import NATIVE, ROOT, Terminal, native, serve, until

FIXTURES = ROOT / "crates/cli/tests/fixtures"
GOAL = "@codex @claude @all Compare two approaches for private Atlas."
FINAL = "Combine both independent perspectives."
RESULT = "Use the simpler design and measure."


def provider(root, name):
    prompt = sys.stdin.read()
    if "Current user request (JSON): " in prompt:
        assert name == "codex"
        ctx = json.loads(prompt.split("Record (JSON): ")[1].split("\nCurrent user request")[0])
        question = json.loads(prompt.split("Current user request (JSON): ")[1])
        with (root / "plans").open("a") as calls:
            calls.write(question + "\n")
        if ctx["mode"] == "chat":
            if question == "What did the team decide?":
                assert ctx["recent_pipelines"][0]["stages"][-1]["answer"] == RESULT
            output = dict(answer="Following the team.", stages=[])
        else:
            assert ctx["mode"] == "team" and "workspace" not in ctx
            assert all("agent" in row and "grant" not in row for row in ctx["catalog"])
            team = ctx["team"]
            assert ctx["catalog"][team["local_lead"]]["device"] == "local"
            remote = team["shared_brief"]
            if not remote:
                assert all(row["device"] == "local" for row in ctx["catalog"])
                assert [row["name"] for row in ctx["devices"]] == ["local"]
            assignments = [dict(choice=i, question="Assess " + ctx["catalog"][i]["agent"])
                           for i in team["analysts"]]
            assert len(assignments) == 2
            if "invalid" in question:
                assignments[-1]["choice"] = assignments[0]["choice"]
            draft = dict(brief="Set comparison criteria." if remote else "",
                         assignments=assignments, synthesis=FINAL)
            output = dict(answer="Two analysts and one conclusion.", team=draft)
            if "inject" in question:
                output["request_device"] = "local"
            if "clarify" in question:
                output = dict(answer="Which constraints?", team=None)
    else:
        assert "private Atlas" not in prompt and str(root) not in prompt
        question = prompt.split("Question: ")[1].split("\n\nExperiment record")[0]
        data = json.loads(prompt.split("Experiment record (JSON):\n")[1])
        inputs = data["inputs"]
        run = data["pipeline"]
        with (root / "delegated").open("a") as calls:
            calls.write(f"{name} {question}\n")
        if question == "Set comparison criteria.":
            assert not inputs and name == "codex"
            summary = "Cost and maintenance."
        elif question == FINAL:
            assert name == "codex"
            assert {e["stage"] for e in inputs} == {"analyst-1", "analyst-2"}
            assert {e["answer"]["summary"] for e in inputs} == {"codex view", "claude view"}
            summary = RESULT
        else:
            assert question == "Assess " + name
            if inputs:
                assert len(inputs) == 1 and inputs[0]["answer"]["summary"] == "Cost and maintenance."
            # Hold this branch until the other starts. Sequential execution must fail.
            (root / f"{run}.{name}").touch()
            other = "codex" if name == "claude" else "claude"
            until(lambda: (root / f"{run}.{other}").exists(), "parallel analysts", timeout=10)
            until(lambda: not (root / "hold").exists(), "controller interruption", timeout=30)
            summary = name + " view"
        output = dict(summary=summary, findings=["Known evidence."], next_steps=["Measure overhead."])
    for line in (FIXTURES / f"{name}-success.jsonl").read_text().splitlines():
        msg = json.loads(line)
        if msg.get("item", {}).get("type") == "agent_message":
            msg["item"]["text"] = json.dumps(output)
        if "structured_output" in msg:
            msg["structured_output"] = output
        print(json.dumps(msg))


def exercise(root):
    def fixture(name):
        path = root / name
        args = [sys.executable, "-B", str(Path(__file__).resolve()), name, str(root)]
        path.write_text("#!/bin/sh\nexec " + shlex.join(args) + "\n")
        path.chmod(0o700)
        return str(path)

    env = dict(HOME=str(root), PATH=os.environ["PATH"], TERM="xterm-256color",
               SUNDANCER_HOME=str(root / "local"), SUNDANCER_CODEX_BIN=fixture("codex"),
               SUNDANCER_CLAUDE_BIN=fixture("claude"))
    peer = dict(env, SUNDANCER_HOME=str(root / "peer"))

    def get(*args):
        return json.loads(native(env, *args))

    def denied(*args):
        result = subprocess.run([NATIVE, *args], env=env, capture_output=True, timeout=20)
        assert result.returncode, (args, result.stdout)

    def allow(host, mission, agent, count):
        native(host, "agent", "allow", "--peer", local, "--mission", mission,
               "--agent", agent, "--calls", str(count))

    def ask(question, mission="team", key="key"):
        return ["chat", "ask", mission, question, "--agent", "codex",
                "--mode", "team", "--request", key, "--allow-agents"]

    def history(mission):
        return get("chat", "history", mission)["turns"]

    def done(mission):
        turn = history(mission)[-1]
        return turn if "conclusion" in turn else None

    def count():
        return len((root / "delegated").read_text().splitlines())

    with serve(peer) as address, serve(env):
        local = native(env, "node", "id")
        remote = native(peer, "node", "id")
        invite = native(peer, "fleet", "invite", "--for", local)
        native(env, "fleet", "join", "--via", address, "--no-mdns", data=invite + "\n")
        allow(env, "short", "codex", 2)
        allow(peer, "short", "claude", 1)
        denied(*ask(GOAL, "short"))
        denied(*ask(GOAL)[:-1])
        denied(*ask(GOAL, key="trust"), "--workspace", str(root))
        assert not (root / "plans").exists()
        allow(env, "team", "codex", 3)
        allow(peer, "team", "claude", 1)
        for goal in ("invalid", "inject"):
            denied(*ask(GOAL + goal, key=goal))
        assert get(*ask(GOAL + "clarify", key="clarify"))["state"] == "answered"
        saved = get(*ask(GOAL))
        assert saved == get(*ask(GOAL)) and not (root / "delegated").exists()
        assert len((root / "plans").read_text().splitlines()) == 4
        assert saved["state"] == "review" and saved["plan"]["parallelism"] == 2
        stages = saved["plan"]["stages"]
        assert [s["id"] for s in stages] == ["brief", "analyst-1", "analyst-2", "synthesis"]
        assert all(s["needs"] == ["brief"] for s in stages[1:3])
        assert all(s["targets"][0]["device"] == local for s in [stages[0], stages[-1]])
        assert {s["targets"][0]["device"] for s in stages[1:3]} == {local, remote}
        approve = ["chat", "approve", "team", saved["id"]]
        denied(*approve)
        assert not (root / "delegated").exists()
        get(*approve, "--allow-agents")
        turn = until(lambda: done("team"), "team conclusion", timeout=35)
        assert turn["conclusion"]["summary"] == RESULT and count() == 4
        assert get(*approve, "--allow-agents")["state"] == "succeeded" and count() == 4
        assert get("chat", "ask", "team", "What did the team decide?", "--agent", "codex",
                   "--mode", "chat")["answer"] == "Following the team."
        print("Team preflight, invalid proposals, paired parallelism, synthesis and replay passed.")

        allow(env, "desk", "codex", 2)
        allow(env, "desk", "claude", 1)
        with Terminal(env, command=[NATIVE]) as ui:
            ui.send("/chat desk\r")
            ui.expect("Ask your master agent")
            ui.send("/team 让@codex、@claude一起比较两种方案\r")
            ui.expect("One planning call")
            ui.send("y")
            ui.expect("Draft ready", 25)
            ui.expect("analyst-1")
            ui.send("/plan\r")
            ui.expect("3 agent calls")
            assert count() == 4
            ui.send("\x1b[F")
            ui.expect("Y Start")
            ui.send("y")
            ui.expect("Plan accepted")
            ui.expect("Team conclusion", 35)
            ui.expect(RESULT)
            ui.expect("Measure overhead.")
            ui.exit_twice()
        assert done("desk")["conclusion"]["summary"] == RESULT and count() == 7
        print("Terminal review and local-only team conclusion passed.")

        allow(env, "held", "codex", 2)
        allow(env, "held", "claude", 1)
        proposal = get(*ask("@codex @claude Compare approaches", "held"))
        key = proposal["id"]
        gate = root / "hold"
        gate.touch()
        try:
            launched = get("chat", "approve", "held", key, "--allow-agents")
            until(lambda: all((root / f"{key}.{agent}").exists() for agent in ("codex", "claude")),
                  "both delegated branches", timeout=20)
            job = get("job", "--json", "status", launched["job"])
            assert job["state"] == "running" and job["id"].startswith("pipeline-")
            assert get("pipeline", "status", key)["job"] == job["id"]
            os.kill(job["pid"], signal.SIGKILL)
            assert get("job", "--json", "wait", job["id"])["state"] == "failed"
            for action in ("status", "run"):
                receipts = get("recovery", action)["controllers"]
                receipt = next(r for r in receipts if r["id"] == key)
                assert receipt["state"] == "agent_review" and receipt["restarts"] == 0, receipt
            denied("pipeline", "resume", key)
            assert done("held") is None and count() == 9
        finally:
            gate.unlink()
        get("pipeline", "resume", key, "--allow-agents")
        turn = until(lambda: done("held"), "explicitly resumed team", timeout=35)
        assert turn["conclusion"]["summary"] == RESULT and count() == 10
        print("Interrupted team needed explicit approval. Both analysts were reused without replay.")


if __name__ == "__main__":
    if sys.argv[1:2] in (["codex"], ["claude"]):
        provider(Path(sys.argv[2]), sys.argv[1])
    else:
        with tempfile.TemporaryDirectory() as folder:
            exercise(Path(folder))
