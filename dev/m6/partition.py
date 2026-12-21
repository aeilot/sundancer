"""Exercise a real 1+2 partition, with multicast disabled on all three voters."""
import json
import os
from pathlib import Path

from lab import docker, until

PROJECT = f"sundancer-partition-{os.getpid()}"
COMPOSE = ["compose", "-p", PROJECT, "-f", "dev/m2/compose.yaml", "--profile", "quorum"]
NODES = ("mac", "arch", "third")
NETWORK = PROJECT + "_lab"


def command(service, *args, **kwargs):
    return docker(*COMPOSE, "exec", "-T", service, "sundancer", *args, **kwargs)


def parsed(service, *args, **kwargs):
    return json.loads(command(service, *args, **kwargs).stdout)


def status(service):
    return parsed(service, "mission", "status", "partition")


def attempts(service):
    return sorted(item["attempt"] for item in status(service)["assignments"])


def run():
    docker(*COMPOSE, "up", "-d", "--wait")
    ids = {n: command(n, "node", "id").stdout.strip() for n in NODES}
    containers = {n: docker(*COMPOSE, "ps", "-q", n).stdout.strip() for n in NODES}
    addresses = {}
    for n in NODES:
        data = json.loads(docker("inspect", containers[n]).stdout)[0]
        networks = data["NetworkSettings"]["Networks"]
        assert list(networks) == [NETWORK] and not data["HostConfig"]["PortBindings"]
        addresses[n] = networks[NETWORK]["IPAddress"] + ":7400"
    for n in NODES:
        if n != "mac":
            invitation = command("mac", "fleet", "invite", "--for", ids[n]).stdout
            command(n, "fleet", "join", "--no-mdns", "--via", addresses["mac"],
                    stdin=invitation)
        docker(*COMPOSE, "exec", "-d", n, "sh", "-c",
               "exec sundancer node serve --bind 0.0.0.0:7400 --no-mdns >/tmp/node.log 2>&1")
        until(lambda: docker(*COMPOSE, "exec", "-T", n, "test", "-s",
                             "/tmp/node/runtime/control.json", check=False).returncode == 0,
              "node start")
    for n in NODES[1:]:
        command("mac", "remote", "--no-mdns", "--via", addresses[n], "--to", ids[n], "ping")
        command("mac", "remote", "--no-mdns", "--to", ids[n], "ping")
    print("Three identities paired over explicit private addresses. Cached routes work without mDNS.")
    command("arch", "mission", "allow", "--mission", "partition", "--peer", ids["mac"])
    for controller in ("mac", "arch"):
        command("third", "grant", "add", "--mission", "partition", "--peer", ids[controller],
                "--id", controller, "--script", "/examples/throughput.sh",
                "--interpreter", "/bin/sh", "--arg", "1..2", "--output", "benchmark.json",
                "--timeout", "30", "--max-runs", "1")
    created = parsed("mac", "mission", "create", "--id", "partition",
                     "--member", ids["arch"], "--member", ids["third"],
                     "--route", ids["arch"] + "=" + addresses["arch"],
                     "--route", ids["third"] + "=" + addresses["third"])
    assert created["leader"] == ids["mac"] and len(created["voters"]) == 3

    def ready():
        return all((s := command(n, "mission", "status", "partition", check=False)).returncode == 0
                   and len(json.loads(s.stdout)["voters"]) == 3 for n in NODES)
    until(ready, "all voters to join")

    def assign(controller, num, wait):
        return command(controller, "mission", "assign", "--mission", "partition",
                       "--device", ids["third"], "--grant", controller, "--task", "t" + num,
                       "--attempt", "a" + num, "--wait", str(wait), "--", num, check=False)

    docker("network", "disconnect", NETWORK, containers["mac"])
    print("Original leader disconnected at the network interface.")
    def election():
        s = status("arch")
        return (s["term"] > created["term"] and s.get("leader") in (ids["arch"], ids["third"])
                and s["leader"])
    leader = until(election, "majority election")
    refused = assign("mac", "1", 2)
    assert refused.returncode and "NO_QUORUM" in refused.stderr, refused
    assert attempts("mac") == []
    committed = assign("arch", "2", 10)
    assert committed.returncode == 0 and json.loads(committed.stdout)["fresh"], committed

    def completed(count):
        jobs = parsed("third", "job", "list", "--json")
        return len(jobs) == count and all(j["state"] == "succeeded" for j in jobs)
    until(lambda: completed(1), "majority's job to finish")
    assert attempts("third") == ["a2"]
    print("Minority refused. Majority elected", next(n for n in NODES if ids[n] == leader),
          "and ran exactly one job.")
    docker("network", "connect", "--alias", "mac", NETWORK, containers["mac"])
    until(lambda: status("mac").get("leader") == leader and attempts("mac") == ["a2"],
          "old leader to catch up and discard its uncommitted entry", timeout=45)
    assert completed(1)
    for fresh in (True, False):
        result = assign("mac", "1", 10)
        assert not result.returncode and json.loads(result.stdout)["fresh"] == fresh, result
    until(lambda: completed(2) and all(attempts(n) == ["a1", "a2"] for n in NODES),
          "identical committed work on all voters")
    print("PASS  Three voters agree. Two unique attempts, two jobs, no duplicate on replay.")


if __name__ == "__main__":
    target = os.environ.get("SUNDANCER_TARGET", "aarch64-unknown-linux-musl")
    binary = Path(os.environ.get("SUNDANCER_BIN", f"target/{target}/debug/sundancer")).resolve()
    if not binary.is_file():
        raise SystemExit("Build the Linux binary first with sh dev/m6/demo.sh")
    os.environ["SUNDANCER_BIN"] = str(binary)
    try:
        run()
    finally:
        docker(*COMPOSE, "down", "--timeout", "1")
