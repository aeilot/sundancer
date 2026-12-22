"""Review and run a dependency graph with a native or container worker."""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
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


def native(env, *args, data=None, timeout=30, binary=NATIVE):
    return subprocess.check_output([binary, *args], env=env, text=True, input=data, timeout=timeout).strip()


@contextlib.contextmanager
def serving_process(env, binary=NATIVE):
    with subprocess.Popen([binary, "node", "serve", "--bind", "127.0.0.1:0", "--no-mdns"],
                          env=env, stdout=subprocess.PIPE, text=True) as worker:
        try:
            yield worker, json.loads(worker.stdout.readline())["addresses"][0]
        finally:
            worker.terminate()


@contextlib.contextmanager
def serve(env, binary=NATIVE):
    with serving_process(env, binary) as (_, address):
        yield address


@contextlib.contextmanager
def peer(root, container, binary=NATIVE):
    if not container:
        env = dict(HOME=str(root), SUNDANCER_HOME=str(root / "peer"), PATH=os.environ["PATH"])
        with serve(env, binary) as address:
            yield address, lambda *args: native(env, *args, binary=binary), str(ROOT / "examples/throughput.sh")
        return
    try:
        docker(*COMPOSE, "up", "-d", "--wait", "arch")
        address = docker(*COMPOSE, "port", "--protocol", "udp", "arch", "7400").stdout.strip()
        assert re.fullmatch(r"127\.0\.0\.1:\d+", address)
        docker(*COMPOSE, "exec", "-d", "arch", "sh", "-c",
               "exec sundancer node serve --bind 0.0.0.0:7400 --no-mdns >/tmp/worker.log 2>&1")
        until(lambda: docker(*COMPOSE, "exec", "-T", "arch", "test", "-s",
                             "/tmp/node/runtime/control.json", check=False).returncode == 0, "worker")
        yield address, linux, "/examples/throughput.sh"
    finally:
        docker(*COMPOSE, "down", "--volumes", "--remove-orphans")


def accelerator(root):
    """Check vendor selection and actual compute separately, with no CPU fallback."""
    vendor, backend = ("apple", "Metal") if sys.platform == "darwin" else ("nvidia", "CUDA")
    script = ROOT / "crates/cli/assets/accelerator.py"
    assert script.read_bytes() == (ROOT / "examples/accelerator.py").read_bytes()
    env = dict(HOME=str(root), SUNDANCER_HOME=str(root / "gpu"), PATH=os.environ["PATH"])
    with serve(env):
        owner = native(env, "node", "id")
        native(env, "grant", "add", "--mission", "ffn", "--id", "gpu", "--peer", owner,
               "--script", script, "--interpreter", sys.executable, "--max-runs", "1",
               "--arg", "1..10", "--timeout", "120", "--output", "benchmark.json")
        stage = dict(id="measure", targets=[dict(device="@local", grant="gpu")], args=["1"],
                     digest=hashlib.sha256(script.read_bytes()).hexdigest(), expect=["benchmark.json"],
                     requires=dict(runtime="python", gpu="nvidia" if vendor == "apple" else "apple"))
        spec = dict(id="check", mission="ffn", stages=[stage])

        def pipeline(*args, data=None):
            return json.loads(native(env, "pipeline", *args, data=data))

        excluded = pipeline("preview", "-", data=json.dumps(spec))["stages"]["measure"]
        assert excluded["preferred"] is None and "GPU" in excluded["candidates"][0]["reason"]
        stage["requires"]["gpu"] = vendor
        allowed = pipeline("preview", "-", data=json.dumps(spec))["stages"]["measure"]
        assert allowed["preferred"]["device"] == owner and allowed["candidates"][0]["remaining"] == 1
        pipeline("start", "-", data=json.dumps(spec))

        def completed():
            state = pipeline("status", "check")
            if state["state"] in ("pending", "running", "waiting"):
                return None
            assert state["state"] == "succeeded", state
            return state["stages"]["measure"]["attempts"]

        attempt, = until(completed, "GPU result", timeout=150)
        output = pipeline("read", "check", "measure", "benchmark.json")
        assert hashlib.sha256(output["content"].encode()).hexdigest() == output["digest"]
        data = json.loads(output["content"])
        assert data["backend"] == backend and data["checked_against_cpu"]
        assert data["task"] == attempt["id"] and data["attempt"] == attempt["receipt"]["attempt_id"]
        assert attempt["receipt"]["verified"] and attempt["receipt"]["benchmark"]["throughput"] > 0
        print(f"Verified {backend} on {data['hardware']}, CPU reference, vendor filter and SHA-256.")


