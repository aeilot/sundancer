"""Two real workers, terminals and scripts. Clipboard and model replies are fixtures."""
import argparse
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import sys
import tempfile
import time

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


def readme_example(env):
    lines = Path("README.md").read_text(encoding="utf-8").splitlines()
    snapshot, = [line for line in lines if line.startswith("sundancer snapshot create ")]
    grant, = [line for line in lines if line.startswith("/grant ci @local ")]
    checked(env, *shlex.split(snapshot)[1:])
    with node(env), Terminal(env) as ui:
        command(ui, "/node", "already serving")
        command(ui, grant, "Allow a script on this device?")
        ui.expect("check.txt")
        ui.send("y")
        ui.expect("Granted syntax to @local")
        command(ui, "/mcp", "list_programs")
        ui.close_sheet()
        command(ui, "/grants", "ci / syntax")
        ui.send("\r")
        ui.expect("Program details")
        ui.expect("check.txt")
        ui.close_sheet()
        ui.expect("Approved programs")
        ui.send("\r")
        ui.expect("Program details")
        ui.send("t")
        ui.expect("/task @local ci syntax t-")
        ui.send("\r")
        ui.expect("Start direct task?")
        ui.close_sheet()
        assert json.loads(checked(env, "task", "list"))["tasks"] == []
        command(ui, "/task @local ci syntax smoke", "Start direct task?")
        ui.send("y")
        ui.expect("Direct tasks")
        ui.expect("Exit code  0")
        ui.expect("check.txt")
        ui.send("v")
        ui.expect("select to preview")
        ui.send("\r")
        ui.expect("SHA-256")
        ui.expect("shell syntax OK")
        ui.close_sheet()
        ui.expect("DIRECT TASK")
        ui.expect("succeeded   ·   exit 0")
        ui.expect("→ check.txt")
        deadline = time.monotonic() + 15
        while True:
            status = json.loads(checked(env, "task", "status", "--mission", "ci", "smoke"))
            if status["terminal"]:
                assert status["state"] == "succeeded", status
                break
            assert time.monotonic() < deadline, status
            time.sleep(0.1)
        command(ui, "/tasks @local ci smoke", "Direct tasks   /   @local")
        ui.expect("check.txt")
        ui.close_sheet()
        command(ui, "/tasks @local", "Direct tasks   /   @local")
        ui.expect("ci / smoke")
        ui.send("\r")
        ui.expect("Exit code  0")
        ui.expect("check.txt")
        ui.close_sheet()
        ui.exit_twice()
        result = json.loads(checked(env, "task", "read-result", "--mission", "ci", "smoke", "check.txt"))
        assert result["content"].startswith("shell syntax OK")
    print("README grant, task and verified result passed.")


