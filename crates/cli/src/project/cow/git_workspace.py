"""Private, deterministic Git history for approved snapshots and returned paths only."""
import subprocess
import tempfile


class GitHistory:
    def __init__(self, directory, timestamp):
        self.repo = Path(directory).absolute()
        # Never use an inherited GIT_DIR, index, object store, signing key or hook.
        self.env = {"PATH": os.environ["PATH"], "LC_ALL": "C", "GIT_CONFIG_NOSYSTEM": "1",
                    "GIT_CONFIG_GLOBAL": os.devnull, "GIT_TERMINAL_PROMPT": "0",
                    "GIT_NO_REPLACE_OBJECTS": "1"}
        for role in ("AUTHOR", "COMMITTER"):
            self.env["GIT_" + role + "_NAME"] = "Sundancer"
            self.env["GIT_" + role + "_EMAIL"] = "workspace@sundancer.invalid"
            self.env["GIT_" + role + "_DATE"] = f"@{timestamp} +0000"

    def call(self, *args, data=b"", tree=None, index=None):
        location = ["-C", str(tree)] if tree else ["--git-dir=" + str(self.repo)]
        env = self.env if index is None else dict(self.env, GIT_INDEX_FILE=str(index))
        cmd = ["git", *location, "-c", "core.hooksPath=" + os.devnull, *args]
        result = subprocess.run(cmd, cwd=self.repo.parent, env=env, input=data, capture_output=True)
        if result.returncode:
            reason = result.stderr[:512].decode("utf-8", "replace").strip()
            raise ValueError(f"private git {args[0]} failed: {reason}")
        return result.stdout.decode("ascii").strip()

    def commit(self, base, versions, subject, parents):
        # Feed blobs directly. Never run filters or stage undeclared worktree changes.
        with tempfile.TemporaryDirectory(dir=self.repo.parent) as tmp:
            index = Path(tmp) / "index"
            if base:
                self.call("read-tree", base, index=index)
            rows = bytearray()
            for path, contents, executable in versions:
                if contents is None:
                    mode, oid = "0", "0" * 40
                else:
                    mode = "100755" if executable else "100644"
                    oid = self.call("hash-object", "-w", "--stdin", data=contents)
                rows.extend(f"{mode} {oid}\t{path}\0".encode("utf-8"))
            self.call("update-index", "-z", "--index-info", data=bytes(rows), index=index)
            tree = self.call("write-tree", index=index)
        options = [arg for parent in parents for arg in ("-p", parent)]
        commit = self.call("commit-tree", tree, *options, "-m", subject)
        return {"base": base, "tree": tree, "commit": commit}

    def initialize(self, source, plan, objects=False):
        # Both ends build the same root commit. No refs, packs, remotes or config
        # from an existing repository cross the connection.
        self.call("init", "-q", "--bare", "--template=", "--initial-branch=base",
                  "--object-format=sha1", str(self.repo))

        def files():
            fd = os.open(source, DIRECTORY)
            try:
                for path, entry in plan["files"].items():
                    name = entry["digest"] if objects else path
                    with parent_fd(fd, name) as (parent, leaf):
                        content, _ = read_leaf(parent, leaf, 64 * 1024 * 1024)
                    if content is None or sha(content) != entry["digest"]:
                        raise ValueError(f"snapshot changed at {path}")
                    yield path, content, entry["executable"]
            finally:
                os.close(fd)
        base = self.commit(None, files(), "Snapshot " + plan["baseline"], [])["commit"]
        self.call("update-ref", "refs/heads/base", base)
        return base

    def checkout(self, tree, base):
        self.call("worktree", "add", "-q", "-b", "worker", "--no-checkout", str(tree), base)
        # The same COW materializer populates all worktrees, including binary inputs.
        self.call("read-tree", base, tree=tree)

    def edit(self, base, versions, subject, parents=None):
        rows = ((name, v["text"].encode("utf-8") if v else None, v and v["executable"])
                for name, v in versions.items())
        return self.commit(base, rows, subject, parents or [base])

    def worker(self, base, versions, alias, task):
        return self.edit(base, versions, f"Worker {alias} ({task})")


def prepare_history(req):
    repo = GitHistory(req["directory"], req["timestamp"])
    return {"base": repo.initialize(req["objects"], req, objects=True),
            "timestamp": req["timestamp"]}


def record_history(req, plan):
    spec = req["git_history"]
    repo = GitHistory(spec["directory"], spec["timestamp"])
    base = spec["base"]
    if repo.call("rev-parse", "--verify", "refs/heads/base^{commit}") != base:
        raise ValueError("private Git baseline changed")
    parents, refs, workers = [], {}, {}
    for worker in spec["workers"]:
        alias, stage = worker["alias"], worker["stage"]
        entry = repo.worker(base, req["patches"][alias], alias, worker["task"])
        if entry != worker["git"]:
            raise ValueError(f"Git receipt does not match verified changes from {alias}")
        refs[stage] = entry["commit"]
        workers[alias] = dict(entry, branch=stage)
        parents.append(entry["commit"])
    history = dict(directory=str(repo.repo), base=base, workers=workers)
    if not plan["conflicts"]:
        # Keep concurrent local edits as a separate parent of this candidate.
        if req["base"] != plan["live"]:
            local = repo.edit(base, plan["live"], "Worktree " + plan["pin"])
            refs["live/" + plan["pin"]] = local["commit"]
            history["local"] = local
            parents.append(local["commit"])
        merged = repo.edit(base, plan["merged"], "Candidate " + plan["pin"], parents)
        refs["candidates/" + plan["pin"]] = merged["commit"]
        history["candidate"] = merged
    # Publish the complete set together only after every worker ID matches.
    transaction = "".join(f"update refs/heads/{name} {oid}\n" for name, oid in refs.items())
    repo.call("update-ref", "--stdin", data=transaction.encode("ascii"))
    return history
