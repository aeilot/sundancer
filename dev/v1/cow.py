"""Verify isolated edits, conflict delegation and gated write-back on two real loopback workers."""
import json
import os
from pathlib import Path
import subprocess
import tempfile

from pipeline import NATIVE, native, serve, until


EDIT = """import os
import subprocess
from pathlib import Path
role = os.environ["SUNDANCER_COW_DEVICE"]
assert os.environ["SUNDANCER_COW_MODE"] == "agents"
assert Path.cwd().samefile(os.environ["SUNDANCER_INPUT_DIR"])
assert Path(".git").is_file() and not Path(".env").exists()
def git(*args):
    return subprocess.check_output(["git", *args], text=True).strip()
assert git("rev-parse", "HEAD") == os.environ["SUNDANCER_COW_GIT_BASE"]
assert git("branch", "--show-current") == "worker"
assert git("status", "--porcelain") == git("remote") == ""
source = Path("src/body")
assert source.read_text().startswith("alpha")
source.write_text(source.read_text().replace(*(("alpha","one") if role == "@local" else ("omega","two"))))
Path("src/decision").write_text(role)
Path("excluded").write_text("private change")
git("add", "excluded")
Path("src/new").write_text("agreed")
if role == "@arch":
    Path("src/old").unlink()
    Path("src/tool").chmod(0o700)
"""

VERIFY = """from pathlib import Path
import os
assert Path("src/decision").read_text() == "resolved"
assert Path("src/new").read_text() == "agreed"
assert Path("excluded").read_text() == "unchanged"
assert not Path("src/old").exists()
assert os.access("src/tool",os.X_OK)
body = Path("src/body").read_text()
assert body.startswith("one") and "two" in body and "mine" in body
"""

RESOLVE = """import json;from pathlib import Path as P;v=json.loads(P("conflict.json").read_text());assert len(v["conflict"]["workers"])==2 and not P("src").exists();P("resolution.txt").write_text("resolved")"""


