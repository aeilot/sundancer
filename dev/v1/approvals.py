"""Scoped review on a third paired device and locked libraries on two real workers."""

import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
from zipfile import ZipFile

from pipeline import NATIVE, Terminal, native, serve, until


def setup_locked(project, env):
    """Generate a real, self-contained library so this test never needs an index."""
    version = f"{sys.version_info.major}.{sys.version_info.minor}"
    wheel = "demo_lib-1.2.3-py3-none-any.whl"
    meta = "demo_lib-1.2.3.dist-info"
    with ZipFile(project / wheel, "w") as archive:
        archive.writestr("demo_lib.py", "value = 123\n")
        archive.writestr(f"{meta}/METADATA", "Metadata-Version: 2.1\nName: demo-lib\nVersion: 1.2.3\n")
        archive.writestr(f"{meta}/WHEEL", "Wheel-Version: 1.0\nRoot-Is-Purelib: true\nTag: py3-none-any\n")
        archive.writestr(
            f"{meta}/RECORD", f"demo_lib.py,,\n{meta}/METADATA,,\n{meta}/WHEEL,,\n{meta}/RECORD,,\n"
        )
    (project / "pyproject.toml").write_text(f"""[project]
name = "locked"
version = "0.1.0"
requires-python = ">={version}"
dependencies = ["demo-lib==1.2.3"]

[tool.uv.sources]
demo-lib = {{ path = "{wheel}" }}
""")
    (project / "tests/test_demo.py").write_text("""import sys, unittest, demo_lib
class TestDemo(unittest.TestCase):
    def test_dependency(self):
        self.assertEqual(demo_lib.value, 123)
        self.assertNotEqual(sys.prefix, sys.base_prefix)
""")
    subprocess.run(
        ["uv", "lock", "--offline", "--no-python-downloads", "--python", sys.executable],
        cwd=project,
        check=True,
        env=env,
    )
    return version, wheel


