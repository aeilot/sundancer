"""Run a low-load, real-time job across two isolated Compose nodes.

Start defaults to one minute. Pass --seconds 72000 for a 20-hour run.
The optional collect command waits on the worker's own completion lock.
"""
import argparse
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import subprocess
import time

from lab import docker, until

SCRIPT = r"""set -eu
duration=$1
interval=5
if [ "$duration" -ge 3600 ]; then interval=300; fi
start=$(date +%s)
elapsed=0
while true; do
    printf '{"progress":%d.%04d,"elapsed":%d,"total":%d}\n' \
        "$((elapsed/duration))" "$((elapsed*10000/duration%10000))" \
        "$elapsed" "$duration" > "$SUNDANCER_PROGRESS_FILE.tmp"
    mv "$SUNDANCER_PROGRESS_FILE.tmp" "$SUNDANCER_PROGRESS_FILE"
    [ "$elapsed" -lt "$duration" ] || break
    step=$((duration-elapsed))
    [ "$step" -le "$interval" ] || step=$interval
    sleep "$step"
    elapsed=$((elapsed+step))
done
printf '{"start":%s,"finish":%s,"slept":%s,"job":"%s"}\n' \
    "$start" "$(date +%s)" "$elapsed" "$SUNDANCER_JOB_ID" > "$SUNDANCER_OUTPUT_DIR/timing.json"
"""


