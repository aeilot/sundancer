"""Descriptor-relative text file reads for both sides of a Sundancer edit."""
import contextlib
import hashlib
import json
import os
from pathlib import Path
import stat
import sys


DIRECTORY = os.O_DIRECTORY | os.O_RDONLY | os.O_NOFOLLOW
MAX_TEXT = 96 * 1024


def sha(data):
    return hashlib.sha256(data).hexdigest()


def encode(value):
    return json.dumps(value, sort_keys=True, ensure_ascii=False, separators=(",", ":")).encode("utf-8")


@contextlib.contextmanager
def parent_fd(root_fd, path):
    # Paths are already checked against the project capture policy.
    parts = path.split("/")
    if not all(p and not p.startswith(".") and "\\" not in p for p in parts):
        raise ValueError("invalid project path")
    parent = os.dup(root_fd)
    try:
        for part in parts[:-1]:
            child = os.open(part, DIRECTORY, dir_fd=parent)
            os.close(parent)
            parent = child
        yield parent, parts[-1]
    finally:
        os.close(parent)


def read_leaf(parent, name, limit=MAX_TEXT):
    try:
        before = os.stat(name, dir_fd=parent, follow_symlinks=False)
    except FileNotFoundError:
        return None, None
    if (not stat.S_ISREG(before.st_mode) or before.st_nlink != 1
            or before.st_size > limit or before.st_mode & 0o7000):
        raise ValueError(f"expected a small regular file without links or special mode bits at {name}")
    flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
    with os.fdopen(os.open(name, flags, dir_fd=parent), "rb") as stream:
        if not os.path.samestat(before, os.fstat(stream.fileno())):
            raise ValueError(f"file replaced while opening {name}")
        data = stream.read(limit + 1)
        after = os.fstat(stream.fileno())
        if (len(data) != before.st_size or before.st_ctime_ns != after.st_ctime_ns
                or before.st_mtime_ns != after.st_mtime_ns or after.st_nlink != 1):
            raise ValueError(f"file changed while reading {name}")
        return data, after


def as_text(data, meta):
    if data is None:
        return None
    if b"\0" in data:
        raise ValueError("binary edits are unsupported")
    return {"text": data.decode("utf-8"), "executable": bool(meta.st_mode & 0o111)}


def read_text_at(fd, path):
    with parent_fd(fd, path) as (parent, name):
        return as_text(*read_leaf(parent, name))
