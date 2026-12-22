"""Provider boundaries, model precedence and a single-node team. No live provider."""
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile
import time

from pipeline import NATIVE, ROOT, Terminal, native, serve, until

PROVIDERS = ("codex", "claude", "gemini", "opencode")
KEYS = ("OPENAI_API_KEY", "ANTHROPIC_API_KEY", "GEMINI_API_KEY", "OPENCODE_API_KEY", "GOOGLE_API_KEY")


def reply(agent, result):
    if agent in ("codex", "claude"):
        for line in (ROOT / f"crates/cli/tests/fixtures/{agent}-success.jsonl").read_text().splitlines():
            event = json.loads(line)
            if event.get("item", {}).get("type") == "agent_message":
                event["item"]["text"] = json.dumps(result)
            if "structured_output" in event:
                event["structured_output"] = result
            print(json.dumps(event))
    elif agent == "gemini":
        print(json.dumps(dict(type="init", session_id="local-1")))
        print(json.dumps(dict(type="message", role="assistant", content=json.dumps(result), delta=True)))
        print(json.dumps(dict(type="result", status="success",
                              stats=dict(input_tokens=15, output_tokens=3, cached=1, tool_calls=0))))
    else:
        print(json.dumps(dict(type="step_start", sessionID="local-2")))
        print(json.dumps(dict(type="text", part=dict(text=json.dumps(result)))))
        print(json.dumps(dict(type="step_finish", part=dict(reason="stop", tokens=dict(
            input=14, output=3, cache=dict(read=1, write=0))))))


def provider(root, agent, args):
    prompt = sys.stdin.read()
    assert not any(k in os.environ for k in KEYS)
    model = args[args.index("--model") + 1]
    if agent == "codex":
        assert "developer_instructions=" in " ".join(args) and "--ephemeral" in args
        assert "shell_tool" in args and "unified_exec" in args
    if agent == "claude":
        assert "--append-system-prompt" in args and not args[args.index("--tools") + 1]
        assert "--strict-mcp-config" in args and "--no-session-persistence" in args
    if agent == "gemini":
        assert "--skip-trust" in args and not list(Path.cwd().iterdir())
        policy = Path(args[args.index("--admin-policy") + 1])
        assert 'decision = "deny"' in policy.read_text() and "stream-json" in args
    if agent == "opencode":
        assert "--pure" in args and json.loads(os.environ["OPENCODE_PERMISSION"]) == {"*": "deny"}
    assert "distributed agent harness" in prompt + str(args)
    if "Current user request (JSON): " in prompt:
        ctx = json.loads(prompt.split("Record (JSON): ")[1].split("\nCurrent user request")[0])
        question = json.loads(prompt.split("Current user request (JSON): ")[1])
        if question == "Inspect project":
            assert not any(s in prompt for s in ("DUMMY_PRIVATE_MARKER", "OUT_OF_SCOPE"))
            assert str(root) not in prompt, "the master should see project-relative names"
            remaining, data = ctx["reads_remaining"], ctx["workspace"]
            if remaining == 2:
                assert not data
                requested = [".", ".env", "../unshared", "linked.txt"]
            elif remaining == 1:
                assert data[0]["entries"] == ["notes.txt"], data[0]
                assert data[1:] == [{"unavailable": True}] * 3
                requested = ["notes.txt"]
            else:
                assert remaining == 0 and data[-1]["text"] == "project value 42\n"
                requested = []
            result = dict(answer="Project inspected" if not requested else "Reading notes",
                          reads=[dict(path=name, first_line=2) for name in requested])
        elif question == "Restricted project":
            assert "workspace" not in ctx and "reads_remaining" not in ctx
            result = dict(answer="No files shared")
        elif question == "Team":
            ids = {c["agent"]: c["index"] for c in ctx["catalog"]}
            assert set(ids) == set(PROVIDERS)
            stages = [dict(needs=[] if i < 2 else [0, 1], choices=[ids[name]], args=[], expect=[],
                           question="Independent assessment" if i < 2 else "Compare both assessments")
                      for i, name in enumerate(PROVIDERS)]
            result = dict(answer="Two assessments and two reviews.", stages=stages)
        else:
            result = dict(answer=f"{agent} using {model}")
    else:
        assert model == f"fixture/{agent}", (agent, model)
        if agent in ("codex", "claude"):
            assert '"inputs":[]' in prompt
            (root / f"{agent}.ready").touch()
            # A serial scheduler would deadlock on this rendezvous.
            deadline = time.monotonic() + 8
            while len(list(root.glob("*.ready"))) < 2:
                assert time.monotonic() < deadline
                time.sleep(0.02)
        else:
            assert "assessment by codex" in prompt and "assessment by claude" in prompt
        result = dict(summary=f"assessment by {agent}", findings=[], next_steps=[])
    with (root / "calls").open("a") as f:
        f.write(agent + " " + model + "\n")
    reply(agent, result)