def direct_tasks(env, root):
    script = root / "waiting.sh"
    script.write_text("set -eu\nsleep 45\n")
    peer = checked(env, "node", "id")
    checked(env, "grant", "add", "--peer", peer, "--mission", "ci", "--id", "hold",
            "--script", script, "--interpreter", "/bin/sh", "--timeout", "50", "--max-runs", "1")
    with node(env), Terminal(env) as ui:
        ui.expect("Distributed Agent Harness")
        command(ui, "/mcp", "mcp --read-only")
        ui.close_sheet()
        command(ui, "/task @local ci hold smoke", "Start direct task?")
        ui.expect("without a sandbox")
        ui.close_sheet()
        assert json.loads(checked(env, "task", "list"))["tasks"] == []
        command(ui, "/task @local ci hold smoke", "Start direct task?")
        ui.send("y")
        ui.expect("Stop with /cancel @local ci smoke")
        ui.close_sheet()
        ui.expect("DIRECT TASK")
        ui.expect("ci / smoke")
        command(ui, "/grants here", "Grants on this device")
        ui.expect("exhausted")
        ui.send("\r")
        ui.expect("Local grant")
        ui.expect("Caller @local")
        ui.close_sheet()
        ui.expect("Grants on this device")
        ui.close_sheet()
        command(ui, "/grants", "Approved programs")
        ui.expect("exhausted")
        ui.send("\r")
        ui.expect("No new attempts")
        ui.settle()
        assert "T Draft task" not in ui.screen()
        ui.send("t")
        ui.settle()
        assert "Program details" in ui.screen() and "/task @local" not in ui.screen()
        ui.send("l")
        ui.expect("Direct tasks   /   @local")
        ui.expect("ci / smoke")
        ui.close_sheet()
        command(ui, "/tasks @local", "Direct tasks   /   @local")
        ui.expect("ci / smoke")
        ui.close_sheet()
        command(ui, "/cancel @local ci smoke", "Cancel direct task?")
        ui.send("y")
        ui.expect("Direct tasks")
        ui.close_sheet()
        ui.send("keep this draft")
        ui.expect("cancelled")
        ui.expect("› keep this draft")
        ui.send("\x15")
        deadline = time.monotonic() + 15
        while True:
            status = json.loads(checked(env, "task", "status", "--mission", "ci", "smoke"))
            if status["terminal"]:
                assert status["state"] == "cancelled", status
                break
            assert time.monotonic() < deadline, status
            time.sleep(0.1)
        command(ui, "/tasks @local ci smoke", "Direct tasks   /   @local")
        ui.expect("cancelled")
        ui.close_sheet()
        ui.exit_twice()
    assert launches(env) == 0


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
        ctl.resize(40, 14)
        ctl.expect("G End")
        ctl.send("G")
        ctl.settle(0.1)
        assert "6 samples" not in ctl.screen()
        ctl.send("g")
        ctl.expect("6 samples")
        ctl.send("y")  # Start from the first page, with more below.
        ctl.resize(120, 34)
        ctl.expect("matrix-" + trial)
        ctl.expect("Complete", 35)
        command(ctl, "/report", "6 / 6 verified")
        ctl.close_sheet()
        command(ctl, "/results run " + trial, "select to preview")
        ctl.expect("benchmark.json")
        ctl.send("\r")
        ctl.expect("SHA-256")
        ctl.expect('"throughput"')
        ctl.close_sheet()
        command(ctl, "/save quick", "Saved quick")
        command(ctl, "/run quick --offline --id again", "Review plan")
        ctl.send("\x1b[F")
        ctl.settle(0.05)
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
        worker.expect("Native process with your file and network permissions.")
        worker.expect("No OS sandbox.")
        take_to_end(worker)
        worker.close_sheet()
        assert not approvals(arch)
        ctl.exit_twice()
        worker.exit_twice()
    with Terminal(mac) as ctl, Terminal(arch) as worker:
        command(ctl, "/sent", trial)
        ctl.close_sheet()
        ctl.send("/launch ")
        ctl.expect("REQUEST_ID")
        ctl.expect(trial)
        ctl.send("\t")
        ctl.expect("› /launch " + trial)
        assert not approvals(arch) and not (root / "mac/results" / trial).exists()
        ctl.send("\r")
        ctl.expect("Waiting for @arch")
        worker.send("/review ")
        worker.expect(trial)
        worker.send("\t")
        worker.expect("› /review " + trial)
        assert not approvals(arch)
        worker.send("\r")
        worker.expect("Review incoming script")
        take_to_end(worker)
        worker.send("y")
        worker.expect("Approved " + trial)
        ctl.expect("Review plan")
        ctl.expect("12 samples")
        assert len(approvals(mac)) == len(approvals(arch)) == 1
        assert not (root / "mac/results" / trial).exists()
        ctl.send("\x1b[F")
        ctl.settle(0.05)
        ctl.send("y")
        ctl.expect("matrix-" + trial)
        ctl.expect("All samples received", 20)
        ctl.exit_twice()
    with Terminal(mac) as ctl:
        ctl.expect("What would you like to run?")
        # The argument hint briefly includes "Tab Complete" before /watch
        # takes effect. Wait for the selected run's actual terminal status.
        command(ctl, "/watch " + trial, "Complete   compare / " + trial, 45)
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
        ctl.send("\x1b[F")
        ctl.settle(0.05)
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
    use_fixture(root / "agent", dict(answer="Compare both workers.", experiment=dict(
        requested_count=2, devices=["local","arch"], distribution="each", script=dict(
        language="sh", summary="Square n with /bin/sh.", params=[dict(name="n", values=["2", "3"])],
        repeats=2, outputs=["value.txt"], source='echo "$(($1 * $1))" > "$SUNDANCER_OUTPUT_DIR/value.txt"\n'))))
    with Terminal(mac) as ctl, Terminal(arch) as worker:
        goal = "/design @codex @local @arch @mission-math Square 2 and 3 twice"
        command(ctl, goal, "Ask the master agent?")
        ctl.close_sheet()
        assert not (root / "calls").exists()
        command(ctl, goal, "Ask the master agent?")
        ctl.send("y")
        ctl.expect("Draft ready")
        assert "Review experiment" not in ctl.screen()
        command(ctl, "/plan", "Review experiment")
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
        ctl.send("\x1b[F")
        ctl.settle(0.05)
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


