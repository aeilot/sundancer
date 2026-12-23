"""Opt-in agent requests, fixed argv and one-turn trusted evidence, over loopback."""

import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

from pipeline import NATIVE, Terminal, client, native, serve


def rejected(fn, **args):
    try:
        fn(**args)
    except RuntimeError:
        return
    raise AssertionError("unexpected grant or access")


def exercise(root):
    fixture = root / "claude"
    fixture.write_text("""#!/usr/bin/env python3
import json, sys
from pathlib import Path
s = sys.stdin.read()
if "Experiment record (JSON):" in s:
    out = Path(__file__).with_name("diagnostic")
    out.write_text(s)
    summary = "With log verified" if "local diagnostic 428" in s else "Without log verified"
    if "Question: check again" in s:
        summary = "Second analysis recorded"
    print(json.dumps({"type":"result","is_error":False,"structured_output":{
        "summary":summary, "findings":["Read report"],"next_steps":["Check inputs"]}}))
    sys.exit(0)
record = json.loads(s.split("Record (JSON): ")[1].split("\\nCurrent user request")[0])
with Path(__file__).with_name("records").open("a") as out:
    print(json.dumps(record), file=out)
reply = {"answer":"Evidence processed"}
if record["mode"] == "plan":
    reply.update(stages=[],request_device="",experiment={"devices":["local"],"requested_count":1,
        "distribution":"each","script":{"summary":"Platform probe","argv":["uname","-s"]}})
print(json.dumps({"type":"result","is_error":False,"structured_output":reply}))
""")
    fixture.chmod(0o700)
    env = dict(
        HOME=str(root),
        PATH=os.environ["PATH"],
        SUNDANCER_CLAUDE_BIN=str(fixture),
        SUNDANCER_CODEX_BIN=str(root / "missing"),
        TERM="xterm-256color",
        SUNDANCER_HOME=str(root / "controller"),
    )
    worker = dict(env, SUNDANCER_HOME=str(root / "worker"))
    with serve(worker) as addr, serve(env):
        ctl = native(env, "node", "id")
        peer = native(worker, "node", "id")
        invite = native(worker, "fleet", "invite", "--for", ctl)
        native(env, "fleet", "join", "--via", addr, "--no-mdns", data=invite + "\n")
        target = {"device": peer, "via": addr}
        request = dict(
            target,
            id="p-0123456789abcdef",
            mission="command",
            argv=["printf", "%s", "literal $HOME && echo more"],
        )
        with client(NATIVE, env) as call:
            rejected(lambda: call("request_grant", **request))
        with client(NATIVE, env, allow_approvals=True) as call:
            rejected(lambda: call("request_grant", **dict(request, device=ctl)))
            assert call("request_grant", **request)["state"] == "pending"
            assert not call("list_approvals", **target)["requests"]
            rejected(lambda: call("request_grant", **dict(request, argv=["uname"])))
            native(
                worker, "approvals", "allow", "--reviewer", ctl, "--controller", ctl, "--mission", "command"
            )
            (pending,) = call("list_approvals", **target)["requests"]
            key = dict(target, id=pending["id"])
            view = call("show_approval", **key)
            assert json.loads(view["offer"]["recipe"]["source"]) == request["argv"]
            assert view["interpreter"].endswith("/printf")
            grant = call("decide_approval", **key, approve=True, confirmation=view["confirmation"])
            assert grant["agent"] == "mcp" and grant["state"] == "approved"
            assert call("request_grant", **request)["state"] == "approved"
            task = dict(target, task="probe", mission="command")
            rejected(lambda: call("start_task", **task, grant=grant["id"], args=["different"]))
            call("start_task", **task, grant=grant["id"])
            deadline = time.monotonic() + 10
            while not call("task_status", **task)["terminal"]:
                assert time.monotonic() < deadline
                time.sleep(0.1)
            assert call("read_result", **task, name="stdout.txt")["content"] == request["argv"][-1]
            second = dict(request, id="p-1123456789abcdef")
            assert call("request_grant", **second)["state"] == "pending"
            assert not call("list_approvals", **target)["requests"]
            owner = json.loads(native(worker, "approvals", "show", second["id"]))
            native(worker, "approvals", "decline", second["id"], "--confirm", owner["confirmation"])
            assert not json.loads(native(worker, "review", "list"))
        print(
            "Opt-in request, grant, immutable literal argv, stdout, quota and local decline passed.",
            flush=True,
        )

        data = root / "readme"
        data.write_text("shared text only")
        native(
            worker,
            "snapshot",
            "create",
            "--name",
            "shared",
            "--file",
            f"README.md={data}",
            "--external",
            f"external={data}",
        )
        share = json.loads(native(worker, "snapshot", "share", "shared", "--peer", ctl))["id"]
        script = root / "probe.sh"
        script.write_text("""printf '{"answer":42}' > "$SUNDANCER_OUTPUT_DIR/preflight.json"\n""")
        targets = []
        for d, identity in [(env, ctl), (worker, peer)]:
            native(
                d,
                "grant",
                "add",
                "--id",
                "pre",
                "--mission",
                "test",
                "--peer",
                ctl,
                "--script",
                str(script),
                "--interpreter",
                "/bin/sh",
                "--output",
                "preflight.json",
                "--arg",
                "probe",
                "--max-runs",
                "1",
                "--timeout",
                "10",
            )
            targets.extend(["--target", identity + ":pre"])
        results = root / "results"
        native(
            env,
            "matrix",
            "run",
            "--mission",
            "test",
            "--id",
            "preflight",
            *targets,
            "--each-target",
            "--param",
            "kind=probe",
            "--max-attempts",
            "1",
            "--expect",
            "preflight.json",
            "--into",
            str(results),
            "--no-mdns",
        )
        ask = ["chat", "ask", "test", "compare", "--agent", "claude", "--mode", "chat"]
        shared = ["--attach-share", f"{peer}:{share}:README.md"]
        outputs = ["--attach-run", "preflight:preflight.json"]
        native(env, *ask, *outputs, *shared)
        records = root / "records"

        def messages():
            return [json.loads(line) for line in records.read_text().splitlines()]

        (first,) = messages()
        a, b, c = first["attachments"]
        assert {a["device"], b["device"]} == {peer, ctl}
        assert a["content"] == b["content"] == '{"answer":42}'
        assert c["share"] == share and c["content"] == data.read_text()
        native(env, *ask)
        assert "attachments" not in messages()[-1]
        with Terminal(env, command=[NATIVE]) as ui:
            ui.send("/chat test\r")
            ui.expect("Ask your master agent")
            ui.send("@claude compare\r")
            ui.expect("preflight.json")
            ui.send("\x1b[F")
            ui.expect("R Send + results")
            ui.send("r")
            ui.expect("Master answered", 20)
            assert len(messages()[-1]["attachments"]) == 2
            ui.send("\x1b[Z")
            ui.expect("Describe or refine your plan")
            ui.send("@claude check uname\r")
            ui.expect("Draft ready", 20)
            assert "attachments" not in messages()[-1]
            ui.send("/plan\r")
            ui.expect("Review experiment")
            ui.send("G")
            ui.expect("S Grant + run")
            ui.send("s")
            ui.expect("Complete", 35)
            ui.send("/report\r")
            ui.expect("1 / 1 verified")
            ui.exit_twice()
        native(worker, "snapshot", "revoke", share)
        next(results.glob("*/preflight.json")).write_text('{"answer":12}')
        count = len(messages())
        for denied in [shared, outputs, ["--attach-share", f"{peer}:{share}:auth.json"]]:
            p = subprocess.run([NATIVE, *ask, *denied], env=env, capture_output=True, timeout=20)
            assert p.returncode and len(messages()) == count
        draft = json.loads(native(env, "chat", "ask", "test", "check uname", "--agent", "claude"))
        assert draft["experiment"]["recipe"]["language"] == "command"
        print(
            "One-turn result and share reads, proactive suggestion, tamper and revoke checks passed.",
            flush=True,
        )
        script.write_text("echo 'local diagnostic 428' >&2\nexit 1\n")
        native(
            env,
            "grant",
            "add",
            "--id",
            "fails",
            "--mission",
            "failed",
            "--peer",
            ctl,
            "--script",
            str(script),
            "--interpreter",
            "/bin/sh",
            "--arg",
            "probe",
            "--max-runs",
            "1",
        )
        p = subprocess.run(
            [
                NATIVE,
                "matrix",
                "run",
                "--id",
                "failure",
                "--mission",
                "failed",
                "--target",
                ctl + ":fails",
                "--param",
                "kind=probe",
                "--expect",
                "result.json",
                "--into",
                str(root / "failure"),
                "--max-attempts",
                "1",
            ],
            env=env,
            capture_output=True,
            timeout=30,
        )
        assert p.returncode, p
        for key in ["y", "l"]:
            with Terminal(env, command=[NATIVE]) as ui:
                ui.send("/watch failure\r")
                ui.expect("failure")
                ui.send("/analyze @claude why did the task fail?\r")
                ui.expect("local diagnostic 428")
                ui.send("\x1b[F")
                ui.expect("L With stderr")
                ui.send(key)
                ui.expect("With log verified" if key == "l" else "Without log verified", 20)
                assert ("local diagnostic 428" in (root / "diagnostic").read_text()) == (key == "l")
                if key == "l":
                    ui.send("/analyze @claude check again\r")
                    ui.expect("Second analysis recorded", 20)
                    second_prompt = (root / "diagnostic").read_text()
                    assert "Question: check again" in second_prompt
                    assert "local diagnostic 428" not in second_prompt
                ui.exit_twice()
        print("Failed local task stderr is only shared with explicit consent.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="sundancer-agent-scope-") as temp:
        exercise(Path(temp))