def exercise(root, container):
    env = dict(HOME=str(root), SUNDANCER_HOME=str(root / "controller"), PATH=os.environ["PATH"],
               TERM="xterm-256color")
    with peer(root, container) as (address, remote, script), serve(env):
        controller = native(env, "node", "id")
        worker = remote("node", "id")
        invitation = remote("fleet", "invite", "--for", controller)
        native(env, "fleet", "join", "--via", address, "--no-mdns", data=invitation + "\n")
        cpu = ROOT / "examples/throughput.sh"
        digest = hashlib.sha256(cpu.read_bytes()).hexdigest()
        for run, path in ((lambda *a: native(env, *a), str(cpu)), (remote, script)):
            grant = json.loads(run("grant", "add", "--mission", "bench", "--id", "cpu",
                                   "--script", path, "--interpreter", "/bin/sh", "--arg", "1..3",
                                   "--peer", controller, "--max-runs", "2", "--output", "benchmark.json",
                                   "--timeout", "30"))
            assert grant["digest"] == digest

        with Terminal(env, command=[NATIVE]) as panel:
            panel.send(f"/name @{worker[:8]} arch\r")
            panel.expect("Device name updated.")
            panel.exit_twice()

        spec = json.loads((ROOT / "examples/pipeline.json").read_text())
        for step in spec["stages"]:
            step["digest"] = digest
        with client(NATIVE, env, read_only=True) as read:
            plan = read("preview_pipeline", spec=spec)
            assert plan["max_agent_calls"] == 0 and plan["max_task_attempts"] == 3
            assert plan["budget"]["status"] == "sufficient" and plan["budget"]["matched"] == 3
            assert plan["stages"]["worker"]["preferred"]["device"] == worker
            resources = read("list_programs", device=worker)["capabilities"]
            print("Worker", resources["os"], resources["arch"], resources["resources"]["memory_mib"], "MiB")
            if container:
                assert resources["os"] == "linux"
        path = root / "reviewed graph.json"
        # First route all three stages to a single two-use grant. A
        # dependency does not create another allowance. Reading to the end
        # and pressing Y must not start a partial graph.
        blocked = json.loads(json.dumps(spec))
        blocked["stages"][0]["targets"] = blocked["stages"][1]["targets"]
        path.write_text(json.dumps(blocked))
        with Terminal(env, command=[NATIVE]) as panel:
            panel.send(f"/pipeline start {shlex.quote(str(path))}\r")
            panel.expect("Insufficient grant budget")
            panel.expect("2 / 3 first attempts")
            panel.send("\x1b[Fy")
            panel.settle()
            assert "Y Start pipeline" not in panel.screen()
            assert json.loads(native(env, "pipeline", "list")) == []
            panel.close_sheet()
            panel.exit_twice()
        path.write_text(json.dumps(spec))
        with Terminal(env, command=[NATIVE]) as panel:
            panel.send(f"/pipeline start {shlex.quote(str(path))}\r")
            panel.expect("Review pipeline")
            panel.expect("3 task attempts and 0 agent calls")
            panel.expect("3 / 3 first attempts")
            panel.expect("Preferred   @local")
            panel.resize(40, 14)
            panel.expect("Read to end")
            panel.send("y")
            panel.settle()
            assert json.loads(native(env, "pipeline", "list")) == []
            panel.resize(120, 34)
            # An edited file must never change the operation being confirmed.
            path.write_text("{}")
            panel.send("\x1b[F")
            panel.expect("Y Start pipeline")
            panel.send("y")
            panel.expect("Pipeline   /   bench")
            panel.close_sheet()
            panel.exit_twice()
        with client(NATIVE, env, read_only=True) as read:
            def done():
                p = read("pipeline_status", id="bench")
                if p["state"] in ("failed", "skipped", "needs_review"):
                    raise AssertionError(p)
                return p if p["state"] == "succeeded" else None
            report = until(done, "pipeline controller", timeout=50)
            stages = report["stages"]
            assert all(len(s["attempts"]) == 1 for s in stages.values())
            for name, step in stages.items():
                receipt = step["attempts"][0]["receipt"]
                output = read("read_pipeline_result", id="bench", stage=name, name="benchmark.json")
                assert hashlib.sha256(output["content"].encode()).hexdigest() == output["digest"]
                assert receipt["verified"] and receipt["benchmark"]["throughput"] > 0
            assert stages["repeat"]["attempts"][0]["created_ms"] >= max(
                stages[s]["attempts"][0]["receipt"]["updated_ms"] for s in ("host", "worker"))
            history = read("list_activity", mission="bench")
            assert not history["unavailable"]
            parent, = history["items"]
            assert parent["kind"] == "pipeline" and len(parent["tasks"]) == 3
            assert {t["id"] for t in parent["tasks"]} == {s["attempts"][0]["id"] for s in stages.values()}
        with Terminal(env, command=[NATIVE]) as panel:
            panel.send("/activity bench\r")
            panel.expect("Activity")
            panel.expect("3 / 3 stages")
            panel.close_sheet()
            panel.send("/pipeline bench\r")
            panel.expect("Verified")
            panel.close_sheet()
            panel.send("/pipeline read bench worker benchmark.json\r")
            panel.expect("SHA-256")
            panel.expect("throughput")
            panel.exit_twice()
        for run in (lambda *a: native(env, *a), remote):
            assert json.loads(run("quota", "show"))["requests"]["attempts"] == 0
        print("TUI review, restart, three CPU measurements, verified artifacts and read-only history passed.")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run with assertions enabled")
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--linux", action="store_true", help="Use the Linux Docker worker from SUNDANCER_BIN")
    mode.add_argument("--gpu", action="store_true", help="Use this Python's NumPy and PyTorch on Metal or CUDA")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="sundancer-pipeline-") as name:
        if args.gpu:
            accelerator(Path(name))
        else:
            exercise(Path(name), args.linux)
