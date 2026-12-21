"""Exercise the documented MCP and shell calls against an isolated Linux worker."""
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shlex
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / "dev/m6"), str(ROOT / "examples")]
from agent import client
from host import COMPOSE, NATIVE, linux
from lab import docker, until
from terminal import Terminal


def check(root):
    env = dict(HOME=str(root), SUNDANCER_HOME=str(root / "client"),
               PATH=os.environ["PATH"], TERM="xterm-256color")

    def native(*args, data=None):
        return subprocess.check_output([NATIVE, *args], cwd=root, env=env, input=data,
                                       text=True, timeout=30).strip()

    docker(*COMPOSE, "up", "-d", "--wait", "arch")
    route = docker(*COMPOSE, "port", "--protocol", "udp", "arch", "7400").stdout.strip()
    assert re.fullmatch(r"127\.0\.0\.1:\d+", route), route
    peer = linux("node", "id")
    controller = native("node", "id")
    docker(*COMPOSE, "exec", "-d", "arch", "sh", "-c",
           "exec sundancer node serve --bind 0.0.0.0:7400 --no-mdns >/tmp/worker.log 2>&1")
    until(lambda: docker(*COMPOSE, "exec", "-T", "arch", "test", "-s",
                         "/tmp/node/runtime/control.json", check=False).returncode == 0, "worker")
    invitation = linux("fleet", "invite", "--for", controller)
    native("fleet", "join", "--via", route, "--no-mdns", data=invitation + "\n")
    with Terminal(env, command=[NATIVE]) as ui:
        ui.send(f"/name @{peer[:8]} arch\r")
        ui.expect("Device name updated.")
        ui.exit_twice()

    guide = (ROOT / "docs/mcp.md").read_text(encoding="utf-8").splitlines()
    for line in guide:
        if line.startswith(("sundancer snapshot create ", "sundancer grant add ", "sundancer snapshot share ")):
            reply = linux(*shlex.split(line.replace("$CONTROLLER", controller))[1:])
            if line.startswith("sundancer snapshot share "):
                share = json.loads(reply)["id"]
    requests = [json.loads(line.replace("SHARE_ID", share)) for line in guide if line.startswith('{"name":')]
    assert len(requests) == 8
    with client(NATIVE, env) as call:
        for request in requests[:5]:
            name, args = request["name"], request["arguments"]
            data = call(name, **args)
            if name == "list_programs":
                assert data["capabilities"]["os"] == "linux" and data["device"] == peer
                print("Linux worker binary", data["capabilities"]["arch"], data["capabilities"]["version"])
            if name == "read_file":
                assert data["content"] == (ROOT / "examples/squares.sh").read_text()
            if name == "start_task":
                assert data["task"] == "smoke"
    with client(NATIVE, env, read_only=True) as read:
        for request in requests[5:]:
            name, args = request["name"], request["arguments"]
            data = read(name, **args)
            if name == "list_tasks":
                assert [item["task"] for item in data["tasks"]] == ["smoke"]
            if name == "task_status":
                until(lambda: read(name, **args)["terminal"], "direct task")
                assert read(name, **args)["state"] == "succeeded"
            if name == "read_result":
                assert data["content"].startswith("shell syntax OK on Linux")
                digest = data["digest"]
                print(f"{platform.system()} controller verified {data['content'].strip()}")
    for line in guide:
        if line.startswith("sundancer task --device @arch "):
            native(*shlex.split(line)[1:])
    assert hashlib.sha256((root / "smoke-results/check.txt").read_bytes()).hexdigest() == digest
    assert len(json.loads(linux("job", "list", "--json"))) == 1
    assert json.loads(linux("quota", "show"))["requests"]["attempts"] == 0
    assert json.loads(native("quota", "show"))["requests"]["attempts"] == 0
    print("Documented MCP and shell requests agreed. One Linux job, zero model calls.")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run with Python assertions enabled")
    with tempfile.TemporaryDirectory(prefix="sundancer-mcp-") as name:
        try:
            check(Path(name))
        finally:
            docker(*COMPOSE, "down", "--timeout", "1")
