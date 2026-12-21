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
from threading import Thread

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
    server.answer = dict(language="sh", summary=ANSWER["summary"], source=ANSWER["source"],
                         params=PLAN["params"], repeats=1, outputs=ANSWER["outputs"])
    with node(env), Terminal(env) as ui:
        for candidates, result in (("@codex", "codex"), ("@claude", "claude"), ("@codex @claude", "claude")):
            server.refuse = " " in candidates
            prompt = f"{candidates} @local @mission-fixture Write n to value.txt for inputs 1 and 2"
            if server.refuse:
                ui.send("/design " + prompt + "\r")
                ui.expect("Design an experiment?")
            else:
                # An ordinary goal with no existing grants can propose a new script.
                ui.send(prompt + "\r")
                ui.expect("Ask Pilot for a plan?")
            ui.send("y")
            ui.expect("Review experiment", 35)
            ui.expect("Drafted by " + result)
            ui.expect("2 samples per device")
            ui.expect("Shell fixture")
            assert not json.loads(checked(env, "grant", "list"))
            if not server.refuse:
                ui.close_sheet()
        assert server.calls == ["codex", "claude", "codex", "claude"], server.calls
        ui.send("\x1b[F")
        ui.expect("End of source")
        ui.send("y")
        ui.expect("Review plan")
        assert len(json.loads(checked(env, "grant", "list"))) == 1
        assert not json.loads(checked(env, "job", "list", "--json"))
        ui.send("y")
        ui.expect("Complete", 25)
        ui.send("/report\r")
        ui.expect("2 / 2 verified")
        ui.exit_twice()
    usage = json.loads(checked(env, "quota", "show"))
    assert usage["requests"] == dict(attempts=4, reported=3, unreported=1, unresolved=0)
    assert len(server.calls) == 4 and not any(server.saw_raw)
    print("PASS  Installed CLIs designed a v1 grid, handed off once, then ran two verified jobs.")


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
            ui.send("@cod\tCompare both workers at n=1,2 and collect value.txt\r")
            ui.expect("Ask Pilot")
            assert not server.calls
            ui.send("y")
            ui.expect("Review plan")
            ui.expect("4 samples")
            assert server.calls == ["codex"]
            for worker in (mac, arch):
                assert json.loads(checked(worker, "job", "list", "--json")) == []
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
        finally:
            server.shutdown()
