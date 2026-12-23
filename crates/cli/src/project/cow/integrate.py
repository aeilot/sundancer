# Appended to file_io.py. The controller supplies verified versions on stdin.
# No project file or proposed resolution is evaluated as Python or shell code.
import difflib
import secrets
import subprocess
import tempfile


def merge_file(old, current, incoming):
    if current == old or current == incoming:
        return incoming
    if incoming == old:
        return current
    if old is None or incoming is None or current is None:
        raise Conflict("add/add or delete/edit")
    # If the same bit changed on both sides the two new values agree.
    executable = incoming["executable"] if current["executable"] == old["executable"] else current["executable"]
    if current["text"] == old["text"] or incoming["text"] == current["text"]:
        text = incoming["text"]
    elif incoming["text"] == old["text"]:
        text = current["text"]
    else:
        with tempfile.TemporaryDirectory(prefix="sundancer-merge-") as tmp:
            for name, version in [("current", current), ("base", old), ("incoming", incoming)]:
                (Path(tmp) / name).write_bytes(version["text"].encode("utf-8"))
            proc = subprocess.run(["git", "merge-file", "-p", "current", "base", "incoming"],
                                  cwd=tmp, stdin=subprocess.DEVNULL, capture_output=True)
            if 0 < proc.returncode <= 127:
                raise Conflict("overlapping lines")
            proc.check_returncode()
            text = proc.stdout.decode("utf-8")
    if len(text.encode("utf-8")) > MAX_TEXT:
        raise Conflict("merged file exceeds the text limit")
    return {"text": text, "executable": executable}


class Conflict(Exception):
    pass


def patch(name, before, after):
    if before == after:
        return ""
    lines = [f"diff --git a/{name} b/{name}\n"]
    def mode(file):
        return "100755" if file["executable"] else "100644"
    if before is None:
        lines.append(f"new file mode {mode(after)}\n")
    elif after is None:
        lines.append(f"deleted file mode {mode(before)}\n")
    elif mode(before) != mode(after):
        lines.extend([f"old mode {mode(before)}\n", f"new mode {mode(after)}\n"])
    def content(file):
        return [] if file is None else file["text"].splitlines(keepends=True)
    for row in difflib.unified_diff(content(before), content(after),
                                    fromfile=f"a/{name}" if before else "/dev/null",
                                    tofile=f"b/{name}" if after else "/dev/null"):
        lines.append(row)
        if not row.endswith("\n"):
            lines.append("\n\\ No newline at end of file\n")
    return "".join(lines)


def git_state(root, paths):
    # Only query existing index entries and HEAD. Do not refresh the index.
    if not os.path.lexists(root / ".git"):
        return None
    def git(*args):
        return subprocess.run(["git", "--no-optional-locks", "--literal-pathspecs", *args],
                              cwd=root, stdin=subprocess.DEVNULL, capture_output=True)
    head = git("rev-parse", "--verify", "HEAD")
    index = git("ls-files", "-s", "-z", "--", *paths)
    index.check_returncode()
    return {"head": sha(head.stdout), "index": sha(index.stdout)}


def file_stamp(meta):
    return None if meta is None else [meta.st_dev, meta.st_ino, meta.st_mode,
                                     meta.st_mtime_ns, meta.st_uid, meta.st_gid]


def inspect(req, root):
    info = os.fstat(root)
    if [info.st_dev, info.st_ino] != req["identity"]:
        raise ValueError("original worktree changed")
    for path, expected in req["inputs"].items():
        with parent_fd(root, path) as (parent, name):
            raw, meta = read_leaf(parent, name, 64 * 1024 * 1024)
        if (raw is None or sha(raw) != expected["digest"]
                or bool(meta.st_mode & 0o111) != expected["executable"]):
            raise ValueError(f"non-edit input {path} changed, prepare a new workspace")
    live, stamps = {}, {}
    for path in req["base"]:
        with parent_fd(root, path) as (parent, name):
            raw, meta = read_leaf(parent, name)
            live[path], stamps[path] = as_text(raw, meta), file_stamp(meta)
    return live, stamps


