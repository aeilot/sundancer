"""Check both installed MCP clients in throwaway homes. No account required."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

BIN = Path(os.environ.get("SUNDANCER_BIN", "target/debug/sundancer")).resolve()


def environment(root):
    return dict(HOME=str(root), CODEX_HOME=str(root / "codex"),
                CLAUDE_CONFIG_DIR=str(root / "claude"),
                SUNDANCER_HOME=str(root / "test workspace"), LANG="en_US.UTF-8",
                CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1", DISABLE_AUTOUPDATER="1",
                PATH=os.environ["PATH"])


def exercise(root, agent, flags, mode, tools):
    env = environment(root)
    config = root / agent
    config.mkdir(exist_ok=True)
    skill = config / "skills/sundancer"

    def run(*cmd, data=None, ok=True, overrides=None):
        result = subprocess.run(cmd, text=True, env={**env, **(overrides or {})}, cwd=root, capture_output=True,
                                input=data, timeout=45)
        assert (result.returncode == 0) == ok, (cmd, result.stderr[-480:])
        return result.stdout.strip()

    def setup(*args, **kwargs):
        return run(BIN, "setup", agent, *args, **kwargs)

    assert "Preview only" in setup(*flags)
    assert not skill.exists()
    for _ in range(2):
        assert "Skill and MCP ready" in setup(*flags, "--apply")
    status = json.loads(setup("--status"))
    assert status["ready"] and status["mcp"] == mode, status
    assert "name: sundancer" in (skill / "SKILL.md").read_text()
    for name in ("throughput.sh", "accelerator.py"):
        assert (skill / "scripts" / name).is_file()
    if agent == "codex":
        entry = json.loads(run("codex", "mcp", "get", "sundancer", "--json"))["transport"]
    else:
        entry = json.loads((config / ".claude.json").read_text())["mcpServers"]["sundancer"]
        assert "sundancer" in run("claude", "mcp", "get", "sundancer")
    assert Path(entry["command"]) == BIN
    assert entry["args"] == ["mcp", *flags]
    assert entry["env"] == {"SUNDANCER_HOME": env["SUNDANCER_HOME"]}
    # Use the registration as written. The parent deliberately has another
    # workspace. Both clients must still refer to the original controller.
    controller = run(BIN, "node", "id")
    requests = [("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                "clientInfo": {"name": "fixture", "version": "1"}}),
                ("tools/list", {}), ("tools/call", {"name": "list_devices", "arguments": {}})]
    lines = [json.dumps(dict(jsonrpc="2.0", id=n, method=m, params=p)) for n, (m, p) in enumerate(requests)]
    lines.insert(1, json.dumps(dict(jsonrpc="2.0", method="notifications/initialized")))
    parent = {"SUNDANCER_HOME": str(root / "unrelated")}
    output = run(entry["command"], *entry["args"], data="\n".join(lines) + "\n",
                 overrides={**parent, **entry["env"]})
    _, catalog, devices = (json.loads(line)["result"] for line in output.splitlines())
    assert len(catalog["tools"]) == tools
    assert devices["structuredContent"]["controller"] == controller
    # Nothing outside the original file set may be deleted.
    note = skill / "note.txt"
    note.write_text("kept")
    setup("--remove", "--apply", ok=False)
    assert note.read_text() == "kept" and json.loads(setup("--status"))["mcp"] == mode
    note.unlink()
    assert "Preview only" in setup("--remove") and skill.exists()
    setup("--remove", "--apply")
    status = json.loads(setup("--status"))
    assert not skill.exists() and status["mcp"] == status["skill"] == "missing", status
    assert run(BIN, "node", "id") == controller
    print(f"{agent} · {mode} · {tools} MCP tools · setup, inspect, connect and remove passed")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run with assertions enabled")
    for name in ("codex", "claude"):
        if not shutil.which(name):
            raise SystemExit(f"Install {name} to run this optional integration test")
        with tempfile.TemporaryDirectory(prefix="sundancer agents ") as directory:
            for args, access, count in (([], "full", 21), (["--read-only"], "read-only", 14),
                                        (["--allow-agents"], "full with agent stages", 21)):
                exercise(Path(directory), name, args, access, count)
