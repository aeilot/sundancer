"""Exercise actual mDNS and two terminals on an isolated, non-routed LAN."""
import argparse
import json
import os
from pathlib import Path
import secrets
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "dev/m6"))
from lab import docker
from terminal import Terminal, pair_in_terminals

COMPOSE = ["compose", "-p", "sd-nearby-" + secrets.token_hex(5),
           "-f", str(ROOT / "dev/m2/compose.yaml")]


def cli(node, *args):
    return docker(*COMPOSE, "exec", "-T", node, "sundancer", *args).stdout.strip()


def terminal(name, program="sundancer", home="/tmp/node"):
    return Terminal(command=["docker", *COMPOSE, "exec", "-e", "TERM=xterm-256color",
                             "-e", f"SUNDANCER_HOME={home}", name, program])


def same_host(local, remote):
    # A second private home gets a new key, but still shares all of mac's IPs.
    def other(*args):
        return docker(*COMPOSE, "exec", "-T", "-e", "SUNDANCER_HOME=/tmp/other",
                      "mac", "sundancer", *args).stdout.strip()

    assert other("node", "id") not in (local, remote)
    routes = json.loads(other("node", "discover", "--seconds", "5"))
    assert [r["endpoint"] for r in routes] == [remote], routes
    assert routes[0]["nearby_pairing"] is True
    print("Second workspace excluded its own host and found the other machine.")


def pair(owner, guest, decision):
    accept = decision == "accept"
    mac = cli("mac", "node", "id")
    arch = cli("arch", "node", "id")
    for panel in (owner, guest):
        panel.send("/pair\r")
        panel.expect("Pair device")
    guest.expect(mac[:10] + "…", seconds=25)
    if decision == "decline":
        same_host(mac, arch)
    guest.settle()
    assert "sd1." not in guest.screen() and "Invitation only" not in guest.screen()
    guest.send("\r")
    guest.expect("Join nearby fleet?")
    guest.expect(mac)
    guest.expect(arch)
    guest.send("y")
    owner.expect("Request received")
    owner.expect("Incoming request")
    owner.settle()
    assert owner.screen().count(arch[:10] + "…") == 1
    if decision == "close":
        owner.close_sheet()
        guest.expect("The owner is not accepting requests")
        assert "declined" not in guest.screen()
    else:
        owner.send("r")
        owner.expect("Review nearby request")
        owner.expect(arch)
        owner.expect(mac)
        owner.send("y" if accept else "n")
    if accept:
        owner.expect("Device paired")
        guest.expect("Paired with")
    elif decision == "decline":
        owner.expect("Request declined")
        guest.expect("Request declined by the owner")
    for service in ("mac", "arch"):
        roster = json.loads(cli(service, "fleet", "members"))
        assert len(roster["members"]) == (2 if accept else 1)
        assert json.loads(cli(service, "grant", "list")) == []
        if accept:
            assert roster["owner"] == mac
    return mac, arch


def compatibility():
    # Use the released executable for both the old UI and the background worker.
    with terminal("mac", "sundancer-old") as owner, terminal("arch") as guest:
        owner.send("/pair\r")
        owner.expect("sd1.")
        owner.settle()
        token = "sd1." + "".join(owner.screen().split("sd1.", 1)[1].split("Check the full", 1)[0].split())
        with terminal("mac") as upgraded:
            upgraded.send("/pair\r")
            upgraded.expect("This worker supports invitations only")
            upgraded.expect("C Copy invitation")
            upgraded.close_sheet()
            upgraded.exit_twice()
        guest.send("/pair\r")
        guest.expect("Invitation only", seconds=25)
        guest.send("\r")
        guest.expect("Use an invitation")
        guest.send("y")
        guest.settle()
        assert "Use an invitation" in guest.screen()
        guest.close_sheet()
        guest.close_sheet()
        guest.send("\x1b[200~" + token + "\x1b[201~\r")
        guest.expect("Join this fleet?")
        guest.expect(cli("mac", "node", "id"))
        guest.send("y")
        owner.expect("Request received")
        owner.send("r")
        owner.expect("Review pairing request")
        owner.expect(cli("arch", "node", "id"))
        owner.send("y")
        guest.expect("Paired with")
        for service in ("mac", "arch"):
            assert len(json.loads(cli(service, "fleet", "members"))["members"]) == 2
            program = "sundancer-old" if service == "mac" else "sundancer"
            grants = docker(*COMPOSE, "exec", "-T", service, program, "grant", "list")
            assert json.loads(grants.stdout) == []
        owner.exit_twice()
        guest.exit_twice()
        print("Old local worker detected. Old peer marked invitation-only. Reviewed 1.3 → current invitation succeeded.")

    def reversed_roles(service):
        program = "sundancer-old" if service == "mac" else "sundancer"
        return terminal(service, program, home="/tmp/reverse")

    pair_in_terminals("arch", "mac", terminal=reversed_roles)
    print("Reviewed current → 1.3 invitation also succeeded.")


def test():
    with terminal("mac") as owner, terminal("arch") as guest:
        pair(owner, guest, "decline")
        print("Both full identities visible. Rejection kept both rosters unchanged.")
        pair(owner, guest, "close")
        print("Closing the window reported unavailability without claiming a refusal.")
        mac, arch = pair(owner, guest, "accept")
        print("Paired over mDNS without an invitation. No grants created.")
        guest.expect("Enter   Set up")
        guest.send("\r")
        guest.expect("N Rename", seconds=24)
        guest.send("n")
        guest.expect("Local nickname")
        guest.send("studio\r")
        guest.expect("Device   /   @studio")
        guest.close_sheet()
        print("Post-pairing setup and local nickname passed.")
        owner.send("/fleet\r")
        owner.expect("online", seconds=24)
        owner.close_sheet()
        for service, peer in (("mac", arch), ("arch", mac)):
            ping = json.loads(cli(service, "remote", "--to", peer, "ping"))
            assert ping["endpoint"] == peer and ping["resources"]["memory_mib"] > 0
        owner.exit_twice()
        guest.exit_twice()
        print("Both nodes authenticated the other and returned hardware observations.")


if __name__ == "__main__":
    if not __debug__ or not Path(os.environ["SUNDANCER_BIN"]).is_absolute():
        raise SystemExit("Enable assertions and set SUNDANCER_BIN to the absolute Linux executable")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--legacy-bin", type=Path, help="exercise manual pairing with the 1.3.0 Linux binary")
    args = parser.parse_args()
    if args.legacy_bin:
        os.environ["SUNDANCER_LEGACY_BIN"] = str(args.legacy_bin.resolve(strict=True))
        COMPOSE.extend(["-f", str(ROOT / "dev/v1/legacy-pair.yaml")])
    try:
        docker(*COMPOSE, "up", "-d", "--wait", "mac", "arch")
        if args.legacy_bin:
            compatibility()
        else:
            test()
    finally:
        docker(*COMPOSE, "down", "--volumes", "--remove-orphans")
