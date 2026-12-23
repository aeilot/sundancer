"""Test upgrades from 0.1.0 and 1.0.0 through 1.7.3 using local archives in disposable homes."""
import argparse
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import shlex
import sqlite3
import subprocess
import sys
import tempfile
import time

DEV = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(DEV), str(DEV / "m6")]
from install import system_label
from terminal import Terminal


@contextmanager
def serving(exe, env, identity, *, legacy=False):
    cmd = [exe, "node", "serve", "--bind", "127.0.0.1:0", "--no-mdns"]
    with subprocess.Popen(cmd, env=env, text=True, stdout=subprocess.PIPE) as child:
        try:
            assert json.loads(child.stdout.readline())["endpoint"] == identity
            if legacy:
                # 0.1.0 advertised QUIC before binding its local control socket.
                ticket = Path(env["SUNDANCER_HOME"]) / "runtime/control.json"
                deadline = time.monotonic() + 10
                while not ticket.is_file():
                    assert child.poll() is None and time.monotonic() < deadline
                    time.sleep(0.02)
            yield
        finally:
            child.terminate()
            child.wait(timeout=10)


def schemas(home):
    def version(name):
        db = sqlite3.connect((home / "runtime" / name).as_uri() + "?mode=ro", uri=True)
        try:
            assert db.execute("pragma integrity_check").fetchall() == [("ok",)]
            return db.execute("pragma user_version").fetchone()[0]
        finally:
            db.close()

    return version("runtime.db"), version("runs.db")