def conversation_layout(ctl, capture):
    """Check the painted cells, including the unused end of each colored row."""
    def surfaces():
        ctl.settle()
        def at(label, column=None):
            y = next(i for i, line in enumerate(ctl.screen().splitlines()) if label in line)
            x = "".join(ctl.cells[y]).index(label) if column is None else column
            return ctl.styles[y][x][1]
        colors = [
            at("Findings"), at("Mission Control"), at("› You"), at("Ask about this run"), at("› Analyze results")
        ]
        assert None not in colors and len(set(colors)) == 5, colors
        assert at("› You", 70) == colors[2]
        assert at("Ask about this run", 70) == colors[3]
        return colors

    ctl.resize(120, 30)
    ctl.expect("Mission Control")
    ctl.expect("online")
    ctl.expect("核对结果文件与收据")
    dark = surfaces()
    if capture:
        ctl.capture(capture)
    command(ctl, "/theme", "Appearance   /   Preview")
    ctl.send("\x1b[B\r")
    ctl.expect("Analysis   /   @arch/claude")
    light = surfaces()
    assert all(a != b for a, b in zip(light, dark))
    if capture:
        ctl.capture(capture.with_name(capture.stem + "-light" + capture.suffix))
    ctl.send("/theme mono\r")
    ctl.settle()
    assert "› Analyze results" in ctl.screen() and "› You" in ctl.screen()
    assert all(bg is None for row in ctl.styles for _, bg, _ in row)
    ctl.send("/theme dark\r")
    assert surfaces() == dark


def followup(mac, arch, root, trial, earlier, capture):
    owner = checked(mac, "node", "id")
    checked(arch, "agent", "allow", "--peer", owner, "--agent", "claude", "--mission", "math", "--calls", "1")
    fixture = Path(__file__).resolve().parents[2] / "crates/cli/tests/fixtures/claude-success.jsonl"
    messages = [json.loads(line) for line in fixture.read_text().splitlines()]
    answer = dict(summary="两台设备都已完成，8 个样本全部通过验证。",
                  findings=["每台设备分别计算 2 和 3 的平方，每个输入重复两次。",
                            "一共执行了 8 次，没有重试。"],
                  next_steps=["用 /report 核对结果文件与收据。"])
    messages[-1]["structured_output"] = answer
    fixture = root / "answer.jsonl"
    fixture.write_text("".join(json.dumps(m) + "\n" for m in messages))
    (root / "agent").write_text(
        '#!/bin/sh\ncat > "$HOME/remote-prompt"\necho called >> "$HOME/calls"\n'
        f'cat "{fixture}"\n'
    )
    with Terminal(mac) as ctl:
        ctl.expect("What would you like to run?")
        assert "Design   /   codex" not in ctl.screen()
        command(ctl, "/watch " + trial, "Design   /   codex")
        command(ctl, "现在跑到哪了？", "8 / 8 valid")
        ctl.close_sheet()
        command(ctl, "/note private-note-42", "Note saved locally")
        command(ctl, "/history", "private-note-42")
        ctl.expect("Square 2 and 3 twice")
        ctl.close_sheet()
        command(ctl, "/watch " + earlier, earlier)
        ctl.exit_twice()
    with Terminal(mac) as ctl:
        ctl.expect("What would you like to run?")
        assert earlier not in ctl.screen()
        command(ctl, "/watch " + earlier, earlier)
        command(ctl, "/watch " + trial, "Design   /   codex")
        question = "/followup @arch/claude 两台设备都跑完了吗？有重试吗？"
        command(ctl, question, "Previous question")
        ctl.expect("Square n")
        ctl.close_sheet()
        assert not (root / "remote-prompt").exists()
        assert launches(mac) == 1
        command(ctl, question, "Previous summary")
        ctl.send("\x1b[F")
        ctl.settle()
        ctl.send("y")
        ctl.expect("Analysis   /   @arch/claude")
        ctl.expect("全部通过验证")
        ctl.expect("Next steps")
        ctl.expect("核对结果文件与收据")
        conversation_layout(ctl, capture)
        # The answer stays on screen and the composer accepts input immediately.
        ctl.send("解释一下")
        ctl.expect("› 解释一下")
        ctl.send("\r")
        ctl.expect("Ask Pilot about this run?")
        ctl.expect("Y Analyze")
        ctl.close_sheet()
        ctl.expect("全部通过验证")
        ctl.exit_twice()
    prompt = (root / "remote-prompt").read_text()
    assert "Square 2 and 3 twice" in prompt and "Square n" in prompt
    for private in ["private-note-42", "value.txt", str(root), "SUNDANCER_OUTPUT_DIR", earlier]:
        assert private not in prompt, private
    assert launches(mac) == 2 and launches(arch) == 1
    history = json.loads(checked(mac, "history", trial))
    assert {e["kind"] for e in history} == {"run", "design", "analysis", "note"}
    assert all("details" not in item for item in history)
    full = json.loads(checked(mac, "history", trial, "--full"))
    detail, = [item["details"] for item in full if "details" in item]
    assert detail == {key: answer[key] for key in ("findings", "next_steps")}
    with Terminal(mac) as ctl:
        ctl.expect("What would you like to run?")
        assert "全部通过验证" not in ctl.screen()
        command(ctl, "/watch " + trial, "全部通过验证")
        assert "private-note-42" not in ctl.screen()
        ctl.resize(40, 14)
        ctl.expect("PgUp/PgDn")
        ctl.send("\x1b[H")
        ctl.expect("Square 2")
        ctl.send("\x1b[F")
        ctl.expect("核对结果文件与收据")
        ctl.resize(120, 34)
        ctl.expect("Mission Control")
        command(ctl, "/runs", "Experiments")
        ctl.send("h")
        ctl.expect("Conversation")
        ctl.expect("没有重试")
        ctl.close_sheet()
        ctl.expect("Experiments")
        ctl.close_sheet()
        ctl.send("\x1b[B")
        ctl.expect("↑↓ Pick")
        ctl.expect("Analyze results")
        ctl.send("\r")
        ctl.expect("Ask about this run")
        ctl.send("\x1b[Z")
        ctl.expect("Ask with the last answer")
        command(ctl, "/chat bench", "Ask your master agent")
        ctl.send("\x1b[Z")
        ctl.settle()
        assert "Describe or refine your plan" in ctl.screen() and "全部通过验证" not in ctl.screen()
        command(ctl, "/chat off", "全部通过验证")
        ctl.exit_twice()
    assert launches(mac) == 2 and launches(arch) == 1
    assert json.loads(checked(mac, "matrix", "status", trial))["attempts"] == 8
    print("Run focus, local notes and conversation restored. Approved excerpt delivered without raw files.", flush=True)


