"""Exercise the real CLI adapters over pipes. No API or subscription calls."""
import json
import os
from pathlib import Path
import shlex
import sys
import tempfile
import time

from pipeline import NATIVE, ROOT, Terminal, native, serve

FIXTURES = ROOT / "crates/cli/tests/fixtures"


def provider(agent, root):
    def emit(msg):
        print(json.dumps(msg), flush=True)

    def wait_for(gate):
        for _ in range(400):
            if (root / gate).exists():
                return
            time.sleep(0.05)
        raise RuntimeError("no signal to release fixture")

    def event(action, **kwargs):
        emit(dict(type="stream_event", event=dict(type="content_block_" + action, index=1, **kwargs)))

    if agent == "claude":
        assert sys.argv[sys.argv.index("--effort") + 1] == "high"
    else:
        assert 'model_reasoning_effort="high"' in sys.argv
        assert 'model_reasoning_summary="auto"' in sys.argv
        assert 'show_raw_agent_reasoning=false' in sys.argv
    prompt = sys.stdin.read()
    record = json.loads(prompt.split("Record (JSON): ")[1].split("\nCurrent user request")[0])
    name, = [d["name"] for d in record["devices"] if d["online"]]
    decision = dict(answer="Live answer. Final text.", request_device=name, stages=[])
    if agent == "claude":
        assert "--include-partial-messages" in sys.argv
        event("start", content_block=dict(type="thinking"))
        event("delta", delta=dict(type="thinking_delta", thinking="private-event"))
        wait_for("summary")
        event("stop")
        event("start", content_block=dict(type="tool_use", name="StructuredOutput"))
        event("delta", delta=dict(type="input_json_delta", partial_json='{"answer":"Live answer.'))
        wait_for("next")
        event("delta", delta=dict(type="input_json_delta", partial_json=' Final text.","stages":[],"request_device":"'+name+'"}'))
        event("stop")
        wait_for("finish")
        for line in (FIXTURES / "claude-success.jsonl").read_text().splitlines():
            msg = json.loads(line)
            if "structured_output" in msg:
                msg["structured_output"] = decision
            emit(msg)
    else:
        assert "--include-partial-messages" not in sys.argv
        for line in (FIXTURES / "codex-success.jsonl").read_text().splitlines():
            msg = json.loads(line)
            if msg.get("item", {}).get("type") == "reasoning":
                msg["item"]["text"] = '{"answer":"private-event"}'
                emit(msg)
                wait_for("summary")
                emit(dict(method="item/reasoning/summaryTextDelta", params=dict(delta="Checking ")))
                emit(dict(type="response.reasoning_summary_text.delta", delta="the device."))
                continue
            if msg.get("item", {}).get("type") == "agent_message":
                wait_for("next")
                msg["item"]["text"] = json.dumps(decision)
            if msg["type"] == "turn.completed":
                wait_for("finish")
            emit(msg)


def test(root, agent):
    runner = root / agent
    args = [sys.executable, "-B", str(Path(__file__).resolve()), agent, str(root)]
    runner.write_text('#!/bin/sh\nexec ' + shlex.join(args) + ' "$@"\n')
    runner.chmod(0o700)
    env = dict(HOME=str(root), PATH=os.environ["PATH"], TERM="xterm-256color",
               SUNDANCER_HOME=str(root / "controller"), SUNDANCER_CODEX_BIN=str(root / "none"),
               SUNDANCER_CLAUDE_BIN=str(root / "none"))
    env["SUNDANCER_" + agent.upper() + "_BIN"] = str(runner)
    with serve(env), Terminal(env, command=[NATIVE]) as ui:
        ui.send(f"/effort {agent} high\r")
        ui.expect("Reasoning effort")
        ui.send("/chat demo\r")
        ui.expect("Ask your master agent")
        ui.send("\x1b[Z")
        ui.expect("Describe or refine your plan")
        ui.send("Run my script on this machine\r")
        ui.expect("Ask the master agent?")
        ui.expect("high")
        ui.send("y")
        ui.expect("Thinking")
        assert "private-event" not in ui.screen()
        (root / "summary").touch()
        ui.expect("Live answer." if agent == "claude" else "Checking the device.")
        if agent == "codex":
            ui.expect("Reasoning summary")
        ui.expect("1s")
        assert "private-event" not in ui.screen() and "Final text." not in ui.screen()
        ui.send("my draft")
        ui.expect("my draft")
        # A provider can stream the complete text before recording the turn.
        # Submitting early must neither erase the next message nor queue it.
        ui.send("\r")
        ui.expect("finish the current request first")
        ui.settle()
        assert "my draft" in ui.screen(), ui.screen()
        (root / "next").touch()
        ui.expect("Live answer. Final text.")
        ui.expect("Draft reply")
        assert "my draft" in ui.screen() and "request_device" not in ui.screen()
        (root / "finish").touch()
        ui.expect("Request access   ·   /request @local")
        assert "my draft" in ui.screen() and "Draft reply" not in ui.screen()
        ui.send("\x15")
        ui.expect("Script permission needed")
        ui.send("\r")
        ui.expect("Script (.py .sh .bash .js .rb)")
        assert "@local" in ui.screen()
        ui.close_sheet()
        ui.exit_twice()
        assert json.loads(native(env, "pipeline", "list")) == []
        turn, = json.loads(native(env, "chat", "history", "demo"))["turns"]
        assert turn["answer"] == "Live answer. Final text." and turn["state"] == "answered"
        assert "private-event" not in json.dumps(turn) and "Checking the device." not in json.dumps(turn)
        assert turn["effort"] == "high"
    print(f"{agent} preview, elapsed time, typed draft and permission handoff passed.")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run with Python assertions enabled")
    if len(sys.argv) > 1:
        provider(sys.argv[1], Path(sys.argv[2]))
    else:
        for agent in ("claude", "codex"):
            with tempfile.TemporaryDirectory() as directory:
                test(Path(directory), agent)
