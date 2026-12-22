"""One fresh fleet, a shared input and two verified direct tasks over MCP."""
import hashlib
import json
import os
from pathlib import Path
import time

from pipeline import NATIVE, client, native, serve


def measure_system(root: Path, *, many_files=False) -> dict:
    if not __debug__:
        raise RuntimeError("Run with Python assertions enabled")
    env = dict(HOME=str(root), PATH=os.environ["PATH"])
    local = dict(env, SUNDANCER_HOME=str(root / "local"))
    remote = dict(env, SUNDANCER_HOME=str(root / "remote"))
    if many_files:
        # Keep the input size at 1 MiB. Distinct bytes prevent deduplication.
        inputs = {f"part{i:02d}": bytes([33 + i]) * 16384 for i in range(64)}
        script = 'cat part00 part01 part02 part03 > "$SUNDANCER_OUTPUT_DIR/out.txt"\n'
    else:
        inputs = {"input": b"0123456789abcdef" * 65536}
        script = 'dd if=input bs=65536 count=1 of="$SUNDANCER_OUTPUT_DIR/out.txt"\n'
    data = b"".join(inputs.values())
    files = ["--file", f"copy.sh={root / 'copy.sh'}"]
    (root / "copy.sh").write_text(script)
    for name, body in inputs.items():
        (root / name).write_bytes(body)
        files.extend(["--file", f"{name}={root / name}"])
    objects = len(inputs) + 1
    stats = dict(verified=0, attempts=0, model_calls=0, worker_ms=0)

    def timed(metric, fn, *args, **kwargs):
        start = time.perf_counter()
        result = fn(*args, **kwargs)
        stats[metric + "_ms"] = (time.perf_counter() - start) * 1000
        return result

    start = time.perf_counter()
    ctl = timed("cli_init", native, local, "node", "id")
    assert timed("cli_reopen", native, local, "node", "id") == ctl
    peer = native(remote, "node", "id")
    with serve(remote) as address:
        invite = native(remote, "fleet", "invite", "--for", ctl)
        timed("join", native, local, "fleet", "join", "--via", address, "--no-mdns", data=invite + "\n")
        ping = timed("cli_ping", native, local, "remote", "--to", peer, "--no-mdns", "ping")
        assert json.loads(ping)["endpoint"] == peer
        timed("snapshot_create", native, remote, "snapshot", "create", "--name", "sample", *files)
        share = json.loads(native(remote, "snapshot", "share", "sample", "--peer", ctl))
        pull = ("snapshot", "pull", "--from", peer, "--no-mdns", "--name", "sample", "--share", share["id"])
        first = json.loads(timed("snapshot_pull", native, local, *pull))
        again = json.loads(timed("snapshot_reuse", native, local, *pull))
        assert first["manifest"] == again["manifest"] == share["manifest"]
        assert first["downloaded_objects"] == again["reused_objects"] == objects
        assert first["reused_objects"] == again["downloaded_objects"] == 0
        check = json.loads(native(local, "snapshot", "verify", "sample", "--exact"))
        assert check["verified"] == objects and check["exact"] and check["manifest"] == share["manifest"]
        if many_files:
            stats.update(input_files=len(inputs), input_bytes=len(data), verified_objects=check["verified"])
        for home in (local, remote):
            native(home, "grant", "add", "--id", "copy", "--mission", "test", "--peer", ctl,
                   "--snapshot", "sample", "--run", "copy.sh", "--interpreter", "/bin/sh",
                   "--output", "out.txt", "--max-runs", "1", "--timeout", "15")

        with serve(local):
            init = time.perf_counter()
            with client(NATIVE, local) as call:
                stats["mcp_init_ms"] = (time.perf_counter() - init) * 1000
                for label, target in [("local", dict(device=ctl)), ("remote", dict(device=peer, via=address))]:
                    catalog = timed(label + "_programs", call, "list_programs", **target)
                    program, = catalog["programs"]
                    assert program["grant"] == "copy" and program["remaining_runs"] == 1
                    task = dict(target, mission="test", task="copy")
                    begin = time.perf_counter()
                    receipt = timed(label + "_submit", call, "start_task", **task, grant="copy")
                    while not receipt["terminal"]:
                        if time.perf_counter() - begin > 30:
                            raise TimeoutError(label)
                        time.sleep(0.01)
                        receipt = call("task_status", **task)
                    assert receipt["state"] == "succeeded" and receipt["exit_code"] == 0
                    stats["worker_ms"] += receipt["metrics"]["elapsed_ms"]
                    output = timed(label + "_read", call, "read_result", **task, name="out.txt")
                    assert output["content"].encode() == data[:65536]
                    assert output["digest"] == hashlib.sha256(data[:65536]).hexdigest()
                    stats[label + "_task_ms"] = (time.perf_counter() - begin) * 1000
                    stats["verified"] += 1
                    replay = timed(label + "_replay", call, "start_task", **task, grant="copy")
                    assert replay["attempt_id"] == receipt["attempt_id"] and replay["state"] == "succeeded"
                    assert call("list_programs", **target)["programs"][0]["remaining_runs"] == 0
        for home in (local, remote):
            stats["attempts"] += len(json.loads(native(home, "job", "list", "--json")))
            stats["model_calls"] += json.loads(native(home, "quota", "show"))["requests"]["attempts"]
        assert stats["verified"] == stats["attempts"] == 2 and stats["model_calls"] == 0
        stats["wall_ms"] = (time.perf_counter() - start) * 1000
    return stats