def test(root):
    env = dict(HOME=str(root), SUNDANCER_HOME=str(root / "state"), PATH=os.environ["PATH"],
               TERM="xterm-256color", **{k: "fixture-only" for k in KEYS})
    for agent in PROVIDERS:
        script = root / agent
        cmd = [sys.executable, "-B", str(Path(__file__).resolve()), str(root), agent]
        script.write_text('#!/bin/sh\nexec ' + shlex.join(cmd) + ' "$@"\n')
        script.chmod(0o700)
        env[f"SUNDANCER_{agent.upper()}_BIN"] = str(script)

    def run(*args):
        return json.loads(native(env, *args))

    def reject(*args):
        result = subprocess.run([NATIVE, *args], env=env, text=True, capture_output=True, timeout=12)
        assert result.returncode != 0, result.stdout

    def calls():
        return (root / "calls").read_text().splitlines()

    with serve(env):
        for agent in PROVIDERS:
            name = "fixture/" + agent
            assert run("model", agent, name)[0]["model"] == name
            reject("model", agent, "extra flag")
            ask = ["chat", "ask", "standalone", "Hello", "--mode", "chat", "--agent", agent]
            turn = run(*ask)
            assert turn["model"] == name and turn["answer"] == f"{agent} using {name}", turn
            assert run(*ask, "--model", "one/off")["answer"] == f"{agent} using one/off"
            assert run("model", agent)[0]["model"] == name
            if agent != "opencode":
                grant = run("agent", "allow", "--peer", "@local", "--mission", "solo",
                            "--agent", agent, "--calls", "1")
                assert grant["model"] == name
        env["SUNDANCER_GEMINI_MODEL"] = "environment"
        assert run("model", "gemini")[0]["source"] == "environment"
        reject("model", "gemini", "local")
        del env["SUNDANCER_GEMINI_MODEL"]
        print("All four CLI boundaries and explicit, saved and environment model selection passed.")
        with Terminal(env, command=[NATIVE]) as ui:
            ui.send("/chat solo\r")
            ui.expect("Ask your master agent")
            ui.send("/agents allow opencode 1\r")
            ui.expect("Allow a local analyst?")
            ui.expect("fixture/opencode")
            assert len(run("agent", "list")) == 3
            ui.send("y")
            ui.expect("Local analyst enabled")
            ui.send("/agents list\r")
            ui.expect("Local analysts")
            ui.expect("fixture/opencode")
            ui.exit_twice()
        assert len(run("agent", "list")) == 4 and len(calls()) == 8
        turn = run("chat", "ask", "solo", "Team", "--agent", "codex", "--allow-agents")
        assert turn["state"] == "review" and len(turn["plan"]["stages"]) == 4
        approve = ["chat", "approve", "solo", turn["id"]]
        reject(*approve)
        assert not run("pipeline", "list") and len(calls()) == 9
        for agent in PROVIDERS:
            run("model", agent, "changed/model")
        run(*approve, "--allow-agents")

        def done():
            status = run("chat", "history", "solo")["turns"][0]["progress"]
            assert status["state"] not in ("failed", "review", "cancelled"), status
            return status if status["state"] == "succeeded" else None

        progress = until(done, "single-device team", timeout=40)
        assert {s["answer"]["summary"] for s in progress["stages"]} == {
            "assessment by " + a for a in PROVIDERS}
        assert len(calls()) == 13 and all("changed" not in line for line in calls())
        assert all(g["remaining"] == 0 and g["calls"] == 1 for g in run("agent", "list"))
        assert not run("task", "programs", "--mission", "solo")["analysis"]
        assert run(*approve, "--allow-agents")["state"] == "succeeded" and len(calls()) == 13
        assert run("model", "gemini", "default")[0]["source"] == "cli"
        assert run("quota", "show")["requests"]["reported"] == 13
        print("Two parallel independent agents and two linked reviewers consumed exactly four pinned grants.")

        cache = root / ".codex/models_cache.json"
        cache.parent.mkdir(exist_ok=True)
        cache.write_text(json.dumps(dict(models=[
            dict(visibility="list", slug="cached-codex"),
            dict(visibility="list", slug="--invalid"),
            dict(visibility="hide", slug="hidden-codex"),
        ])))
        right, left, down = "\x1b[C", "\x1b[D", "\x1b[B"
        with Terminal(env, command=[NATIVE]) as ui:
            ui.send("/chat menu\r")
            ui.expect("Ask your master agent")
            ui.send("/model\r")
            ui.expect("Master agent")
            ui.expect("→ Models")
            ui.send(down + right)
            ui.expect("cached-codex")
            assert "--invalid" not in ui.screen() and "hidden-codex" not in ui.screen()
            ui.send(left + down + right)
            ui.expect("Default model   ·   claude")
            ui.expect("sonnet")
            # Current, default, previous, sonnet. Enter saves the provider and its model.
            ui.send(down * 3 + "\r")
            ui.expect("Model saved")
            assert run("model", "claude")[0]["model"] == "sonnet"
            assert len(calls()) == 13
            ui.send("Compare @cla" + right)
            ui.expect("@claude:sonnet")
            ui.send(left)
            ui.expect("Compare @cla")
            ui.send(right + down * 4 + "\r")
            ui.expect("Compare @claude:opus")
            ui.send("@all\r\r")
            ui.expect("Ask the master agent?")
            ui.expect("claude / opus")
            ui.send("a")
            ui.expect("claude using opus")
            # The same text can appear in a provisional streaming preview.
            # Switch models only after the controller records the turn.
            ui.expect("Master answered")
            ui.send("@claude\rHello\r")
            ui.expect("Ask the master agent?")
            ui.expect("claude / sonnet")
            ui.send("y")
            ui.expect("claude using sonnet")
            ui.expect("Master answered")
            ui.send("@opencode:demo/id next\r")
            ui.expect("Ask the master agent?")
            ui.expect("opencode / demo/id")
            ui.send("y")
            ui.expect("opencode using demo/id")
            ui.expect("Master answered")
            ui.exit_twice()
        assert calls()[13:] == ["claude opus", "claude sonnet", "opencode demo/id"]
        assert run("model", "opencode")[0]["model"] == "changed/model"
        assert run("model", "claude")[0]["model"] == "sonnet"
        print("Saved models, one-message overrides, @all and the model-specific consent boundary passed.")

        project = root / "sample project"
        project.mkdir()
        (root / "unshared").write_text("OUT_OF_SCOPE")
        (project / ".env").write_text("DUMMY_PRIVATE_MARKER")
        (project / "linked.txt").symlink_to(root / "unshared")
        notes = project / "notes.txt"
        notes.write_text("Heading\nproject value 42\n")
        with Terminal(env, command=[NATIVE]) as ui:
            ui.send(f"/open {project}\r")
            ui.expect("Working directory")
            ui.close_sheet()
            ui.send("/model codex changed/model\r")
            ui.expect("Model saved")
            ui.send("Restricted project\r")
            ui.expect("Workspace files are private")
            ui.send("a")
            ui.expect("No files shared")
            ui.expect("Master answered")
            ui.send("/trust session\r")
            ui.expect("Read only · session")
            ui.send("Inspect project\r")
            ui.expect("Up to 3 calls")
            assert len(calls()) == 17
            ui.send("y")
            ui.expect("Project inspected", 20)
            ui.expect("Master answered")
            ui.expect("notes.txt")
            ui.exit_twice()
        assert len(calls()) == 20 and notes.read_text() == "Heading\nproject value 42\n"
        with Terminal(env, command=[NATIVE]) as ui:
            ui.send(f"/open {project}\r")
            ui.expect("Working directory")
            ui.close_sheet()
            ui.expect("Restricted")
            ui.send("/trust always\r")
            ui.expect("Read only · saved")
            ui.exit_twice()
        with Terminal(env, command=[NATIVE]) as ui:
            ui.send(f"/open {project}\r")
            ui.expect("Working directory")
            ui.close_sheet()
            ui.expect("Read only · saved")
            ui.send("/trust off\r")
            ui.expect("Restricted")
            ui.exit_twice()
        turn = run("chat", "ask", "inspection", "Inspect project", "--agent", "codex",
                   "--workspace", project, "--mode", "chat")
        assert turn["answer"] == "Project inspected" and turn["reads"] == [".", "notes.txt"]
        assert len(set(turn["decisions"])) == 3 and turn["usage"]["output"] == 600, turn
        assert len(calls()) == 23
        print("Workspace consent, two read rounds, per-turn totals, link filtering and revocation passed.")


if __name__ == "__main__":
    if len(sys.argv) > 1:
        provider(Path(sys.argv[1]), sys.argv[2], sys.argv[3:])
    else:
        with tempfile.TemporaryDirectory(prefix="sundancer-backends-") as directory:
            test(Path(directory))
