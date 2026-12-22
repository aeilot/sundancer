"""Exercise read-only recovery against disposable workers. No model, LAN peer or GPU needed."""
import argparse
import json
import os
from pathlib import Path
import shlex
import signal
import sqlite3
import subprocess
import tempfile

from pipeline import NATIVE, Terminal, native, serve, serving_process, until


def environment(root, name):
    return dict(HOME=str(root), PATH=os.environ["PATH"], TERM="xterm-256color",
                SUNDANCER_HOME=str(root / name),
                **{f"SUNDANCER_{agent}_BIN": str(root / "missing")
                   for agent in ("CODEX", "CLAUDE", "GEMINI", "OPENCODE")})


def follows(env):
    db = Path(env["SUNDANCER_HOME"]) / "runtime" / "following.db"
    with sqlite3.connect(f"file:{db}?mode=ro", uri=True) as connection:
        return [row[0] for row in connection.execute("SELECT item FROM following ORDER BY item")]


def approve(ui):
    ui.send("\x1b[F")
    ui.settle()
    ui.send("y")


def exercise(root):
    env = environment(root, "controller")
    peer = environment(root, "peer")
    owner = native(env, "node", "id")
    worker = native(peer, "node", "id")
    log = root / "launch-count"
    gate = root / "gate"
    source = root / "hold.sh"
    source.write_text(f"""set -eu
printf 'one\\n' >> {shlex.quote(str(log))}
while ! test -f {shlex.quote(str(gate))}; do sleep 0.1; done
printf 'complete\\n' > "$SUNDANCER_OUTPUT_DIR/done.txt"
""")

    def start(ui, label, key):
        ui.send(f"/task @{label} daily once {key}\r")
        ui.expect("Start direct task?")
        approve(ui)
        ui.expect(f"Stop with /cancel @{label} daily {key}", 20)
        assert follows(env) == [key]

    def grant(host):
        native(host, "grant", "add", "--peer", owner, "--mission", "daily",
               "--id", "once", "--max-runs", "1", "--timeout", "180",
               "--script", source, "--interpreter", "/bin/sh", "--output", "done.txt")

    try:
        with serve(env):
            with Terminal(env, command=[NATIVE]) as ui:
                with serving_process(peer) as (process, original):
                    invite = native(peer, "fleet", "invite", "--for", owner)
                    native(env, "fleet", "join", "--via", original, "--no-mdns", data=invite + "\n")
                    grant(peer)
                    ui.send(f"/name @{worker[:8]} station\r")
                    ui.expect("Device name updated.")
                    start(ui, "station", "network")
                    until(log.exists, "first start")
                    # Pause only our disposable node. The route and the job stay intact.
                    try:
                        process.send_signal(signal.SIGSTOP)
                        ui.expect("Reconnecting in", 25)
                        ui.expect("Last verified")
                        assert follows(env) == ["network"]
                    finally:
                        process.send_signal(signal.SIGCONT)
                    ui.expect("Following this task in Mission Control.", 40)
                    assert follows(env) == ["network"] and log.read_text() == "one\n"
                    print("A timed-out status query reconnected without any command or new execution.")
                # The supervisor outlives the worker's control process.
                ui.expect("Reconnecting in", 25)
                ui.expect("Last verified")
                ui.close_sheet()
                with serve(peer) as changed:
                    ui.send(f"/route @station {changed}\r")
                    ui.expect("Address verified for @station", 25)
                    ui.send("/tracking\r")
                    ui.expect("/tasks @station daily network")
                    ui.close_sheet()
                    ui.send("keep this draft")
                    gate.touch()
                    ui.expect("daily   ·   succeeded", 50)
                    assert "keep this draft" in ui.screen()
                    ui.send("\x15/alerts\r")
                    ui.expect("@station / network")
                    assert not follows(env)
                    ui.send("\r")
                    ui.expect("Exit code  0")
                    ui.expect("done.txt")
                    ui.close_sheet()
                    jobs = json.loads(native(peer, "job", "--json", "list"))
                    assert len(jobs) == 1 and log.read_text() == "one\n"
                    receipt = json.loads(native(env, "task", "--device", "@station", "status",
                                                "--mission", "daily", "network"))
                    assert receipt["attempt_id"] == "direct-network-1" and receipt["terminal"]
                ui.exit_twice()
            print("Route changed after a worker outage. One execution, original ID, draft and receipt preserved.")

            gate.unlink()
            grant(env)
            with Terminal(env, command=[NATIVE]) as ui:
                start(ui, "local", "resume")
                ui.close_sheet()
                ui.exit_twice()
            until(lambda: log.read_text() == "one\none\n", "second start")
            gate.touch()
            until(lambda: json.loads(native(env, "task", "status", "--mission", "daily", "resume"))["terminal"],
                  "completion while away")
            with Terminal(env, command=[NATIVE]) as ui:
                ui.expect("While away")
                ui.expect("daily   ·   succeeded")
                ui.send("/alerts\r")
                ui.expect("@local / resume")
                ui.close_sheet()
                assert follows(env) == []
                ui.exit_twice()
            with Terminal(env, command=[NATIVE]) as ui:
                ui.send("/tracking\r")
                ui.expect("No active checks.")
                ui.close_sheet()
                ui.exit_twice()
            assert len(json.loads(native(env, "job", "--json", "list"))) == 1
            assert json.loads(native(env, "quota", "show"))["requests"]["attempts"] == 0
            print("Reopening the terminal recovered one unseen completion. Acknowledgement persisted, zero model calls.")
    finally:
        gate.touch()


