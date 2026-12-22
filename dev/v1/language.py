"""Switch locale without touching command syntax, decisions or untrusted text."""
import json
import os
from pathlib import Path
import tempfile

from pipeline import NATIVE, Terminal, native, serve


def exercise(root):
    env = dict(HOME=str(root), PATH=os.environ["PATH"], TERM="xterm-256color", LANG="zh_CN.UTF-8",
               SUNDANCER_HOME=str(root / "controller"), SUNDANCER_CODEX_BIN=str(root / "none"),
               SUNDANCER_CLAUDE_BIN=str(root / "none"))
    script = root / "读取 Results.sh"
    script.write_text("# signed text stays unchanged\necho 'Results' > Results.txt\n")
    with serve(env), Terminal(env, command=[NATIVE]) as ui:
        ui.expect("控制面板")
        ui.send("/help\r")
        ui.expect("空行按")
        ui.expect("界面语言")
        ui.close_sheet()
        ui.send("/language\r")
        ui.expect("Language / 界面语言")
        ui.send("\x1b[B\r")
        ui.expect("Language saved")
        ui.expect("Mission Control")
        ui.exit_twice()
    with serve(env), Terminal(env, command=[NATIVE]) as ui:
        ui.expect("Mission Control")
        ui.send("/language zh\r")
        ui.expect("已保存界面语言")
        ui.send("/chat Results\r")
        ui.expect("询问主 Agent")
        ui.send("Results logged in\r")
        ui.expect("没有可用的主 Agent")
        ui.send("/device @local\r")
        ui.expect("设备   /   @local")
        ui.send("a")
        ui.expect("脚本 (.py .sh .bash .js .rb)")
        ui.resize(40, 14)
        ui.settle()
        ui.send("\x1b[200~" + str(script) + "\x1b[201~\tResults.txt\t'Complete'\r")
        ui.expect("审阅授权申请")
        ui.expect("请读到末尾")
        ui.send("y")
        ui.settle()
        assert "审阅授权申请" in ui.screen()
        assert not json.loads(native(env, "grant", "list"))
        ui.send("\x1b[F")
        ui.expect("源码结束")
        assert "echo 'Results'" in ui.screen() and "lts.txt" in ui.screen()
        ui.resize(122, 40)
        ui.settle()
        ui.send("\x1b[H")
        ui.expect("无操作系统沙箱")
        ui.expect("signed text stays unchanged")
        ui.expect("echo 'Results' > Results.txt")
        ui.expect('["Complete"]')
        ui.close_sheet()
        ui.send("/language auto\r")
        ui.expect("跟随系统")
        ui.exit_twice("再按一次 Ctrl+C 退出")
    with Terminal(dict(env, LC_ALL="C"), command=[NATIVE]) as ui:
        ui.expect("Mission Control")
        ui.exit_twice()
    with Terminal(dict(env, SUNDANCER_LANG="zh", LC_ALL="C"), command=[NATIVE]) as ui:
        ui.expect("控制面板")
        ui.send("/language en\r")
        ui.expect("Language saved")
        ui.exit_twice()
    print("Language detection, persistence, localized review and narrow-screen approval guard passed.")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run with assertions enabled")
    with tempfile.TemporaryDirectory() as tmp:
        exercise(Path(tmp))
