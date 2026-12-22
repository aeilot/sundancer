"""Optional macOS check of installed Gemini CLI and OpenCode against synthetic HTTP streams."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import tempfile
from threading import Thread
import time

from pipeline import NATIVE, native, serve

QUESTION = "Read the synthetic project state."
ANSWER = "Synthetic result from the local fixture."
AGENTS = {"gemini": "gemini-2.5-flash", "opencode": "fixture/test"}


class Local(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        length = int(self.headers.get("Content-Length", 0))
        if not 0 < length < 2 ** 20:
            return self.send_error(413)
        data = json.loads(self.rfile.read(length))
        path = self.path.partition("?")[0]
        body = json.dumps(data)
        has_context = QUESTION in body and "distributed agent harness" in body
        text = json.dumps({"answer": ANSWER})
        if path.endswith(":streamGenerateContent") or path.endswith(":generateContent"):
            agent = "gemini"
            result = dict(candidates=[dict(index=0, content={"role": "model", "parts": [{"text": text}]},
                                           finishReason="STOP")],
                          usageMetadata=dict(promptTokenCount=20, candidatesTokenCount=6,
                                             cachedContentTokenCount=2, totalTokenCount=26),
                          modelVersion=AGENTS[agent], responseId="local")
            if path.endswith(":generateContent"):
                return self.respond("application/json", json.dumps(result))
            payload = f"data: {json.dumps(result)}\n\n"
        elif path == "/v1/chat/completions":
            agent = "opencode"
            base = dict(id="chatcmpl-test", model="test", object="chat.completion.chunk", created=int(time.time()))
            first = dict(base, choices=[dict(index=0, delta=dict(role="assistant", content=text), finish_reason=None)])
            last = dict(base, choices=[dict(index=0, delta={}, finish_reason="stop")],
                        usage=dict(prompt_tokens=20, completion_tokens=6, total_tokens=26,
                                   prompt_tokens_details=dict(cached_tokens=2)))
            payload = f"data: {json.dumps(first)}\n\ndata: {json.dumps(last)}\n\ndata: [DONE]\n\n"
        else:
            return self.send_error(404)
        self.server.received.append((agent, has_context, path))
        self.respond("text/event-stream", payload)

    def respond(self, mime, body):
        data = body.encode()
        self.send_response(200)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def environment(root, agent, port):
    binary = shutil.which(agent)
    assert binary and Path(binary).is_absolute(), f"Install {agent} first"
    url = f"http://127.0.0.1:{port}"
    profile = f'(version 1)(allow default)(deny network*)(allow network-outbound (remote ip "localhost:{port}"))'
    root.mkdir()
    base = root / ".config"
    (base / "opencode").mkdir(parents=True)
    (root / ".gemini").mkdir()
    (root / ".gemini/settings.json").write_text(json.dumps(
        dict(security=dict(auth=dict(selectedType="gemini-api-key")), general=dict(enableAutoUpdate=False))))
    provider = dict(npm="@ai-sdk/openai-compatible", name="Fixture", options=dict(
        baseURL=url + "/v1", apiKey="fixture"), models={"test": {"name": "Fixture"}})
    (base / "opencode/opencode.json").write_text(json.dumps(
        dict(provider=dict(fixture=provider), enabled_providers=["fixture"], model="fixture/test")))
    env = dict(HOME=str(root), SUNDANCER_HOME=str(root / "workspace"), LANG="en_US.UTF-8",
               XDG_CONFIG_HOME=str(base), XDG_CACHE_HOME=str(root / ".cache"),
               XDG_DATA_HOME=str(root / ".local/share"), XDG_STATE_HOME=str(root / ".local/state"),
               PATH="/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin", TERM="dumb",
               GEMINI_CLI_HOME=str(root), GOOGLE_GEMINI_BASE_URL=url,
               CI="1", NO_BROWSER="true", NO_COLOR="1", OPENCODE_DISABLE_MODELS_FETCH="true")
    cmd = ["/usr/bin/sandbox-exec", "-p", profile, binary]
    key = "export GEMINI_API_KEY=local-fixture-only\n" if agent == "gemini" else ""
    wrapper = root / "provider"
    wrapper.write_text("#!/bin/sh\n" + key + "exec " + shlex.join(cmd) + ' "$@" 2>"$HOME/stderr"\n')
    wrapper.chmod(0o700)
    env[f"SUNDANCER_{agent.upper()}_BIN"] = str(wrapper)
    return env


def check(root, server, agent):
    env = environment(root, agent, server.server_port)
    server.received = []
    with serve(env):
        result = subprocess.run([NATIVE, "chat", "ask", "fixture", QUESTION, "--mode", "chat",
                                 "--agent", agent, "--model", AGENTS[agent]],
                                env=env, text=True, capture_output=True, timeout=75)
        if result.returncode:
            log = root / "stderr"
            print(log.read_text(errors="replace")[-1100:] if log.exists() else "CLI did not launch")
            raise AssertionError((agent, result.stderr[:500], server.received))
        turn = json.loads(result.stdout)
        assert [a for a, present, _ in server.received if present] == [agent], server.received
        assert turn["answer"] == ANSWER and turn["state"] == "answered" and turn["model"] == AGENTS[agent]
        assert turn["usage"]["output"] == 6, turn["usage"]
        assert json.loads(native(env, "grant", "list")) == []
        print(f"PASS  Installed {agent} returned the local answer with counters {turn['usage']}")


if __name__ == "__main__":
    if not __debug__ or sys.platform != "darwin" or not Path("/usr/bin/sandbox-exec").is_file():
        raise SystemExit("Run with assertions on macOS with sandbox-exec. No unrestricted fallback.")
    selected = sys.argv[1:] or list(AGENTS)
    assert all(agent in AGENTS for agent in selected)
    with ThreadingHTTPServer(("127.0.0.1", 0), Local) as server:
        Thread(target=server.serve_forever, daemon=True).start()
        try:
            with tempfile.TemporaryDirectory(prefix="sundancer-providers-") as home:
                for agent in selected:
                    check(Path(home) / agent, server, agent)
        finally:
            server.shutdown()
