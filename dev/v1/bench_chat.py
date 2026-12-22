"""Measure one mission conversation with loopback workers and replayed provider output."""
import hashlib
import json
import math
import os
from pathlib import Path
import shlex
import sys
from time import perf_counter

from chat import FOLLOW_UP, GOAL
from pipeline import ROOT, native, serve


def work_mib(measurement):
    """Each iteration in this fixture processes one MiB of zeros."""
    assert measurement["args"] == ["1"] and measurement["unit"] == "MiB/s"
    assert measurement["input"] == "sha256-" + hashlib.sha256(bytes(1 << 20)).hexdigest()
    # The receipt exposes the two factors, with throughput rounded to six decimals.
    seconds = measurement["elapsed_seconds"]
    amount = measurement["throughput"] * seconds
    assert seconds >= 1 and math.isfinite(amount) and round(amount) > 0
    assert abs(amount - round(amount)) <= seconds * 1e-6
    return round(amount)


def measure_chat(root: Path) -> dict:
    """Time the CLI from the first ask through the follow-up, excluding fleet setup."""
    if not __debug__:
        raise RuntimeError("Run with Python assertions enabled")
    root = root.resolve()

    def fixture(role):
        runner = root / role
        args = [sys.executable, "-B", str(ROOT / "dev/v1/chat.py"), role, str(root)]
        runner.write_text("#!/bin/sh\nexec " + shlex.join(args) + "\n")
        runner.chmod(0o700)
        return str(runner)

    env = dict(HOME=str(root), PATH=os.environ["PATH"], SUNDANCER_HOME=str(root / "controller"),
               SUNDANCER_CODEX_BIN=fixture("master"), SUNDANCER_CLAUDE_BIN=str(root / "disabled"))
    peer = dict(env, SUNDANCER_HOME=str(root / "peer"), SUNDANCER_CLAUDE_BIN=fixture("analyst"))

    def get(*args):
        return json.loads(native(env, *args))

    with serve(peer) as address, serve(env):
        controller = native(env, "node", "id")
        worker = native(peer, "node", "id")
        invite = native(peer, "fleet", "invite", "--for", controller)
        native(env, "fleet", "join", "--via", address, "--no-mdns", data=invite + "\n")
        # The replay checks the same local alias that /name sets in the TUI.
        (root / "controller/runtime/names.json").write_text(json.dumps({worker: "studio"}))
        for host in (env, peer):
            native(host, "grant", "add", "--mission", "bench", "--id", "cpu", "--peer", controller,
                   "--script", ROOT / "examples/throughput.sh", "--interpreter", "/bin/sh",
                   "--arg", "1", "--max-runs", "1", "--output", "benchmark.json")
        native(peer, "agent", "allow", "--peer", controller, "--mission", "bench",
               "--agent", "claude", "--calls", "1")

        start = perf_counter()
        turn = get("chat", "ask", "bench", GOAL, "--agent", "codex", "--allow-agents")
        assert turn["state"] == "review" and len(turn["plan"]["stages"]) == 3, turn
        planned = perf_counter()
        launch = get("chat", "approve", "bench", turn["id"], "--allow-agents")
        native(env, "job", "wait", launch["job"])
        result = get("pipeline", "status", turn["id"])
        assert result["state"] == "succeeded", result
        executed = perf_counter()
        reply = get("chat", "ask", "bench", FOLLOW_UP, "--agent", "codex")
        end = perf_counter()
        assert reply["state"] == "answered" and reply["answer"].startswith("Both checks passed."), reply

        stages = result["stages"]
        assert all(s["state"] == "succeeded" and len(s["attempts"]) == 1 for s in stages.values())
        first, second, analyst = (stages[s["id"]]["attempts"][0] for s in turn["plan"]["stages"])
        tasks = [first, second]
        assert {a["target"]["device"] for a in tasks} == {controller, worker}
        verified = sum(a["receipt"]["verified"] is True for a in tasks)
        work = sum(work_mib(a["receipt"]["benchmark"]) for a in tasks)
        assert verified == 2 and analyst["target"]["device"] == worker
        assert analyst["receipt"]["answer"]["summary"] == "Both measurements received."
        assert (root / "master.calls").read_text().splitlines() == ["turn", "turn"]

        quota = get("quota", "show")
        calls, usage = quota["requests"], quota["usage"]
        assert calls["attempts"] == calls["reported"] == quota["turns"] == 3 and calls["unresolved"] == 0
        # Codex includes cache hits in input. The ledger counts each token once.
        assert usage == dict(input=2800, cached_input=1000, cache_write=0, output=700), usage
        return dict(plan_ms=(planned - start) * 1000, execute_ms=(executed - planned) * 1000,
                    follow_up_ms=(end - executed) * 1000, wall_ms=(end - start) * 1000,
                    work_mib=work, work_mib_per_s=work / (end - start),
                    worker_ms=sum(a["receipt"]["metrics"]["elapsed_ms"] for a in tasks),
                    attempts=len(tasks), verified=verified, model_calls=calls["attempts"],
                    reported_calls=calls["reported"], total_tokens=sum(usage.values()),
                    **{f"{name}_tokens": count for name, count in usage.items()})
