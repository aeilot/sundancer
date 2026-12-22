"""Local Linux Docker acceptance. Uses a preinstalled image and a disposable test container."""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "m6"))
from terminal import BIN, Terminal, checked, node


def docker(*args):
    return subprocess.check_output(["docker", *args], text=True, timeout=20).strip()


@contextlib.contextmanager
def existing(image):
    container = docker("run", "--pull=never", "-d", "--rm", "--network=none",
                       "--cap-drop=ALL", "--security-opt=no-new-privileges",
                       "--memory=128m", "--pids-limit=64", "--read-only", "--tmpfs",
                       "/tmp:rw,nosuid,nodev,size=32m,mode=1777", "--entrypoint=/bin/sh",
                       image, "-c", "exec sleep 240")
    try:
        yield container
    finally:
        docker("stop", "-t", "1", container)


def wait_for(get, condition, seconds=12):
    deadline = time.monotonic() + seconds
    while True:
        value = get()
        if condition(value):
            return value
        assert time.monotonic() < deadline, value
        time.sleep(0.1)


def test(root, image):
    host = os.environ.get("DOCKER_HOST") if not os.environ.get("DOCKER_CONTEXT") else None
    host = host or docker("context", "inspect", "--format", "{{.Endpoints.docker.Host}}")
    assert host.startswith("unix:///"), "use a local Docker context"
    home = root / "state"
    env = dict(PATH=os.environ["PATH"], HOME=str(root), SUNDANCER_HOME=str(home),
               TERM="xterm-256color", DOCKER_HOST=host, HOST_TEST_VALUE="host-only")

    def run(*args):
        return json.loads(checked(env, *args))

    def denied(*args):
        p = subprocess.run([BIN, *args], env=env, text=True, capture_output=True, timeout=15)
        assert p.returncode != 0, args

    owner = checked(env, "node", "id")
    script = root / "task.sh"
    script.write_text("""set -eu
test "$(id -u)" = 65534
test "$PWD" = "$SUNDANCER_OUTPUT_DIR"
test -z "${HOST_TEST_VALUE:-}"
test ! -e /var/run/docker.sock
test "$SUNDANCER_MISSION_ID" = lab
echo skip > ignored.txt
ln -s /etc/hosts not-regular
echo "$1" > result.txt
printf 'abc\\000xyz' > piece.bin
printf '%s' "$SUNDANCER_TASK_ID" >> result.txt
case "$1" in
    long) sleep 90 ;;
    error) exit 12 ;;
    *) sleep 1 ;;
esac
""")
    grant = ["grant", "add", "--peer", owner, "--mission", "lab", "--script", str(script),
             "--interpreter", "/bin/sh", "--arg", "first,second,long,error", "--timeout", "15",
             "--max-runs", "5", "--output", "result.txt", "--output", "piece.bin", "--output", "not-regular"]
    denied(*grant, "--docker-image", image, "--docker-container", "none")
    denied(*grant, "--docker-image", "--privileged")
    denied(*grant, "--docker-image", "sundancer-missing-fixture:never")
    assert not run("grant", "list")

    def start(key, name, value):
        return run("task", "start", "--mission", "lab", "--id", name, "--grant", key, "--", value)

    def finished(name):
        status = wait_for(lambda: run("task", "status", "--mission", "lab", name),
                          lambda s: s["terminal"], 25)
        if status["state"] != "succeeded" and name in ("fresh", "reuse"):
            for log in home.rglob("*stderr*"):
                if log.is_file():
                    print(log.name, log.read_bytes()[:500])
        return status

    def verify(name, value):
        status = finished(name)
        assert status["state"] == "succeeded" and status["exit_code"] == 0, status
        dest = root / name
        files = run("task", "fetch", "--mission", "lab", name, "--into", dest)["files"]
        assert sorted(f["name"] for f in files) == ["piece.bin", "result.txt"], files
        for file in files:
            data = Path(file["path"]).read_bytes()
            assert hashlib.sha256(data).hexdigest() == file["digest"]
            assert data == (b"abc\x00xyz" if file["name"] == "piece.bin" else f"{value}\n{name}".encode())

    with node(env):
        with existing(image) as container:
            for key, target in [("image", image), ("container", container)]:
                approval = run(*grant, "--id", key, "--docker-" + key, target)
                assert approval["execution"]["kind"] == key
                assert approval["execution"]["name"] == target
                assert approval["execution"]["id"] == (docker("image", "inspect", "--format", "{{.Id}}", image)
                                                    if key == "image" else container)
            inventory = run("task", "programs")["programs"]
            assert {p["backend"].split("/")[0] for p in inventory} == {"docker-image", "docker-container"}
            assert all("socket" not in p and "client" not in p for p in inventory)
            denied("task", "start", "--mission", "lab", "--grant", "image", "--id", "bad", "--", "other")
            start("image", "fresh", "first")
            start("container", "reuse", "second")
            verify("fresh", "first")
            verify("reuse", "second")
            print("Both Docker modes returned only approved binary and text files with verified digests.")
            start("image", "error", "error")
            error = finished("error")
            assert error["state"] == "failed" and error["exit_code"] == 12, error
            start("container", "stop", "long")

            def owned_jobs():
                return docker("exec", "--user", "65534:65534", container, "/bin/sh", "-c",
                              "find /tmp -name result.txt | wc -l")

            wait_for(owned_jobs, lambda count: count == "1")
            run("task", "cancel", "--mission", "lab", "stop")
            assert finished("stop")["state"] == "cancelled"
            wait_for(owned_jobs, lambda count: count == "0", 5)
            assert docker("inspect", "--format", "{{.State.Running}}", container) == "true"
            print("Preserved exit code 12 and cancelled only the owned job in the shared container.")
            with Terminal(env) as ui:
                ui.resize(120, 40)
                ui.send("/docker image " + image + "\r")
                ui.expect("New local grants")
                ui.send("/grant lab @local --id terminal --script " + str(script) +
                        " --interpreter /bin/sh --output result.txt --max-runs 1\r")
                ui.expect("Fresh container per attempt")
                ui.expect("docker-image/")
                ui.send("\x1b[F")
                ui.expect("Y Grant access")
                ui.send("y")
                ui.expect("Granted terminal")
                ui.send("/docker native\r")
                ui.expect("No OS sandbox")
                ui.exit_twice()
            approved = next(g for g in run("grant", "list") if g["id"] == "terminal")
            assert approved["execution"]["kind"] == "image"
            print("Terminal review pinned its image and retained it across a change to native defaults.")
        # A stopped target must never fall back to native execution.
        start("container", "gone", "second")
        assert finished("gone")["state"] == "failed"
        print("An unavailable container failed closed.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--image", default="alpine:3.23", help="locally installed Linux image")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="sundancer-docker-") as directory:
        test(Path(directory), args.image)
