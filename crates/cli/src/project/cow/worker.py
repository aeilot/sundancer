# This file is appended to file_io.py in the approved project snapshot.
import ctypes
import fcntl
import shutil
import subprocess
import tempfile


def clone(src, dst):
    """Prefer APFS clonefile or Linux FICLONE, always use a distinct inode."""
    if sys.platform == "darwin":
        copier = getattr(ctypes.CDLL(None), "clonefile", None)
        if copier and copier(os.fsencode(src), os.fsencode(dst), 0) == 0:
            return "clone"
    if sys.platform.startswith("linux"):
        with open(src, "rb") as source, open(dst, "xb") as target:
            try:
                fcntl.ioctl(target.fileno(), 0x40049409, source.fileno())
                return "clone"
            except OSError:
                pass
    shutil.copyfile(src, dst)
    return "copy"


def materialize(root, tree, files):
    counts = {"clone": 0, "copy": 0}
    # Include exactly the pinned inputs, excluding the runner and any generated
    # files from the optional dependency preparation step.
    for path, entry in files.items():
        src, dst = root / path, tree / path
        meta = src.lstat()
        if (not stat.S_ISREG(meta.st_mode) or meta.st_nlink != 1
                or src.resolve(strict=True) != src):
            raise ValueError("expected private input files")
        dst.parent.mkdir(parents=True, exist_ok=True)
        counts[clone(src, dst)] += 1
        if src.samefile(dst) or sha(dst.read_bytes()) != entry["digest"]:
            raise ValueError("workspace does not match the pinned snapshot")
        dst.chmod(0o700 if entry["executable"] else 0o600)
    return counts


def identity(file):
    if file is None:
        return None
    return {"sha256": sha(file["text"].encode("utf-8")), "executable": file["executable"]}


def claude_options(test):
    """Allow one literal command. It still runs with this account's access."""
    if not test:
        return []
    return ["--settings", encode({"permissions": {"allow": [f"Bash({test})"]}}).decode("utf-8")]


@contextlib.contextmanager
def conversation(plan, task):
    if not plan.get("session"):
        yield None
        return
    talk = Conversation(plan["session"], task, plan.get("test"))
    try:
        yield talk
    except BaseException as error:
        talk.fail(error)
        raise
    finally:
        talk.release()


def worker():
    root = Path.cwd()
    plan = json.loads((root / "sundancer-cow.json").read_bytes())
    device = sys.argv[-1]
    argv = sys.argv[1:-1]
    output = Path(os.environ["SUNDANCER_OUTPUT_DIR"]).absolute()
    task = os.environ["SUNDANCER_TASK_ID"]
    with tempfile.TemporaryDirectory(dir=root.parent, prefix=".cow-") as tmp, \
            conversation(plan, task) as talk:
        # A provider may tie its history to the working directory. Each round
        # of a conversation gets a new tree at the same private path.
        tree = talk.tree if talk else Path(tmp) / "project"
        history = None
        if plan["git"]:
            history = GitHistory(Path(tmp) / "history.git", plan["git"]["timestamp"])
            base = history.initialize(root, plan)
            if base != plan["git"]["base"]:
                raise ValueError("worker Git baseline differs from the controller")
            history.checkout(tree, base)
        else:
            tree.mkdir(mode=0o700)
        stats = materialize(root, tree, plan["files"])
        fd = os.open(tree, DIRECTORY)
        try:
            before = {name: read_text_at(fd, name) for name in plan["edit"]}
            env = dict(os.environ, PWD=str(tree), SUNDANCER_INPUT_DIR=str(tree),
                       SUNDANCER_COW_DEVICE=device, SUNDANCER_COW_MODE=plan["mode"])
            for name in list(env):
                if (name.startswith(("GIT_", "SUNDANCER_SESSION_"))
                        or name == "SUNDANCER_COW_GIT_BASE"):
                    del env[name]
            if history:
                env["SUNDANCER_COW_GIT_BASE"] = base
            env["SUNDANCER_COW_EDIT"] = json.dumps(plan["edit"])
            if plan.get("goal") is None:
                subprocess.run(argv, cwd=tree, env=env, stdin=subprocess.DEVNULL, check=True)
            else:
                prompt = (f"You are {device} in a private project copy. Work in this directory. "
                          f"Only changes to {plan['edit']} can be returned. Do not commit or push.\n"
                          + (f"To run the project's tests, use exactly: {plan['test']}\n"
                             if plan.get("test") else "")
                          + (talk.reminder if talk else "") + plan["goal"])
                if talk:
                    talk.run(tree, env, prompt)
                else:
                    subprocess.run([*argv, *claude_options(plan.get("test"))], cwd=tree, env=env, input=prompt.encode("utf-8"),
                                   check=True)
            if not os.path.samestat(os.fstat(fd), tree.lstat()):
                raise ValueError("workspace was replaced")
            changes = {}
            for name, old in before.items():
                new = read_text_at(fd, name)
                if old != new:
                    changes[name] = {"before": identity(old), "after": new, "digest": identity(new)}
        finally:
            os.close(fd)
        result_data = {"schema": 1, "device": device, "task": task,
                       "baseline": plan["baseline"], "mode": plan["mode"],
                       "storage": stats, "changes": changes}
        if history:
            edits = {name: edit["after"] for name, edit in changes.items()}
            commit = history.worker(base, edits, device, task)
            history.call("update-ref", "refs/heads/worker", commit["commit"])
            result_data["git"] = commit
        payload = encode(result_data)
        if len(payload) > 128 * 1024:
            raise ValueError("edit response exceeds 128 KiB")
        with open(output / "cow.json", "xb") as result:
            result.write(payload)
        if talk:
            talk.complete(output, device)


if __name__ == "__main__":
    worker()
