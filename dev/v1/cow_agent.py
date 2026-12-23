"""Check the workspace opt-in, tool scope, real MCP session and terminal reviews."""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from pipeline import NATIVE, Terminal, client, serve, until
from recovery import environment

AGENT = """#!/usr/bin/env python3
from pathlib import Path
import os
import sys

client = Path(sys.argv[0]).name
args = {"codex": ["exec", "--skip-git-repo-check", "--sandbox", "workspace-write", "-"],
        "claude": ["-p", "--permission-mode", "acceptEdits", "--settings",
                   '{"permissions":{"allow":["Bash(/bin/sh -eu tests/check.sh)"]}}']}
assert sys.argv[1:] == args[client]
assert os.environ["SUNDANCER_COW_MODE"] == "agents"
assert Path(".git").is_file()
assert not Path("sundancer-cow.json").exists()
task = sys.stdin.buffer.read().decode("utf-8")
assert task.startswith("You are @local ") and "tests/text" in task
assert task.endswith("请分别在副本里测试并修复。\\n"*100)
Path("tests/text").write_text("agent-" + client)
"""


@contextmanager
def rejected():
    try:
        yield
    except RuntimeError:
        pass
    else:
        raise AssertionError("unexpected agent authority")


def exercise(root):
    env = environment(root, "agent")
    # These fixtures are the only clients on the worker's PATH. Never call a provider.
    clients = root / "clients"
    clients.mkdir()
    env["PATH"] = os.pathsep.join([str(clients), "/usr/bin", "/bin"])
    for client_name in ("codex", "claude"):
        tool = clients / client_name
        tool.write_text(AGENT)
        tool.chmod(0o700)
        assert shutil.which(client_name, path=env["PATH"]) == str(tool)
    project = root / "project"
    tests = project / "tests"
    tests.mkdir(parents=True)
    source = tests / "text"
    source.write_text("base")
    (tests / "check.sh").write_text('test "$(cat tests/text)" = edited\n')

    def call(*args):
        return json.loads(subprocess.check_output([NATIVE, *args], env=env, cwd=project, text=True))

    call("init", "--file", "tests")
    cmd = dict(edit=["tests/text"], on=["@local"],
               argv=["python3", "-c", 'from pathlib import Path;Path("tests/text").write_text("half")'])
    with serve(env):
        for read_only in [False, True]:
            with client(NATIVE, env, read_only=read_only) as request, rejected():
                request("cow_preview", **cmd)
        with client(NATIVE, env, cow_project=project) as request:
            with rejected():
                request("cow_preview", **cmd, use_delegation=True)
            with rejected():
                request("cow_preview", **cmd, mode="agents")
            with rejected():
                request("cow_preview", **cmd, project=str(root))
            with rejected():
                request("cow_preview", **dict(cmd, on=["@missing"]))
            with rejected():
                request("cow_preview", **dict(cmd, edit=[".env"]))
            preview = request("cow_preview", **cmd, git=True)
            ws = preview["workspace"]
            with rejected():
                request("cow_resume", id=ws)
            with rejected():
                request("cow_start", id=ws, confirmation="0"*64)

            def submit(review):
                key = review["workspace"]
                start = request("cow_start", id=key, confirmation=review["confirmation"])
                until(lambda: request("cow_status", id=key).get("terminal"), "MCP workspace")
                assert request("cow_resume", id=key)["pipeline"] == start["pipeline"]

            submit(preview)
            diff = request("cow_diff", id=ws)
            assert diff["state"] == "merged" and "+half" in diff["diff"], diff
            next_round = request("cow_refine", id=ws, on=["@local"], argv=["python3", "-c",
                'from pathlib import Path;p=Path("tests/text");assert p.read_text()=="half";p.write_text("edited")'])
            assert source.read_text() == "base" and next_round["previous"] == ws
            assert next_round["git_workspace"]["base"] != preview["git_workspace"]["base"]
            submit(next_round)
            ws = next_round["workspace"]
            diff = request("cow_diff", id=ws)
            assert "-base" in diff["diff"] and "+edited" in diff["diff"] and "half" not in diff["diff"]
            submit(request("cow_test", id=ws, on=["@local"]))
            stamp = call("cow", "apply", ws)["confirmation"]
            with rejected():
                request("cow_apply", id=ws, confirmation=stamp)
            with rejected():
                request("cow_resolve", id=ws, path="tests/text", file=str(source))
            cfg = project / "sundancer.json"
            config = cfg.read_bytes()
            cfg.write_text(json.dumps(dict(json.loads(config), timeout_secs=1)))
            with rejected():
                request("cow_status", id=ws)
            cfg.write_bytes(config)
        assert source.read_text() == "base"
        # Long agent instructions remain in the reviewed spec, never in an argv flag.
        with client(NATIVE, env, cow_project=project, allow_agents=True) as request:
            goal = "请分别在副本里测试并修复。\n" * 100
            for client_name in ("codex", "claude"):
                ai = request("cow_preview", edit=cmd["edit"], on=["@local"], mode="agents",
                             agent=client_name, goal=goal, git=True)
                assert ai["goal"] == goal and ai["agent_warning"]
                argv = ai["targets"][0]["argv"]
                assert goal not in argv and client_name in argv
                submit(ai)
                patch = request("cow_diff", id=ai["workspace"])
                assert "+agent-" + client_name in patch["diff"]
                assert source.read_text() == "base"
        with client(NATIVE, env, cow_project=project) as request, rejected():
            request("cow_start", id=ai["workspace"], confirmation="0"*64)
        # The operator may review the agent's diff from the project terminal.
        previous = Path.cwd()
        os.chdir(project)
        try:
            with Terminal(env, command=[NATIVE]) as ui:
                ui.send("/cow\r")
                ui.expect("/cow run")
                ui.close_sheet()
                ui.send("/cow run --on @local --edit tests/text -- true\r")
                ui.expect("Share these inputs", 20)
                ui.expect("No OS sandbox")
                ui.send("y")
                ui.expect("pipeline   ci-", 20)
                ui.close_sheet()
                ui.send(f"/cow apply {ws}\r")
                ui.expect("Apply this tested diff", 20)
                ui.expect("+edited")
                ui.send("y")
                ui.expect("Changes applied.", 20)
                assert source.read_text() == "edited"
                ui.close_sheet()
                ui.exit_twice()
        finally:
            os.chdir(previous)
        assert call("cow", "status", ws)["applied"] == stamp
        print("Scoped MCP edit, test and operator-only terminal write-back passed.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="sundancer-cow-agent-") as temp:
        exercise(Path(temp))
