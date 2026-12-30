"""Restart only the default idle worker in a disposable workspace."""
import argparse
import json
import os
from pathlib import Path
import shlex
import shutil
import sys
import sqlite3
import subprocess
import tempfile

from pipeline import NATIVE, Terminal, native, serve, until


def exercise(root, legacy, *, package_link=False):
    env = dict(HOME=str(root), PATH=os.environ["PATH"], TERM="xterm-256color",
               SUNDANCER_HOME=str(root / "home"))
    if package_link:
        link = root.resolve() / "package prefix/bin/sundancer"
        link.parent.mkdir(parents=True)
        link.symlink_to(os.path.relpath(legacy.resolve(), link.parent))
        legacy = link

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

    # A previous release must create the workspace before a new worker
    # opens it. Starting the new worker first would test a downgrade.
    original = legacy or NATIVE
    identity = native(env, "node", "id", binary=original)
    assert status()["state"] == "stopped"
    with serve(env, binary=original):
        assert not status()["job"]
        refuse("foreground")
        assert status()["state"] == "running"

    try:
        if package_link:
            # A PID and command path match is insufficient with custom arguments.
            custom = "node-123456788"
            native(env, "job", "start", "--id", custom, "--", str(legacy), "node", "serve",
                   "--bind", "127.0.0.1:0", "--no-mdns", binary=legacy)
            until(lambda: status()["state"] == "running", "custom worker")
            assert status()["job"] is None
            refuse("foreground")
            assert status()["state"] == "running"
            stop(custom)
            until(lambda: status()["state"] == "stopped", "custom worker exit")
        # Deliberately use the correct-looking name for an unrelated job.
        native(env, "job", "start", "--id", "node-123456789", "--", "/bin/sleep", "90", binary=original)
        if legacy:
            version = native(env, "--version", binary=legacy).split()[1]
            assert version in ("1.3.0", "1.4.0", "1.5.0", "1.5.1", "1.6.0",
                               "1.7.0", "1.7.1", "1.7.2", "1.7.3", "1.7.4"), version
            with Terminal(env, command=[legacy]) as ui:
                ui.send("/node\r")
                ui.expect("Serving as")
                ui.exit_twice()
            previous = status()
            assert previous["version"] == version and previous["job"], previous
            schemas = {"1.5": (11, 7), "1.6": (12, 7), "1.7": (12, 7)}.get(version[:3], (10, 6))
            check_busy_upgrade(root, env, legacy, identity, refuse, schemas)
            if package_link:
                # A package manager may already have retired its old link.
                link.rename(link.with_name("retired"))
            assert status() == previous
        initial = run("node", "restart")
        assert initial["endpoint"] == identity and initial == status() and initial["nearby_pairing"]
        assert initial["version"] == initial["cli_version"]
        if legacy:
            assert initial["job"] != previous["job"]
            assert run("task", "status", "--mission", "earlier", "held")["state"] == "succeeded"
            result = run("task", "read-result", "--mission", "earlier", "held", "result.txt")
            assert result["content"] == "ok\n"
            print(f"Upgraded idle {version} to {initial['version']} after the original task finished.")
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
        budgets = {(p["mission"], p["grant"]): p["remaining_runs"] for p in run("task", "programs")["programs"]}
        assert budgets["demo", "check"] == 1
        if legacy:
            assert budgets["earlier", "before"] == 0
        assert run("task", "list", "--mission", "demo")["tasks"][0]["state"] == "succeeded"
        print("Restart preserved identity, grant and result. Stale approval, foreground, busy and unrelated jobs protected.")
    finally:
        for job in run("job", "--json", "list"):
            if job["state"] in ("starting", "running"):
                stop(job["id"])