def approvals(root):
    env = environment(root, "sender")
    peer = environment(root, "reviewer")
    owner = native(env, "node", "id")
    worker = native(peer, "node", "id")
    script = root / "sample.sh"
    script.write_text("printf '%s\\n' \"$1\" > \"$SUNDANCER_OUTPUT_DIR/sample.txt\"\n")
    with serve(env), serve(peer) as address:
        invitation = native(peer, "fleet", "invite", "--for", owner)
        native(env, "fleet", "join", "--via", address, "--no-mdns", data=invitation + "\n")

        def request(ui):
            ui.send(f"/send daily @station n=1..2 --script {shlex.quote(str(script))} --output sample.txt\r")
            ui.expect("Review experiment")
            approve(ui)
            ui.expect("Waiting for @station")
            key, = follows(env)
            report = json.loads(native(env, "diagnostics"))
            assert report["tracking"] == {"tasks": 0, "approvals": 1}
            assert not report["unavailable"] and key not in json.dumps(report)
            assert json.loads(native(peer, "diagnostics"))["approvals"]["pending"] == 1
            return key

        def allow(key):
            with Terminal(peer, command=[NATIVE]) as remote:
                remote.send(f"/review {key}\r")
                remote.expect("Review incoming script")
                approve(remote)
                remote.expect("Approved " + key)
                remote.exit_twice()

        with Terminal(env, command=[NATIVE]) as ui:
            ui.send(f"/name @{worker[:8]} station\r")
            ui.expect("Device name updated.")
            first = request(ui)
            ui.send("/diagnostics\r")
            ui.expect("Local diagnostics")
            ui.expect("Saved checks")
            assert follows(env) == [first]
            ui.close_sheet()
            ui.exit_twice()
        allow(first)
        with Terminal(env, command=[NATIVE]) as ui:
            ui.expect("Review plan", 25)
            assert not follows(env) and not native(peer, "job", "list")
            ui.close_sheet()
            second = request(ui)
            assert second != first
            for command, title in [("/doctor", "Device check"), ("/activity", "No matching work yet."),
                                   ("/tracking", "Awaiting approval")]:
                ui.send(command + "\r")
                ui.expect(title, 25)
                assert follows(env) == [second]
                ui.close_sheet()
            ui.send("keep this draft")
            ui.expect("keep this draft")
            allow(second)
            # Keep the editor busy across a full two-second status poll.
            ui.settle(3)
            assert "keep this draft" in ui.screen() and "Review plan" not in ui.screen()
            assert follows(env) == [second] and not native(peer, "job", "list")
            ui.send("\x15")
            ui.expect("Review plan", 25)
            assert not follows(env) and not native(peer, "job", "list")
            ui.close_sheet()
            print("Doctor, activity and an open draft preserved approval until the editor was idle.")
            third = request(ui)
            assert third not in (first, second)
            ui.send("/tracking off\r")
            ui.expect("Tracking stopped.")
            assert not follows(env)
            ui.exit_twice()
        assert len(json.loads(native(peer, "grant", "list"))) == 2
        assert not native(peer, "job", "list") and not native(env, "job", "list")
        print("Approval after terminal exit returned to review without launching. Tracking stopped independently.")


