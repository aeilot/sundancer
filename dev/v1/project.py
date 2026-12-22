"""End-to-end project approvals and result checks on two loopback nodes."""
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile

from pipeline import NATIVE, native, serve, until


def exercise(root):
    project = root / "sample"
    tests = project / "tests"
    tests.mkdir(parents=True)
    source = tests / "check.sh"
    source.write_text("test -f tests/check.sh\n")
    (tests / ".env").write_text("excluded\n")
    env = dict(HOME=str(root), PATH=os.environ["PATH"], SUNDANCER_HOME=str(root / "controller"))
    # Keep Cargo's cache isolated while letting rustup locate an installed compiler.
    env["RUSTUP_HOME"] = os.environ.get("RUSTUP_HOME", str(Path.home() / ".rustup"))
    env["CARGO_NET_OFFLINE"] = "true"
    other = dict(env, SUNDANCER_HOME=str(root / "worker"))

    def call(*args, worker=False, success=True):
        p = subprocess.run([NATIVE, *args], cwd=project, env=other if worker else env, text=True,
                           stdin=subprocess.DEVNULL, capture_output=True, timeout=60)
        assert (p.returncode == 0) == success, (args, p.stdout[:1400], p.stderr[:600])
        return json.loads(p.stdout) if p.stdout else {}

    def ci(*args, **kwargs):
        return call("ci", *args, **kwargs)

    def attempts():
        counts = []
        for device in (env, other):
            path = Path(device["SUNDANCER_HOME"]) / "runtime/runtime.db"
            with sqlite3.connect(path) as con:
                counts.append(con.execute("SELECT count(*) FROM attempts").fetchone()[0])
        return counts

    with serve(other) as addr, serve(env) as here:
        local = native(env, "node", "id")
        remote = native(other, "node", "id")
        invitation = native(other, "fleet", "invite", "--for", local)
        native(env, "fleet", "join", "--via", addr, "--no-mdns", data=invitation + "\n")
        (root / "controller/runtime/names.json").write_text(json.dumps({remote: "arch"}))
        assert call("init", "--on", "@local,@arch")["config"]["test"] == "shell"
        call("init", success=False)
        path = project / "sundancer.json"
        cfg = json.loads(path.read_text())
        cfg.update(files=["tests"], max_runs=2)
        path.write_text(json.dumps(cfg))
        preview = ci("--preview", "--on", "@local,@arch")
        assert len(preview["files"]) == 2 and len(preview["targets"]) == 2
        assert preview["capture"]["stored_objects"] == 2
        cached = ci("--preview")
        assert cached["capture"]["stored_bytes"] == 0 and cached["capture"]["reused_objects"] == 2
        assert cached["confirmation"] == preview["confirmation"]
        token = preview["confirmation"]
        assert ci(success=False)["confirmation"] == token
        ci("--confirm", "0" * 64, success=False)
        assert ci("pending", worker=True)["requests"] == []
        assert ci("status")["state"] == "idle"
        pending = ci("--confirm", token, success=False)
        assert pending["state"] == "pending", pending
        req = pending["id"]
        assert attempts() == [0, 0]
        assert ci("pending", worker=True)["requests"][0]["id"] == req
        assert ci("status")["state"] == "pending"
        info = ci("review", req, "--file", "project/tests/check.sh", "--via", here,
                  "--no-mdns", worker=True)
        assert info["source"]["content"] == source.read_text()
        assert info["transfer"]["downloaded_objects"] == 2
        assert info["transfer"]["downloaded_bytes"] == sum(f["size"] for f in preview["files"])
        again = ci("review", req, "--via", here, "--no-mdns", worker=True)
        assert again["transfer"]["downloaded_bytes"] == 0 and again["transfer"]["reused_objects"] == 2
        assert again["confirmation"] == info["confirmation"]
        ci("approve", req, "--confirm", token, worker=True, success=False)
        assert ci("approve", req, "--confirm", info["confirmation"], worker=True)["state"] == "approved"
        assert ci("status")["state"] == "ready" and attempts() == [0, 0]
        result = ci("resume")
        assert result["state"] == "succeeded" and all(w["verified"] for w in result["workers"])
        assert ci("--confirm", token)["pipeline"] == result["pipeline"]
        assert ci("resume")["pipeline"] == result["pipeline"]
        assert attempts() == [1, 1]
        latest = ci()
        assert latest["pipeline"] != result["pipeline"] and attempts() == [2, 2]
        assert ci(success=False)["state"] == "blocked" and attempts() == [2, 2]
        original = root / "controller/runtime/pipelines" / latest["workers"][0]["task"] / "ci.json"
        saved = original.read_bytes()
        original.write_bytes(b"{}")
        assert ci("status", success=False)["workers"][0]["state"] == "invalid"
        original.write_bytes(saved)
        assert ci("status")["state"] == "succeeded"
        stamp = source.stat()
        source.write_text("exit 7\n".ljust(stamp.st_size))
        os.utime(source, ns=(stamp.st_atime_ns, stamp.st_mtime_ns))
        delta = ci("--preview")
        assert delta["capture"]["stored_objects"] == 1 and delta["capture"]["stored_bytes"] == stamp.st_size
        assert delta["capture"]["reused_objects"] == 1 and delta["confirmation"] != token
        ci("--confirm", token, success=False)
        changed = ci(success=False)
        assert changed["confirmation"] != token and attempts() == [2, 2]
        new = ci("--confirm", changed["confirmation"], success=False)
        only_change = ci("review", new["id"], "--via", here, "--no-mdns", worker=True)
        assert only_change["transfer"]["downloaded_bytes"] == stamp.st_size
        assert only_change["transfer"]["reused_objects"] == 1
        print("Second capture and pull reused all objects. Same-size, same-mtime edit sent one object.")
        ci("decline", new["id"], worker=True)
        assert ci("resume", success=False)["state"] == "blocked"
        assert attempts() == [2, 2]
        print("Paired CI, owner review, replay, reuse, changed files, refusal and verified history passed.")

        def local_run(success=True):
            token = ci("--on", "@local", "--preview")["confirmation"]
            return ci("--on", "@local", "--confirm", token, success=success)

        assert local_run(False)["workers"][0]["exit_code"] == 7
        script = tests / "custom.sh"
        script.write_text("""test "$1" = 'a,b; test' || exit 9
printf '%s\\n' '{"score":2,"rows":[1,2]}' > "$SUNDANCER_OUTPUT_DIR/report.json"
""")
        cfg.update(test={"command": ["/bin/sh", "tests/custom.sh", "a,b; test"]},
                   outputs=["ci.json", "report.json"],
                   checks={"report.json": {"required": ["score"], "ranges": {"score": [1, 3]},
                                           "samples": {"rows": 2}}})
        path.write_text(json.dumps(cfg))
        assert local_run()["state"] == "succeeded"
        cfg["checks"]["report.json"]["samples"]["rows"] = 3
        path.write_text(json.dumps(cfg))
        assert "samples" in local_run(False)["workers"][0]["reason"]
        cfg.update(test="python", outputs=["ci.json"], checks={}, min_passed=1)
        path.write_text(json.dumps(cfg))
        (tests / "test_one.py").write_text("import unittest\nclass Test(unittest.TestCase):\n"
                                           "    def test_one(self): self.assertTrue(True)\n")
        assert local_run()["workers"][0]["tests_passed"] == 1
        cfg["min_passed"] = 2
        path.write_text(json.dumps(cfg))
        assert "at least 2" in local_run(False)["workers"][0]["reason"]
        before = attempts()
        link = tests / "link"
        link.symlink_to(source)
        ci("--preview", success=False)
        link.unlink()
        os.link(source, link)
        ci("--preview", success=False)
        link.unlink()
        cfg["files"] = ["../worker"]
        path.write_text(json.dumps(cfg))
        ci("--preview", success=False)
        path.write_text('{"version":1,"version":2}')
        ci("--preview", success=False)
        assert before == attempts()
        print("Exit 7, literal argv, required JSON, ranges, counts, Python, path and link checks passed.")

        # Kill the controller after admission, leaving its worker task intact.
        cfg.pop("min_passed")
        cfg.update(test="shell", files=["tests/check.sh"], on=["@local"])
        path.write_text(json.dumps(cfg))
        source.write_text('i=0\nwhile ! test -f "$HOME/done"; do i=$((i+1)); test "$i" -lt 350; sleep 0.1; done\n')
        token = ci("--preview")["confirmation"]
        active = ci("--confirm", token, "--detach")
        pid = active["pipeline"]

        def running():
            run = call("pipeline", "status", pid)
            attempts = run["stages"]["worker-1"]["attempts"]
            return run if attempts and attempts[0]["state"] == "running" else None

        until(running, "CI stage running")
        run = running()
        job = run["job"]
        task = run["stages"]["worker-1"]["attempts"][0]["id"]
        native(env, "job", "cancel", job)
        native(env, "job", "wait", job)
        (root / "done").touch()
        source.write_text("exit 9\n")
        assert ci("status", "--project", project)["controller_active"] is False
        restored = ci("resume")
        assert restored["state"] == "succeeded" and restored["pipeline"] == pid
        assert restored["workers"][0]["task"] == task
        assert attempts() == [before[0] + 1, before[1]]
        print("Resumed the original controller task with edited working files and exactly one charge.")

        cargo = root / "cargo"
        src = cargo / "src"
        src.mkdir(parents=True)
        (cargo / "Cargo.toml").write_text('[package]\nname="fixture"\nversion="0.1.0"\nedition="2021"\n')
        lib = src / "lib.rs"
        lib.write_text("")
        subprocess.run(["cargo", "generate-lockfile", "--offline"], cwd=cargo, env=env, check=True)
        assert call("init", "--project", cargo)["config"]["test"] == "cargo"
        for code, expected in [("", False), ("#[test] #[ignore] fn ignored() {}", False),
                               ("#[test] fn passing() {}", True),
                               ("#[test] fn failing() { panic!() }", False)]:
            lib.write_text(code)
            token = ci("--project", cargo, "--preview")["confirmation"]
            report = ci("--project", cargo, "--confirm", token, success=expected)
            assert (report["state"] == "succeeded") == expected, report
            if expected:
                assert report["workers"][0]["tests_passed"] == 1
        assert ci("status")["pipeline"] == pid
        print("Actual Cargo empty, ignored-only, passing and failing projects checked under a separate root.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        exercise(Path(folder))
