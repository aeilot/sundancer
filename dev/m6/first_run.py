"""Pair two pristine homes from real terminals without prestarting any node."""
import json
import os
from pathlib import Path

from lab import docker
from terminal import Terminal, pair_in_terminals


def run():
    # Use the exact three commands distributed in each archive. Skip the
    # separate, optional GPU portion of the guide.
    commands = Path("docs/quick-start.md").read_text().splitlines()
    grants = [s for s in commands if s.startswith("/grant compare ")]
    assert len(grants) == 2
    run_line, = [s for s in commands if s.startswith("/run compare ")]
    project = f"sundancer-boot-{os.getpid()}"
    compose = ["compose", "-p", project, "-f", "dev/m2/compose.yaml"]

    def command(node, *args):
        return docker(*compose, "exec", "-T", node, "sundancer", *args).stdout.strip()

    def terminal(node):
        return Terminal(command=["docker", *compose, "exec", "-e", "TERM=xterm-256color",
                                 node, "sundancer"])

    try:
        docker(*compose, "up", "-d", "--wait")
        for node in ("mac", "arch"):
            docker(*compose, "exec", "-T", node, "test", "!", "-e", "/tmp/node")
        pair_in_terminals("mac", "arch", terminal=terminal)

        mac = command("mac", "node", "id")
        for node, grant in zip(("mac", "arch"), grants):
            jobs = json.loads(command(node, "job", "list", "--json"))
            assert len(jobs) == 1 and jobs[0]["state"] == "running", jobs
            assert jobs[0]["id"].startswith("node-"), jobs
            script = grant + "\r"
            with terminal(node) as ui:
                if node == "arch":
                    ui.send("/name @" + mac[:8] + " mac\r")
                    ui.expect("Device name updated")
                ui.send(script)
                ui.expect("Allow a script on this device?")
                ui.expect("No OS sandbox.")
                ui.expect("SHA-256")
                ui.expect(mac)
                ui.close_sheet()
                assert not json.loads(command(node, "grant", "list"))
                ui.send(script)
                ui.expect("Allow a script on this device?")
                ui.send("y")
                ui.expect("Granted cpu")
                ui.send("/grants here\r")
                ui.expect("Grants on this device")
                ui.expect("issued")
                ui.exit_twice()
        print("Both workers came up on demand and outlived their terminals.")

        with terminal("mac") as ui:
            ui.send(run_line + "\r")
            ui.expect("Review plan", 30)
            ui.expect("12 samples")
            ui.expect("SHA-256")
            ui.send("y")
            ui.expect("matrix-first")
            ui.exit_twice()
        with terminal("mac") as ui:
            ui.expect("Complete", 40)
            ui.expect("PER DEVICE")
            ui.send("/report\r")
            ui.expect("12 / 12 verified")
            ui.expect("@arch / @local")
            ui.close_sheet()
            ui.send("/save quick\r")
            ui.expect("Saved quick")
            ui.send("/run quick --id replay\r")
            ui.expect("Review plan", 30)
            ui.expect("12 samples")
            ui.send("y")
            ui.expect("matrix-replay")
            ui.expect("Complete", 45)
            ui.exit_twice()
        for run_id in ("first", "replay"):
            report = json.loads(command("mac", "matrix", "report", run_id))
            assert report["verified"] == report["summary"]["attempts"] == 12
            assert len(report["comparisons"]) == 3
            assert [d["valid"] for d in report["summary"]["devices"]] == [6, 6]
        for node in ("mac", "arch"):
            usage = json.loads(command(node, "quota", "show"))
            assert usage["turns"] == usage["requests"]["attempts"] == 0
            with terminal(node) as ui:
                ui.send("/revoke cpu\r")
                ui.expect("Revoke this script grant?")
                ui.send("y")
                ui.expect("Revoked cpu")
                ui.exit_twice()
            assert json.loads(command(node, "grant", "list"))[0]["revoked_ms"]
        assert json.loads(command("mac", "matrix", "report", "first"))["verified"] == 12
        print("PASS  First run from the guide and one workflow replay. "
              "24 samples, three ratios per run, zero requests and both grants revoked.")
    finally:
        docker(*compose, "down", "--timeout", "1")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run with assertions enabled")
    target = os.getenv("SUNDANCER_TARGET", "aarch64-unknown-linux-musl")
    binary = Path(os.getenv("SUNDANCER_BIN", f"target/{target}/debug/sundancer")).resolve()
    if not binary.is_file():
        raise SystemExit("Build the Linux binary first with sh dev/m6/demo.sh")
    os.environ["SUNDANCER_BIN"] = str(binary)
    run()