class Lab:
    def __init__(self, directory, seconds):
        self.root = Path(directory).resolve()
        self.path = self.root / "lab.json"
        binary = self.root / "sundancer"
        if seconds is not None:
            if not 10 <= seconds <= 72000:
                raise SystemExit("Expected 10 to 72000 seconds.")
            target = os.getenv("SUNDANCER_TARGET", "aarch64-unknown-linux-musl")
            source = Path(os.getenv("SUNDANCER_BIN", f"target/{target}/debug/sundancer"))
            if not source.is_file():
                raise SystemExit("Build the Linux binary first with sh dev/m6/demo.sh")
            self.root.mkdir(mode=0o700, parents=True, exist_ok=False)
            # Isolate the running executable from cargo rebuilds.
            strip = shutil.which("aarch64-linux-musl-strip") if target.startswith("aarch64") else None
            if strip:
                subprocess.run([strip, "-o", binary, source], check=True)
            else:
                shutil.copyfile(source, binary)
            binary.chmod(0o755)
            self.state = dict(project="sundancer-endurance-" + secrets.token_hex(6),
                              seconds=seconds, request_audit=True)
            self.save()
        self.state = json.loads(self.path.read_text())
        project = self.state["project"]
        if not re.fullmatch("sundancer-endurance-[0-9a-f]{12}", project):
            raise SystemExit("Not an endurance lab.")
        self.compose = ["compose", "-p", project, "-f", "dev/m2/compose.yaml"]
        self.network = project + "_lab"
        os.environ["SUNDANCER_BIN"] = str(binary)

    def save(self, **updates):
        self.state.update(updates)
        self.path.write_text(json.dumps(self.state, indent=2) + "\n")

    def command(self, node, *args, **kwargs):
        return docker(*self.compose, "exec", "-T", node, "sundancer", *args, **kwargs).stdout.strip()

    def parsed(self, *args):
        return json.loads(self.command(*args))

    def serve(self, node):
        docker(*self.compose, "exec", "-d", node, "sh", "-c",
               "exec sundancer node serve --bind 0.0.0.0:7400 >/tmp/node.log 2>&1")
        until(lambda: docker(*self.compose, "exec", "-T", node, "test", "-s",
                             "/tmp/node/runtime/control.json", check=False).returncode == 0,
              f"{node} startup")

    def start(self):
        docker(*self.compose, "up", "-d", "--wait")
        mac, arch = [self.command(n, "node", "id") for n in ("mac", "arch")]
        self.serve("mac")
        invitation = self.command("mac", "fleet", "invite", "--for", arch)
        self.command("arch", "fleet", "join", stdin=invitation)
        self.serve("arch")
        self.command("mac", "remote", "--to", arch, "ping")
        docker(*self.compose, "exec", "-T", "arch", "sh", "-c", "cat > /tmp/run.sh", stdin=SCRIPT)
        n = self.state["seconds"]
        self.command("arch", "grant", "add", "--peer", mac, "--mission", "soak", "--id", "once",
                     "--script", "/tmp/run.sh", "--interpreter", "/bin/sh", "--arg", str(n),
                     "--max-runs", "1", "--timeout", str(n + 3600), "--ttl", "108000",
                     "--output", "timing.json")
        self.command("mac", "matrix", "run", "--mission", "soak", "--id", "long",
                     "--param", f"seconds={n}", "--target", arch + ":once",
                     "--expect", "timing.json", "--into", "/tmp/results", "--detach")
        jobs = until(lambda: self.parsed("arch", "job", "list", "--json"), "worker admission")
        assert len(jobs) == 1, jobs
        job = jobs[0]
        self.save(arch=arch, job=job["id"], started_ms=job["created_ms"])
        eta = datetime.fromtimestamp(job["created_ms"] / 1000 + n, timezone.utc)
        print(f"{self.state['project']} · {n}s · expected finish around {eta.isoformat()}")
        self.check()

    def connection(self, online):
        container = docker(*self.compose, "ps", "-q", "arch").stdout.strip()
        networks = json.loads(docker("inspect", container).stdout)[0]["NetworkSettings"]["Networks"]
        if online:
            if self.network not in networks:
                docker("network", "connect", "--alias", "arch", self.network, container)
            self.command("mac", "remote", "--to", self.state["arch"], "ping")
            self.command("mac", "matrix", "resume", "long")
        else:
            # Stop the detached controller so the offline interval costs no retries.
            status = self.parsed("mac", "matrix", "status", "long")
            assert status["pending"] == 1
            self.command("mac", "job", "cancel", status["controller"])
            self.command("mac", "job", "wait", status["controller"])
            if self.network in networks:
                docker("network", "disconnect", self.network, container)
        self.save(online=online)
        self.check()

    def check(self):
        jobs = self.parsed("arch", "job", "list", "--json")
        assert len(jobs) == 1 and jobs[0]["id"] == self.state["job"], jobs
        job = self.parsed("arch", "job", "status", self.state["job"], "--json")
        assert job["state"] in ("starting", "running", "succeeded"), job
        status = self.parsed("mac", "matrix", "status", "long")
        assert status["attempts"] == 1, status
        usage = [self.parsed(node, "quota", "show") for node in ("mac", "arch")]
        turns = [u["turns"] for u in usage]
        assert turns == [0, 0], turns
        # Older pinned binaries predate the separate request counter.
        requests = [u.get("requests", {}).get("attempts") for u in usage]
        if self.state.get("request_audit"):
            assert requests == [0, 0], requests
        else:
            assert requests in ([0, 0], [None, None]), requests
        recent, = status["recent"]
        assert recent["device"] == self.state["arch"]
        observed = dict(checked_at=datetime.now(timezone.utc).isoformat(), job=job["id"],
                        state=job["state"], pid=job["pid"], progress=job.get("progress"),
                        controller=status["controller"], remote_progress=recent.get("progress"),
                        online=self.state.get("online", True), cursor=recent.get("cursor"),
                        valid=status["valid"], attempts=status["attempts"], turns=turns, requests=requests)
        print(json.dumps(observed))
        with (self.root / "observations.jsonl").open("a") as log:
            log.write(json.dumps(observed) + "\n")
        return status

    def collect(self):
        """Join a running test, including an intentionally disconnected worker."""
        self.check()
        job = json.loads(self.command("arch", "job", "wait", self.state["job"], "--json",
                                      timeout=self.state["seconds"] + 3900))
        assert job["state"] == "succeeded" and job["exit_code"] == 0, job
        status = self.check()
        if not self.state.get("online", True):
            # Preserve evidence of local completion before network restoration.
            assert status["valid"] == 0 and status["pending"] == 1, status
            self.connection(True)
            status = self.parsed("mac", "matrix", "status", "long")
        if status["valid"] != 1:
            self.command("mac", "job", "wait", status["controller"], timeout=180)
        self.finish()

    def finish(self):
        status = self.check()
        if status["valid"] != 1:
            raise SystemExit("Results still pending. Reconnect the lab if offline, then check again.")
        history = [json.loads(row) for row in (self.root / "observations.jsonl").read_text().splitlines()]
        assert len({row["job"] for row in history}) == 1
        assert len({row["pid"] for row in history if row["pid"]}) == 1
        assert all(row["attempts"] == 1 and row["turns"] == [0, 0] for row in history)
        if self.state.get("request_audit"):
            assert all(row["requests"] == [0, 0] for row in history)
        else:
            assert all(row.get("requests") in (None, [None, None], [0, 0]) for row in history)
        progress = [row["progress"]["elapsed"] for row in history if row.get("progress")]
        assert progress == sorted(progress) and progress[-1] == self.state["seconds"]
        cursors = [row["cursor"] for row in history if row.get("cursor")]
        assert cursors == sorted(cursors)
        assert history[-1]["state"] == "succeeded" and history[-1]["progress"]["progress"] == 1
        report = self.parsed("mac", "matrix", "report", "long")
        assert report["verified"] == 1 and report["missing"] == 0
        sample, = report["samples"]
        assert sample["receipt"]["device"] == self.state["arch"]
        timing = json.loads(docker(*self.compose, "exec", "-T", "mac", "cat",
                                   f"/tmp/results/{sample['task']}/timing.json").stdout)
        assert timing["job"] == self.state["job"] and timing["slept"] == self.state["seconds"]
        assert timing["finish"] - timing["start"] >= timing["slept"] - 1, timing
        (self.root / "timing.json").write_text(json.dumps(timing, indent=2) + "\n")
        (self.root / "report.json").write_text(json.dumps(report, indent=2) + "\n")
        self.down()
        summary = dict(job=timing["job"], elapsed=timing["finish"] - timing["start"],
                       verified=report["verified"], attempts=status["attempts"],
                       turns=history[-1]["turns"], requests=history[-1].get("requests"),
                       finished_offline=any(row.get("online") is False and row["state"] == "succeeded"
                                            for row in history))
        (self.root / "passed.json").write_text(json.dumps(summary, indent=2) + "\n")
        evidence = "zero agent requests" if self.state.get("request_audit") else "zero usage records"
        print(f"PASS  One job, one verified result, {evidence}. Lab removed.")

    def down(self):
        docker(*self.compose, "down", "--timeout", "1")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run with assertions enabled")
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("action", choices=["start", "check", "offline", "online", "collect", "finish", "down"])
    p.add_argument("--dir", required=True, help="Dedicated output directory, new on start")
    p.add_argument("--seconds", type=int, default=60,
                   help="Duration for start in seconds (10..72000, default 60). Use 72000 for 20 hours.")
    args = p.parse_args()
    lab = Lab(args.dir, args.seconds if args.action == "start" else None)
    if args.action == "start":
        try:
            lab.start()
        except BaseException:
            lab.down()
            raise
    elif args.action in ("offline", "online"):
        lab.connection(args.action == "online")
    else:
        getattr(lab, args.action)()
