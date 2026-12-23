"""Check COW write-back recovery and Git reconstruction without running a worker."""
import json
import os
from pathlib import Path
import subprocess
import tempfile


def helpers():
    package = Path(__file__).resolve().parents[2] / "crates/cli/src/project/cow"
    namespace = {"__name__": "sundancer_cow_fixture"}
    for source in ("file_io.py", "git_workspace.py", "integrate.py"):
        file = package / source
        exec(compile(file.read_bytes(), str(file), "exec"), namespace)
    return namespace


def text(s):
    return dict(text=s, executable=False)


def exercise(tree, helper):
    root = os.open(tree, helper["DIRECTORY"])
    try:
        info = os.fstat(root)
        base = {"a": text("one\n"), "b": text("two\n"), "c": None}
        edits = {"a": text("first\n"), "b": None, "c": text("third\n")}
        for name, value in base.items():
            if value:
                (tree / name).write_bytes(value["text"].encode())
        request = dict(root=str(tree), identity=[info.st_dev, info.st_ino], inputs={},
                       action="merge", base=base, patches={"@local": edits}, resolutions={})
        combine = helper["combine"]
        plan = combine(request, root)
        assert plan["merged"] == edits and not plan["conflicts"]
        request.update(action="apply", expect=plan["pin"])
        original = helper["move_new"]

        def interrupted(parent, source, name):
            if name == "c":
                raise OSError("interrupted after two files")
            original(parent, source, name)

        helper["move_new"] = interrupted
        try:
            combine(request, root)
        except OSError as error:
            assert "interrupted after two" in str(error)
        else:
            raise AssertionError("expected write failure")
        finally:
            helper["move_new"] = original
        assert helper["inspect"](request, root)[0] == base
        assert not list(tree.glob(".sundancer-*"))
        (tree / "c").write_text("concurrent")
        try:
            combine(request, root)
        except ValueError as error:
            assert "changed since review" in str(error)
        else:
            raise AssertionError("stale review accepted")
        assert (tree / "c").read_text() == "concurrent"
        assert (tree / "b").read_text() == "two\n"
    finally:
        os.close(root)


def check_git(root, helper):
    tree = root / "source"
    tree.mkdir()
    content = b"source\r\n"
    (tree / "file").write_bytes(content)
    sha = helper["sha"]
    repo = helper["GitHistory"](root / "history.git", 1700000000)
    spec = dict(files={"file": {"digest": sha(content), "executable": False}}, baseline="s-fixture")
    base = repo.initialize(tree, spec)
    change = {"file": text("edit\n")}
    receipt = repo.worker(base, change, "@local", "task-1")
    worker = dict(stage="worker-1", alias="@local", task="task-1", git=dict(receipt, tree="0"*40))
    version = {"file": text(content.decode())}
    req = dict(git_history=dict(directory=str(repo.repo), timestamp=1700000000,
                                base=base, workers=[worker]), base=version, patches={"@local": change})
    plan = dict(pin=sha(b"candidate"), conflicts={}, live=version, merged=change)
    try:
        helper["record_history"](req, plan)
    except ValueError as error:
        assert "Git receipt" in str(error)
    else:
        raise AssertionError("worker tree with incorrect Git ID accepted")
    assert repo.call("for-each-ref", "--format=%(refname)") == "refs/heads/base"
    worker["git"] = receipt
    checked = helper["record_history"](req, plan)
    assert checked["candidate"]["tree"] == receipt["tree"]
    assert checked["workers"]["@local"]["commit"] == receipt["commit"]
    assert subprocess.check_output(["git", "--git-dir=" + str(repo.repo), "show", "base:file"]) == content
    assert json.loads(json.dumps(checked)) == helper["record_history"](req, plan)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run this check without -O")
    with tempfile.TemporaryDirectory(prefix="sundancer-write-back-") as temp:
        namespace = helpers()
        exercise(Path(temp), namespace)
        check_git(Path(temp), namespace)
        print("COW rollback, concurrent changes and independent Git object checks passed.")