def unknown(root, binary=NATIVE):
    """Model a supervisor that disappeared before recording a final outcome."""
    env = environment(root, "observer")
    worker = environment(root, "unconfirmed")
    home = Path(worker["SUNDANCER_HOME"])
    observer = native(env, "node", "id")

    def owner(*args):
        return native(worker, *args, binary=binary)

    peer = owner("node", "id")
    with serve(worker, binary) as address:
        invitation = owner("fleet", "invite", "--for", observer)
        native(env, "fleet", "join", "--via", address, "--no-mdns", data=invitation + "\n")
    script = root / "unconfirmed.sh"
    script.write_text("exit 1\n")
    owner("grant", "add", "--peer", observer, "--mission", "daily", "--id", "once",
          "--max-runs", "1", "--script", script, "--interpreter", "/bin/sh", "--output", "done.txt")
    with sqlite3.connect(home / "state.db") as jobs:
        jobs.execute("""INSERT INTO jobs(id,fingerprint,state,supervisor_pid,created_ms,updated_ms)
                        VALUES ('missing','fixture','starting',0,1,1)""")
        jobs.execute("UPDATE jobs SET state='unknown',revision=2 WHERE id='missing'")
    database = home / "runtime/runtime.db"
    with sqlite3.connect(database) as db:
        db.execute("""INSERT INTO attempts(peer,mission,attempt,task,grant_id,args,job,created_ms,phase)
                      VALUES (?,'daily','direct-partial-1','partial','once','[]','missing',1,'launched')""",
                   (observer,))
    partial = home / "runtime/attempts/missing/out/done.txt"
    partial.parent.mkdir(mode=0o700, parents=True)
    partial.write_text("not the final answer\n")
    with serve(env), serve(worker, binary) as address:
        task = ["task", "--device", peer, "--via", address, "--no-mdns"]
        remote = ["remote", "--to", peer, "--via", address, "--no-mdns"]
        key = ["--mission", "daily", "--attempt", "direct-partial-1"]
        receipt = json.loads(native(env, *task, "status", "--mission", "daily", "partial"))
        reply = json.loads(native(env, *remote, "status", *key))
        listing = json.loads(native(env, *task, "list"))["tasks"]
        assert receipt["state"] == reply["state"] == listing[0]["state"] == "unknown"
        assert receipt["terminal"] and len(listing) == 1
        with sqlite3.connect(database) as db:
            collected, = db.execute("SELECT collected FROM attempts WHERE job='missing'").fetchone()
            entries, = db.execute("SELECT COUNT(*) FROM artifacts WHERE job='missing'").fetchone()
        assert not receipt["artifacts"] and not reply.get("artifacts") and listing[0]["artifact_count"] == 0
        if binary == NATIVE:
            assert collected == entries == 0
        else:
            # Confirm this fixture exercises 1.4's actual stale index.
            assert collected == entries == 1
        target = str(root / "saved")
        for args in [task + ["fetch", "--mission", "daily", "partial"],
                     remote + ["fetch", *key]]:
            refusal = subprocess.run([NATIVE, *args, "--into", target], env=env,
                                     capture_output=True, text=True, timeout=20)
            assert refusal.returncode and "outcome unknown" in refusal.stderr, refusal
            assert not (Path(target) / "done.txt").exists()
        grants = json.loads(native(env, *task, "programs"))["programs"]
        assert len(grants) == 1 and grants[0]["remaining_runs"] == 0
    assert partial.read_text() == "not the final answer\n"
    print("An unknown outcome kept the original use spent and withheld the unconfirmed file.")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run with assertions enabled")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--legacy-bin", type=Path, help="Exercise an unconfirmed result against a 1.4 worker")
    options = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="sundancer-recovery-") as directory:
        if options.legacy_bin:
            unknown(Path(directory), options.legacy_bin.resolve(strict=True))
        else:
            exercise(Path(directory))
            approvals(Path(directory))
            unknown(Path(directory))
