"""Run a batch on two temporary workers, close MCP and verify it in a new session."""
import argparse
import json
import os
from pathlib import Path
import tempfile
import time

import agent

HERE = Path(__file__).resolve().parent


def demo(root):
    env = {"HOME": str(root), "PATH": os.environ["PATH"]}
    local = dict(env, SUNDANCER_HOME=str(root / "local"))
    remote = dict(env, SUNDANCER_HOME=str(root / "remote"))
    owner = agent.run(local, "node", "id")
    peer = agent.run(remote, "node", "id")
    check = json.loads((HERE / "cluster-check.json").read_text())
    batch = json.loads((HERE / "cluster.json").read_text())
    with agent.worker(local, "--slots", "cpu=1") as address:
        invite = agent.run(local, "fleet", "invite", "--for", peer)
        agent.run(remote, "fleet", "join", "--via", address, "--no-mdns", data=invite)
        for home in (local, remote):
            agent.run(home, "grant", "add", "--mission", "lab", "--id", "bench",
                      "--peer", owner, "--script", str(HERE / "cluster.sh"),
                      "--interpreter", "/bin/sh", "--pool", "cpu", "--arg", "1..1024",
                      "--output", "report.txt", "--max-runs", "8", "--timeout", "30")
        with agent.worker(remote, "--slots", "cpu=1") as route:
            with agent.client(agent.BIN, local) as call:
                # Establish a direct return route without LAN discovery.
                program, = call("list_programs", device=peer, via=route)["programs"]
                assert program["digest"] == check["digest"] == batch["program"]["digest"]
                pool = call("inspect_pool", check=check)
                assert pool["summary"]["eligible"] == 2, pool
                print("Two workers match the pinned script. Submitting eight samples.")
                job = call("submit_cluster_job", id="squares", spec=batch)
            print("First session closed. Looking up the original reference in read-only mode.")
            with agent.client(agent.BIN, local, read_only=True) as read:
                activity = read("list_activity", mission="lab")
                assert any(item["ref"] == job["ref"] for item in activity["items"])
                key = {k: job["ref"][k] for k in ("id", "mission", "by")}
                deadline = time.monotonic() + 60
                while not (result := read("inspect_cluster_job", **key))["terminal"]:
                    if time.monotonic() >= deadline:
                        raise TimeoutError(result)
                    time.sleep(0.2)
                assert result["succeeded"] == result["attempts"] == 8, result
                devices = set()
                for index, (value,) in enumerate(batch["samples"]):
                    output = read("read_cluster_result", **key, sample=index, name="report.txt")
                    assert output["verified"] and output["content"] == f"{int(value) ** 2}\n"
                    devices.add(output["device"])
            for home in (local, remote):
                assert json.loads(agent.run(home, "quota", "show"))["requests"]["attempts"] == 0
    print(f"8 verified results from {len(devices)} worker(s), 8 attempts, 0 model calls.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="Path to the Sundancer 2.0 executable")
    agent.BIN = parser.parse_args().binary.resolve(strict=True)
    if not __debug__:
        raise SystemExit("Run with Python assertions enabled")
    with tempfile.TemporaryDirectory(prefix="sundancer-cluster-") as tmp:
        demo(Path(tmp))
