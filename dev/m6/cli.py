"""Test installed CLI event handling against an in-memory, loopback-only reply."""
import json
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import tempfile
import time
from threading import Event, Thread

from terminal import BIN, Terminal, checked, node, pair_in_terminals

ANSWER = dict(summary="Shell fixture", parameters=["n"], outputs=["value.txt"],
              source='printf "%s\\n" "$1" > "$SUNDANCER_OUTPUT_DIR/value.txt"\n')
PLAN = dict(selections=[0, 1], params=[dict(name="n", values=["1", "2"])],
            repeats=1, each_target=True, expect=["value.txt"])
ANALYSIS = dict(summary="All four samples arrived.", findings=["All verified"], next_steps=[])


def responses(answer):
    text = json.dumps(answer)
    usage = dict(input_tokens=25, input_tokens_details=dict(cached_tokens=5, cache_write_tokens=3),
                 output_tokens=10, output_tokens_details=dict(reasoning_tokens=1), total_tokens=35)
    message = dict(type="message", id="msg_fixture", status="completed", role="assistant",
                   content=[dict(type="output_text", text=text, annotations=[])])
    resp = dict(id="resp_fixture", object="response", created_at=1, output=[], status="in_progress")
    yield dict(type="response.created", response=resp.copy())
    yield dict(type="response.output_item.added", output_index=0,
               item=dict(message, content=[], status="in_progress"))
    yield dict(type="response.output_text.delta", item_id=message["id"],
               output_index=0, content_index=0, delta=text)
    yield dict(type="response.output_item.done", output_index=0, item=message)
    yield dict(type="response.completed", response=dict(resp, output=[message], status="completed", usage=usage))


def messages(model, answer):
    usage = dict(input_tokens=17, output_tokens=1, cache_read_input_tokens=5, cache_creation_input_tokens=3)
    msg = dict(type="message", id="msg_fixture", model=model, role="assistant", content=[],
               stop_reason=None, stop_sequence=None, usage=usage)
    yield dict(type="message_start", message=msg)
    content = dict(type="tool_use", id="toolu_fixture", name="StructuredOutput", input={})
    delta = dict(type="input_json_delta", partial_json=json.dumps(answer))
    yield dict(type="content_block_start", index=0, content_block=content)
    yield dict(type="content_block_delta", index=0, delta=delta)
    yield dict(type="content_block_stop", index=0)
    yield dict(type="message_delta", delta=dict(stop_reason="tool_use", stop_sequence=None),
               usage=dict(output_tokens=10))
    yield dict(type="message_stop")


class Local(BaseHTTPRequestHandler):
    """Serve fixed decisions without logging request bodies or headers."""

    def log_message(self, *_):
        pass

    def do_POST(self):
        size = int(self.headers.get("Content-Length", "0"))
        if size <= 0 or size > 1024 * 1024:
            return self.send_error(413)
        path = self.path.partition("?")[0]
        data = json.loads(self.rfile.read(size))
        if not data.get("stream"):
            return self.send_error(400)
        # The caller opts into raw results for local analysis. The delegated
        # request may carry only aggregates, including after a local refusal.
        self.server.saw_raw.append("private-result-" in json.dumps(data))
        if path == "/v1/responses" and not data.get("tools"):
            self.server.calls.append("codex")
            if self.server.refuse:
                error = dict(type="usage_limit_reached", message="You've hit your usage limit.",
                             resets_at=int(time.time()) + 1200, plan_type="plus")
                return self.reply(429, "application/json", json.dumps({"error": error}).encode())
            events = responses(self.server.answer)
        elif path == "/v1/messages" and [t.get("name") for t in data.get("tools", [])] == ["StructuredOutput"]:
            self.server.calls.append("claude")
            events = messages(data["model"], self.server.answer)
        else:
            return self.send_error(400)
        stream = b""
        for i, event in enumerate(events):
            if path.endswith("responses"):
                event["sequence_number"] = i
            stream += f"event: {event['type']}\ndata: {json.dumps(event)}\n\n".encode()
        self.reply(200, "text/event-stream", stream)

    def reply(self, status, mime, data):
        self.send_response(status)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        # For the preview test, withhold the actual completion. HTTP has
        # delivered the text, but the CLI has no authority to finish yet.
        gate = getattr(self.server, "preview_gate", None)
        if gate and mime == "text/event-stream":
            marker = b"event: " + gate[0]
            first, sep, rest = data.partition(marker)
            assert sep
            self.wfile.write(first)
            self.wfile.flush()
            gate[1].set()
            if not gate[2].wait(timeout=30):
                return
            data = sep + rest
        self.wfile.write(data)