def theme_defaults(env, capture=None):
    for extra, background in [
        (dict(NO_COLOR="1"), None),
        (dict(COLORFGBG="0;15"), "#ffffff"),
        (dict(NO_COLOR="1", SUNDANCER_THEME="dark"), "#121212"),
    ]:
        with Terminal(dict(env, COLORTERM="", **extra)) as ui:
            ui.expect("Mission Control")
            assert ui.styles[0][0][1] == background
            if background is None:
                ui.send("/theme light\r")
                ui.settle()
                assert ui.styles[0][0][1] == "#ffffff"
                ui.send("/theme mono\r")
                ui.settle()
                assert ui.styles[0][0][1] is None
            ui.exit_twice()


    home = Path(env["SUNDANCER_HOME"])
    default = home / "terminal-theme"
    truecolor = dict(env, COLORTERM="truecolor")
    with Terminal(truecolor) as ui:
        ui.expect("Mission Control")
        ui.resize(102, 21)
        # resize() clears the emulated display. Wait for the new PTY frame
        # before typing a command into it.
        ui.expect("Mission Control")
        command(ui, "/theme", "Appearance   /   Preview")
        ui.send("\x1b[6~\x1b[B")
        ui.expect("› Catppuccin Mocha")
        ui.expect("/theme mocha")
        ui.settle()
        assert ui.styles[0][0][1] == "#1e1e2e" and not default.exists()
        if capture:
            ui.capture(capture.with_name(capture.stem + "-themes.svg"))
        ui.close_sheet()
        assert ui.styles[0][0][1] == "#10141b" and not default.exists()
        command(ui, "/theme nord", "Sundancer")
        ui.settle()
        assert ui.styles[0][0][1] == "#242933" and not default.exists()
        command(ui, "/theme", "› Nord")
        ui.resize(40, 14)
        ui.expect("3 attempts left")
        ui.send("\x1b[B")
        ui.expect("› Tokyo Night")
        ui.send("s")
        ui.expect("Saved Tokyo Night")
        assert default.read_text().strip() == "tokyo-night"
        ui.exit_twice()

    for override, bg in [
        (dict(COLORFGBG="0;15"), "#171a29"),
        (dict(NO_COLOR="1"), None),
        (dict(TERM="dumb"), None),
        (dict(SUNDANCER_THEME="catppuccin-latte"), "#eff1f5"),
    ]:
        with Terminal(dict(truecolor, **override)) as ui:
            ui.expect("Mission Control")
            ui.settle()
            assert ui.styles[0][0][1] == bg
            if override.get("NO_COLOR"):
                command(ui, "/theme", "› Monochrome")
                ui.send("\x1b[B")
                ui.expect("› Midnight")
                ui.settle()
                assert ui.styles[0][0][1] == "#000000"
                ui.close_sheet()
                assert all(fg is None and bg is None for row in ui.styles for fg, bg, _ in row)
            ui.exit_twice()
    with Terminal(truecolor) as ui:
        ui.expect("Mission Control")
        command(ui, "/theme reset", "Workspace theme reset")
        ui.settle()
        assert not default.exists() and ui.styles[0][0][1] == "#10141b"
        ui.exit_twice()
    assert launches(env) == 0
    print("Theme preview, cancellation, saved workspace preference and startup overrides passed.")


