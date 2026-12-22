"""Review and run each available native language through the terminal with no model."""
import json
import os
from pathlib import Path
import shutil
import tempfile

from pipeline import NATIVE, Terminal, native, serve, until
from workspace import approve

CASES = [
    ("sh", "sh", "sh", 'printf "%s" "$1" > result-sh.txt\n'),
    ("py", "python", "python3", 'import sys\nopen("result-py.txt", "w").write(sys.argv[1])\n'),
    ("bash", "bash", "bash", 'items=("$1")\nprintf "%s" "${items[0]}" > result-bash.txt\n'),
    ("js", "javascript", "node", 'require("fs").writeFileSync("result-js.txt", process.argv[2])\n'),
    ("rb", "ruby", "ruby", 'File.write("result-rb.txt", ARGV.fetch(0))\n'),
]


def test(root):
    env = dict(HOME=str(root), SUNDANCER_HOME=str(root / "node"), TERM="xterm-256color",
               PATH=os.environ["PATH"], SUNDANCER_CODEX_BIN=str(root / "none"),
               SUNDANCER_CLAUDE_BIN=str(root / "none"))

    def get(*args):
        return json.loads(native(env, *args))

    with serve(env), Terminal(env, command=[NATIVE]) as ui:
        ui.resize(120, 38)
        for ext, lang, exe, source in CASES:
            if not shutil.which(exe):
                print(f"Skip {lang}, no {exe} on PATH")
                continue
            name = f"result-{ext}.txt"
            path = root / f"work script.{ext}"
            path.write_text(source)
            mission = f"script-{ext}"
            ui.send(f"/chat {mission}\r")
            ui.expect("Ask your master agent")
            ui.send("/request @local\r")
            ui.expect("Script (.py .sh .bash .js .rb)")
            ui.send(f"\x1b[200~{path}\x1b[201~\t{name}\tverified-{ext}\r")
            ui.expect("Review access request")
            ui.expect(name)
            ui.expect("No OS sandbox")
            before = len(get("pipeline", "list"))
            approve(ui)
            ui.expect("Review master plan", 25)
            assert len(get("pipeline", "list")) == before
            approve(ui)
            ui.expect("Plan accepted", 25)

            def complete():
                progress = get("chat", "history", mission)["turns"][0].get("progress", {})
                assert progress.get("state") not in ("failed", "cancelled", "blocked"), progress
                return progress.get("state") == "succeeded"

            until(complete, lang, timeout=45)
            results = list((root / "node").glob("**/" + name))
            assert results and all(f.read_text() == f"verified-{ext}" for f in results), results
            assert get("quota", "show")["requests"]["attempts"] == 0
            print(f"{lang} reviewed, approved separately, ran and returned the requested result.")
        ui.exit_twice()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="sundancer-languages-") as directory:
        test(Path(directory))
