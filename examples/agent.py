"""A two-worker MCP client demo. Python standard library only, no model account."""
import argparse
from contextlib import contextmanager
import hashlib
from itertools import count
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

HERE = Path(__file__).resolve().parent


def run(env, *args, data=None):
    return subprocess.check_output([BIN, *args], input=data, text=True, env=env, timeout=30).strip()


@contextmanager
def worker(env, *options):
    command = [BIN, "node", "serve", "--bind", "127.0.0.1:0", "--no-mdns", *options]
    with subprocess.Popen(command, env=env, text=True, stdout=subprocess.PIPE) as node:
        try:
            yield json.loads(node.stdout.readline())["addresses"][0]
        finally:
            node.terminate()


def approve(env, controller):
    # The operator uses the local CLI. The default tool set cannot issue a grant or share.
    run(env, "snapshot", "create", "--name", "source",
        "--file", f"check.sh={HERE / 'check.sh'}", "--file", f"candidate.sh={HERE / 'squares.sh'}")
    run(env, "grant", "add", "--id", "syntax", "--mission", "ci", "--peer", controller,
        "--snapshot", "source", "--run", "check.sh", "--interpreter", "/bin/sh",
        "--output", "check.txt", "--max-runs", "1", "--timeout", "15")


@contextmanager
def client(binary, env, read_only=False, *, allow_approvals=False, cow_project=None, allow_agents=False):
    """Start a real stdio server. Each call returns its structured JSON result."""
    command = [binary, "mcp"] + (["--read-only"] if read_only else [])
    if allow_approvals:
        command.append("--allow-approvals")
    if cow_project is not None:
        command.extend(["--cow-project", str(cow_project)])
    if allow_agents:
        command.append("--allow-agents")
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          text=True, encoding="utf-8", env=env) as server:
        ids = count(1)

        def send(message):
            print(json.dumps({"jsonrpc": "2.0", **message}), file=server.stdin, flush=True)

        def request(method, params):
            number = next(ids)
            send({"id": number, "method": method, "params": params})
            reply = json.loads(server.stdout.readline())
            assert reply["id"] == number
            if "error" in reply:
                raise RuntimeError(reply["error"])
            return reply["result"]

        def call(tool, **arguments):
            reply = request("tools/call", {"name": tool, "arguments": arguments})
            if reply["isError"]:
                raise RuntimeError(reply["content"][0]["text"])
            return reply["structuredContent"]

        try:
            request("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                   "clientInfo": {"name": "sundancer-demo", "version": "1"}})
            send({"method": "notifications/initialized"})
            tools = {t["name"] for t in request("tools/list", {})["tools"]}
            assert ("start_task" in tools) != read_only
            assert ("decide_approval" in tools) == allow_approvals
            assert ("cow_preview" in tools) == (cow_project is not None)
            assert "cow_apply" not in tools
            yield call
        finally:
            server.stdin.close()
            server.wait(timeout=10)


def demo(root):
    env = {"HOME": str(root), "PATH": os.environ["PATH"]}
    local = dict(env, SUNDANCER_HOME=str(root / "local"))
    remote = dict(env, SUNDANCER_HOME=str(root / "peer"))
    controller = run(local, "node", "id")
    peer = run(remote, "node", "id")
    with worker(local) as address:
        ticket = run(local, "fleet", "invite", "--for", peer)
        run(remote, "fleet", "join", "--via", address, "--no-mdns", data=ticket)
        for home in (local, remote):
            approve(home, controller)
        share = json.loads(run(remote, "snapshot", "share", "source", "--peer", controller))
        with worker(remote) as route:
            targets = [{"device": controller}, {"device": peer, "via": route}]
            task = {"mission": "ci", "task": "smoke"}
            with client(BIN, local) as call:
                devices = call("list_devices")["devices"]
                assert {d["device"] for d in devices} == {controller, peer}
                print("Found two workers on loopback.")
                scope = dict(targets[1], share=share["id"])
                files = call("list_files", **scope)["files"]
                candidate = next(f for f in files if f["path"] == "candidate.sh")
                source = call("read_file", **scope, path=candidate["path"])
                assert source["content"] == (HERE / "squares.sh").read_text(encoding="utf-8")
                assert source["digest"] == candidate["digest"]
                print("Verified candidate.sh from the peer's snapshot.")
                for target in targets:
                    program, = call("list_programs", **target)["programs"]
                    assert program["remaining_runs"] == 1
                    call("start_task", **target, **task, grant=program["grant"])
            print("Closed the first MCP session. Reconnecting in read-only mode.")
            with client(BIN, local, read_only=True) as read:
                for name, target in zip(("local", "peer"), targets):
                    entry, = read("list_tasks", **target)["tasks"]
                    assert entry["task"] == task["task"]
                    deadline = time.monotonic() + 30
                    while not (status := read("task_status", **target, **task))["terminal"]:
                        if time.monotonic() > deadline:
                            raise TimeoutError(status)
                        time.sleep(0.1)
                    assert status["state"] == "succeeded", status
                    output = read("read_result", **target, **task, name="check.txt")
                    assert output["content"].startswith("shell syntax OK")
                    assert hashlib.sha256(output["content"].encode()).hexdigest() == output["digest"]
                    print(f"{name}  {output['content'].strip()}")
            for home in (local, remote):
                assert json.loads(run(home, "quota", "show"))["requests"]["attempts"] == 0
    print("2 verified results, 0 model calls.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="Path to the sundancer executable")
    BIN = parser.parse_args().binary.resolve(strict=True)
    if not __debug__:
        raise SystemExit("Run with Python assertions enabled")
    with tempfile.TemporaryDirectory(prefix="sundancer-agent-") as tmp:
        demo(Path(tmp))
