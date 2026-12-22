"""Switch locale without touching command syntax, decisions or untrusted text."""
import json
import os
from pathlib import Path
import tempfile

from pipeline import NATIVE, Terminal, native, serve


# Keep these expectations independent from the catalogs compiled into the UI.
LOCALES = [
    ("zh_TW.UTF-8", "zh-TW", "控制面板", "介面語言", "主 Agent", "指令碼",
     "審閱授權申請", "請讀到末尾", "原始碼結束", "已儲存介面語言", "再按一次 Ctrl+C 離開"),
    ("ja_JP.UTF-8", "ja", "ミッション管理", "表示言語", "マスターエージェント", "スクリプト",
     "アクセス申請を確認", "最後まで読む", "ソースの末尾", "言語を保存しました", "終了するにはもう一度 Ctrl+C"),
    ("ko_KR.UTF-8", "ko", "미션 관리", "표시 언어", "마스터 에이전트", "스크립트",
     "접근 요청 검토", "끝까지 읽기", "소스 끝", "언어 저장됨", "종료하려면 Ctrl+C 를 다시 누르세요"),
    ("es_MX.UTF-8", "es", "Control de misión", "Idioma de la interfaz", "Agente principal", "Script",
     "Revisar solicitud de acceso", "Leer hasta el final", "Fin del código", "Idioma guardado", "Pulsa Ctrl+C otra vez para salir"),
]


def exercise_locale(env, script, row):
    locale, code, panel, help_text, agent, script_text, review, guard, end, saved, leave = row
    env = dict(env, LANG=locale, SUNDANCER_HOME=env["SUNDANCER_HOME"] + "-" + code)
    with serve(env), Terminal(env, command=[NATIVE]) as ui:
        ui.expect(panel)
        ui.send("/help\r")
        ui.expect(help_text)
        ui.expect("/model")
        ui.close_sheet()
        ui.send("/model\r")
        ui.expect(agent)
        ui.expect("Gemini")
        ui.close_sheet()
        if code == "zh-TW":
            ui.send("/effort claude\r")
            ui.expect("思考強度")
            ui.expect("CLI 預設值")
            ui.close_sheet()
        ui.send("/request @local\r")
        ui.expect(script_text + " (.py .sh .bash .js .rb)")
        ui.resize(40, 14)
        ui.settle()
        ui.send("\x1b[200~" + str(script) + "\x1b[201~\tResults.txt\t'Complete'\r")
        ui.expect(review)
        ui.expect(guard)
        ui.send("y")
        ui.settle()
        assert review in ui.screen() and not json.loads(native(env, "grant", "list"))
        ui.send("\x1b[F")
        ui.expect(end)
        ui.resize(122, 40)
        ui.settle()
        ui.send("\x1b[H")
        ui.expect("signed text stays unchanged")
        ui.expect("echo 'Results' > Results.txt")
        ui.expect('["Complete"]')
        ui.close_sheet()
        ui.send(f"/language {code}\r")
        ui.expect(saved)
        ui.exit_twice(leave)
    with Terminal(dict(env, LC_ALL="C"), command=[NATIVE]) as ui:
        ui.expect(panel)
        ui.exit_twice(leave)


def exercise(root):
    env = dict(HOME=str(root), PATH=os.environ["PATH"], TERM="xterm-256color", LANG="zh_CN.UTF-8",
               SUNDANCER_HOME=str(root / "controller"), SUNDANCER_CODEX_BIN=str(root / "none"),
               SUNDANCER_CLAUDE_BIN=str(root / "none"))
    script = root / "读取 Results.sh"
    script.write_text("# signed text stays unchanged\necho 'Results' > Results.txt\n")
    with serve(env), Terminal(env, command=[NATIVE]) as ui:
        ui.expect("控制面板")
        ui.send("/effort\r")
        ui.expect("思考强度")
        ui.expect("/effort codex")
        ui.send("\r")
        ui.expect("/effort codex high")
        ui.expect("CLI 默认值")
        ui.send("\x1b[B" * 3 + "\r")
        ui.expect("思考强度   ·   codex   ·   high")
        assert json.loads(native(env, "effort", "codex"))[0]["effort"] == "high"
        assert json.loads(native(env, "effort", "claude"))[0]["effort"] == "default"
        ui.send("/effort codex default\r")
        ui.expect("思考强度   ·   codex   ·   default")
        assert json.loads(native(env, "effort", "codex"))[0]["effort"] == "default"
        assert not json.loads(native(env, "chat", "list"))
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
    for row in LOCALES:
        exercise_locale(env, script, row)
    print("Six locales, persistence, localized review and narrow-screen approval guard passed.")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run with assertions enabled")
    with tempfile.TemporaryDirectory() as tmp:
        exercise(Path(tmp))
