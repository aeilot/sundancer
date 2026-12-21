"""Compare a native macOS/Linux process with an isolated Linux worker over loopback UDP."""
import argparse
import json
import os
from pathlib import Path
import platform
import re
import secrets
import subprocess
import tempfile

from lab import docker, until
from verify import verify

COMPOSE = ["compose", "-p", "sundancer-host-" + secrets.token_hex(6),
           "-f", "dev/m2/compose.yaml", "-f", "dev/m6/host.yaml"]
NATIVE = Path(os.getenv("SUNDANCER_NATIVE_BIN", "target/debug/sundancer")).resolve()


def linux(*args):
    return docker(*COMPOSE, "exec", "-T", "arch", "sundancer", *args).stdout.strip()


def compare(home, dest, repeats):
    # Never mount the host's Sundancer home in the lab. Pair over the same
    # direct QUIC path a second physical machine would use.
    env = dict(HOME=str(home), SUNDANCER_HOME=str(home), PATH=os.environ["PATH"])

    def native(*args, data=None, timeout=30):
        return subprocess.check_output([NATIVE, *args], env=env, text=True, input=data,
                                       timeout=timeout).strip()

    docker(*COMPOSE, "up", "-d", "--wait", "arch")
    address = docker(*COMPOSE, "port", "--protocol", "udp", "arch", "7400").stdout.strip()
    assert re.fullmatch(r"127\.0\.0\.1:\d+", address), address
    worker = linux("node", "id")
    controller = native("node", "id")
    docker(*COMPOSE, "exec", "-d", "arch", "sh", "-c",
           "exec sundancer node serve --bind 0.0.0.0:7400 --no-mdns >/tmp/worker.log 2>&1")
    until(lambda: docker(*COMPOSE, "exec", "-T", "arch", "test", "-s",
                         "/tmp/node/runtime/control.json", check=False).returncode == 0, "worker")
    invitation = linux("fleet", "invite", "--for", controller)
    native("fleet", "join", "--via", address, "--no-mdns", data=invitation + "\n")
    native("remote", "--to", worker, "--no-mdns", "ping")
    print(f"Paired {platform.system()} with Linux over {address}. Reused the saved route.")

    linux("snapshot", "create", "--name", "portable", "--file", "run.sh=/examples/throughput.sh")
    share = json.loads(linux("snapshot", "share", "portable", "--peer", controller))
    pull = ("snapshot", "pull", "--name", "portable", "--from", worker,
            "--share", share["id"], "--no-mdns")
    first, second = (json.loads(native(*pull)) for _ in range(2))
    assert first["manifest"] == second["manifest"] == share["manifest"]
    assert first["downloaded_objects"] == second["reused_objects"] == 1
    assert second["downloaded_objects"] == 0
    linux("snapshot", "revoke", share["id"])
    assert json.loads(native("grant", "list")) == []
    print("Transferred a single snapshot object, reused it, then revoked the read grant.")
    for run in [native, linux]:
        run("snapshot", "verify", "portable", "--exact")
        run("grant", "add", "--id", "cpu", "--mission", "compare", "--peer", controller,
            "--snapshot", "portable", "--run", "run.sh", "--interpreter", "/bin/sh",
            "--arg", "1..10", "--timeout", "30", "--max-runs", str(10 * repeats),
            "--output", "benchmark.json")

    child = subprocess.Popen([NATIVE, "node", "serve", "--bind", "127.0.0.1:0", "--no-mdns"],
                             text=True, env=env, stdout=subprocess.PIPE)
    try:
        assert json.loads(child.stdout.readline())["endpoint"] == controller
        args = ("matrix", "run", "--mission", "compare", "--id", "host",
                "--target", controller + ":cpu", "--target", worker + ":cpu", "--each-target",
                "--param", "mib=1..10", "--repeats", str(repeats), "--max-attempts", "1",
                "--concurrency", "2", "--per-device", "1", "--expect", "benchmark.json",
                "--into", str(dest), "--no-mdns")
        plan = json.loads(native(*args, "--plan"))
        assert plan["samples"] == 20 * repeats and plan["model_calls"] == 0
        assert plan["programs"][worker]["os"] == "linux"
        assert plan["programs"][controller]["os"] == {"Darwin": "macos", "Linux": "linux"}[platform.system()]
        print(f"Approved a common snapshot. Running {20 * repeats} samples in {dest}")
        native(*args, timeout=300)
        native("matrix", "report", "host", "--write")
        for run in [native, linux]:
            usage = json.loads(run("quota", "show"))
            assert usage["turns"] == usage["requests"]["attempts"] == 0
        verify(json.loads((dest / "report.json").read_text()),
               {controller: platform.system(), worker: "Linux"}, repeats, dest)
        print("PASS  Native host and Linux container. Zero model calls.")
    finally:
        child.terminate()
        child.wait(timeout=10)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run with assertions enabled")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--into", type=Path, required=True, help="New directory for raw samples and reports")
    parser.add_argument("--repeats", type=int, choices=range(1, 6), default=5)
    args = parser.parse_args()
    destination = args.into.resolve()
    destination.mkdir(parents=True, exist_ok=False)
    with tempfile.TemporaryDirectory(prefix="sundancer-native-") as folder:
        try:
            compare(Path(folder), destination, args.repeats)
        finally:
            docker(*COMPOSE, "down", "--timeout", "1")
