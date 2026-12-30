"""Exercise 1.7.4 and 2.0 side by side with a disposable two-voter mission."""
import argparse
from contextlib import closing, contextmanager
import json
import os
from pathlib import Path
import shutil
import sqlite3
import subprocess
import tempfile
import time

EXAMPLES = Path(__file__).resolve().parents[2] / "examples"


class Node:
    def __init__(self, root, name, binary):
        self.home = root / name
        self.env = dict(HOME=str(root), PATH=os.environ["PATH"], SUNDANCER_HOME=str(self.home))
        self.binary = binary
        self.id = self.run("node", "id")
        self.address = "127.0.0.1:0"

    def run(self, *args, data=None, refused=None):
        result = subprocess.run([self.binary, *args], env=self.env, input=data, text=True,
                                capture_output=True, timeout=30)
        if refused:
            assert result.returncode and any(s in result.stderr for s in refused), result
        else:
            assert result.returncode == 0, result
        return result.stdout.strip()

    @contextmanager
    def serve(self):
        command = [self.binary, "node", "serve", "--bind", self.address, "--no-mdns",
                   "--slots", "cpu=1"]
        with subprocess.Popen(command, env=self.env, text=True, stdout=subprocess.PIPE) as node:
            try:
                info = json.loads(node.stdout.readline())
                assert info["endpoint"] == self.id
                self.address = info["addresses"][0]
                yield
            finally:
                node.terminate()
                node.wait(timeout=10)

    def schema(self):
        path = self.home / "runtime/missions/lab.db"
        with closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True)) as db:
            assert db.execute("pragma integrity_check").fetchall() == [("ok",)]
            return db.execute("pragma user_version").fetchone()[0]

    def budget(self):
        path = self.home / "runtime/runtime.db"
        with closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True)) as db:
            assert db.execute("pragma integrity_check").fetchall() == [("ok",)]
            return db.execute("""
                SELECT max_runs, (SELECT count(*) FROM attempts WHERE grant_id = grants.id),
                       revoked_ms IS NOT NULL
                  FROM grants WHERE id = 'bench'
            """).fetchone()

    def wait(self, predicate, *args):
        deadline = time.monotonic() + 45
        while True:
            reply = json.loads(self.run(*args))
            if predicate(reply):
                return reply
            if time.monotonic() > deadline:
                raise TimeoutError(reply)
            time.sleep(0.2)


def test(root, old, new):
    owner = Node(root, "owner", old)
    peer = Node(root, "worker", old)
    assert owner.run("--version") == peer.run("--version") == "sundancer 1.7.4"
    launch = ("cluster", "submit", "--file", EXAMPLES / "cluster.json", "--id", "rolling")
    check = ("pool", "check", "--file", EXAMPLES / "cluster-check.json")
    status = ("mission", "status", "lab")
    with owner.serve():
        ticket = owner.run("fleet", "invite", "--for", peer.id)
        peer.run("fleet", "join", "--via", owner.address, "--no-mdns", data=ticket)
        peer.run("grant", "add", "--mission", "lab", "--id", "bench", "--peer", owner.id,
                 "--script", EXAMPLES / "cluster.sh", "--interpreter", "/bin/sh",
                 "--arg", "1..1024", "--output", "report.txt", "--max-runs", "8", "--pool", "cpu")
        with peer.serve():
            owner.run("task", "--device", peer.id, "--via", peer.address, "programs")
            peer.run("mission", "allow", "--mission", "lab", "--peer", owner.id)
            owner.run("mission", "create", "--id", "lab", "--member", peer.id,
                      "--route", f"{peer.id}={peer.address}")
            owner.wait(lambda s: s["leader"] in (owner.id, peer.id), *status)
    # Both writers are stopped. Back up identities, journals and grant ledgers together.
    assert owner.schema() == peer.schema() == 1
    assert peer.budget() == (8, 0, False)
    for node in (owner, peer):
        shutil.copytree(node.home, root / "before" / node.home.name, symlinks=True)

    owner.binary = new
    assert owner.run("--version").startswith("sundancer 2.")
    with owner.serve(), peer.serve():
        owner.wait(lambda s: s["leader"] in (owner.id, peer.id), *status)
        pool = json.loads(owner.run(*check))
        worker = next(d for d in pool["devices"] if d["device"] == peer.id)
        assert worker["candidate"]["eligible"] and worker["cluster_protocol"] is None, worker
        assert worker["resources"]["slots"]["cpu"]["free"] is None
        owner.run(*launch, refused=("UNSUPPORTED", "NOT_READY"))
        assert json.loads(owner.run("cluster", "list", "--mission", "lab"))["jobs"] == []
        assert owner.schema() == peer.schema() == 1
        print("Old worker eligible for direct work. Mixed voters refused the cluster job.")
    peer.binary = new
    with owner.serve(), peer.serve():
        owner.wait(lambda s: s["leader"] in (owner.id, peer.id), *status)
        assert json.loads(owner.run(*check))["summary"]["cluster_capable"] == 2
        assert json.loads(owner.run(*launch))["fresh"]
        done = owner.wait(lambda j: j["terminal"], "cluster", "inspect", "rolling", "--mission", "lab")
        assert done["succeeded"] == done["attempts"] == 8, done
        assert owner.schema() == peer.schema() == 2
        print("Both voters upgraded. The original grant produced eight successful attempts.")
    assert peer.budget() == (8, 8, False)
    peer.binary = old
    peer.run("node", "serve", "--bind", peer.address, "--no-mdns",
             refused=("unsupported mission database version 2",))
    assert peer.schema() == 2
    print("The old executable refused the upgraded mission database.")

    # Restore at the original paths while offline. A pre-upgrade grant is stale
    # even though its ledger has no record of the eight completed attempts.
    for node in (owner, peer):
        node.home.rename(root / ("after-" + node.home.name))
        shutil.copytree(root / "before" / node.home.name, node.home, symlinks=True)
        node.binary = old
        assert node.run("node", "id") == node.id and node.schema() == 1
    assert peer.budget() == (8, 0, False)
    peer.run("grant", "revoke", "bench")
    assert peer.budget() == (8, 0, True)
    print("Restored both 1.7.4 identities offline and revoked the stale grant before reconnecting.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("old", type=Path)
    parser.add_argument("new", type=Path)
    args = parser.parse_args()
    if not __debug__:
        raise SystemExit("Run with Python assertions enabled")
    with tempfile.TemporaryDirectory(prefix="sundancer-upgrade-") as tmp:
        test(Path(tmp), args.old.resolve(strict=True), args.new.resolve(strict=True))
