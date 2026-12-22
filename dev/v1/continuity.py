"""Interrupt only disposable controllers, leaving their scripted workers alive."""
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import shlex
import signal
import subprocess
import tempfile

from pipeline import NATIVE, Terminal, native, serve, until
from recovery import environment


def exercise(root):
    env = environment(root, "device")
    local = native(env, "node", "id")
    counts = root / "counts"
    gate = root / "go"
    counts.touch()
    source = root / "test.sh"
    source.write_text(f"""set -eu
echo "$1" >> {shlex.quote(str(counts))}
while ! test -f {shlex.quote(str(gate))}; do test -d {shlex.quote(str(root))} || exit 2; sleep 0.1; done
echo result > "$SUNDANCER_OUTPUT_DIR/result.txt"
""")

    def sd(*args, data=None):
        return json.loads(native(env, *args, data=data))

    def tickets(cmd="status"):
        return {c["id"]: c for c in sd("recovery", cmd)["controllers"]}

    def interrupt(key):
        until(lambda: key in counts.read_text().splitlines(), f"{key} worker")
        item = tickets()[key]
        assert item["state"] == "active"
        job = sd("job", "--json", "status", item["job"])
        assert job["state"] == "running" and job["id"].startswith(("pipeline-", "matrix-"))
        os.kill(job["pid"], signal.SIGKILL)
        assert sd("job", "--json", "wait", item["job"])["state"] == "failed"
        assert tickets()[key]["state"] == "interrupted"
        return item["job"]

    def graph(key):
        plan = {"mission": "demo", "id": key, "stages": [
            {"id": "test", "args": [key], "expect": ["result.txt"],
             "targets": [{"device": local, "grant": "once"}]}]}
        return sd("pipeline", "start", "-", data=json.dumps(plan))

    def matrix(key):
        return sd("matrix", "run", "--detach", "--id", key, "--mission", "demo", "--param",
                  "case=" + key, "--expect", "result.txt", "--target", local + ":once",
                  "--max-attempts", "1", "--into", root / key)

    with serve(env):
        cases = ["pipe", "paused", "held", "disabled", "auto", "service"]
        sd("grant", "add", "--peer", local, "--mission", "demo", "--id", "once", "--max-runs",
           str(len(cases)), "--script", source, "--interpreter", "/bin/sh", "--timeout", "120",
           "--arg", ",".join(cases), "--output", "result.txt")
        try:
            graph("pipe")
            old = interrupt("pipe")
            with ThreadPoolExecutor(max_workers=2) as pool:
                states = list(pool.map(tickets, ["run", "run"]))
            assert sum(s["pipe"]["state"] == "restarted" for s in states) == 1, states
            item = tickets()["pipe"]
            assert item["restarts"] == 1 and item["job"] != old, item
            gate.touch()
            until(lambda: sd("pipeline", "status", "pipe")["state"] == "succeeded", "collection")
            assert tickets("run").get("pipe", {}).get("state") != "restarted"
            print("Concurrent recoveries launched one replacement controller and one worker attempt.")
            gate.unlink()
            matrix("paused")
            interrupt("paused")
            sd("matrix", "pause", "paused")
            assert tickets("run")["paused"]["state"] == "paused"
            sd("matrix", "resume", "paused")
            gate.touch()
            until(lambda: sd("matrix", "status", "paused")["valid"] == 1, "paused matrix")
            gate.unlink()
            matrix("held")
            interrupt("held")
            (root / "held").rename(root / "original")
            (root / "held").mkdir()
            assert tickets("run")["held"]["state"] == "changed"
            (root / "held").rmdir()
            (root / "original").rename(root / "held")
            assert tickets("run")["held"]["state"] == "restarted"
            gate.touch()
            until(lambda: sd("matrix", "status", "held")["valid"] == 1, "matrix")
            print("Paused runs and replaced directories protected. Original attempts collected after resume.")
            gate.unlink()
            graph("disabled")
            interrupt("disabled")
            assert sd("recovery", "disable")["enabled"] is False
            assert not tickets("run")
            sd("recovery", "enable")
            assert not tickets()
            sd("pipeline", "resume", "disabled")
            gate.touch()
            until(lambda: sd("pipeline", "status", "disabled")["state"] == "succeeded", "manual resume")
            gate.unlink()
            graph("auto")
            interrupt("auto")
            with Terminal(env, command=[NATIVE]) as ui:
                until(lambda: tickets()["auto"]["restarts"] == 1, "TUI recovery")
                for command, expected in [("/recovery", "/pipeline auto"),
                                          ("/storage 0d", "Eligible after 0d"),
                                          ("/notifications", "Disabled"),
                                          ("/update", "/update check")]:
                    ui.send(command + "\r")
                    ui.expect(expected)
                    ui.close_sheet()
                ui.exit_twice()
            gate.touch()
            until(lambda: sd("pipeline", "status", "auto")["state"] == "succeeded", "final result")
            gate.unlink()
            graph("service")
            interrupt("service")
            proposed = sd("service", "install", "--dry-run")
            assert proposed["dry_run"] and not Path(proposed["path"]).exists()
            assert sd("notifications", "status")["enabled"] is False
            with subprocess.Popen([NATIVE, "service", "run"], env=env, text=True,
                                  stdout=subprocess.PIPE) as service:
                try:
                    until(lambda: tickets()["service"]["restarts"] == 1, "service recovery")
                    assert sd("service", "status")["running"]
                    duplicate = subprocess.run([NATIVE, "service", "run"], env=env, timeout=10,
                                               capture_output=True, text=True)
                    assert duplicate.returncode and "already" in duplicate.stderr
                finally:
                    service.terminate()
                    service.wait(timeout=10)
            assert not sd("service", "status")["running"]
            assert sd("node", "status")["state"] == "running"
            gate.touch()
            until(lambda: sd("pipeline", "status", "service")["state"] == "succeeded", "service collection")
            print("Foreground service recovered work, refused a duplicate and left the custom worker intact.")
            assert counts.read_text().splitlines() == cases
            assert sd("task", "programs")["programs"][0]["remaining_runs"] == 0
            print("Disabling recovery cleared tickets. Six original executions and exactly six charges.")
        finally:
            gate.touch()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        exercise(Path(folder))