def command_editing(env, root):
    script = root / "local-example.sh"
    script.write_text("#!/bin/sh\nexit 0\n")
    with Terminal(env) as ui:
        ui.send("/start @")
        ui.expect("@local")
        ui.settle()
        assert "@codex" not in ui.screen() and "@claude" not in ui.screen()
        ui.send("\x15\x1b[200~/run demo a=1\r\n--top 2\x1b[201~")
        ui.expect("› /run demo a=1 --top 2")
        ui.send("\x15")
        command(ui, '/run demo a="1..3', "unclosed quote in /run")
        ui.expect("↑ Edit failed command")
        ui.send("\x1b[A")
        ui.expect('› /run demo a="1..3')
        ui.send('\x1b[D\x1b[3~4"')
        ui.expect('› /run demo a="1..4"')
        ui.send("\x15")
        command(ui, f'/grant demo @local --id ui-preview --script "{script}" '
                '--interpreter /bin/sh --arg 1..3 --output n.txt --max-runs 1',
                "Allow a script on this device?")
        ui.resize(40, 14)
        ui.expect("Read to end")
        ui.send("y")
        ui.settle()
        assert "Read to end" in ui.screen() and not approvals(env)
        ui.send("\x1b[F")
        ui.expect("Y Grant access")
        ui.resize(34, 10)
        ui.expect("resize to 40")
        ui.send("y")
        ui.settle()
        assert not approvals(env)
        ui.resize(120, 34)
        ui.expect("Argument 1")
        ui.expect("Y Grant access")
        ui.send("y")
        ui.expect("Granted ui-preview")
        assert [g["id"] for g in approvals(env)] == ["ui-preview"]
        ui.exit_twice()
    print("Command editing, draft recovery and grant review after resize passed.", flush=True)


def pairing_controls(env, root):
    """Exercise cancellation, selection across a refresh and both decisions."""
    host, one, two = [dict(env, SUNDANCER_HOME=str(root / name))
                      for name in ("owner", "guest1", "guest2")]
    earlier, later = sorted((one, two), key=lambda e: checked(e, "node", "id"), reverse=True)
    first, second = [checked(e, "node", "id") for e in (earlier, later)]

    def request(guest, via):
        code = checked(host, "fleet", "invite")
        guest.send(f"/join --via {via} ")
        guest.send("\x1b[200~" + code + "\x1b[201~\r")
        guest.expect("Join this fleet?")
        guest.resize(40, 14)
        guest.expect("Read to end")
        guest.send("y")
        guest.settle()
        assert "Join this fleet?" in guest.screen()
        guest.send("\x1b[F")
        guest.expect("Y Confirm")
        guest.send("y")
        guest.expect("Esc Stop waiting")
        guest.resize(120, 34)
        guest.expect("Waiting for the fleet owner")

    with node(host) as address, node(earlier), node(later), Terminal(earlier) as a, Terminal(later) as b, Terminal(host) as owner:
        request(a, address)
        command(owner, "/fleet", first)
        a.send("\x1b")
        a.expect("Stopped waiting")
        command(a, "/doctor", "Device check")
        a.close_sheet()
        request(b, address)
        # The newly arrived ID sorts first. Preserve the original selection.
        owner.expect("Pending   2 / 2")
        owner.expect(first)
        owner.send("\x1b[B")
        owner.expect("Pending   1 / 2")
        owner.send("\r")
        owner.expect("Review pairing request")
        owner.expect(second)
        owner.send("n")
        owner.expect("Request declined.")
        pending, = json.loads(checked(host, "fleet", "pending"))
        assert pending["endpoint"] == first
        command(owner, "/fleet", first)
        owner.send("\r")
        owner.expect("Review pairing request")
        owner.send("y")
        owner.expect("Approved.")
        # A cancelled client must not finish enrolling on the next retry.
        a.settle(1.4)
        for device in (host, earlier, later):
            assert len(json.loads(checked(device, "fleet", "members"))["members"]) == 1
        for ui in (a, b, owner):
            ui.exit_twice()
    print("Small-screen review, cancelled join and identity-bound pairing decisions passed.", flush=True)