def test(root, legacy, current):
    home, prefix = root / "workspace", root / "install path"
    env = dict(HOME=str(root), PATH=os.environ["PATH"], SUNDANCER_HOME=str(home))
    exe = prefix / "bin/sundancer"

    def install(bundle, *extra, fails=None):
        archive, = bundle.glob(f"sundancer-*-{system_label()}.tar.gz")
        proc = subprocess.run([sys.executable, "-B", DEV / "install.py", archive, "--prefix", prefix,
                               *extra], env=env, text=True, capture_output=True, timeout=15)
        if fails:
            assert proc.returncode and fails in proc.stderr, proc
        else:
            assert proc.returncode == 0, proc.stderr
            print(proc.stdout.strip())
            return proc.stdout

    def raw(*args):
        return subprocess.check_output([exe, *args], env=env, text=True, timeout=45).strip()

    def run(*args):
        return json.loads(raw(*args))

    install(legacy)
    old_version = raw("--version")
    assert old_version in ("sundancer 0.1.0", "sundancer 1.0.0", "sundancer 1.1.0",
                           "sundancer 1.2.0", "sundancer 1.3.0", "sundancer 1.4.0", "sundancer 1.5.0", "sundancer 1.5.1", "sundancer 1.6.0", "sundancer 1.7.0", "sundancer 1.7.1", "sundancer 1.7.2", "sundancer 1.7.3"), old_version
    previous_history = None
    recover = old_version == "sundancer 1.4.0"
    original_schema = (8, 4) if old_version.endswith("0.1.0") else (10, 6)
    if old_version.startswith("sundancer 1.5."):
        original_schema = (11, 7)
    if old_version.startswith(("sundancer 1.6.", "sundancer 1.7.")):
        original_schema = (12, 7)
    assert not home.exists()
    identity = raw("node", "id")
    source = root / "source.sh"
    source.write_text('printf "%d\\n" "$(($1 * $1))" > "$SUNDANCER_OUTPUT_DIR/n.txt"\n')
    raw("grant", "add", "--id", "stable", "--mission", "migration", "--peer", identity,
        "--script", source, "--interpreter", "/bin/sh", "--arg", "1..3", "--max-runs", "7" if recover else "6",
        "--output", "n.txt", "--timeout", "30")
    with serving(exe, env, identity, legacy=True):
        raw("matrix", "run", "--mission", "migration", "--id", "old", "--target", identity + ":stable",
            "--param", "n=1..3", "--expect", "n.txt", "--into", root / "before",
            "--no-mdns", "--max-attempts", "1")
        if recover:
            conflict = root / "conflict/c000-r1/n.txt"
            conflict.parent.mkdir(parents=True)
            conflict.write_text("preserve\n")
            result = subprocess.run([exe, "matrix", "run", "--mission", "migration", "--id", "recover",
                                     "--target", identity + ":stable", "--param", "n=2", "--expect", "n.txt",
                                     "--into", root / "conflict", "--no-mdns", "--max-attempts", "1"],
                                    env=env, capture_output=True, text=True, timeout=45)
            assert result.returncode and json.loads(result.stdout)["blocked"] == 1, result
            assert conflict.read_text() == "preserve\n"
        assert run("workflow", "save", "squares", "--from", "old")["version"] == 1
        assert run("matrix", "report", "old")["verified"] == 3
        if old_version in ("sundancer 1.1.0", "sundancer 1.2.0", "sundancer 1.3.0", "sundancer 1.4.0", "sundancer 1.5.0", "sundancer 1.5.1", "sundancer 1.6.0", "sundancer 1.7.0", "sundancer 1.7.1", "sundancer 1.7.2", "sundancer 1.7.3"):
            # Store one real analysis with an offline reply. Disable the
            # fixture before upgrading so a replay cannot hide a missing answer.
            fixture = root / "reply"
            fixture.write_text("#!/bin/sh\ncat >/dev/null\ncat <<'EOF'\n"
                               + (DEV.parent / "crates/cli/tests/fixtures/codex-success.jsonl").read_text()
                               + "\nEOF\n")
            fixture.chmod(0o700)
            env["SUNDANCER_CODEX_BIN"] = env["SUNDANCER_CLAUDE_BIN"] = str(fixture)
            raw("analyze", "--agent", "codex", "--run", "old", "--question", "What changed?")
            fixture.chmod(0o600)
            previous_history = run("history", "old")
            assert previous_history[0]["text"] == "ok"
    grants = run("grant", "list")
    assert len(grants) == 1
    assert schemas(home) == original_schema
    previous = hashlib.sha256(exe.read_bytes()).digest()
    install(current, fails="--replace")
    install(current, "--replace", "--sha256", "0" * 64, fails="SHA-256 mismatch")
    assert hashlib.sha256(exe.read_bytes()).digest() == previous
    print("Preserved old installation after a refused overwrite and a corrupted checksum.")
    live = old_version in ("sundancer 1.3.0", "sundancer 1.4.0", "sundancer 1.5.0", "sundancer 1.5.1", "sundancer 1.6.0", "sundancer 1.7.0", "sundancer 1.7.1", "sundancer 1.7.2", "sundancer 1.7.3")
    try:
        if live:
            # Simulate a normal upgrade, where atomically replacing the
            # executable does not replace the running worker.
            with Terminal(dict(env, TERM="xterm-256color"), command=[exe]) as ui:
                ui.send("/node\r")
                ui.expect("Serving as")
                ui.exit_twice()
        receipt = install(current, "--replace")
        assert schemas(home) == original_schema, "installer must not mutate workspace data"
        if live:
            commands = [shlex.split(line) for line in receipt.splitlines() if line.startswith("  ")]
            assert commands == [[str(exe), "node", "status"], [str(exe), "restart"]]
            old = run(*commands[0][1:])
            assert old["version"] == old_version.split()[1] and old["job"]
            active = run(*commands[1][1:])
            assert active["endpoint"] == identity and active["job"] != old["job"]
            assert active["version"] == active["cli_version"] and active["nearby_pairing"]
            print("PASS  Replaced the running binary and used the installer's two quoted commands.")
    finally:
        if live:
            for job in run("job", "--json", "list"):
                if job["id"].startswith("node-") and job["state"] in ("running", "starting"):
                    raw("job", "cancel", job["id"])
            deadline = time.monotonic() + 10
            while any(j["state"] in ("running", "starting") for j in run("job", "--json", "list")):
                assert time.monotonic() < deadline, "test worker is still running"
                time.sleep(.05)
    new_version = raw("--version")
    assert new_version.startswith("sundancer 1.") and new_version != old_version
    assert raw("node", "id") == identity
    assert run("grant", "list") == grants
    assert run("matrix", "report", "old")["verified"] == 3
    if previous_history is None:
        assert run("history", "old")[0]["kind"] == "run"
    else:
        assert run("history", "old") == previous_history
        answer = run("history", "old", "--full")[0]
        assert answer["question"] == "What changed?"
        assert answer["details"] == {"findings": ["b"], "next_steps": []}
    assert schemas(home) == (12, 7)
    with serving(exe, env, identity):
        raw("workflow", "run", "squares", "--id", "new", "--into", root / "after",
            "--offline", "--no-mdns")
        for key in ["old", "new"]:
            report = run("matrix", "report", key)
            assert report["verified"] == report["summary"]["attempts"] == 3
        if recover:
            stats = run("diagnostics")
            assert stats["matrix"]["collect_existing"] == stats["matrix"]["blocked"] == 1
            assert not stats["unavailable"] and not stats["storage"]["partial"]
            assert conflict.read_text() == "preserve\n"
            conflict.rename(root / "retained")
            assert run("matrix", "resume", "recover")["resuming_collections"] == 1
            deadline = time.monotonic() + 15
            while run("matrix", "status", "recover")["valid"] != 1:
                assert time.monotonic() < deadline, "failed to recover a legacy transfer"
                time.sleep(.1)
            assert conflict.read_text() == "4\n" and (root / "retained").read_text() == "preserve\n"
            assert run("matrix", "report", "recover")["summary"]["attempts"] == 1
            assert run("diagnostics")["matrix"]["collect_existing"] == 0
            print("PASS  Collected an interrupted 1.4.0 result with the original grant fully spent.")
        if new_version != "sundancer 1.0.0":
            assert run("task", "list")["tasks"] == [], "matrix attempts leaked into direct tasks"
            program, = run("task", "programs")["programs"]
            assert program["grant"] == "stable" and program["remaining_runs"] == 0
        assert run("quota", "show")["requests"]["attempts"] == int(previous_history is not None)
        if new_version.startswith(("sundancer 1.5.", "sundancer 1.6.")):
            assert run("chat", "history", "migration")["turns"] == []
            assert run("pipeline", "list") == []
            recent = run("activity", "--mission", "migration")
            assert {i["id"] for i in recent["items"] if i["kind"] == "matrix"} == (
                {"old", "new", "recover"} if recover else {"old", "new"})
            assert run("matrix", "report", "old")["verified"] == 3
    for name in ["before", "after"]:
        assert sorted(int(p.read_text()) for p in (root / name).glob("*/n.txt")) == [1, 4, 9]
    print(f"PASS  {old_version} to {new_version}, same identity and grant, 3 existing + 3 replayed results, "
          "healthy databases, zero model calls.")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run with assertions enabled")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("legacy", type=Path)
    parser.add_argument("current", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="sundancer-upgrade-") as name:
        test(Path(name), args.legacy.resolve(), args.current.resolve())
