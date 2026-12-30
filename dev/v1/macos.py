"""Build the native Mac workflow tests. No live provider or user workspace."""
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import sys
import tempfile

from pipeline import NATIVE, ROOT, native, serve


def check_localizations(app):
    sources = app / "Sundancer"
    codes = {"en", "zh-Hans", "zh-Hant", "es", "ja", "ko"}
    strings = json.loads((sources / "Localizable.xcstrings").read_text())["strings"]
    used = {
        key for path in sources.glob("*.swift")
        for key in re.findall(r'\bL\("([^"\n]+)"', path.read_text())
    }
    assert used == set(strings), sorted(used ^ set(strings))
    for key, value in strings.items():
        assert set(value["localizations"]) == codes, key
        for language, record in value["localizations"].items():
            text = record["stringUnit"]["value"]
            assert text.strip() and text.count("%@") == key.count("%@"), (key, language)


def provider(agent):
    record = json.loads(sys.stdin.read().split("Record:\n", 1)[1])
    request = record["request"]
    if "devices" in record:
        devices = record["devices"]
        assert len(devices) == 2 and request["directory"] is None and not request["discussion"]
        assert all(set(d) == {"name", "target", "os", "arch", "programs", "python", "memory_mib",
                              "gpu", "required", "local"} for d in devices)
        local = next(d for d in devices if d["local"])
        studio = next(d for d in devices if d["name"] == "@studio")

        def step(device, script, title="检查", program="", needs=None, inputs=None):
            return dict(target=device["target"], title=title, program=program, script=script,
                        outputs=[], needs=needs or [], inputs=inputs or [])

        text = request["prompt"]
        if "语法" in text:
            assert local["required"] and local["programs"] == [dict(name="ci/syntax", outputs=["check.txt"])]
            steps = [step(local, "", program="ci/syntax")]
        elif text == "Claude 本机检查":
            assert agent == "claude"
            steps = [step(local, "echo claude")]
        elif text == "在 @studio 上查看系统":
            assert studio["required"]
            steps = [step(studio, "uname")]
        elif text == "在这台 Mac 和 @studio 上各自输出系统名":
            assert all(d["required"] for d in devices)
            steps = [step(local, "uname"), step(studio, "uname")]
        elif text == "在远端生成数字，然后在本地加起来":
            assert not any(d["required"] for d in devices)
            steps = [step(studio, "printf '1\\n4\\n9\\n'", "生成数据"),
                     step(local, """awk '{n+=$1} END {print n}' "$SUNDANCER_INPUT_DIR/data.txt" """,
                          "计算总和", inputs=[dict(artifact="stdout.txt", alias="data.txt", **{"from": 1})])]
        elif text == "本机检查脚本并让 @studio 查看版本":
            assert all(d["required"] for d in devices)
            steps = [step(local, "", program="ci/syntax"), step(studio, "uname -r")]
        elif text == "刚才的两步成功了吗":
            assert [m["role"] for m in request["history"]][-3:] == ["user", "assistant", "result"]
            assert "Completed" in request["history"][-1]["text"] and "@studio" in request["history"][-1]["text"]
            assert "14\\n" not in str(request["history"])
            print(json.dumps(dict(type="item.completed", item=dict(type="agent_message", text=json.dumps(
                dict(kind="answer", summary="两步都已完成。", steps=[]))))))
            print(json.dumps(dict(type="turn.completed",
                                  usage=dict(input_tokens=0, output_tokens=0, cached_input_tokens=0))))
            return
        elif text == "自动选择远端":
            steps = [step(studio, "echo remote")]
        elif text == "先本地生成再传到远端":
            steps = [step(local, "echo hello"),
                     step(studio, 'cat "$SUNDANCER_INPUT_DIR/greeting"', inputs=[
                         dict(artifact="stdout.txt", alias="greeting", **{"from": 1})])]
        elif text == "不得猜测陌生设备":
            steps = [step(dict(target="d99"), "exit 9")]
        elif text == "请在这台 Mac 和 @studio 上执行":
            steps = [step(studio, "exit 9")]
        else:
            raise AssertionError(text)
        routed = dict(kind="run", summary="Claude 任务。" if agent == "claude" else "检查任务。", steps=steps)
        if agent == "codex":
            print(json.dumps(dict(type="item.completed", item=dict(type="agent_message", text=json.dumps(routed)))))
            print(json.dumps(dict(type="turn.completed",
                                  usage=dict(input_tokens=0, output_tokens=0, cached_input_tokens=0))))
            return
    if agent == "claude":
        args = sys.argv[2:]
        assert args[args.index("--tools") + 1] == ""
        assert args[args.index("--model") + 1] == "sonnet"
        assert args[args.index("--effort") + 1] == "medium"
        assert request["prompt"] == "Claude 本机检查"
        if request["discussion"]:
            reply = dict(kind="answer", program="", summary="Claude 对话。", script="", outputs=[])
        else:
            reply = dict(kind="command", program="", summary="Claude 任务。", script="echo claude", outputs=[])
        print(json.dumps(dict(type="result", subtype="success", is_error=False,
                              structured_output=routed if "devices" in record else reply)))
        return
    assert agent == "codex" and request["prompt"] != "Claude 本机检查"
    reply = dict(kind="program", program="ci/syntax", summary="检查脚本语法。", script="", outputs=[])
    if request["prompt"] == "前一条任务成功了吗？":
        assert not request["discussion"] and record["device"] == "studio"
        context = request["history"]
        assert [m["role"] for m in context] == ["user", "assistant", "result"]
        assert context[0]["text"] == "查看系统" and "stdout.txt" in context[2]["text"]
        assert all("studio\n" not in m["text"] and "diagnostic" not in m["text"] for m in context)
        assert all(set(m) == {"role", "text"} for m in context)
        reply.update(kind="answer", program="", summary="上一条任务成功了。")
    elif request["prompt"] == "再看看":
        assert request["history"][-1]["text"] == "上一条任务成功了。"
        reply.update(kind="clarify", program="", summary="想查看哪一项？")
    elif request["prompt"] == "本机独立问题":
        assert record["local"] and not request["history"]
        reply.update(kind="answer", program="", summary="本机。")
    elif request["prompt"] == "根据引用检查":
        assert request["history"][-1] == dict(role="result", text="a" * 2000)
        reply.update(kind="command", program="", summary="只供检查。", script="echo reviewed")
    elif request["discussion"] and request["prompt"] == "检查结果怎么样？":
        assert any(m["text"] == "syntax OK\n" for m in request["history"])
        reply.update(kind="answer", program="", summary="语法检查通过。")
    elif "语法" in request["prompt"]:
        assert record["local"] and record["programs"] == [dict(name="ci/syntax", outputs=["check.txt"])]
    else:
        assert record["device"] == "studio" and record["personal"]
        reply.update(kind="command", program="", summary="查看系统。",
                     script="printf 'studio\\n'; printf 'diagnostic\\n' >&2")
    print(json.dumps(dict(type="item.completed", item=dict(type="agent_message", text=json.dumps(reply)))))
    print(json.dumps(dict(type="turn.completed",
                          usage=dict(input_tokens=0, output_tokens=0, cached_input_tokens=0))))