def pair_with_clipboard(mac, arch, peer, via, root):
    # Isolate PATH so these checks cannot change the developer's clipboard.
    helpers = root / "clipboard"
    helpers.mkdir(mode=0o700)
    sender = dict(mac, PATH=str(helpers), WAYLAND_DISPLAY="test")
    for program in ("pbcopy", "wl-copy"):
        helper = helpers / program
        helper.write_text("""#!/bin/sh
printf '%s %s\\n' "${0##*/}" "$*" >> "$HOME/clipboard/calls"
if [ ! -f "$HOME/clipboard/ready" ]; then
    echo "private helper diagnostic" >&2
    exit 1
fi
/bin/cat > "$HOME/clipboard/copied"
""")
        helper.chmod(0o700)

    def copy(owner):
        calls = helpers / "calls"
        assert not calls.exists()
        owner.send("c")
        owner.expect("Clipboard unavailable")
        owner.expect("C Retry copy")
        assert "private helper diagnostic" not in owner.screen()
        (helpers / "ready").touch()
        owner.send("C")
        owner.expect("Copied to clipboard")
        expected = "pbcopy" if sys.platform == "darwin" else "wl-copy --type text/plain"
        assert [line.rstrip() for line in calls.read_text().splitlines()] == [expected] * 2
        return (helpers / "copied").read_bytes().decode("ascii")

    pair_in_terminals(sender, arch, peer, via=via, copy_invitation=copy)


