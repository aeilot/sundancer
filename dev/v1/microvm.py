"""Optional BoxLite acceptance. Supply a trusted Alpine Linux OCI layout for this host."""
import argparse
import fcntl
import json
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import tempfile

from containers import BIN, Terminal, checked, node, wait_for


def test(root, layout):
    cli = shutil.which("boxlite")
    assert cli, "BoxLite CLI required"
    runtime = root / "state/runtime/boxlite"
    image = root / "offline image"
    shutil.copytree(layout, image, symlinks=True)
    env = dict(PATH=os.environ["PATH"], HOME=str(root), SUNDANCER_HOME=str(root / "state"),
               BOXLITE_HOME=str(root / "unexpected"), BOXLITE_REST_URL="http://127.0.0.1:1",
               HOST_TEST_VALUE="never forwarded", TERM="xterm-256color")

    def run(*args):
        return json.loads(checked(env, *args))

    def instances():
        boxes = []
        for slot in runtime.glob("slot-*"):
            lock = slot / "sundancer.lock"
            if not lock.exists():
                continue
            with lock.open("r") as handle:
                try:
                    fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
                except BlockingIOError:
                    boxes.append("leased")
                    continue
                result = subprocess.run([cli, "--home", slot, "list", "-aq"], text=True,
                                        env={"HOME": str(root), "PATH": env["PATH"]}, timeout=8, capture_output=True)
                if "Failed to acquire runtime lock" in result.stderr:
                    boxes.append("stopping")
                else:
                    assert not result.returncode, result.stderr
                    boxes.extend(result.stdout.splitlines())
        return boxes

    def start(name, arg):
        return run("task", "start", "--mission", "vm", "--grant", "small", "--id", name, "--", arg)

    def finish(name):
        return wait_for(lambda: run("task", "status", "--mission", "vm", name),
                        lambda s: s["terminal"], 35)

    script = root / "check.sh"
    script.write_text("""set -eu
test "$(uname -s)" = Linux
test "$(id -u)" = 65534
test -z "${HOST_TEST_VALUE:-}"
test ! -e /sys/class/net/eth0
test ! -e /var/run/docker.sock
test "$SUNDANCER_MISSION_ID" = vm
cat /proc/sys/kernel/random/boot_id > boot.txt
echo skip > private.txt
case "$1" in
    stop) sleep 120 ;;
    exit) exit 17 ;;
    *) sleep 2 ;;
esac
""")
    with node(env):
        owner = checked(env, "node", "id")
        assert run("microvm")["installed"]
        image_id = run("microvm", image)["image"]["id"]
        grant = run("grant", "add", "--peer", owner, "--mission", "vm", "--id", "small",
                    "--script", script, "--interpreter", "/bin/sh", "--arg", "stop,exit,pass",
                    "--output", "boot.txt", "--max-runs", "5", "--timeout", "30", "--microvm", image)
        assert grant["execution"]["type"] == "microvm" and grant["execution"]["id"] == image_id
        program, = run("task", "programs")["programs"]
        assert program["backend"].startswith("boxlite/") and str(root) not in json.dumps(program)
        start("one", "pass")
        start("two", "pass")
        wait_for(instances, lambda names: names.count("leased") == 2, 10)
        boots = set()
        for name in ["one", "two"]:
            status = finish(name)
            if status["state"] != "succeeded":
                for log in root.rglob("stderr.log"):
                    print(log.read_text(errors="replace")[:500])
            assert status["state"] == "succeeded" and status["exit_code"] == 0, status
            file, = run("task", "fetch", "--mission", "vm", name, "--into", root / name)["files"]
            assert file["name"] == "boot.txt"
            boots.add(Path(file["path"]).read_text().strip())
        assert len(boots) == 2
        assert not instances() and not (root / "unexpected").exists()
        print("Two concurrent offline guests had distinct Linux boot IDs. Only approved files arrived.")
        start("code", "exit")
        status = finish("code")
        assert status["state"] == "failed" and status["exit_code"] == 17, status
        start("quit", "stop")
        wait_for(instances, lambda names: "leased" in names, 10)
        # Cancel only after the guest has started, including on cold disks.
        wait_for(lambda: list(runtime.glob("slot-*/boxes/*")), bool, 10)
        run("task", "cancel", "--mission", "vm", "quit")
        assert finish("quit")["state"] == "cancelled"
        wait_for(instances, lambda names: not names, 8)
        print("Exit code 17 preserved. Cancellation left no running or stopped microVM.")
        with Terminal(env) as ui:
            ui.send("/microvm " + shlex.quote(str(image)) + "\r")
            ui.expect("New local grants")
            ui.send("/grant vm @local --script " + str(script) +
                    " --interpreter /bin/sh --output boot.txt --max-runs 1\r")
            ui.expect("Allow a script on this device?")
            ui.expect("Experimental BoxLite")
            ui.expect("boxlite/")
            ui.close_sheet()
            ui.send("/microvm off\r")
            ui.expect("No OS sandbox")
            ui.exit_twice()
        # Only damage the throwaway layout, never the operator's source.
        manifest = image / "blobs/sha256" / image_id.split(":")[1]
        manifest.write_bytes(manifest.read_bytes() + b" ")
        start("changed", "pass")
        assert finish("changed")["state"] == "failed"
        assert not instances()
        print("Confirmed terminal review, changed-image rejection and no native fallback.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("layout", type=Path, help="Local Linux OCI layout for the host architecture")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="sundancer-boxlite-") as directory:
        test(Path(directory), args.layout)
