"""Two disposable workers. Exercise the operator flow without a model account."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import tempfile

from pipeline import COMPOSE, NATIVE, ROOT, Terminal, native, peer as test_peer, serve, until


def approve(ui):
    ui.send("\x1b[F")
    ui.settle()
    ui.send("y")


def exercise(root):
    env = dict(HOME=str(root), PATH=os.environ["PATH"], TERM="xterm-256color",
               SUNDANCER_DOWNLOADS=str(root / "downloads"),
               SUNDANCER_HOME=str(root / "controller"), SUNDANCER_CODEX_BIN=str(root / "none"),
               SUNDANCER_CLAUDE_BIN=str(root / "none"))
    peer = dict(env, SUNDANCER_HOME=str(root / "worker"))
    script = root / "results with spaces.sh"
    script.write_text("""sleep 3
printf 'name,value\\n"one, two",42\\n' > output.csv
printf '{"verified":true,"count":42}\\n' > summary.json
printf 'finished\\n' > run.log
""")

    def get(*args):
        return json.loads(native(env, *args))

    def history():
        return get("chat", "history", "demo")["turns"]

    with serve(peer) as address, serve(env):
        ctl = native(env, "node", "id")
        worker = native(peer, "node", "id")
        invite = native(peer, "fleet", "invite", "--for", ctl)
        native(env, "fleet", "join", "--via", address, "--no-mdns", data=invite + "\n")
        with Terminal(env, command=[NATIVE]) as ui, Terminal(peer, command=[NATIVE]) as remote:
            ui.send(f"/device @{worker[:8]}\r")
            ui.expect("N Rename")
            ui.expect("CPU ")
            ui.expect("Load 1m")
            ui.expect("No usable program")
            ui.send("n")
            ui.expect("Local nickname")
            ui.send("studio\r")
            ui.expect("Device   /   @studio")
            ui.close_sheet()
            ui.send("/chat demo\r")
            ui.expect("Ask your master agent")
            ui.send("/request @studio\r")
            ui.expect("Request access")
            ui.send("\x1b[200~" + str(script) + "\x1b[201~\toutput.csv summary.json run.log\r")
            ui.expect("Review access request")
            ui.expect("1 attempt per device")
            ui.expect("Single script run")
            assert not get("pipeline", "list") and not history()
            script.write_text("exit 78\n")
            approve(ui)
            ui.expect("Waiting for @studio")
            ui.send("/doctor\r")
            ui.expect("Device check")
            ui.close_sheet()
            ui.send("/tracking\r")
            ui.expect("Awaiting approval")
            ui.expect("/sent")
            ui.close_sheet()
            ui.send("/activity demo\r")
            ui.expect("No matching work yet.")
            remote.send("/review\r")
            remote.expect("Review incoming script")
            remote.expect("one, two")
            assert "exit 78" not in remote.screen()
            approve(remote)
            remote.expect("Approved p-")
            # Passive checks continue behind the page. Confirmation cannot
            # cover it or consume a key intended for that page.
            def ready_behind_page():
                # Like a terminal emulator, drain the PTY while polling.
                # Otherwise a full tty buffer stalls the event loop.
                ui.settle(0.12)
                assert "No matching work yet." in ui.screen() and "Review master plan" not in ui.screen()
                turns = history()
                return turns and turns[-1]["state"] == "review"

            until(ready_behind_page, "approval while browsing", timeout=25)
            ui.close_sheet()
            ui.expect("Review master plan", 25)
            assert not get("pipeline", "list")
            ui.close_sheet()
            ui.expect("Awaiting approval")
            ui.exit_twice()
            remote.exit_twice()
        turn, = history()
        assert turn["state"] == "review" and turn["agent"] == "Sundancer"
        assert str(script) not in json.dumps(turn)
        stage, = turn["plan"]["stages"]
        assert stage["args"] == [] and stage["max_attempts"] == 1
        assert stage["targets"][0]["device"] == worker
        with Terminal(env, command=[NATIVE, "resume", "demo"]) as ui:
            ui.expect("Awaiting approval")
            ui.send("/alerts\r")
            ui.expect("Notifications")
            ui.expect("awaiting approval")
            ui.close_sheet()
            ui.send("/plan\r")
            ui.expect("Review master plan")
            approve(ui)
            ui.expect("Plan accepted")
            ui.exit_twice()
        until(lambda: get("pipeline", "list")[0]["state"] == "succeeded", "finish while away")
        with Terminal(env, command=[NATIVE, "resume", "--last"]) as ui:
            ui.expect("While away")
            ui.expect("Complete")
            ui.expect("demo")
            ui.send("/chat other\r")
            ui.expect("Ask your master agent")
            ui.send("/alerts\r")
            ui.expect("Notifications")
            ui.expect("succeeded")
            ui.expect("demo")
            ui.send("\r")
            ui.expect("Pipeline   /   ")
            ui.send("v")
            ui.expect("select to preview")
            ui.close_sheet()
            ui.send("/chat demo\r")
            ui.expect("Complete")
            ui.send("/results\r")
            ui.expect("select to preview")
            ui.expect("output.csv")
            ui.send("\r")
            ui.expect("SHA-256")
            ui.expect("2 records")
            ui.expect("one, two")
            ui.send("v")
            ui.expect('"one, two",42')
            ui.send("d")
            ui.expect("Download this result?")
            outfile = root / "downloads/output.csv"
            assert not outfile.exists()
            approve(ui)
            ui.expect("Download verified")
            ui.close_sheet()
            assert outfile.read_text() == 'name,value\n"one, two",42\n'
            ui.send(f"/pipeline read {turn['id']} script summary.json\r")
            ui.expect("SHA-256")
            ui.expect('"count": 42')
            ui.close_sheet()
            ui.send(f"/pipeline read {turn['id']} script run.log\r")
            ui.expect("SHA-256")
            ui.expect("finished")
            ui.close_sheet()
            ui.send("/chat off\r")
            ui.expect("Mission chat closed")
            ui.exit_twice()
        with Terminal(env, command=[NATIVE]) as ui:
            ui.expect("What would you like to run?")
            assert "demo" not in ui.screen() and "While away" not in ui.screen()
            ui.exit_twice()
        print("Verified CSV table, raw text, JSON, logs and explicit download.")
        run, = get("pipeline", "list")
        assert run["state"] == "succeeded" and run["completed"] == 1
        assert get("chat", "approve", "demo", turn["id"])["state"] == "succeeded"
        assert get("quota", "show")["requests"]["attempts"] == 0
        print("Device inspection, rename, one-shot request and restart passed. One approved task, zero model calls.")


def failure(root):
    env = dict(HOME=str(root), PATH=os.environ["PATH"], TERM="xterm-256color",
               SUNDANCER_HOME=str(root / "failure"), SUNDANCER_CODEX_BIN=str(root / "none"),
               SUNDANCER_CLAUDE_BIN=str(root / "none"))
    script = root / "failed.sh"
    script.write_text("sleep 2\necho 'training log'\necho 'missing measurement' >&2\nexit 8\n")
    owner = native(env, "node", "id")
    native(env, "grant", "add", "--mission", "check", "--id", "localtest", "--peer", owner,
           "--script", script, "--interpreter", "/bin/sh", "--max-runs", "1")
    with serve(env), Terminal(env, command=[NATIVE]) as ui:
        ui.send("/task @local check localtest failed-check\r")
        ui.expect("Start direct task?")
        approve(ui)
        ui.expect("Direct tasks   /   @local")
        ui.close_sheet()
        ui.send("/chat other\r")
        ui.expect("Ask your master agent")
        ui.send("do not overwrite")
        ui.expect("check   ·   failed", 22)
        assert "do not overwrite" in ui.screen()
        ui.send("\x15/alerts\r")
        ui.expect("Notifications")
        ui.expect("failed-check")
        ui.send("\r")
        ui.expect("Exit code  8")
        ui.close_sheet()
        job, = json.loads(native(env, "job", "--json", "list"))
        for suffix, match in [("", "training log"), (" --stderr", "missing measurement")]:
            ui.send(f"/logs {job['id']}{suffix}\r")
            ui.expect("Local log")
            ui.expect(match)
            ui.close_sheet()
        ui.send("/grants\r")
        ui.expect("check / localtest")
        ui.send("\r")
        ui.expect("A Request")
        ui.send("a")
        ui.expect("Request access")
        ui.expect("check")
        ui.close_sheet()
        ui.exit_twice()
    print("Failure alert, retained draft, stdout, stderr and spent grant recovery passed.")


def squares(root, capture):
    """Drive the Mac–Arch walkthrough in two terminals on an isolated Docker bridge."""
    downloads = root / "downloads"
    env = dict(HOME=str(root), SUNDANCER_HOME=str(root / "controller"),
               SUNDANCER_DOWNLOADS=str(downloads), PATH=os.environ["PATH"], TERM="xterm-256color",
               SUNDANCER_CODEX_BIN=str(root / "disabled"), SUNDANCER_CLAUDE_BIN=str(root / "disabled"))
    script = ROOT / "examples/squares.sh"
    bundled = NATIVE.parent / "examples/squares.sh"
    if bundled.is_file():
        assert bundled.read_bytes() == script.read_bytes()
        script = bundled
    expected = b"sample,square\n1,1\n3,9\n5,25\n7,49\n9,81\n"
    filename = "squares-odd.csv"
    with test_peer(root, True) as (address, remote, _), serve(env):
        controller = native(env, "node", "id")
        worker = remote("node", "id")
        invite = remote("fleet", "invite", "--for", controller)
        native(env, "fleet", "join", "--via", address, "--no-mdns", data=invite + "\n")
        tty = ["docker", *COMPOSE, "exec", "-e", "TERM=xterm-256color", "arch", "sundancer"]
        with Terminal(env, command=[NATIVE]) as ui, Terminal(command=tty) as owner:
            ui.send(f"/name @{worker[:8]} arch\r")
            ui.expect("Device name updated.")
            ui.send("/chat lab\r")
            ui.expect("Ask your master agent")
            ui.send("/request @arch\r")
            ui.expect("Script (.py .sh .bash .js .rb)")
            ui.send(f"\x1b[200~{script}\x1b[201~\t{filename}\todd\r")
            ui.expect("Review access request")
            ui.expect("1 attempt per device")
            ui.expect('["odd"]')
            approve(ui)
            ui.expect("Waiting for @arch")
            owner.send("/review\r")
            owner.expect("Review incoming script")
            owner.expect("squares-odd.csv")
            approve(owner)
            owner.expect("Approved p-")
            ui.expect("Review master plan", 25)
            assert not json.loads(native(env, "pipeline", "list"))
            approve(ui)
            ui.expect("Plan accepted")
            owner.exit_twice()
            ui.exit_twice()

        def finished():
            records = json.loads(native(env, "pipeline", "list"))
            return records[0] if records and records[0]["state"] == "succeeded" else None

        plan = until(finished, "squares after closing both terminals", timeout=50)
        assert plan["mission"] == "lab" and plan["completed"] == 1
        with Terminal(env, command=[NATIVE, "resume", "lab"]) as ui:
            ui.expect("While away")
            ui.expect("Complete")
            ui.send("/results\r")
            ui.expect(filename)
            ui.send("\r")
            ui.expect("SHA-256")
            ui.expect("6 records")
            ui.expect("square")
            if capture:
                ui.settle()
                ui.capture(capture)
            ui.send("v")
            ui.expect("9,81")
            ui.send("d")
            ui.expect("Download this result?")
            assert not (downloads / filename).exists()
            approve(ui)
            ui.expect("Download verified")
            ui.close_sheet()
            ui.exit_twice()
        assert (downloads / filename).read_bytes() == expected
        assert json.loads(native(env, "quota", "show"))["requests"]["attempts"] == 0
        assert json.loads(remote("quota", "show"))["requests"]["attempts"] == 0
        print("PASS  Reviewed one argument on Linux. Both UIs closed and the master recovered the result.")
        print(f"PASS  {filename} · five correct rows · zero model calls · SHA-256 {hashlib.sha256(expected).hexdigest()}")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run with Python assertions enabled")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--linux", action="store_true", help="Use the packaged squares example on a Linux worker")
    parser.add_argument("--capture", type=Path, help="Save the CSV preview as an SVG with --linux")
    args = parser.parse_args()
    if args.capture and not args.linux:
        parser.error("--capture requires --linux")
    with tempfile.TemporaryDirectory() as temp:
        if args.linux:
            squares(Path(temp), args.capture)
        else:
            exercise(Path(temp))
            failure(Path(temp))
