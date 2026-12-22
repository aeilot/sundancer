"""Restart only the default idle worker in a disposable workspace."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

from pipeline import NATIVE, Terminal, native, serve, until


def exercise(root, legacy):
    env = dict(HOME=str(root), PATH=os.environ["PATH"], TERM="xterm-256color",
               SUNDANCER_HOME=str(root / "home"))

    def run(*args):
        return json.loads(native(env, *args))

    def status():
        return run("node", "status")

    def refuse(part):
        result = subprocess.run([NATIVE, "restart"], env=env, capture_output=True, text=True, timeout=20)
        assert result.returncode and part in result.stderr, result

    def stop(job):
        native(env, "job", "cancel", job)
        until(lambda: run("job", "--json", "status", job)["state"] not in ("running", "starting"), "stop")

    identity = native(env, "node", "id")
    assert status()["state"] == "stopped"
    with serve(env):
        assert not status()["job"]
        refuse("foreground")
        assert status()["state"] == "running"

    try:
        # Deliberately use the correct-looking name for an unrelated job.
        native(env, "job", "start", "--id", "node-123456789", "--", "/bin/sleep", "60")
        if legacy:
            with Terminal(env, command=[legacy]) as ui:
                ui.send("/node\r")
                ui.expect("Serving as")
                ui.exit_twice()
            previous = status()
            assert previous["version"] == "1.3.0" and previous["job"], previous
        initial = run("node", "restart")
        assert initial["endpoint"] == identity and initial == status() and initial["nearby_pairing"]
        assert initial["version"] == initial["cli_version"]
        with Terminal(env, command=[NATIVE]) as ui:
            ui.send("/restart\r")
            ui.expect("Restart local worker?")
            ui.close_sheet()
            assert status() == initial
            # A second terminal restarted the worker after we opened the
            # confirmation. The old approval cannot replace the new job.
            ui.send("/restart\r")
            ui.expect("Restart local worker?")
            changed = run("restart")
            assert changed["job"] != initial["job"]
            ui.send("y")
            ui.expect("worker changed")
            assert status() == changed
            ui.send("/restart\r")
            ui.expect("Restart local worker?")
            ui.send("y")
            ui.expect("Worker ready")
            ui.exit_twice()
        next_worker = status()
        assert next_worker["endpoint"] == identity and next_worker["job"] != changed["job"]
        assert run("job", "--json", "status", "node-123456789")["state"] == "running"
        script = root / "wait.sh"
        script.write_text("sleep 3; echo ok > result.txt\n")
        native(env, "grant", "add", "--mission", "demo", "--id", "check", "--peer", identity,
               "--script", str(script), "--interpreter", "/bin/sh", "--output", "result.txt", "--max-runs", "2")
        run("task", "start", "--mission", "demo", "--grant", "check", "--id", "busy")
        refuse("active tasks")
        assert status() == next_worker
        until(lambda: run("task", "list")["tasks"][0]["state"] == "succeeded", "busy task")
        updated = run("restart")
        assert updated["job"] != next_worker["job"]
        assert run("task", "programs")["programs"][0]["remaining_runs"] == 1
        assert run("task", "list")["tasks"][0]["state"] == "succeeded"
        print("Restart preserved identity, grant and result. Stale approval, foreground, busy and unrelated jobs protected.")
    finally:
        for job in run("job", "--json", "list"):
            if job["state"] in ("starting", "running"):
                stop(job["id"])


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Enable assertions")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--legacy-bin", type=Path)
    with tempfile.TemporaryDirectory() as temp:
        exercise(Path(temp), parser.parse_args().legacy_bin)
