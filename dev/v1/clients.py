"""Drive installed Codex and Claude Code through an MCP tool call on macOS.

Both clients are restricted to a private loopback fixture. The fixture returns
exactly one read-only tool request and then checks the controller's reply.
No login, external API, model subscription or user directory is used.
"""
import json
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from threading import Thread

from agents import BIN, environment

PROMPT = "Use Sundancer to list the paired device IDs. Call only list_devices."


def codex_events(name, finish, namespace):
    resp = dict(id="resp_local", object="response", created_at=1, output=[], status="in_progress")
    yield dict(type="response.created", response=resp.copy())
    if finish:
        item = dict(type="message", id="msg_local", status="completed", role="assistant",
                    content=[dict(type="output_text", text="Verified the device list.", annotations=[])])
        yield dict(type="response.output_item.added", output_index=0, item=dict(item, content=[], status="in_progress"))
        yield dict(type="response.output_text.delta", item_id=item["id"], output_index=0, content_index=0,
                   delta=item["content"][0]["text"])
    else:
        item = dict(type="function_call", id="fc_local", call_id="call_local", name=name,
                    arguments="{}", status="completed")
        if namespace:
            item["namespace"] = namespace
        yield dict(type="response.output_item.added", output_index=0, item=dict(item, arguments="", status="in_progress"))
        yield dict(type="response.function_call_arguments.delta", output_index=0, item_id=item["id"], delta="{}")
        yield dict(type="response.function_call_arguments.done", output_index=0, item_id=item["id"], arguments="{}")
    yield dict(type="response.output_item.done", output_index=0, item=item)
    usage = dict(input_tokens=11, output_tokens=6, total_tokens=17, input_tokens_details=dict(cached_tokens=0),
                 output_tokens_details=dict(reasoning_tokens=0))
    yield dict(type="response.completed", response=dict(resp, output=[item], status="completed", usage=usage))


def claude_events(name, finish, model):
    msg = dict(type="message", id="msg_local", role="assistant", model=model, content=[], stop_reason=None,
               stop_sequence=None, usage=dict(input_tokens=10, output_tokens=1))
    yield dict(type="message_start", message=msg)
    if finish:
        content = dict(type="text", text="")
        delta = dict(type="text_delta", text="Verified the device list.")
    else:
        content = dict(type="tool_use", id="toolu_local", name=name, input={})
        delta = dict(type="input_json_delta", partial_json="{}")
    yield dict(type="content_block_start", index=0, content_block=content)
    yield dict(type="content_block_delta", index=0, delta=delta)
    yield dict(type="content_block_stop", index=0)
    yield dict(type="message_delta", delta=dict(stop_reason="end_turn" if finish else "tool_use", stop_sequence=None),
               usage=dict(output_tokens=7))
    yield dict(type="message_stop")


class Fixture(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        route = self.path.partition("?")[0]
        size = int(self.headers.get("Content-Length", "0"))
        if route not in ("/v1/responses", "/v1/messages") or not 0 < size <= 4 * 1024 * 1024:
            return self.send_error(400)
        data = json.loads(self.rfile.read(size))
        if not data.get("stream"):
            return self.send_error(400)
        tools = data.get("tools", [])
        names = [item.get("name", "") for item in tools]
        name = next((n for n in names if n.endswith("list_devices") and "sundancer" in n), None)
        namespace = None
        for ns in tools:
            if ns.get("name") == "mcp__sundancer" and ns.get("type") == "namespace":
                if any(t.get("name") == "list_devices" for t in ns.get("tools", [])):
                    namespace, name = ns["name"], "list_devices"
        if not name:
            self.server.problem = f"missing Sundancer MCP tools among {names[:30]}"
            return self.send_error(400)
        result = json.dumps(data.get("input", data.get("messages", [])))
        done = self.server.controller in result
        if self.server.calls == 1 and done:
            self.server.verified = True
        elif self.server.calls or done:
            self.server.problem = "no authentic MCP tool result on the second turn"
            return self.send_error(400)
        self.server.calls += 1
        codex = route.endswith("responses")
        events = codex_events(name, done, namespace) if codex else claude_events(name, done, data["model"])
        body = b""
        for n, event in enumerate(events):
            if codex:
                event["sequence_number"] = n
            body += f"event: {event['type']}\ndata: {json.dumps(event)}\n\n".encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def exercise(server, root, name):
    home = root / name
    home.mkdir()
    env = environment(home)
    Path(env["CODEX_HOME"]).mkdir()
    Path(env["CLAUDE_CONFIG_DIR"]).mkdir()
    binary = shutil.which(name)
    assert binary and Path(binary).is_absolute()
    setup = [BIN, "setup", name, "--read-only", "--apply"]
    subprocess.run(setup, cwd=home, env=env, capture_output=True, check=True, timeout=30)
    server.controller = subprocess.check_output([BIN, "node", "id"], cwd=home, env=env, text=True).strip()
    server.calls, server.problem, server.verified = 0, "", False
    url = f"http://127.0.0.1:{server.server_port}"
    profile = f'(version 1)(allow default)(deny network*)(allow network-outbound (remote ip "localhost:{server.server_port}"))'
    cmd = ["/usr/bin/sandbox-exec", "-p", profile, binary]
    if name == "codex":
        cmd += ["-c", 'model_provider="fixture"', "-c", 'model_providers.fixture.name="Loopback"',
                "-c", f'model_providers.fixture.base_url="{url}/v1"', "-c", 'model_providers.fixture.wire_api="responses"',
                "-c", "model_providers.fixture.requires_openai_auth=false", "-c", "model_providers.fixture.request_max_retries=0",
                "-c", "model_providers.fixture.stream_max_retries=0", "-c", "analytics.enabled=false",
                "-c", 'model="gpt-5.2-codex"', "exec", "--sandbox", "read-only", "--ephemeral", "--skip-git-repo-check", "--json", PROMPT]
    else:
        env.update(ANTHROPIC_API_KEY="loopback-placeholder", ANTHROPIC_BASE_URL=url,
                   ENABLE_TOOL_SEARCH="false", CLAUDE_CODE_MAX_RETRIES="0")
        config = json.loads((Path(env["CLAUDE_CONFIG_DIR"]) / ".claude.json").read_text())
        servers = json.dumps({"mcpServers": config["mcpServers"]})
        cmd += ["--bare", "-p", PROMPT, "--strict-mcp-config", "--mcp-config", servers, "--tools", "",
                "--allowedTools", "mcp__sundancer__list_devices", "--output-format", "json"]
    result = subprocess.run(cmd, cwd=home, env=env, capture_output=True, text=True, timeout=45)
    assert result.returncode == 0 and server.verified and server.calls == 2, (
        name, server.problem, server.calls, result.stderr[-380:], result.stdout[:990])
    subprocess.run([BIN, "setup", name, "--remove", "--apply"], cwd=home, env=env,
                   capture_output=True, check=True, timeout=30)
    print(f"{name} called Sundancer list_devices and received the isolated controller ID.")


if __name__ == "__main__":
    if not __debug__ or sys.platform != "darwin" or not Path("/usr/bin/sandbox-exec").is_file():
        raise SystemExit("Requires macOS sandbox-exec and Python assertions")
    with ThreadingHTTPServer(("127.0.0.1", 0), Fixture) as server, tempfile.TemporaryDirectory() as directory:
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            for agent in ("codex", "claude"):
                exercise(server, Path(directory), agent)
        finally:
            server.shutdown()
            thread.join()