def combine(req, root):
    live, stamps = inspect(req, root)
    if req["action"] == "initial":
        if live != req["base"]:
            raise ValueError("edit targets must be captured files or absent new paths")
        return {}
    merged, conflicts, used = {}, {}, {}
    for name, old in req["base"].items():
        current = live[name]
        alternatives = {alias: changes[name] for alias, changes in req["patches"].items()
                        if name in changes}
        seen = []
        try:
            if req.get("anchor") is not None:
                # The prior integrated tree was never applied. Incorporate
                # only worktree edits made since that round was forked.
                current = merge_file(req["anchor"][name], current, old)
            for incoming in alternatives.values():
                if incoming not in seen:
                    current = merge_file(old, current, incoming)
                    seen.append(incoming)
        except Conflict as conflict:
            detail = {"path": name, "base": old, "live": live[name], "workers": alternatives,
                      "reason": str(conflict)}
            token = sha(encode(detail))
            choice = req["resolutions"].get(name)
            if choice is None or choice["pin"] != token:
                conflicts[name] = dict(detail, pin=token)
                continue
            current = choice["version"]
            used[name] = choice["source"]
        merged[name] = current
    changes = [name for name in merged if merged[name] != live[name]]
    diff = "".join(patch(name, live[name], merged[name]) for name in changes)
    git = git_state(Path(req["root"]), req["base"])
    pin = sha(encode([req["identity"], stamps, git, live, merged, used, conflicts]))
    plan = dict(live=live, merged=merged, changes=changes, diff=diff, conflicts=conflicts,
                used=used, pin=pin, git=git)
    if "git_history" in req and req["action"] != "apply":
        plan["git_history"] = record_history(req, plan)
    if req["action"] == "apply":
        if conflicts or pin != req["expect"]:
            raise ValueError("worktree or candidate changed since review")
        install(req, root, plan, stamps)
    return plan


def create_temp(parent, name, version, old):
    if version is None:
        return
    mode = old[2] & 0o777 if old else 0o600
    if version["executable"] and not (mode & 0o111):
        mode |= (mode & 0o444) >> 2 | 0o100
    if not version["executable"]:
        mode &= ~0o111
    flags = os.O_CREAT | os.O_EXCL | os.O_WRONLY | os.O_NOFOLLOW
    with os.fdopen(os.open(name, flags, 0o600, dir_fd=parent), "wb") as out:
        out.write(version["text"].encode("utf-8"))
        out.flush()
        os.fchmod(out.fileno(), mode)
        os.fsync(out.fileno())


def move_new(parent, source, name):
    # An exclusive publication never overwrites a concurrently created file.
    # Only the staged file has two names, briefly, within the same directory.
    os.link(source, name, src_dir_fd=parent, dst_dir_fd=parent, follow_symlinks=False)
    os.unlink(source, dir_fd=parent)


def install(req, root, plan, stamps):
    staged = []
    with contextlib.ExitStack() as stack:
        try:
            for path in plan["changes"]:
                parent, name = stack.enter_context(parent_fd(root, path))
                tmp = ".sundancer-" + secrets.token_hex(16)
                row = dict(parent=parent, name=name, path=path, temp=tmp, backup=tmp + "-prior",
                           moved=False, written=False)
                staged.append(row)
                create_temp(parent, tmp, plan["merged"][path], stamps[path])
            if inspect(req, root) != (plan["live"], stamps) or git_state(Path(req["root"]), req["base"]) != plan["git"]:
                raise ValueError("worktree changed during staging")
            for row in staged:
                parent, name, path = row["parent"], row["name"], row["path"]
                with parent_fd(root, path) as (actual, _):
                    if not os.path.samestat(os.fstat(actual), os.fstat(parent)):
                        raise ValueError("target directory replaced")
                if stamps[path] is not None:
                    os.rename(name, row["backup"], src_dir_fd=parent, dst_dir_fd=parent)
                    row["moved"] = True
                    data, meta = read_leaf(parent, row["backup"])
                    if file_stamp(meta) != stamps[path] or as_text(data, meta) != plan["live"][path]:
                        raise ValueError(f"file changed before write at {path}")
                if plan["merged"][path] is not None:
                    move_new(parent, row["temp"], name)
                    row["written"] = True
            if inspect(req, root)[0] != plan["merged"]:
                raise ValueError("files changed during write-back")
        except BaseException as error:
            problems = []
            for row in reversed(staged):
                parent, name, path = row["parent"], row["name"], row["path"]
                try:
                    if row["written"]:
                        if as_text(*read_leaf(parent, name)) != plan["merged"][path]:
                            raise ValueError("another writer changed the result")
                        os.unlink(name, dir_fd=parent)
                    if row["moved"]:
                        move_new(parent, row["backup"], name)
                except (OSError, ValueError):
                    problems.append(path + " (" + row["backup"] + ")")
            if problems:
                raise RuntimeError("check preserved backups after concurrent writes: " + ", ".join(problems)) from error
            raise
        finally:
            for row in staged:
                with contextlib.suppress(FileNotFoundError):
                    os.unlink(row["temp"], dir_fd=row["parent"])
        for row in staged:
            if row["moved"]:
                os.unlink(row["backup"], dir_fd=row["parent"])


if __name__ == "__main__":
    try:
        request = json.load(sys.stdin.buffer)
        if request["action"] == "history":
            sys.stdout.buffer.write(encode(prepare_history(request)))
        else:
            root_fd = os.open(request["root"], DIRECTORY)
            try:
                sys.stdout.buffer.write(encode(combine(request, root_fd)))
            finally:
                os.close(root_fd)
    except (ValueError, OSError, RuntimeError, subprocess.CalledProcessError) as problem:
        sys.exit(str(problem))