def check_busy_upgrade(root, env, legacy, identity, refuse, schemas):
    """A refused restart must leave a busy worker able to read its ledger."""
    def old(*args):
        return json.loads(native(env, *args, binary=legacy))

    def version(name):
        path = (Path(env["SUNDANCER_HOME"]) / "runtime" / name).resolve()
        db = sqlite3.connect(path.as_uri() + "?mode=ro", uri=True)
        try:
            return db.execute("PRAGMA user_version").fetchone()[0]
        finally:
            db.close()

    started, release = root / "started", root / "release"
    script = root / "held.sh"
    script.write_text(f"set -eu\ntouch {shlex.quote(str(started))}\n"
                      f"while [ ! -f {shlex.quote(str(release))} ]; do sleep 1; done\n"
                      'echo ok > "$SUNDANCER_OUTPUT_DIR/result.txt"\n')
    old("grant", "add", "--mission", "earlier", "--id", "before", "--peer", identity,
        "--script", str(script), "--interpreter", "/bin/sh", "--output", "result.txt",
        "--max-runs", "1", "--timeout", "45")
    attempt = old("task", "start", "--mission", "earlier", "--grant", "before", "--id", "held")
    try:
        until(started.exists, "legacy job to start")
        assert (version("runtime.db"), version("runs.db")) == schemas
        with Terminal(env, command=[NATIVE]) as ui:
            ui.send("/restart\r")
            ui.expect("Restart local worker?")
            ui.close_sheet()
            ui.exit_twice()
        assert (version("runtime.db"), version("runs.db")) == schemas, "passive refresh migrated a live home"
        blocked = subprocess.run([NATIVE, "grant", "list"], env=env, text=True, capture_output=True, timeout=20)
        if schemas == (12, 7):
            assert blocked.returncode == 0, blocked  # 1.6 and 1.7 share this schema
        else:
            assert blocked.returncode and "sundancer restart" in blocked.stderr, blocked
        refuse("active tasks")
        assert version("runtime.db") == schemas[0], "refused restart migrated the active worker's ledger"
        live = old("task", "status", "--mission", "earlier", "held")
        assert live["state"] == "running"
        assert live["attempt_id"] == attempt["attempt_id"]
    finally:
        release.touch()
    until(lambda: old("task", "status", "--mission", "earlier", "held")["state"] == "succeeded",
          "legacy job to finish")


def npm_prefix(root, executable, local):
    """Recreate 1.6's relative npm symlink without the registry or an npm account."""
    prefix = root / ("local modules" if local else "global prefix")
    modules = prefix / "node_modules" if local else prefix / "lib/node_modules"
    package = modules / "sundancer"
    link = (modules / ".bin" if local else prefix / "bin") / "sundancer"
    link.parent.mkdir(parents=True)
    (package / "native").mkdir(parents=True)
    # --legacy-bin accepts either the archive executable or the actual npm
    # link. Stage the bundled Mach-O, never a second copy of the launcher.
    source = executable.resolve()
    if source.name == "sundancer.sh":
        source = source.parent / "native/macos-arm64"
    shutil.copy2(source, package / "native/macos-arm64")
    launcher = package / "sundancer.sh"
    # Before 1.7 the launcher preserved the link's ../ path segments.
    launcher.write_text('#!/bin/sh\nself=$(dirname "$0")/$(readlink "$0")\n'
                        'exec "$(dirname "$self")/native/macos-arm64" "$@"\n')
    launcher.chmod(0o700)
    link.symlink_to(os.path.relpath(launcher, link.parent))
    return link


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Enable assertions")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--legacy-bin", type=Path)
    previous = parser.parse_args().legacy_bin
    with tempfile.TemporaryDirectory() as temp:
        exercise(Path(temp), previous)
    if sys.platform == "darwin" and previous and subprocess.check_output(
            [previous, "--version"], text=True).strip() == "sundancer 1.7.4":
        # The old CLI stores /tmp/... while Darwin reports /private/tmp/...
        # to the new CLI running from a different installation prefix.
        with tempfile.TemporaryDirectory(dir="/tmp") as temp:
            alias = Path(temp) / "old prefix/bin/sundancer"
            alias.parent.mkdir(parents=True)
            shutil.copy2(previous.resolve(), alias)
            assert alias.resolve() != alias
            for binary in (alias, alias.resolve()):
                with tempfile.TemporaryDirectory() as home:
                    exercise(Path(home), binary)
            print("PASS  Cross-prefix upgrade from both macOS temporary directory spellings.")
            # A package manager's bin link has a different spelling from the
            # executable reported by macOS, even without the /tmp alias.
            with tempfile.TemporaryDirectory() as home:
                exercise(Path(home), alias, package_link=True)
            print("PASS  Cross-prefix upgrade from a macOS package manager symlink.")
    if sys.platform == "darwin" and previous and subprocess.check_output(
            [previous, "--version"], text=True).strip() == "sundancer 1.6.0":
        for local in (False, True):
            with tempfile.TemporaryDirectory() as temp:
                root = Path(temp)
                exercise(root, npm_prefix(root, previous, local))
                print("PASS  Cross-prefix upgrade from a", "local" if local else "global", "npm launcher.")