def exercise(root):
    project = root / "sample"
    (project / "tests").mkdir(parents=True)
    script = project / "tests/check.sh"
    script.write_text("test -f tests/check.sh\n")
    agent = root / "fixture"
    agent.write_text("""#!/usr/bin/env python3
import json, sys
from pathlib import Path
data = json.loads(sys.stdin.read().strip().splitlines()[-1])
assert data["files"]["project/tests/check.sh"] == "test -f tests/check.sh\\n"
decision = Path(__file__).with_name("verdict").read_text()
print(json.dumps({"type":"result", "is_error":False, "structured_output":{
    "confirmation":data["confirmation"], "decision":decision}}))
""")
    agent.chmod(0o700)

    def device(name):
        home = root / name
        home.mkdir()
        return dict(
            HOME=str(home),
            PATH=f"{Path(sys.executable).parent}:{os.environ['PATH']}",
            SUNDANCER_HOME=str(home / "node"),
            SUNDANCER_CLAUDE_BIN=str(agent),
        )

    owner, ctl, reviewer = map(device, ("owner", "controller", "reviewer"))

    def call(env, *args, ok=True):
        p = subprocess.run(
            [NATIVE, *args],
            env=env,
            cwd=project,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=60,
        )
        assert (p.returncode == 0) == ok, (args, p.stdout[:1600], p.stderr[:600])
        return json.loads(p.stdout) if p.stdout else {}

    with serve(owner) as addr, serve(ctl) as here, serve(reviewer):
        worker, controller, peer = [native(d, "node", "id") for d in (owner, ctl, reviewer)]
        for d, who in [(ctl, controller), (reviewer, peer)]:
            invite = native(owner, "fleet", "invite", "--for", who)
            native(d, "fleet", "join", "--via", addr, "--no-mdns", data=invite + "\n")
        native(owner, "remote", "--to", controller, "--via", here, "--no-mdns", "ping")
        target = ["--worker", worker, "--via", addr, "--no-mdns"]
        scope = ["--controller", controller, "--mission", "ci-sample"]

        def policy(*args):
            return call(owner, "approvals", *args)

        def review(*args, ok=True):
            return call(reviewer, "approvals", *args, *target, ok=ok)

        def offer():
            path = project / "sundancer.json"
            cfg = json.loads(path.read_text())
            cfg.update(max_runs=1)
            path.write_text(json.dumps(cfg))
            preview = call(ctl, "ci", "--preview")
            result = call(ctl, "ci", "--confirm", preview["confirmation"], ok=False)
            assert result["state"] == "pending", result
            return result["id"]

        call(ctl, "init", "--on", f"@{worker}")
        req = offer()
        assert not review("pending")["requests"]
        review("show", req, ok=False)
        allow = ["allow", "--reviewer", peer, *scope]
        policy(*allow, "--timeout", "30")
        assert not review("pending")["requests"]
        expired = policy(*allow, "--ttl", "1")
        time.sleep(1.05)
        assert expired["active"] and not review("pending")["requests"]
        delegation = policy(*allow)
        assert review("pending")["requests"][0]["id"] == req
        assert not call(ctl, "approvals", "pending", *target)["requests"]
        info = review("show", req, "--file", "project/tests/check.sh")
        assert info["source"]["content"] == script.read_text()
        assert info["delegation"] == delegation["id"]
        review("approve", req, "--confirm", "0" * 64, ok=False)
        assert not policy("revoke", delegation["id"])["active"]
        current = policy(*allow)
        review("approve", req, "--confirm", info["confirmation"], ok=False)
        assert not policy("audit")["decisions"]
        auto = ["auto", "--agent", "claude", "--id", req, *scope]
        with Terminal(dict(reviewer, TERM="xterm-256color"), command=[NATIVE]) as ui:
            ui.send(f"/approvals auto @{worker} @claude\r")
            ui.expect("Start automatic review?")
            ui.expect(req)
            ui.close_sheet()
            ui.exit_twice()
        assert not policy("audit")["decisions"]
        (root / "verdict").write_text("needs_human")
        result = review(*auto)
        assert result["review_attempts"] == 1 and not result["approved_runs"], result
        assert review("pending")["requests"][0]["id"] == req
        (root / "verdict").write_text("approve")
        result = review(*auto)
        assert result["approved_runs"] == 1, result
        (audit,) = policy("audit")["decisions"]
        assert (
            audit["reviewer"] == peer
            and audit["agent"] == "claude"
            and audit["delegation"] == current["id"]
        )
        assert policy("list")["delegations"][0]["remaining_runs"] == 0
        review("approve", req, "--confirm", audit["confirmation"], ok=False)
        assert call(ctl, "ci", "status")["state"] == "ready"
        assert call(ctl, "ci", "resume")["state"] == "succeeded"
        print(
            "Third-device AI review, scope, expiry, revocation, quota and explicit launch passed.",
            flush=True,
        )

        if not shutil.which("uv"):
            print("Skipping locked library fixture because uv is missing.")
            return
        project = root / "locked"
        (project / "tests").mkdir(parents=True)
        version, wheel = setup_locked(project, ctl)
        call(
            ctl,
            "init",
            "--on",
            f"@local,@{worker}",
            "--suite",
            "python",
            "--python",
            version,
            "--file",
            "tests",
            "--file",
            wheel,
        )
        req = offer()
        policy("allow", "--reviewer", controller, "--controller", controller, "--mission", "ci-locked",
               "--max-runs", "3")
        info = call(ctl, "approvals", "show", req, *target)
        assert info["offer"]["policy"]["dependencies"] == {"python": version, "offline": True}
        call(ctl, "approvals", "approve", req, "--confirm", info["confirmation"], *target)
        result = call(ctl, "ci", "resume")
        assert len(result["workers"]) == 2 and result["state"] == "succeeded", result
        digest = hashlib.sha256((project / "uv.lock").read_bytes()).hexdigest()
        for worker_result in result["workers"]:
            assert worker_result["verified"] and worker_result["tests_passed"] == 1
            report = worker_result["dependencies"]
            assert report["lock_sha256"] == digest and report["python"].startswith(version + ".")
            assert report["packages"] == {"demo-lib": "1.2.3"}, report
        assert not (project / ".venv").exists()
        print("Two workers installed and tested the same locked wheel completely offline.")
        # The same lock must be available inside each private Git worktree.
        command = ('import demo_lib;from pathlib import Path;assert not Path(".venv").exists();'
                   'Path("tests/version").write_text(str(demo_lib.value))')
        preview = call(ctl, "cow", "run", "--git", "--use-delegation", "--edit", "tests/version",
                       "--", "python3", "-c", command)
        workspace = preview["workspace"]
        start = call(ctl, "cow", "start", workspace, "--confirm", preview["confirmation"])
        assert list(start["delegated_reviews"].values()) == ["approved"]

        def completed():
            status = call(ctl, "cow", "status", workspace)
            return status if status.get("terminal") else None

        status = until(completed, "locked private worktrees", timeout=60)
        assert len(status["workers"]) == 2
        for row in status["workers"]:
            assert row["verified"] and row["dependencies"]["lock_sha256"] == digest
            assert row["dependencies"]["packages"] == {"demo-lib": "1.2.3"}
        diff = call(ctl, "cow", "diff", workspace)
        assert diff["changed"] == ["tests/version"] and "+123" in diff["diff"]
        assert not (project / "tests/version").exists() and not (project / ".venv").exists()
        print("Two private Git worktrees used the same offline dependency lock.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="sundancer-approvals-") as tmp:
        exercise(Path(tmp))