def agent_setup(root):
    """Run only fixture executables, including the package manager and login."""
    root = root.resolve()
    tools = root / "setup bin"
    tools.mkdir(mode=0o700)
    env = dict(HOME=str(root), SUNDANCER_HOME=str(root / "setup"),
               TERM="xterm-256color", PATH=str(tools),
               ANTHROPIC_API_KEY="fixture", OPENAI_API_KEY="fixture")
    log = root / "setup.log"
    skill = root / ".codex/skills/sundancer/SKILL.md"

    def fixture(name, script):
        path = tools / name
        path.write_text('#!/bin/sh\nset -eu\ntest -z "${ANTHROPIC_API_KEY:-}${OPENAI_API_KEY:-}"\n'
                        'echo "${0##*/} $*" >> "$HOME/setup.log"\n' + script)
        path.chmod(0o700)

    fixture("claude", r'''
case "$*" in
  --version) echo '2.1.99 (Claude Code)' ;;
  'auth status') echo '{"loggedIn":true,"email":"private@example.org"}' ;;
  *) exit 90 ;;
esac
''')
    env["SUNDANCER_FIXTURE_SERVERS"] = str(root / "servers.json")
    fixture("candidate", r'''
case "$*" in
  --version) echo 'codex-cli 0.160.0' ;;
  'login status') echo "private account" >&2; test -f "$HOME/logged-in" ;;
  'mcp list --json') if test -f "$SUNDANCER_FIXTURE_SERVERS"; then /bin/cat "$SUNDANCER_FIXTURE_SERVERS"; else echo '[]'; fi ;;
  'mcp add sundancer '*)
      test "$4" = --env && test "$5" = "SUNDANCER_HOME=$SUNDANCER_HOME" || exit 94
      test "$6" = -- && test -x "$7" && test "$8" = mcp || exit 95
      test "$#" = 8 || { test "$#" = 9 && test "$9" = --read-only; }
      mode=""
      if test "$#" = 9; then mode=',"--read-only"'; fi
      printf '[{"name":"sundancer","enabled":true,"transport":{"type":"stdio","command":"%s","args":["mcp"%s],"env":{"SUNDANCER_HOME":"%s"}}}]' "$7" "$mode" "$SUNDANCER_HOME" > "$SUNDANCER_FIXTURE_SERVERS" ;;
  login) test -t 0 && test -t 1 || exit 92
         echo "Finish fixture login"
         read -r reply
         test "$reply" = ok
         : > "$HOME/logged-in" ;;
  *) exit 91 ;;
esac
''')
    fixture("npm", r'''
test "$*" = 'install --global @openai/codex'
test -t 0 && test -t 1 || exit 93
/bin/cp "$HOME/setup bin/candidate" "$HOME/setup bin/codex"
''')
    with Terminal(env) as ui:
        ui.expect("/setup")
        ui.expect("Codex Missing")
        ui.expect("Claude Found")
        assert not log.exists(), "startup must not execute local CLIs"
        command(ui, "/setup", "Set up local agents")
        ui.expect("Review installation with npm")
        ui.expect("Signed in")
        assert "private@example.org" not in ui.screen()
        ui.send("i")
        ui.settle()
        assert "Connect Codex" not in ui.screen() and not skill.exists()
        ui.send("\r")
        ui.expect("npm install --global @openai/codex")
        ui.resize(40, 14)
        ui.expect("Read to end")
        ui.send("y")
        ui.settle()
        assert not (tools / "codex").exists(), "hidden content must block approval"
        ui.close_sheet()
        ui.expect("Set up local agents")
        ui.expect("Esc Back")
        ui.resize(120, 34)
        ui.expect("Review installation with npm")
        assert not (tools / "codex").exists()
        ui.send("\r")
        ui.expect("Y Install")
        ui.send("y")
        ui.expect("Review sign-in")
        ui.expect("0.160.0")
        assert not (root / "logged-in").exists()
        assert "private account" not in ui.screen()
        ui.send("\r")
        ui.expect("codex login")
        ui.send("y")
        ui.expect("Finish fixture login")
        ui.send("\x03")
        ui.expect("Command failed or cancelled")
        ui.expect("Review sign-in")
        assert not (root / "logged-in").exists()
        ui.send("\r")
        ui.expect("Y Sign in")
        ui.send("y")
        ui.expect("Finish fixture login")
        ui.send("ok\r")
        ui.expect("Use Codex as the master agent")
        ui.expect("Install Skill + MCP")
        ui.send("O")
        ui.expect("Connect Codex")
        ui.expect("read-only")
        ui.close_sheet()
        ui.expect("Use Codex as the master agent")
        assert not skill.exists() and "codex mcp" not in log.read_text()

        # A CLI change after review must invalidate that approval.
        ui.send("i")
        ui.expect("Connect Codex")
        ui.send("\x1b[F")
        ui.expect("Y Connect")
        with (tools / "codex").open("a") as executable:
            executable.write("\n")
        ui.send("y")
        ui.expect("Connection failed")
        assert not skill.exists() and "codex mcp" not in log.read_text()

        ui.send("I")
        ui.expect("Connect Codex")
        ui.expect("full")
        ui.resize(40, 14)
        ui.expect("Read to end")
        ui.send("y")
        ui.settle()
        assert not skill.exists() and "codex mcp" not in log.read_text()
        ui.send("\x1b[F")
        ui.expect("Y Connect")
        ui.send("Y")
        ui.expect("Skill and MCP ready")
        assert "name: sundancer" in skill.read_text()
        ui.resize(120, 34)
        ui.expect("Use Codex as the master agent")
        ui.send("\r")
        ui.expect("Pilot   ·   Codex")
        ui.exit_twice()
    alternate = root / "read-only codex"
    with Terminal(dict(env, CODEX_HOME=str(alternate), SUNDANCER_FIXTURE_SERVERS=str(root / "other-servers.json"))) as ui:
        command(ui, "/agents", "Master agent")
        ui.expect("› Codex")
        ui.send("s")
        ui.expect("Use Codex as the master agent")
        ui.send("o")
        ui.expect("Connect Codex")
        ui.expect("read-only")
        ui.send("\x1b[F")
        ui.expect("Y Connect")
        ui.send("y")
        ui.expect("Skill and MCP ready")
        assert (alternate / "skills/sundancer/SKILL.md").read_bytes() == skill.read_bytes()
        ui.send("\x1b[B")
        ui.expect("Use Claude Code as the master agent")
        assert "Skill and MCP ready" not in ui.screen()
        ui.send("o")
        ui.expect("Connect Claude Code")
        ui.expect("read-only")
        ui.close_sheet()
        ui.expect("Use Claude Code as the master agent")
        assert not (root / ".claude/skills/sundancer").exists()
        ui.send("r")
        ui.expect("Use Claude Code as the master agent")
        ui.close_sheet()
        ui.exit_twice()
    calls = log.read_text().splitlines()
    assert calls.count("npm install --global @openai/codex") == 1
    assert calls.count("codex login") == 2  # First cancelled, then explicitly retried.
    add = f"codex mcp add sundancer --env SUNDANCER_HOME={root / 'setup'} -- {BIN} mcp"
    assert calls.count(add) == 1, calls
    assert calls.count(add + " --read-only") == 1, calls
    assert calls.count("codex mcp list --json") == 4
    assert set(calls) <= {"claude --version", "claude auth status", "codex --version",
                          "codex mcp list --json", add, add + " --read-only",
                          "codex login status", "codex login", "npm install --global @openai/codex"}
    assert launches(env) == 0
    print("Passive discovery, reviewed installation, sign-in, Skill + MCP and agent selection passed.")


