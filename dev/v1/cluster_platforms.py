"""Pair a local macOS worker with an isolated ARM64 Linux controller using BoxLite."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time

GUEST = r'''
set -eu
# No invitations or traffic should be sent to an unrelated gateway.
test "$(getent hosts host.boxlite.internal | awk 'NR==1 {print $1}')" = "${MAC_ADDR%:*}"
export SUNDANCER_HOME=/tmp/identity
cp /opt/test/sundancer /tmp/sundancer
chmod +x /tmp/sundancer
sd() { /tmp/sundancer "$@"; }
wait_for() {
    n=0
    while ! test -s "/exchange/$1"; do
        n=$((n+1))
        test "$n" -lt 300 || { echo "Timeout waiting for $1" >&2; exit 1; }
        sleep 0.1
    done
}
sd node id > /exchange/linux
wait_for invitation
sd fleet join --via "$MAC_ADDR" --no-mdns < /exchange/invitation >/dev/null
echo ready > /exchange/joined
sd node serve --bind 127.0.0.1:0 --no-mdns --slots cpu=1 >/exchange/serving &
server=$!
trap 'kill "$server" 2>/dev/null || true' EXIT
wait_for serving
sd grant add --mission lab --id bench --peer "$(cat /exchange/linux)" --script /opt/test/program.sh \
    --interpreter /bin/sh --pool cpu --arg 1..8 --output report.txt --max-runs 8 --timeout 30 >/dev/null
wait_for granted
sd task --device "$MAC_ID" --via "$MAC_ADDR" --no-mdns programs >/dev/null
sd pool check --file /opt/test/check.json >/exchange/pool.json
sd cluster submit --id cross --file /opt/test/job.json >/exchange/receipt.json
for n in $(seq 1 80); do
    sd cluster inspect cross --mission lab >/exchange/detail.json
    if grep -Eq '"terminal"[[:space:]]*:[[:space:]]*true' /exchange/detail.json; then break; fi
    sleep 0.25
done
for sample in $(seq 0 7); do
    sd cluster fetch cross --mission lab --sample "$sample" --name report.txt >"/exchange/result-$sample.json"
done
'''


def wait_for(node, guest, path):
    deadline = time.monotonic() + 40
    while not (path.is_file() and path.read_text().endswith("\n")):
        if node.poll() is not None or guest.poll() is not None or time.monotonic() > deadline:
            raise RuntimeError(f"Failed waiting for {path.name}")
        time.sleep(0.05)
    return path.read_text().strip()


def check(root, native, linux, image):
    payload = root / "payload"
    payload.mkdir()
    exchange = root / "exchange"
    exchange.mkdir()
    env = dict(HOME=str(root), PATH=os.environ["PATH"], SUNDANCER_HOME=str(root / "mac"))
    shutil.copy2(linux, payload / "sundancer")
    script = payload / "program.sh"
    script.write_text('set -eu\nsleep 0.4\necho "$(uname -s) $1" > "$SUNDANCER_OUTPUT_DIR/report.txt"\n')
    program = dict(mission="lab", grant="bench", digest=hashlib.sha256(script.read_bytes()).hexdigest(),
                   requires=dict(runtime="sh"), expect=["report.txt"])
    batch = dict(program=program, samples=[[str(n)] for n in range(1, 9)], max_parallel=2)
    (payload / "check.json").write_text(json.dumps(dict(program, args=["1"])))
    (payload / "job.json").write_text(json.dumps(batch))

    def sd(*args):
        return subprocess.check_output([native, *args], text=True, timeout=20, env=env).strip()

    mac = sd("node", "id")
    serve = [native, "node", "serve", "--bind", "127.0.0.1:0", "--no-mdns", "--slots", "cpu=1"]
    with subprocess.Popen(serve, env=env, text=True, stdout=subprocess.PIPE) as node:
        try:
            addr = json.loads(node.stdout.readline())["addresses"][0]
            # BoxLite's local host mapping is the guest's only allowed destination.
            host = "192.168.127.254"
            cmd = ["boxlite", "run", "--rm", "--allow-net", host, "--cpus", "2", "--memory", "1024",
                   "-v", f"{payload}:/opt/test:ro", "-v", f"{exchange}:/exchange",
                   "-e", f"MAC_ID={mac}", "-e", f"MAC_ADDR={host}:{addr.rsplit(':', 1)[1]}",
                   image, "/bin/sh", "-ec", GUEST]
            with subprocess.Popen(cmd) as guest:
                try:
                    peer = wait_for(node, guest, exchange / "linux")
                    ticket = sd("fleet", "invite", "--for", peer)
                    pending = exchange / "pending"
                    pending.write_text(ticket + "\n")
                    pending.rename(exchange / "invitation")
                    wait_for(node, guest, exchange / "joined")
                    sd("grant", "add", "--mission", "lab", "--id", "bench", "--peer", peer,
                       "--script", script, "--interpreter", "/bin/sh", "--pool", "cpu", "--arg", "1..8",
                       "--output", "report.txt", "--max-runs", "8", "--timeout", "30")
                    (exchange / "granted").write_text("ok\n")
                    assert guest.wait(timeout=90) == 0
                finally:
                    if guest.poll() is None:
                        guest.terminate()
                        guest.wait(timeout=10)
        finally:
            node.terminate()
            node.wait(timeout=10)

    def read(name):
        return json.loads((exchange / (name + ".json")).read_text())

    pool = read("pool")
    assert pool["summary"]["eligible"] == 2, pool
    assert {d["resources"]["os"] for d in pool["devices"]} == {"linux", "macos"}, pool
    assert read("receipt")["pinned_remote_workers"] == [mac]
    detail = read("detail")
    assert detail["attempts"] == detail["succeeded"] == 8, detail
    counts = {"Linux": 0, "Darwin": 0}
    for index in range(8):
        result = read(f"result-{index}")
        system = "Darwin" if result["device"] == mac else "Linux"
        assert result["verified"] and result["content"] == f"{system} {index + 1}\n"
        counts[system] += 1
    assert min(counts.values()) > 0, counts
    print(f"Linux controller verified 8 outputs in 8 attempts. Execution counts {counts}.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("native", type=Path)
    parser.add_argument("linux", type=Path)
    parser.add_argument("--image", default="docker.io/library/debian:bookworm-slim")
    args = parser.parse_args()
    if not __debug__:
        raise SystemExit("Run with Python assertions enabled")
    with tempfile.TemporaryDirectory(prefix="sd-mixed-") as tmp:
        check(Path(tmp).resolve(), args.native.resolve(strict=True), args.linux.resolve(strict=True), args.image)
