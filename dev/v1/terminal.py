"""Two real workers, terminals and scripts. Only model replies are fixtures."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "m6"))
from terminal import BIN, Terminal, checked, node, pair_in_terminals


def command(ui, text, expected, seconds=12):
    ui.send(text + "\r")
    ui.expect(expected, seconds)


def approvals(env):
    return json.loads(checked(env, "grant", "list"))


def launches(env):
    return json.loads(checked(env, "quota", "show"))["requests"]["attempts"]


def request_id(ui):
    ui.settle()
    match = re.search(r"Request\s+(p-[0-9a-f]{16})", ui.screen())
    assert match, ui.screen()
    return match.group(1)


def headless_approval(env, key, expected):
    pending, = json.loads(checked(env, "review", "list"))
    assert pending["id"] == key
    view = json.loads(checked(env, "review", "show", key, "--pool", "trial"))
    assert view["offer"]["recipe"]["source"] == expected
    assert view["grant"]["max_runs"] == 9
    assert view["grant"]["pool"] == "trial"
    approve = ["review", "approve", key, "--confirmation", view["confirmation"]]
    # The same script digest must not authorize a different local pool.
    denied = subprocess.run([BIN, *approve], env=env, capture_output=True, text=True, timeout=8)
    assert denied.returncode and "Review again" in denied.stderr, denied
    assert not any(grant["id"] == key for grant in approvals(env))
    grant = json.loads(checked(env, *approve, "--pool", "trial"))
    assert grant["id"] == key and grant["digest"] == view["grant"]["digest"]
    assert not json.loads(checked(env, "review", "list"))


def take_to_end(ui):
    for _ in range(14):
        if "End of source" in ui.screen():
            return
        ui.send("\x1b[6~")
        ui.settle(0.05)
    raise AssertionError(ui.screen())


def solo(env):
    # Use an isolated listener even when the test host has a reachable LAN.
    with node(env), Terminal(env) as ctl:
        command(ctl, "/node", "already serving")
        command(ctl, "/start @local", "6 samples per device")
        trial = request_id(ctl)
        take_to_end(ctl)
        ctl.send("y")
        ctl.expect("Review plan")
        assert len(approvals(env)) == 1
        assert not json.loads(checked(env, "review", "list"))
        ctl.send("y")
        ctl.expect("matrix-" + trial)
        ctl.expect("Complete", 35)
        command(ctl, "/report", "6 / 6 verified")
        ctl.close_sheet()
        command(ctl, "/save quick", "Saved quick")
        command(ctl, "/run quick --offline --id again", "Review plan")
        ctl.send("y")
        ctl.expect("matrix-again")
        ctl.expect("Complete", 35)
        ctl.exit_twice()
    for key in (trial, "again"):
        report = json.loads(checked(env, "matrix", "report", key))
        assert report["verified"] == report["summary"]["attempts"] == 6
        assert report["summary"]["offline"] == {"ready": True, "received": 6}
        assert not report["comparisons"]
    assert launches(env) == 0
    print("Solo run and offline replay verified 6 + 6 samples without a model.", flush=True)


def example(mac, arch, root):
    with Terminal(mac) as ctl, Terminal(arch) as worker:
        command(ctl, "/doctor", "Device check")
        ctl.expect("@arch")
        ctl.expect("sh found")
        ctl.close_sheet()
        command(ctl, "/start", "Review experiment")
        ctl.expect("6 samples per device")
        ctl.expect("Read to end")
        ctl.send("y")
        ctl.settle()
        ctl.expect("Review experiment")
        ctl.close_sheet()
        assert not approvals(mac) and not approvals(arch)
        command(ctl, "/start", "Review experiment")
        trial = request_id(ctl)
        take_to_end(ctl)
        ctl.send("y")
        ctl.expect("Waiting for @arch")
        worker.expect("1 script request")
        command(worker, "/review", "Review incoming script")
        worker.expect("Native program")
        take_to_end(worker)
        worker.close_sheet()
        assert not approvals(arch)
        ctl.exit_twice()
        worker.exit_twice()
    with Terminal(mac) as ctl, Terminal(arch) as worker:
        command(ctl, "/sent", trial)
        ctl.close_sheet()
        command(ctl, f"/launch {trial}", "Waiting for @arch")
        command(worker, "/review", "Review incoming script")
        take_to_end(worker)
        worker.send("y")
        worker.expect("Approved " + trial)
        ctl.expect("Review plan")
        ctl.expect("12 samples")
        assert len(approvals(mac)) == len(approvals(arch)) == 1
        assert not (root / "mac/results" / trial).exists()
        ctl.send("y")
        ctl.expect("matrix-" + trial)
        ctl.expect("All samples received", 20)
        ctl.exit_twice()
    with Terminal(mac) as ctl:
        ctl.expect("Complete", 35)
        command(ctl, "/report", "12 / 12 verified")
        ctl.exit_twice()
    result = json.loads(checked(mac, "matrix", "report", trial))
    assert result["summary"]["attempts"] == 12 and len(result["comparisons"]) == 3
    assert launches(mac) == launches(arch) == 0
    print("First run passed. Both terminals reopened. 12 verified samples, 3 comparisons, 0 model calls.", flush=True)
    return trial


def script_offer(mac, arch, root):
    script = root / "sample.sh"
    script.write_text('echo "$1" > "$SUNDANCER_OUTPUT_DIR/data.txt"\n')
    with Terminal(mac) as ctl, Terminal(arch) as worker:
        command(ctl, f"/send local @arch n=1..2 --script {script} --output data.txt",
                "Review experiment")
        key = request_id(ctl)
        take_to_end(ctl)
        ctl.send("y")
        ctl.expect("Waiting for @arch")
        worker.expect("1 script request")
        command(worker, "/decline", "Decline script request?")
        worker.send("y")
        worker.expect("Declined " + key)
        ctl.expect("declined this script")
        assert len(approvals(arch)) == 1 and not (root / "mac/results" / key).exists()
    print("Declining the request created no grant or run.", flush=True)


def retest(mac, arch, root):
    script = root / "comparison.sh"
    script.write_text(r'''set -eu
printf '{"schema":"sundancer.benchmark.v1","task":"%s","attempt":"%s","args":["%s"],"hardware":"fixture","backend":"native","input":"input-%s","unit":"ops","throughput":%s,"elapsed_seconds":1}\n' \
    "$SUNDANCER_TASK_ID" "$SUNDANCER_ATTEMPT_ID" "$1" "$1" "$1" > "$SUNDANCER_OUTPUT_DIR/benchmark.json"
''')
    original = script.read_text()
    with Terminal(mac) as ctl:
        command(ctl, f"/send score @local @arch n=1..3 x2 --script {script} "
                "--output benchmark.json --top 1 --retest 3 --pool host", "Review experiment")
        key = request_id(ctl)
        ctl.expect("9 samples per device")
        ctl.expect("pool host")
        ctl.expect("retest the top 1 inputs 3 times")
        # A later edit to a file on disk must have no effect after preview.
        script.write_text("exit 42\n")
        take_to_end(ctl)
        ctl.send("y")
        ctl.expect("Waiting for @arch")
        headless_approval(arch, key, original)
        assert next(g for g in approvals(mac) if g["id"] == key)["pool"] == "host"
        ctl.expect("Review plan")
        ctl.expect("18 samples")
        ctl.send("y")
        ctl.expect("matrix-" + key)
        ctl.expect("Complete", 25)
        ctl.exit_twice()
    report = json.loads(checked(mac, "matrix", "report", key))
    assert report["verified"] == report["summary"]["attempts"] == 18
    assert report["summary"]["retest"]["winners"][0]["args"] == ["3"]
    assert len([s for s in report["samples"] if s["stage"] == 2 and s["args"] == ["3"]]) == 6
    assert launches(mac) == launches(arch) == 0
    print("Reviewed bytes survived file edits. Both workers agreed on 12 + 6 retest samples.", flush=True)


def use_fixture(binary, answer):
    events = [
        {"type": "thread.started", "thread_id": "fixture"},
        {"type": "item.completed", "item": {"type": "agent_message", "text": json.dumps(answer)}},
        {"type": "turn.completed", "usage": {"input_tokens": 34, "output_tokens": 11}},
    ]
    binary.write_text('#!/bin/sh\ncat > "$HOME/prompt"\necho called >> "$HOME/calls"\n'
                      "cat <<'EOF'\n" + "\n".join(map(json.dumps, events)) + "\nEOF\n")
    binary.chmod(0o700)


def design(mac, arch, root):
    use_fixture(root / "agent", dict(
        language="sh", summary="Square n with /bin/sh.", params=[dict(name="n", values=["2", "3"])],
        repeats=2, outputs=["value.txt"], source='echo "$(($1 * $1))" > "$SUNDANCER_OUTPUT_DIR/value.txt"\n'))
    with Terminal(mac) as ctl, Terminal(arch) as worker:
        goal = "/design @codex @local @arch @mission-math Square 2 and 3 twice"
        command(ctl, goal, "Design an experiment?")
        ctl.close_sheet()
        assert not (root / "calls").exists()
        command(ctl, goal, "Design an experiment?")
        ctl.send("y")
        ctl.expect("Review experiment")
        ctl.expect("Drafted by codex")
        ctl.expect("Square n")
        trial = request_id(ctl)
        assert "Square 2" in (root / "prompt").read_text()
        assert str(root) not in (root / "prompt").read_text()
        take_to_end(ctl)
        ctl.send("y")
        ctl.expect("Waiting for @arch")
        worker.expect("1 script request")
        command(worker, "/review", "Review incoming script")
        worker.expect("value.txt")
        take_to_end(worker)
        worker.send("y")
        worker.expect("Approved " + trial)
        ctl.expect("Review plan")
        ctl.expect("8 samples")
        ctl.send("y")
        ctl.expect("matrix-" + trial)
        ctl.expect("Complete", 20)
        command(ctl, "/launch " + trial, "Already submitted")
        ctl.exit_twice()
    report = json.loads(checked(mac, "matrix", "report", trial))
    assert report["verified"] == report["summary"]["attempts"] == 8
    for sample in report["samples"]:
        path = root / "mac/results" / trial / sample["task"] / "value.txt"
        assert int(path.read_text()) == int(sample["args"][0]) ** 2
    assert (root / "calls").read_text().splitlines() == ["called"]
    assert launches(mac) == 1 and launches(arch) == 0
    print("One approved draft reached both devices. 8 correct samples. No repeat or remote inference.", flush=True)
    return trial


def followup(mac, arch, root, trial, earlier):
    owner = checked(mac, "node", "id")
    checked(arch, "agent", "allow", "--peer", owner, "--agent", "claude", "--mission", "math", "--calls", "1")
    fixture = Path(__file__).resolve().parents[2] / "crates/pilot/fixtures/claude-success.jsonl"
    (root / "agent").write_text(
        '#!/bin/sh\ncat > "$HOME/remote-prompt"\necho called >> "$HOME/calls"\n'
        f'cat "{fixture}"\n'
    )
    with Terminal(mac) as ctl:
        ctl.expect("Last exchange")
        command(ctl, "现在跑到哪了？", "8 / 8 valid")
        ctl.close_sheet()
        command(ctl, "/note private-note-42", "Note saved locally")
        command(ctl, "/history", "private-note-42")
        ctl.expect("Square 2 and 3 twice")
        ctl.close_sheet()
        command(ctl, "/watch " + earlier, earlier)
        ctl.exit_twice()
    with Terminal(mac) as ctl:
        ctl.expect(earlier)
        command(ctl, "/watch " + trial, "Last exchange")
        command(ctl, "/followup @arch/claude What was the goal?", "Previous question")
        ctl.expect("Square n")
        ctl.close_sheet()
        assert not (root / "remote-prompt").exists()
        assert launches(mac) == 1
        command(ctl, "/followup @arch/claude What was the goal?", "Previous summary")
        ctl.send("\x1b[F")
        ctl.settle()
        ctl.send("y")
        ctl.expect("Analysis   /")
        ctl.exit_twice()
    prompt = (root / "remote-prompt").read_text()
    assert "Square 2 and 3 twice" in prompt and "Square n" in prompt
    for private in ["private-note-42", "value.txt", str(root), "SUNDANCER_OUTPUT_DIR", earlier]:
        assert private not in prompt, private
    assert launches(mac) == 2 and launches(arch) == 1
    history = json.loads(checked(mac, "history", trial))
    assert {e["kind"] for e in history} == {"run", "design", "analysis", "note"}
    assert json.loads(checked(mac, "matrix", "status", trial))["attempts"] == 8
    print("Run focus, local notes and conversation restored. Approved excerpt delivered without raw files.", flush=True)


def test(root):
    env = dict(HOME=str(root), PATH=os.environ["PATH"], TERM="xterm-256color",
               SUNDANCER_CLAUDE_BIN=str(root / "agent"), SUNDANCER_CODEX_BIN=str(root / "agent"))
    mac = dict(env, SUNDANCER_HOME=str(root / "mac"))
    arch = dict(env, SUNDANCER_HOME=str(root / "arch"))
    solo(dict(env, SUNDANCER_HOME=str(root / "solo")))
    peer = checked(arch, "node", "id")
    status, = json.loads(checked(arch, "doctor", "--no-mdns"))["devices"]
    assert status["endpoint"] == peer and not status["available"] and "/node" in status["next"]
    with node(mac) as ma, node(arch) as aa:
        pair_in_terminals(mac, arch, peer, via=ma)
        with Terminal(mac) as ctl:
            command(ctl, f"/route @arch {aa}", "Address verified for @arch")
            ctl.exit_twice()
        check = json.loads(checked(mac, "doctor", "--no-mdns"))
        assert check["model_calls"] == 0 and len(check["devices"]) == 2
        assert all(d["ready_for_review"] and d["capabilities"]["sh"] for d in check["devices"])
        earlier = example(mac, arch, root)
        script_offer(mac, arch, root)
        retest(mac, arch, root)
        trial = design(mac, arch, root)
        followup(mac, arch, root, trial, earlier)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run with assertions enabled")
    with tempfile.TemporaryDirectory(prefix="sundancer-v1-") as tmp:
        test(Path(tmp))
    print("v1 terminal acceptance passed.")
