"""Exercise the documented daily examples with isolated identities and real subprocesses."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from pipeline import NATIVE, ROOT, native, peer, serve, until

EXAMPLES = ROOT / "examples"


def daily(env, *args):
    return json.loads(subprocess.check_output(
        [sys.executable, "-B", EXAMPLES / "daily.py", *args],
        env=dict(env, SUNDANCER_BIN=str(NATIVE)), timeout=40))


def submit(env, plan, expected="succeeded"):
    def pipeline(*args, data=None):
        return json.loads(native(env, "pipeline", *args, data=data))

    raw = json.dumps(plan)
    preview = pipeline("preview", "-", data=raw)
    assert preview["budget"]["status"] == "sufficient", preview
    assert preview["max_agent_calls"] == 0
    job = pipeline("start", "-", data=raw)["job"]

    def done():
        record = pipeline("status", plan["id"])
        if record["state"] in ("pending", "waiting", "running"):
            return None
        assert record["state"] == expected, record
        return record

    record = until(done, "completed daily run", timeout=150)
    assert pipeline("start", "-", data=raw)["job"] == job, "reopen dispatched a new job"
    if expected != "succeeded":
        return
    for stage in record["stages"].values():
        attempt, = stage["attempts"]
        assert attempt["receipt"]["verified"] and attempt["receipt"]["exit_code"] == 0


def environment(root):
    return dict(HOME=str(root), SUNDANCER_HOME=str(root / "controller"), PATH=os.environ["PATH"])


def suites(root):
    # An empty Python suite must not produce a passing receipt.
    project = root / "project"
    tests = project / "tests"
    tests.mkdir(parents=True)
    env = dict(os.environ, SUNDANCER_OUTPUT_DIR=str(root), CARGO_TARGET_DIR=str(root / "target"))

    def run(suite):
        (root / "ci.json").unlink(missing_ok=True)
        return subprocess.run(["/bin/sh", EXAMPLES / "ci.sh", suite], cwd=root, env=env,
                              capture_output=True, text=True, timeout=45)

    assert run("python").returncode != 0 and not (root / "ci.json").exists()
    (tests / "test_platform.py").write_text(
        "import unittest\nclass Platform(unittest.TestCase):\n"
        "    @unittest.skip('unsupported platform')\n"
        "    def test_on_other_platform(self): pass\n")
    skipped = run("python")
    assert skipped.returncode != 0 and not (root / "ci.json").exists(), skipped
    (tests / "test_add.py").write_text("import unittest\nclass Add(unittest.TestCase):\n"
                                       "    def test_add(self): self.assertEqual(1+2, 3)\n")
    check = run("python")
    assert check.returncode == 0 and "Ran 2 tests" in check.stderr and "skipped=1" in check.stderr, check
    report = json.loads((root / "ci.json").read_text())
    assert report["suite"] == "python" and report["tests_passed"] == 1
    (project / "src").mkdir()
    lib = project / "src/lib.rs"
    lib.write_text("pub fn add(a:u8, b:u8) -> u8 {a+b}\n")
    (project / "Cargo.toml").write_text('[package]\nname="probe"\nversion="1.0.0"\nedition="2021"\n')
    subprocess.run(["cargo", "generate-lockfile", "--offline"], cwd=project, env=env, check=True, timeout=20)

    def cargo(expected):
        check = run("cargo")
        assert check.returncode == (0 if expected else 1), check
        if not expected:
            assert "0 passed" in check.stdout and not (root / "ci.json").exists(), check
            return
        report = json.loads((root / "ci.json").read_text())
        assert report["suite"] == "cargo" and report["tests_passed"] == expected, report

    cargo(0)
    lib.write_text("#[test] #[ignore] fn skipped() { panic!() }\n")
    cargo(0)
    lib.write_text("#[test] fn add() { assert_eq!(1+2,3); }\n")
    cargo(1)
    integration = tests / "probe.rs"
    integration.write_text("#[test] fn ok() {}\n#[test] #[ignore] fn skipped() { panic!() }\n")
    cargo(2)
    integration.write_text("#[test] fn fails() { assert_eq!(1+2,4); }\n")
    check = run("cargo")
    assert check.returncode == 101 and "1 passed" in check.stdout and "1 failed" in check.stdout, check
    assert not (root / "ci.json").exists()
    print("PASS  Python and offline Cargo. Empty, skipped and failed suites rejected. Passing targets counted.")


def ci(root, container, worker=NATIVE):
    env = environment(root)
    with peer(root, container, worker) as (address, remote, script), serve(env):
        controller = native(env, "node", "id")
        station = remote("node", "id")
        invite = remote("fleet", "invite", "--for", controller)
        native(env, "fleet", "join", "--via", address, "--no-mdns", data=invite + "\n")
        examples = Path(script).parent
        snap = json.loads(remote("snapshot", "create", "--file", f"ci.sh={examples}/ci.sh",
                                 "--file", f"project/squares.sh={examples}/squares.sh",
                                 "--file", f"project/tests/check.sh={examples}/ci-tests.sh"))["id"]
        share = json.loads(remote("snapshot", "share", snap, "--peer", controller))["id"]
        pulled = json.loads(native(env, "snapshot", "pull", "--from", station,
                                   "--share", share, "--via", address, "--no-mdns"))
        assert pulled["snapshot"] == snap and pulled["downloaded_objects"] == 3, pulled
        remote("snapshot", "revoke", share)
        for run in (lambda *args: native(env, *args), remote):
            assert json.loads(run("snapshot", "verify", snap, "--exact"))["verified"] == 3
            run("grant", "add", "--mission", "ci", "--id", "ci", "--peer", controller,
                "--snapshot", snap, "--run", "ci.sh", "--interpreter", "/bin/sh",
                "--arg", "shell", "--output", "ci.json", "--max-runs", "1", "--timeout", "60")
        system = "linux" if container or sys.platform != "darwin" else "macos"
        plan = daily(env, "ci", "daily-ci", snap, "--peer", station, "--suite", "shell", "--peer-os", system)
        submit(env, plan)
        journal = root / "journal"
        for _ in range(2):
            observed = daily(env, "observe", plan["id"], "--journal", journal)
            assert observed["state"] == "succeeded" and observed["attempts"] == 2
        unchecked = daily(env, "summary", journal)
        assert unchecked["unverified_by_last_state"] == {"succeeded": 1} and not unchecked["verified"]
        # The shell suite has no test counter. A stricter request must fail
        # closed even when both artifact digests and exit codes are correct.
        rejected = subprocess.run(
            [sys.executable, "-B", EXAMPLES / "daily.py", "verify", plan["id"], "--journal", journal,
             "--min-passed", "1"], env=dict(env, SUNDANCER_BIN=str(NATIVE)),
            capture_output=True, text=True, timeout=40)
        assert rejected.returncode and "passing tests" in rejected.stderr and not daily(
            env, "summary", journal)["verified"], rejected
        for _ in range(2):
            report = daily(env, "verify", plan["id"], "--journal", journal, "--require", "arch")
            assert report["attempts"] == report["workers"] == 2
        daily(env, "note", journal, "route")
        counts = daily(env, "summary", journal)
        assert counts["verified"] == {"ci": 1} and counts["interventions"] == {"route": 1}
        assert counts["unlinked_interventions"] == 1 and counts["attempts_observed"] == 2
        assert not counts["unverified_by_last_state"] and counts["observed_runs"] == 1
        if not container and worker == NATIVE:
            failed_check(root, env, controller, station, journal, system)
        assert all((file.stat().st_mode & 0o777) == 0o600 for file in journal.iterdir())
        contents = "".join(file.read_text() for file in journal.iterdir())
        assert not any(secret in contents for secret in (station, controller, share, snap, plan["id"], "failing-ci", str(root)))
        print("PASS  Identical snapshot on two workers. One attempt each. Verified CI outputs and journal.",
              report["platforms"])


def failed_check(root, env, controller, station, journal, system):
    check = root / "intentionally-failing-test"
    check.write_text("exit 7\n")
    snap = json.loads(native(env, "snapshot", "create", "--file", f"ci.sh={EXAMPLES}/ci.sh",
                             "--file", f"project/tests/check.sh={check}"))["id"]
    native(env, "grant", "add", "--mission", "ci", "--id", "broken", "--peer", controller,
           "--snapshot", snap, "--run", "ci.sh", "--interpreter", "/bin/sh", "--arg", "shell",
           "--output", "ci.json", "--max-runs", "1", "--timeout", "30")
    plan = daily(env, "ci", "failing-ci", snap, "--peer", station, "--suite", "shell",
                 "--grant", "broken", "--peer-os", system)
    plan["stages"] = plan["stages"][:1]
    submit(env, plan, "failed")
    for _ in range(2):
        observed = daily(env, "observe", plan["id"], "--journal", journal)
        assert observed["state"] == "failed" and observed["attempts"] == 1
        daily(env, "note", journal, "other", "--run", plan["id"])
    counts = daily(env, "summary", journal)
    assert counts["unverified_by_last_state"] == {"failed": 1} and counts["verified"] == {"ci": 1}
    assert counts["observed_runs"] == 2 and counts["attempts_observed"] == 3
    assert counts["interventions"]["other"] == 2 and counts["runs_with_interventions"] == 1
    assert len(list(journal.glob("daily-*.json"))) == 6
    print("PASS  Failed work remains visible. Duplicate checks and separate interventions are distinguished.")


def retrieval(root):
    import numpy as np

    env = environment(root)
    rng = np.random.default_rng(150)
    # The three queries select rows on opposite sides of the GPU block boundary.
    corpus = rng.standard_normal((5137, 64)).astype("<f4")
    queries = corpus[[0, 4095, 5136]].copy()
    for name, value in (("queries", queries), ("corpus", corpus)):
        np.save(root / name, value, allow_pickle=False)
    with serve(env):
        owner = native(env, "node", "id")
        snap = json.loads(native(env, "snapshot", "create", "--file", f"retrieval.py={EXAMPLES}/retrieval.py",
                                 "--file", f"queries.npy={root}/queries.npy",
                                 "--file", f"corpus.npy={root}/corpus.npy"))["id"]
        native(env, "grant", "add", "--mission", "retrieval", "--id", "retrieval", "--peer", owner,
               "--snapshot", snap, "--run", "retrieval.py", "--interpreter", sys.executable,
               "--arg", "1..10", "--output", "matches.json", "--max-runs", "1", "--timeout", "120")
        vendor = "apple" if sys.platform == "darwin" else "nvidia"
        plan = daily(env, "retrieval", "daily-gpu", snap, "--peer", "@local", "--gpu", vendor)
        submit(env, plan)
        report = daily(env, "verify", plan["id"], "--range", "k", "1", "10",
                       "--samples", "matches", "3", "--require", "corpus_rows")
        saved = json.loads(native(env, "pipeline", "read", plan["id"], "search", "matches.json"))
        assert hashlib.sha256(saved["content"].encode()).hexdigest() == saved["digest"]
        actual = json.loads(saved["content"])
        def normalize(a):
            return a / np.linalg.norm(a, axis=1, keepdims=True)

        scores = normalize(queries) @ normalize(corpus).T
        assert len(actual["matches"]) == len(scores)
        for row, matches in zip(scores, actual["matches"]):
            ids = [m["row"] for m in matches]
            assert ids == np.argsort(-row)[:5].tolist(), ids
            np.testing.assert_allclose([m["cosine"] for m in matches], row[ids], atol=1e-5)
        print("PASS  3 queries over 5137 vectors. Every top-5 row and score agreed with NumPy.",
              report["platforms"])


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run with assertions enabled")
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--linux", action="store_true", help="Use the Linux Docker worker")
    mode.add_argument("--gpu", action="store_true", help="Require NumPy, PyTorch and Metal or CUDA")
    mode.add_argument("--peer-bin", type=Path, help="Run a different release as the second local worker")
    options = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="sundancer-daily-") as tmp:
        if options.gpu:
            retrieval(Path(tmp))
        else:
            if not options.linux and not options.peer_bin:
                suites(Path(tmp))
            ci(Path(tmp), options.linux, options.peer_bin.resolve(strict=True) if options.peer_bin else NATIVE)
