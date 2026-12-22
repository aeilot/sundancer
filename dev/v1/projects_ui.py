"""Drive the project switcher and CI reviews in two independent terminals."""
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile

from pipeline import NATIVE, Terminal, native, serve, until
from recovery import environment, approve


def exercise(root):
    project = root / "one" / "sample"
    second = root / "two" / "sample"
    env = environment(root, "controller")
    peer = environment(root, "peer")

    def sd(*args, worker=False):
        return json.loads(native(peer if worker else env, *args))

    def count():
        with sqlite3.connect(Path(env["SUNDANCER_HOME"]) / "runtime/runtime.db") as db:
            return db.execute("SELECT count(*) FROM attempts").fetchone()[0]

    for folder in [project, second]:
        (folder / "tests").mkdir(parents=True)
        (folder / "tests/check.sh").write_text("exit 0\n")
        assert sd("init", "--project", folder)["remembered"]
    src = project / "tests/check.sh"
    first = sd("project", "status", project)
    other = sd("project", "status", second)
    assert first["chat"] is other["chat"] is None and first["name"] == other["name"]
    assert len(sd("project", "list")["projects"]) == 2
    with serve(env) as here, serve(peer) as addr:
        me = native(env, "node", "id")
        remote = native(peer, "node", "id")
        invite = native(peer, "fleet", "invite", "--for", me)
        native(env, "fleet", "join", "--no-mdns", "--via", addr, data=invite + "\n")
        names = root / "controller/runtime/names.json"
        names.write_text(json.dumps({remote: "lab"}))
        os.chdir(project)
        sd("project", "open", "--on", "@local,@lab")
        names.write_text(json.dumps({remote: "workstation"}))
        assert sd("project", "status")["on"] == [f"@{me}", f"@{remote}"]
        preview = sd("ci", "--preview")
        assert [t["device"] for t in preview["targets"]] == [me, remote]
        assert len(sd("ci", "--on", "@local", "--preview")["targets"]) == 1
        with Terminal(env, command=[NATIVE]) as ui:
            ui.send("/project\r")
            ui.expect("Project workspace")
            ui.expect("@workstation")
            ui.close_sheet()
            ui.send("/chat daily\r")
            ui.expect("daily")
            ui.send("run ci\r")
            ui.expect("Share the listed files")
            ui.expect("No OS sandbox")
            assert not count()
            src.write_text("test -f tests/check.sh\n")
            approve(ui)
            ui.expect("confirmation does not match")
            assert not count() and not sd("ci", "pending", worker=True)["requests"]
            ui.send("/ci\r")
            ui.expect("Share the listed files")
            approve(ui)
            ui.expect("/ci resume", 20)
            ui.close_sheet()
            pending = sd("ci", "pending", worker=True)["requests"]
            assert len(pending) == 1 and not count()
            req = pending[0]["id"]
            with Terminal(peer, command=[NATIVE]) as recipient:
                recipient.send(f"/route @{me[:8]} {here}\r")
                recipient.expect("Address verified")
                recipient.send("/dashboard approvals\r")
                recipient.expect("Dashboard")
                recipient.expect(req)
                recipient.send("\r")
                recipient.expect("project/tests/check.sh")
                recipient.close_sheet()
                recipient.send(f"/ci review {req} project/tests/check.sh\r")
                recipient.expect("test -f tests/check.sh")
                recipient.close_sheet()
                recipient.send(f"/ci approve {req}\r")
                recipient.expect("Allow these CI tests")
                approve(recipient)
                recipient.expect("approved", 20)
                recipient.close_sheet()
                recipient.exit_twice()
            assert not count() and sd("ci", "status")["state"] == "ready"
            ui.send("/ci resume\r")
            ui.expect("Continue this saved CI request")
            src.write_text("exit 7\n")
            approve(ui)
            ui.expect("/pipeline ci-", 20)
            ui.close_sheet()
            until(lambda: sd("ci", "status")["state"] == "succeeded", "original CI result")
            ui.send("ci status\r")
            ui.expect("/pipeline ci-", 20)
            ui.expect("succeeded")
            ui.expect("@workstation")
            ui.close_sheet()
            assert count() == 1
            ui.send("/dashboard devices\r")
            ui.expect("Dashboard")
            ui.expect("@workstation")
            ui.expect("CPU")
            ui.send("\t")
            ui.expect("stages")
            ui.expect("Project CI")
            ui.expect("2 / 2 stages")
            ui.send("\r")
            # Both the board and the home sidebar can already show the alias.
            # Wait for the status panel itself before sending Escape.
            ui.expect("/pipeline ci-", 20)
            ui.expect("@workstation")
            ui.close_sheet()
            # A successful pipeline receipt alone does not pass CI. Alter a
            # collected artifact and ensure the overview reflects verification.
            result = sd("ci", "status")
            task = result["workers"][0]["task"]
            artifact = root / "controller/runtime/pipelines" / task / "ci.json"
            original = artifact.read_bytes()
            artifact.write_bytes(b"{}")
            invalid = subprocess.run([NATIVE, "ci", "status"], env=env,
                                     capture_output=True, text=True, timeout=20)
            assert invalid.returncode and json.loads(invalid.stdout)["state"] == "failed"
            ui.send("/dashboard activity\r")
            ui.expect("Dashboard")
            ui.expect("failed", 20)
            ui.send("\r")
            ui.expect("invalid")
            ui.close_sheet()
            artifact.write_bytes(original)
            assert sd("ci", "status")["state"] == "succeeded" and count() == 1
            ui.send("/dashboard activity\r")
            ui.expect("Dashboard")
            ui.expect("2 / 2 stages", 20)
            ui.send("4")
            ui.expect("Login service")
            ui.resize(40, 14)
            ui.expect("Dashboard")
            ui.send("\x1b[F")
            ui.expect("Check for updates")
            ui.resize(120, 34)
            ui.close_sheet()
            ui.send(f"/open {second}\r")
            ui.expect("Revoke access")
            ui.close_sheet()
            ui.send("/chat another\r")
            ui.expect("another")
            ui.exit_twice()
        # Empty chats were never sent. Neither can replace a real conversation.
        assert sd("project", "status")["chat"] is None
        assert sd("project", "status", second)["chat"] is None
        with Terminal(env, command=[NATIVE]) as ui:
            ui.expect("What would you like to run?")
            assert "daily" not in ui.screen() and "another" not in ui.screen()
            ui.exit_twice()
        assert sd("project", "forget", second)["removed"] and second.is_dir()
        assert sd("project", "status", second)["remembered"] is False
        assert sd("project", "open", "--use-config")["on"] == ["@local"]
        print("Project chats, pinned devices, changed source, remote review, explicit resume and verified results passed.")


if __name__ == "__main__":
    cwd = Path.cwd()
    with tempfile.TemporaryDirectory() as folder:
        try:
            exercise(Path(folder))
        finally:
            os.chdir(cwd)
