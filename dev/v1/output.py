"""Exercise the public CLI with separate terminal, pipe and protocol streams."""
import json
import os
from pathlib import Path
import pty
import re
import select
import subprocess
import tempfile
import tty

BIN = Path(os.environ.get("SUNDANCER_NATIVE_BIN", os.getenv("SUNDANCER_BIN", "target/debug/sundancer"))).resolve()
SGR = re.compile(rb"\x1b\[[0-9;]*m")


def exercise(root):
    def run(*args, terminal="stdout", error=False, data=b"", **options):
        env = dict(HOME=str(root), SUNDANCER_HOME=str(root / "home"),
                   PATH=str(root) + os.pathsep + os.environ["PATH"], TERM="xterm-256color")
        env.update(options)
        master, slave = pty.openpty()
        try:
            tty.setraw(slave)
            result = subprocess.run([BIN, *args], env=env, input=data, timeout=15,
                                    stdout=slave if terminal == "stdout" else subprocess.PIPE,
                                    stderr=slave if terminal == "stderr" else subprocess.PIPE)
            # Read while the slave is open. macOS can discard unread data
            # when the final slave descriptor is closed.
            output = bytearray()
            while select.select([master], [], [], 0)[0]:
                output += os.read(master, 4096)
        finally:
            os.close(slave)
            os.close(master)
        assert bool(result.returncode) == error, (args, result.returncode, result.stderr)
        for pipe in (result.stdout, result.stderr):
            assert not pipe or b"\x1b" not in pipe, args
        return bytes(output) if terminal else (result.stderr if error else result.stdout)

    status = run("node", "status")
    raw = run("node", "status", terminal=None)
    assert b"\x1b[" in status and b"\n  " in status
    assert json.loads(SGR.sub(b"", status)) == json.loads(raw)
    assert raw.count(b"\n") == 1 and json.loads(raw)["state"] == "stopped"
    for env in (dict(NO_COLOR="1"), dict(TERM="dumb"), dict(CLICOLOR="0")):
        assert run("node", "status", **env) == raw
    assert run("node", "status", NO_COLOR="") == status
    assert run("node", "status", terminal="stderr") == b""
    assert b"\x1b" not in run("node", "id")
    invite = run("fleet", "invite")
    assert invite.startswith(b"sd1.") and b"\x1b" not in invite and b" " not in invite
    worker = run("worker", data=b'{"op":"list"}\n')
    assert json.loads(worker) == {"ok": True, "jobs": []}
    assert b"\x1b" not in run("mcp", "--read-only", data=b'{"jsonrpc":"2.0","id":1,"method":"ping"}\n')
    problem = run("job", "status", "missing", terminal="stderr", error=True)
    assert b"\x1b[" in problem and SGR.sub(b"", problem) == run("job", "status", "missing",
                                                               terminal=None, error=True)
    assert b"\x1b" not in run("job", "status", "missing", terminal="stderr", error=True, NO_COLOR="1")
    run("job", "start", "--id", "hello", "--", "/bin/sh", "-c", "printf 'ok\\n'")
    assert json.loads(run("job", "wait", "hello", "--json"))["state"] == "succeeded"
    colored = run("job", "status", "hello")
    assert b"\x1b[" in colored and SGR.sub(b"", colored) == run("job", "status", "hello", terminal=None)
    assert json.loads(run("job", "--json", "list"))[0]["id"] == "hello"
    assert run("job", "logs", "hello") == b"ok\n"
    assert b"\x1b[" in run("job", "events", "hello")
    codex = root / "codex"
    codex.write_text("#!/bin/sh\nexit 70\n")
    codex.chmod(0o700)
    preview = run("setup", "codex")
    assert b"\x1b[" in preview and SGR.sub(b"", preview) == run("setup", "codex", terminal=None)
    print("CLI colors, plain pipes, independent stderr, setup, jobs, identity, invitation and protocol checks passed.")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Enable assertions")
    with tempfile.TemporaryDirectory() as directory:
        exercise(Path(directory))