def cluster_status(env, root):
    examples = Path(__file__).resolve().parents[2] / "examples"
    owner = checked(env, "node", "id")
    destination = root / "sample-0"
    destination.mkdir()
    with node(env):
        checked(env, "grant", "add", "--id", "bench", "--mission", "lab", "--peer", owner,
                "--script", examples / "cluster.sh", "--interpreter", "/bin/sh", "--pool", "cpu",
                "--arg", "1..1024", "--output", "report.txt", "--max-runs", "8")
        checked(env, "cluster", "submit", "--file", examples / "cluster.json", "--id", "nightly-42")
        deadline = time.monotonic() + 30
        while not json.loads(checked(env, "cluster", "inspect", "nightly-42", "--mission", "lab"))["terminal"]:
            assert time.monotonic() < deadline
            time.sleep(0.1)
        checked(env, "cluster", "fetch", "nightly-42", "--mission", "lab",
                "--sample", "0", "--name", "report.txt", "--into", destination)
        for lang, label, saved in [("en", "Cluster job", "1 / 8 files saved here"),
                                   ("zh", "集群作业", "本机已保存 1 / 8 个文件")]:
            with Terminal(dict(env, SUNDANCER_LANG=lang)) as panel:
                command(panel, "/activity lab", label)
                panel.expect("nightly-42")
                panel.send("\r")
                panel.expect(saved)
                panel.expect("sundancer cluster inspect nightly-42 --mission lab")
                panel.close_sheet()
    print("Cluster ID, Activity details and local collection counts passed in English and Chinese.")


def test(root, capture=None):
    agent_setup(root)
    env = dict(HOME=str(root), PATH=os.environ["PATH"], TERM="xterm-256color",
               SUNDANCER_CLAUDE_BIN=str(root / "agent"), SUNDANCER_CODEX_BIN=str(root / "agent"))
    if capture:
        env["COLORTERM"] = "truecolor"
    mac = dict(env, SUNDANCER_HOME=str(root / "mac"))
    arch = dict(env, SUNDANCER_HOME=str(root / "arch"))
    theme_defaults(dict(env, SUNDANCER_HOME=str(root / "themes")), capture)
    command_editing(dict(env, SUNDANCER_HOME=str(root / "editing")), root)
    readme_example(dict(env, SUNDANCER_HOME=str(root / "readme")))
    cluster_status(dict(env, SUNDANCER_HOME=str(root / "cluster")), root)
    direct_tasks(dict(env, SUNDANCER_HOME=str(root / "direct")), root)
    pairing_controls(env, root)
    solo(dict(env, SUNDANCER_HOME=str(root / "solo")))
    peer = checked(arch, "node", "id")
    status, = json.loads(checked(arch, "doctor", "--no-mdns"))["devices"]
    assert status["endpoint"] == peer and not status["available"] and "/node" in status["next"]
    with node(mac) as ma, node(arch) as aa:
        pair_with_clipboard(mac, arch, peer, ma, root)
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
        followup(mac, arch, root, trial, earlier, capture)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run with assertions enabled")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--capture", type=Path, help="save the conversation, light variant and theme preview as SVG files")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="sundancer-v1-") as tmp:
        test(Path(tmp), args.capture)
    print("v1 terminal acceptance passed.")