def environment(home, port):
    # No inherited tokens, CLI settings or keychain login. Both CLI processes
    # and their descendants may connect only to this temporary loopback port.
    profile = f'(version 1)(allow default)(deny network*)(allow network-outbound (remote ip "localhost:{port}"))'
    base = f"http://127.0.0.1:{port}"
    home.mkdir(exist_ok=True)
    env = dict(HOME=str(home), SUNDANCER_HOME=str(home / "workspace"),
               PATH="/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin", LANG="en_US.UTF-8",
               TERM="xterm-256color", CODEX_HOME=str(home / "codex"), CLAUDE_CONFIG_DIR=str(home / "claude"),
               CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1")
    for agent in ("codex", "claude"):
        binary = shutil.which(agent)
        if not binary or not Path(binary).is_absolute():
            raise SystemExit(f"Install {agent} on an absolute PATH before this optional test.")
        (home / agent).mkdir()
        cmd = ["/usr/bin/sandbox-exec", "-p", profile, binary]
        setup = ""
        if agent == "codex":
            cmd += ["-c", 'model_provider="fixture"', "-c", 'model_providers.fixture.name="Local fixture"',
                    "-c", f'model_providers.fixture.base_url="{base}/v1"',
                    "-c", 'model_providers.fixture.wire_api="responses"',
                    "-c", "model_providers.fixture.requires_openai_auth=false",
                    "-c", "model_providers.fixture.request_max_retries=0",
                    "-c", "model_providers.fixture.stream_max_retries=0", "-c", "analytics.enabled=false"]
        else:
            setup = f"export ANTHROPIC_API_KEY=local-fixture-dummy ANTHROPIC_BASE_URL={base}\n"
            cmd += ["--bare"]
        wrapper = home / f"trial-{agent}"
        wrapper.write_text("#!/bin/sh\n" + setup + "exec " + shlex.join(cmd) + ' "$@"\n')
        wrapper.chmod(0o700)
        env[f"SUNDANCER_{agent.upper()}_BIN"] = str(wrapper)
    return env


def run(server, home):
    env = environment(home, server.server_port)

    def command(*args):
        return json.loads(subprocess.check_output([BIN, *args], text=True, cwd=home, env=env, timeout=30))

    def draft(*agents):
        flags = [flag for agent in agents for flag in ("--agent", agent)]
        receipt = command("draft", "--language", "sh", "--goal", "Fixture. Write n to value.txt.", *flags)
        assert receipt["agent"] == agents[-1]
        assert Path(receipt["path"]).read_text() == ANSWER["source"]
        return receipt["handoffs"]

    server.calls, server.saw_raw = [], []
    server.refuse, server.answer = False, ANSWER
    counts = dict(input=17, cached_input=5, cache_write=3, output=10)
    for agent in ("codex", "claude"):
        assert draft(agent) == 0
        assert command("quota", "show")["by_agent"][agent] == counts
        print(f"Verified {agent} structured output and 35 synthetic tokens.")
    server.refuse = True
    assert draft("codex", "claude") == 1
    assert draft("codex", "claude") == 0
    usage = command("quota", "show")
    assert server.calls == ["codex", "claude", "codex", "claude", "claude"], server.calls
    assert usage["requests"] == dict(attempts=5, reported=4, unreported=1, unresolved=0)
    assert usage["turns"] == 4 and usage["usage"] == {k: 4 * n for k, n in counts.items()}
    assert command("grant", "list") == [] and command("job", "list", "--json") == []
    print("PASS  One simulated Codex refusal, one Claude handoff, then direct Claude selection.")
    print("Five CLI launches. Four usage records. No job, grant or live model call.")


def design(server, root):
    """Exercise installed CLIs with the v1 script-and-matrix schema."""
    env = environment(root / "design", server.server_port)
    server.calls, server.saw_raw = [], []
    script = dict(language="sh", summary=ANSWER["summary"], source=ANSWER["source"],
                  params=PLAN["params"], repeats=1, outputs=ANSWER["outputs"])
    server.refuse = False
    server.answer = dict(answer="I prepared a draft.", experiment=dict(
        devices=["local"], requested_count=1, distribution="each", script=script))
    with node(env), Terminal(env) as ui:
        for selected in ("codex", "claude"):
            prompt = f"@{selected} @local @mission-fixture Write n to value.txt for inputs 1 and 2"
            ui.send("/design " + prompt + "\r")
            ui.expect("Ask the master agent?")
            ui.send("y")
            ui.expect("Draft ready", 35)
            ui.send("/plan\r")
            ui.expect("Review experiment", 35)
            ui.expect("Drafted by " + selected)
            ui.expect("2 samples per device")
            ui.expect("Shell fixture")
            assert not json.loads(checked(env, "grant", "list"))
            if selected == "codex":
                ui.close_sheet()
        assert server.calls == ["codex", "claude"], server.calls
        ui.send("\x1b[F")
        ui.expect("End of source")
        ui.send("y")
        ui.expect("Review plan")
        assert len(json.loads(checked(env, "grant", "list"))) == 1
        assert not json.loads(checked(env, "job", "list", "--json"))
        ui.send("\x1b[F")
        ui.expect("Y Start")
        ui.send("y")
        ui.expect("Complete", 25)
        ui.send("/report\r")
        ui.expect("2 / 2 verified")
        ui.exit_twice()
    usage = json.loads(checked(env, "quota", "show"))
    assert usage["requests"] == dict(attempts=2, reported=2, unreported=0, unresolved=0)
    assert len(server.calls) == 2 and not any(server.saw_raw)
    print("PASS  Installed CLIs drafted two reviewed scripts, then ran two verified jobs.")


def pair(server, root):
    """A Codex plan on one identity, followed by delegated Claude analysis on the other."""
    server.calls, server.saw_raw = [], []
    server.refuse, server.answer = False, PLAN
    mac = environment(root / "controller", server.server_port)
    arch = environment(root / "worker", server.server_port)
    mac["SUNDANCER_CLAUDE_BIN"] = arch["SUNDANCER_CODEX_BIN"] = "/no-local-fallback"
    m, a = (checked(env, "node", "id") for env in (mac, arch))
    script = root / "known.sh"
    script.write_text('echo "private-result-$1" > "$SUNDANCER_OUTPUT_DIR/value.txt"\n')
    with node(mac) as ma, node(arch) as aa:
        pair_in_terminals(mac, arch, a, via=ma)
        checked(mac, "remote", "--to", a, "--no-mdns", "--via", aa, "ping")
        for worker in (mac, arch):
            checked(worker, "grant", "add", "--id", "known", "--peer", m, "--mission", "compare",
                    "--script", script, "--interpreter", "/bin/sh", "--arg", "1..2",
                    "--max-runs", "2", "--output", "value.txt")
        checked(arch, "agent", "allow", "--agent", "claude", "--peer", m,
                "--mission", "compare", "--calls", "2")
        with Terminal(mac) as ui:
            ui.send("/matrix @codex Compare both workers at n=1,2 and collect value.txt\r")
            ui.expect("Ask Pilot")
            assert not server.calls
            ui.send("y")
            ui.expect("Review plan")
            ui.expect("4 samples")
            assert server.calls == ["codex"]
            for worker in (mac, arch):
                assert json.loads(checked(worker, "job", "list", "--json")) == []
            ui.send("\x1b[F")
            ui.expect("Y Start")
            ui.send("y")
            ui.expect("Complete", 25)
            ui.send("/report\r")
            ui.expect("4 / 4 verified")
            ui.exit_twice()
        dest, = (Path(mac["SUNDANCER_HOME"]) / "results").iterdir()
        print("Codex plan confirmed separately. Two workers completed four samples.")
        server.answer, server.refuse = ANALYSIS, True
        for handoffs in (1, 0):
            answer = json.loads(checked(mac, "analyze", "--run", dest.name, "--results", str(dest),
                                        "--question", "Are all samples ready?",
                                        "--agent", "codex", "--agent", f"claude@{a}"))
            assert answer["agent"] == f"claude@{a}" and answer["handoffs"] == handoffs, (
                server.calls, answer["agent"], answer["handoffs"], handoffs,
                [(s["agent"], s["status"]) for s in answer["steps"]], answer.get("skipped"))
            assert answer["attempts_before"] == answer["attempts_after"] == 4
            assert answer["output"] == ANALYSIS
            if handoffs:
                assert answer["steps"][0]["status"] == "exhausted"
        assert server.calls == ["codex", "codex", "claude", "claude"], server.calls
        assert server.saw_raw == [False, True, False, False], server.saw_raw
        assert json.loads(checked(arch, "agent", "list"))[0]["remaining"] == 0
        owner, remote = [json.loads(checked(env, "quota", "show")) for env in (mac, arch)]
        assert owner["requests"] == dict(attempts=4, reported=3, unreported=1, unresolved=0)
        assert owner["turns"] == 3 and sum(owner["usage"].values()) == 105
        assert remote["turns"] == remote["requests"]["attempts"] == 2
        print("PASS  Real CLI handoff across QUIC. Four attempts before and after both analyses.")


def mission_chat(server, root):
    """Run a real master and analyst CLI against only scripted localhost replies."""
    ctl = environment(root / "master", server.server_port)
    peer = environment(root / "analyst", server.server_port)
    controller, worker = (checked(env, "node", "id") for env in (ctl, peer))
    program = Path(__file__).resolve().parents[2] / "examples/throughput.sh"
    server.calls, server.saw_raw, server.refuse = [], [], False

    def run(*args):
        return json.loads(checked(ctl, *args))

    with node(ctl), node(peer) as address:
        invite = checked(peer, "fleet", "invite", "--for", controller)
        checked(ctl, "fleet", "join", "--via", address, "--no-mdns", data=invite + "\n")
        for env in (ctl, peer):
            checked(env, "grant", "add", "--mission", "compare", "--id", "cpu", "--peer", controller,
                    "--script", str(program), "--interpreter", "/bin/sh", "--arg", "1..2",
                    "--max-runs", "1", "--timeout", "30", "--output", "benchmark.json")
        checked(peer, "agent", "allow", "--peer", controller, "--mission", "compare",
                "--scope", "analysis", "--agent", "claude", "--calls", "1")
        # The controller catalog orders by full ID and lists scripts before
        # analysts on each worker. The provider only receives numbered options.
        scripts, analyst = ([0, 1], 2) if controller < worker else ([0, 2], 1)
        steps = [dict(needs=[], choices=[i], args=["1"], expect=["benchmark.json"],
                      question="") for i in scripts]
        steps.append(dict(needs=[0, 1], choices=[analyst], args=[], expect=[], question="Compare."))
        server.answer = dict(answer="Review two tasks and one delegate.", stages=steps, request_device="", experiment=None)
        request = ["chat", "ask", "compare", "private-result-marker compare both workers",
                   "--request", "first", "--agent", "codex", "--allow-agents"]
        turn = run(*request)
        assert turn["state"] == "review" and not run("pipeline", "list")
        assert run(*request) == turn and server.calls == ["codex"]
        server.answer = dict(summary="Both samples verified.", findings=[], next_steps=[])
        run("chat", "approve", "compare", turn["id"], "--allow-agents")
        deadline = time.monotonic() + 40
        while time.monotonic() < deadline:
            result = run("chat", "history", "compare")["turns"][0]["progress"]
            if result["state"] not in ("pending", "waiting", "running"):
                break
            time.sleep(0.25)
        assert result["state"] == "succeeded", result
        assert result["stages"][-1]["answer"] == server.answer
        assert all(s["benchmark"]["throughput"] > 0 for s in result["stages"][:2])
        server.answer = dict(answer="Both workers finished.", stages=[])
        follow = run("chat", "ask", "compare", "What finished?", "--agent", "codex")
        assert follow["state"] == "answered" and follow["plan"] is None
        assert server.calls == ["codex", "claude", "codex"], server.calls
        assert server.saw_raw == [True, False, True], server.saw_raw
        assert len(run("pipeline", "list")) == 1
        print("PASS  Real Codex master, two CPU tasks, remote Claude Code and one master follow-up.")


def preview(server, root):
    """A real CLI on loopback must not commit a draft or execute any work."""
    for agent, stop in (("claude", b"content_block_stop"), ("codex", b"response.completed")):
        env = environment(root / ("preview-" + agent), server.server_port)
        other = "claude" if agent == "codex" else "codex"
        env[f"SUNDANCER_{other.upper()}_BIN"] = str(root / "missing")
        server.calls, server.saw_raw, server.refuse = [], [], False
        server.answer = dict(answer="Preview from the installed CLI.")
        arrived, finish = Event(), Event()
        with node(env), Terminal(env) as ui:
            ui.send("/chat preview\r")
            ui.expect("Ask your master agent")
            ui.send("What is running?\r")
            ui.expect("Ask the master agent?")
            ui.expect(f"{agent} / CLI default")
            server.preview_gate = (stop, arrived, finish)
            try:
                ui.send("y")
                deadline = time.monotonic() + 25
                while not arrived.is_set() and time.monotonic() < deadline:
                    ui.settle(.1)
                assert arrived.is_set(), (agent, server.calls, ui.screen())
                if agent == "claude":
                    ui.expect("Draft reply", 10)
                else:
                    ui.settle(.5)
                    assert any(label in ui.screen() for label in ("Receiving response", "Draft reply")), ui.screen()
                ui.send("next message")
                ui.expect("next message")
                ui.settle(.4)
                if agent == "claude":
                    ui.expect(server.answer["answer"])
                assert "Master answered" not in ui.screen()
                assert "request_device" not in ui.screen()
                assert not json.loads(checked(env, "pipeline", "list"))
                print("Preview before completion:", agent, "draft" if "Draft reply" in ui.screen() else "progress")
            finally:
                finish.set()
                server.preview_gate = None
            ui.expect("Master answered", 25)
            ui.expect(server.answer["answer"])
            assert "next message" in ui.screen() and "Draft reply" not in ui.screen()
            ui.exit_twice()
        turn, = json.loads(checked(env, "chat", "history", "preview"))["turns"]
        assert turn["state"] == "answered" and turn["answer"] == server.answer["answer"]
        assert server.calls == [agent] and not json.loads(checked(env, "pipeline", "list"))
        print(f"PASS  Installed {agent} returned one verified local answer without starting work.")


if __name__ == "__main__":
    if not __debug__ or sys.platform != "darwin" or not Path("/usr/bin/sandbox-exec").is_file():
        raise SystemExit("Run with assertions on macOS with sandbox-exec. No unrestricted fallback.")
    with HTTPServer(("127.0.0.1", 0), Local) as server:
        Thread(target=server.serve_forever, daemon=True).start()
        try:
            with tempfile.TemporaryDirectory(prefix="sundancer-cli-") as directory:
                run(server, Path(directory))
                pair(server, Path(directory))
                design(server, Path(directory))
                mission_chat(server, Path(directory))
                preview(server, Path(directory))
        finally:
            server.shutdown()