def exercise(root):
    app = ROOT / "apps/macos"
    check_localizations(app)
    test = root / "workflow"
    subprocess.run(["xcrun", "swiftc", "-swift-version", "6", "-parse-as-library",
                    *[app / "Sundancer" / f"{name}.swift" for name in (
                        "Localization", "Backend", "Desktop", "Models", "TaskFlow", "TaskOutput", "DeviceIcon", "Workspace"
                    )],
                    app / "Tests/Workflow.swift", "-o", test], check=True)
    def make_fixture(name, flag):
        fixture = root / name
        command = shlex.join([sys.executable, "-B", str(Path(__file__).resolve()), flag])
        fixture.write_text("#!/bin/sh\nexec " + command + ' "$@"\n')
        fixture.chmod(0o700)
        return str(fixture)

    mac = dict(HOME=str(root), PATH=os.environ["PATH"], SUNDANCER_HOME=str(root / "mac"),
               SUNDANCER_CODEX_BIN=make_fixture("fixture", "--codex"),
               SUNDANCER_CLAUDE_BIN=make_fixture("claude", "--claude"), SUNDANCER_BIN=str(NATIVE))
    peer = dict(mac, SUNDANCER_HOME=str(root / "studio"))
    with serve(mac) as owner_address, serve(peer) as worker_address:
        controller = native(mac, "node", "id")
        worker = native(peer, "node", "id")
        invite = native(mac, "fleet", "invite", "--for", worker)
        native(peer, "fleet", "join", "--via", owner_address, "--no-mdns", data=invite + "\n")
        native(peer, "personal", "connect", controller, "--trust")
        native(mac, "remote", "--to", worker, "--via", worker_address, "ping")
        native(mac, "personal", "name", worker, "studio")
        shared = root / "shared"
        shared.mkdir()
        for i in range(51):
            (shared / f"{i:02}.txt").write_text(f"verified {i}\n")
        native(peer, "snapshot", "create", "--name", "sample", "--file", f"docs={shared}")
        mac["TEST_SHARE"] = json.loads(native(peer, "snapshot", "share", "sample", "--peer", controller))["id"]
        native(mac, "personal", "run", "--device", worker, "--id", "terminal-job", data="echo terminal\n")
        script = root / "check.sh"
        script.write_text('set -eu\n/bin/sh -n "$0"\necho "syntax OK" > "$SUNDANCER_OUTPUT_DIR/check.txt"\n')
        native(mac, "grant", "add", "--peer", controller, "--mission", "ci", "--id", "syntax",
               "--script", script, "--interpreter", "/bin/sh", "--output", "check.txt", "--max-runs", "2")
        subprocess.run([test, root], env=mac, check=True, timeout=120)
        retry = dict(mac, SUNDANCER_REAL_HELPER=str(NATIVE), SUNDANCER_RETRY_PEER=worker,
                     SUNDANCER_BIN=make_fixture("intermittent", "--intermittent"))
        subprocess.run([test, root, "--retry"], env=retry, check=True, timeout=60)


def intermittent():
    """Fail only the first inventory read. All later calls go to real workers."""
    real = os.environ["SUNDANCER_REAL_HELPER"]
    args = sys.argv[2:]
    if args != ["mcp", "--read-only"]:
        os.execv(real, [real, *args])
    payload = sys.stdin.read()
    marker = Path(os.environ["HOME"]) / "first-reader"
    if "list_programs" in payload and os.environ["SUNDANCER_RETRY_PEER"] in payload and not marker.exists():
        marker.touch()
        print(json.dumps({"id": 2, "error": {"message": "device unreachable"}}))
        return
    subprocess.run([real, *args], input=payload, text=True, check=True)


if __name__ == "__main__":
    if sys.argv[1:2] == ["--intermittent"]:
        intermittent()
    elif sys.argv[1:2] in (["--codex"], ["--claude"]):
        provider(sys.argv[1][2:])
    else:
        with tempfile.TemporaryDirectory(prefix="sundancer-macos-") as directory:
            exercise(Path(directory).resolve())
