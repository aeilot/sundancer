"""Run the installed Codex and Claude Code through assigned, messaged and resumed workspaces.

The clients are real. The model is a fixed stand-in on 127.0.0.1, so no login,
provider, subscription or user directory is used. This checks the two streaming
protocols and never a model's coding ability. Requires macOS sandbox-exec.
"""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import threading

from cow_sessions import Lab, finish
from pipeline import NATIVE

# Only the first is the project's own test command.
COMMANDS = ["python3 -B check.py", "python3 -B check.py --other", "python3 -c 'print(1)'"]
EDIT = "order = 'fifo'\nties = 'stable'\n"


class Model(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        self.send_error(404)

    def do_POST(self):
        data = json.loads(self.rfile.read(int(self.headers.get("Content-Length", "0"))) or b"{}")
        route = self.path.partition("?")[0]
        if route not in ("/v1/responses", "/v1/messages") or not data.get("stream"):
            return self.send_error(400)
        codex = route.endswith("responses")
        text = json.dumps(data["input"] if codex else data["messages"], ensure_ascii=False)
        marks = sorted(set(re.findall(r"MARK-[a-z0-9]+", text)))
        tools = {t.get("name") for t in data.get("tools", [])}
        with self.server.guard:
            self.server.calls.append((route, marks))
        call = None
        if "EDIT-NOW" in text and "tool_result" not in text and "call_output" not in text and tools:
            # Hold the first turn open until both devices have been told more.
            self.server.arrived[codex].set()
            assert self.server.gate.wait(50)
            if codex:
                name = next(n for n in ("exec_command", "shell_command", "shell") if n in tools)
                cmd = f"printf %s {shlex.quote(EDIT)} > src/policy.py"
                args = {"exec_command": dict(cmd=cmd), "shell_command": dict(command=cmd),
                        "shell": dict(command=["sh", "-c", cmd])}[name]
            else:
                # Claude Code reads an existing file before it may replace it.
                name, args = "Read", dict(file_path=self.policy(data, text))
            call = name, args
        elif "EDIT-NOW" in text and not codex and text.count("tool_result") == 1:
            call = "Write", dict(file_path=self.policy(data, text), content=EDIT)
        elif "EDIT-NOW" in text and not codex and tools:
            results = [part for m in data["messages"] if isinstance(m["content"], list)
                       for part in m["content"] if part["type"] == "tool_result"]
            self.server.results = [not r.get("is_error") for r in results[2:]]
            if len(results) - 2 < len(COMMANDS):
                call = "Bash", dict(command=COMMANDS[len(results) - 2], description="check")
        events = (self.codex if codex else self.claude)(data, call, "saw " + " ".join(marks))
        body = b"".join(f"event: {e['type']}\ndata: {json.dumps(e)}\n\n".encode() for e in events)
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def policy(self, data, text):
        where = re.search(r"working directory: ([^\\\n]+)", json.dumps(data["system"]) + text)
        return where[1].strip() + "/src/policy.py"

    def codex(self, _, call, text):
        n = len(self.server.calls)
        resp = dict(id=f"resp_{n}", object="response", created_at=1, output=[], status="in_progress")
        item = dict(type="message", id=f"msg_{n}", status="completed", role="assistant",
                    content=[dict(type="output_text", text=text, annotations=[])])
        if call:
            item = dict(type="function_call", id=f"fc_{n}", call_id=f"call_{n}", name=call[0],
                        arguments=json.dumps(call[1]), status="completed")
        usage = dict(input_tokens=1, output_tokens=1, total_tokens=2,
                     input_tokens_details=dict(cached_tokens=0),
                     output_tokens_details=dict(reasoning_tokens=0))
        return [dict(type="response.created", response=resp),
                dict(type="response.output_item.done", output_index=0, item=item),
                dict(type="response.completed", response=dict(
                    resp, output=[item], status="completed", usage=usage))]

    def claude(self, data, call, text):
        n = len(self.server.calls)
        msg = dict(type="message", id=f"msg_{n}", role="assistant", model=data["model"], content=[],
                   stop_reason=None, stop_sequence=None, usage=dict(input_tokens=1, output_tokens=1))
        block, delta = dict(type="text", text=""), dict(type="text_delta", text=text)
        if call:
            block = dict(type="tool_use", id=f"toolu_{n}", name=call[0], input={})
            delta = dict(type="input_json_delta", partial_json=json.dumps(call[1]))
        return [dict(type="message_start", message=msg),
                dict(type="content_block_start", index=0, content_block=block),
                dict(type="content_block_delta", index=0, delta=delta),
                dict(type="content_block_stop", index=0),
                dict(type="message_delta", delta=dict(stop_reason="tool_use" if call else "end_turn",
                     stop_sequence=None), usage=dict(output_tokens=1)),
                dict(type="message_stop")]


def install(lab, port):
    """Real binaries behind wrappers that only reach the local stand-in."""
    url = f"http://127.0.0.1:{port}"
    config = ['model_provider="fixture"', 'model_providers.fixture.name="Loopback"',
              f'model_providers.fixture.base_url="{url}/v1"', 'model_providers.fixture.wire_api="responses"',
              "model_providers.fixture.requires_openai_auth=false",
              "model_providers.fixture.request_max_retries=0",
              "model_providers.fixture.stream_max_retries=0", "analytics.enabled=false",
              'model="gpt-5.2-codex"']
    # Codex applies its own macOS sandbox to commands, which cannot nest. A
    # closed proxy keeps every other address out of reach instead.
    codex = ["env", "HTTPS_PROXY=http://127.0.0.1:9", "HTTP_PROXY=http://127.0.0.1:9",
             "ALL_PROXY=http://127.0.0.1:9", "NO_PROXY=127.0.0.1", shutil.which("codex")]
    for item in config:
        codex += ["-c", item]
    profile = ('(version 1)(allow default)(deny network*)'
               f'(allow network-outbound (remote ip "localhost:{port}"))')
    claude = ["env", "ANTHROPIC_API_KEY=loopback-placeholder", f"ANTHROPIC_BASE_URL={url}",
              "DISABLE_AUTOUPDATER=1", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1",
              "CLAUDE_CODE_MAX_RETRIES=0", "/usr/bin/sandbox-exec", "-p", profile, shutil.which("claude")]
    for name, command in (("codex", codex), ("claude", claude)):
        (lab.root / "bin" / name).write_text(f'#!/bin/sh\nexec {shlex.join(command)} "$@"\n')


def exercise(lab, server):
    lab.create(timeout_secs=120)
    first = lab.start(lab.run("@local=codex:EDIT-NOW MARK-mac1", "@arch=claude:EDIT-NOW MARK-arch1"))
    for codex, event in server.arrived.items():
        assert event.wait(50), ("no model call", codex, lab.status(first))
    lab.cow("tell", first, "@local", "MARK-mac2", "--message-id", "mac2")
    lab.cow("tell", first, "@arch", "MARK-arch2", "--message-id", "arch2")
    server.gate.set()
    finish(lab, first, "@local")
    finish(lab, first, "@arch")
    mac, arch = lab.done(first)["workers"]
    assert mac["session"]["reply"] == "saw MARK-mac1 MARK-mac2", mac["session"]
    assert arch["session"]["reply"] == "saw MARK-arch1 MARK-arch2", arch["session"]
    for row in (mac, arch):
        assert [m["state"] for m in row["session"]["messages"]] == ["completed"], row["session"]
    assert server.results == [True, False, False], ("allowed commands", server.results)
    diff = lab.cow("diff", first)
    assert diff["state"] == "merged" and "+order = 'fifo'" in diff["diff"], diff

    second = lab.start(lab.run("@arch=claude:RECALL", "@local=codex:RECALL", on="@arch,@local", previous=first))
    for alias in ("@arch", "@local"):
        finish(lab, second, alias)
    again, other = lab.done(second)["workers"]
    assert again["session"]["reply"] == "saw MARK-arch1 MARK-arch2", again["session"]
    assert other["session"]["reply"] == "saw MARK-mac1 MARK-mac2", other["session"]
    assert again["session"]["conversation"] == arch["session"]["conversation"]
    assert other["session"]["conversation"] == mac["session"]["conversation"]


if __name__ == "__main__":
    if sys.platform != "darwin" or not all(shutil.which(n) for n in ("codex", "claude")):
        raise SystemExit("Requires macOS with codex and claude installed")
    with ThreadingHTTPServer(("127.0.0.1", 0), Model) as server, \
            tempfile.TemporaryDirectory(prefix="sundancer-cow-clients-") as temp:
        server.guard, server.calls, server.results = threading.Lock(), [], []
        server.gate = threading.Event()
        server.arrived = {True: threading.Event(), False: threading.Event()}
        threading.Thread(target=server.serve_forever, daemon=True).start()
        lab = Lab(Path(temp).resolve())
        install(lab, server.server_port)
        for env in (lab.env, lab.other):
            env["PATH"] += ":" + str(Path(shutil.which("node") or "/usr/bin/env").parent)
        try:
            with lab.nodes(NATIVE):
                exercise(lab, server)
        finally:
            server.gate.set()
            server.shutdown()
    for name in ("codex", "claude"):
        version = subprocess.check_output([shutil.which(name), "--version"], text=True).strip()
        print(f"PASS  {version} edited, took a message, kept to its commands and resumed its own conversation")