def exercise(root):
    project = root / "example"
    src = project / "src"
    src.mkdir(parents=True)
    env = dict(HOME=str(root), PATH=os.environ["PATH"], SUNDANCER_HOME=str(root / "controller"))
    other = dict(env, SUNDANCER_HOME=str(root / "worker"))
    body = src / "body"
    original = "alpha\n1\n2\n3\n4\n5\n6\n7\nomega\n"
    body.write_text(original)
    (src / "decision").write_text("unknown")
    (src / "old").write_text("remove me")
    (src / "tool").write_text("tool")
    (project / "excluded").write_text("unchanged")
    (project / ".env").write_text("private")
    (project / "edit.py").write_text(EDIT)
    (project / "verify.py").write_text(VERIFY)
    cfg = dict(version=1, name="lab", on=["@local", "@arch"],
               files=["src", "edit.py", "verify.py", "excluded"],
               test={"command": ["python3", "-B", "verify.py"]}, outputs=["ci.json"],
               max_runs=3, timeout_secs=45, ttl_secs=300, parallelism=2)
    (project / "sundancer.json").write_text(json.dumps(cfg))

    def git(*args):
        return subprocess.check_output(["git", *args], cwd=project, env=env)

    git("init", "-q")
    git("add", "src/body")
    staged = git("ls-files", "-s")

    def call(*args, worker=False, fail=False):
        proc = subprocess.run([NATIVE, *args], cwd=project, env=other if worker else env,
                              text=True, stdin=subprocess.DEVNULL, capture_output=True, timeout=40)
        assert (proc.returncode != 0) == fail, (args, proc.stdout[:1000], proc.stderr[:700])
        if fail:
            assert "panicked" not in proc.stderr
            return proc.stderr
        return json.loads(proc.stdout)

    def cow(*args, **kw):
        return call("cow", *args, **kw)

    def run(preview, delegated=False):
        workspace, req = preview["workspace"], preview["request"]
        assert cow("status", workspace)["state"] == "preview"
        cow("resume", workspace, fail=True)
        cow("start", workspace, "--confirm", "0" * 64, fail=True)
        start = ["start", workspace, "--confirm", preview["confirmation"]]
        status = cow(*start)
        if delegated:
            assert status["delegated_reviews"] == {"@arch": "approved"}, status
            assert not call("ci", "pending", worker=True)["requests"]
        if status["state"] == "pending" and "pipeline" not in status:
            grant = call("ci", "review", req, "--via", here, "--no-mdns", worker=True)
            assert grant["policy"]["snapshot"] == preview["policy"]["snapshot"]
            call("ci", "approve", req, "--confirm", grant["confirmation"],
                 "--via", here, "--no-mdns", worker=True)
            status = cow("resume", workspace)
        pipeline = status["pipeline"]

        def done():
            state = cow("status", workspace)
            return state if state.get("terminal") else None

        report = until(done, "workspace", timeout=60)
        assert all(w["verified"] for w in report["workers"])
        assert cow(*start)["pipeline"] == pipeline
        return workspace

    with serve(other) as addr, serve(env) as here:
        local, remote = native(env, "node", "id"), native(other, "node", "id")
        invitation = native(other, "fleet", "invite", "--for", local)
        native(env, "fleet", "join", "--via", addr, "--no-mdns", data=invitation + "\n")
        native(other, "remote", "--to", local, "--via", here, "--no-mdns", "ping")
        (root / "controller/runtime/names.json").write_text(json.dumps({remote: "arch"}))
        for path in ["../secret", ".env", "excluded.key", "sundancer.json", "src/body/child", "src"]:
            cow("run", "--edit", path, "--", "true", fail=True)
        args = ["run", "--git", "--mode", "agents"]
        for name in ["decision", "body", "new", "old", "tool"]:
            args.extend(["--edit", "src/" + name])
        preview = cow(*args, "--", "python3", "-B", "edit.py")
        snapshot = preview["git_workspace"]

        def history(*args):
            return git("--git-dir=" + snapshot["directory"], *args)

        assert history("rev-parse", "base").decode().strip() == snapshot["base"]
        assert history("remote") == b""
        assert not history("ls-tree", "-r", "base", "--", ".env", "sundancer.json")
        assert {t["argv"][-1] for t in preview["targets"]} == {"@local", "@arch"}
        assert preview["policy"]["max_runs"] == 1 and "agent_warning" in preview
        assert not call("ci", "pending", worker=True)["requests"]
        workspace = run(preview)
        assert body.read_text() == original and not (src / "new").exists()
        task = cow("status", workspace)["workers"][0]["task"]
        receipt = root / "controller/runtime/pipelines" / task / "cow.json"
        data = receipt.read_bytes()
        receipt.write_bytes(b"{}")
        cow("diff", workspace, fail=True)
        receipt.write_bytes(data)
        body.write_text(original.replace("4", "mine"))
        result = cow("diff", workspace)
        assert result["state"] == "conflict" and list(result["conflicts"]) == ["src/decision"]
        assert "candidate" not in result["git_history"]
        for alias, info in result["git_history"]["workers"].items():
            assert history("rev-parse", info["branch"]).decode().strip() == info["commit"]
            assert history("rev-parse", info["commit"]+"^").decode().strip() == snapshot["base"]
            assert history("show", info["commit"]+":src/decision") == alias.encode()
            assert history("show", info["commit"]+":excluded") == b"unchanged"
        assert all(sum(w["storage"].values()) == 7 for w in result["workers"])
        assert "+one" in result["diff"] and "+two" in result["diff"]
        assert "excluded" not in result["changed"]
        cow("test", workspace, fail=True)
        cow("apply", workspace, fail=True)
        assignment = cow("delegate", workspace, "src/decision", "--on", "@arch", "--", "python3", "-c", RESOLVE)
        assert {f["path"] for f in assignment["files"]} == {
            "ci.sh", "project/conflict.json", "project/sundancer-cow.py", "project/sundancer-cow.json"}
        resolver = run(assignment)
        merged = cow("resolve", workspace, "src/decision", "--delegate", resolver)
        assert merged["state"] == "merged" and "+resolved" in merged["diff"]
        first = merged["git_history"]["candidate"]["commit"]
        assert history("show", first+":src/decision") == b"resolved"
        assert len(history("rev-list", "-1", "--parents", first).split()) == 4
        cow("apply", workspace, fail=True)
        run(cow("test", workspace))
        review = cow("apply", workspace)
        assert review["state"] == "apply_review"
        cow("apply", workspace, "--confirm", "f" * 64, fail=True)
        # A changed source, directory alias or receipt may not reuse an old approval.
        args = ["apply", workspace, "--confirm", review["confirmation"]]
        (project / "sundancer.json").write_text(json.dumps(dict(cfg, timeout_secs=1)))
        cow(*args, fail=True)
        (project / "sundancer.json").write_text(json.dumps(cfg))
        (project / "excluded").write_text("changed")
        cow(*args, fail=True)
        (project / "excluded").write_text("unchanged")
        (src / "new").symlink_to(project / "excluded")
        cow(*args, fail=True)
        (src / "new").unlink()
        assert (src / "old").exists() and git("ls-files", "-s") == staged
        body.write_text(body.read_text().replace("5", "local addition"))
        cow(*args, fail=True)
        call("approvals", "allow", "--reviewer", local, "--controller", local, "--mission", "lab",
             "--max-runs", "1", "--timeout", "45", worker=True)
        run(cow("test", workspace, "--on", "@local,@arch", "--use-delegation"), delegated=True)
        stamp = cow("apply", workspace)["confirmation"]
        assert stamp != review["confirmation"]
        applied = cow("apply", workspace, "--confirm", stamp)
        assert applied["state"] == "applied"
        current = cow("status", workspace)
        assert "cow diff" not in current["next"] and current["git_history"] == applied["git_history"]
        final = applied["git_history"]["candidate"]["commit"]
        assert final != first
        for name in ["body", "decision", "new", "tool"]:
            assert history("show", final+":src/"+name) == (src / name).read_bytes()
        assert history("ls-tree", final, "--", "src/old") == b""
        assert history("ls-tree", final, "--", "src/tool").startswith(b"100755 ")
        assert history("show", final+":excluded") == b"unchanged"
        assert not git("for-each-ref", "--format=%(refname)")
        history("fsck", "--strict", "--no-dangling")
        cow("apply", workspace, "--confirm", stamp, fail=True)
        assert git("ls-files", "-s") == staged and not list(src.glob(".sundancer-*"))
        assert "local addition" in body.read_text() and (project / ".env").read_text() == "private"
        subprocess.run(["python3", "-B", "verify.py"], cwd=project, check=True, env=env)
        print("Two Git worktrees, verified commits, conflict assignment, combined tests, stale review and write-back passed.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="sundancer-cow-") as temp:
        exercise(Path(temp))
