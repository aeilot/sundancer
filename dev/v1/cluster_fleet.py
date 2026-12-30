"""Run the 2.0 physical acceptance lab using two hosts and current Personal trust.

The coordinator must be macOS arm64 and its paired test peer Linux x86-64.
The only call in the current workspace that launches work is one time-limited
Personal task. Temporary homes, programs and processes are separate on both
hosts. Run from a checkout with the release kits and openssl installed.
"""
import argparse
import contextlib
from collections import Counter
import hashlib
import ipaddress
import json
from pathlib import Path
import re
import secrets
import socket
import ssl
import subprocess
import sys
import tarfile
import tempfile
import time

import cluster_fleet_peer as fixture
from cluster_fleet_peer import ARCH, MAC, MISSION, OUT, ROLES, VOTERS, WORKERS, Host, recv, require, send

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "examples"))
from agent import client

JOBS = {"main": [("one", 1, 334), ("two", 335, 333), ("three", 668, 333)],
        "lan": [("lan", 1001, 48)], "quorum": [("quorum", 1049, 24)], "host": [("host", 1073, 48)]}
CLOCK = time.monotonic


def until(label, check, timeout=60, pause=0.15):
    end = CLOCK() + timeout
    while CLOCK() < end:
        result = check()
        if result:
            return result
        time.sleep(pause)
    raise TimeoutError(label)


def binary(kit, platform):
    base = f"sundancer-2.0.0-{platform}"
    path = kit / (base + ".tar.gz")
    hashes = [line.split()[0] for line in (kit / "SHA256SUMS").read_text().splitlines()
              if line.split()[1:] == [path.name]]
    require(hashes == [hashlib.sha256(path.read_bytes()).hexdigest()], f"bad archive {platform}")
    with tarfile.open(path, "r:gz") as t:
        item = t.getmember(base + "/sundancer")
        require(item.isfile() and 0 < item.size < 128 * 1024 * 1024, "invalid test executable")
        return t.extractfile(item).read(), hashes[0]


def control(exe, *args, data=None):
    p = subprocess.run([exe, *args], input=data, text=True, capture_output=True, timeout=45)
    require(p.returncode == 0, f"Personal command failed: {p.stderr[:250]}")
    return json.loads(p.stdout)


def connect_peer(local, raw_address, device, task, epoch, linux, root, stack):
    """Use the existing trusted channel to deliver the pinned test script.

    One short-lived TLS connection carries the verified test executable, fresh
    invitations, test gates and observations. No generic shell is exposed. All
    scheduling, monitoring of attempts, elections and fetches use the real CLI.
    """
    key, cert = root / "server.key", root / "server.crt"
    subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-noenc", "-days", "1",
                    "-keyout", key, "-out", cert, "-subj", "/CN=sd-lab.invalid",
                    "-addext", "subjectAltName=DNS:sd-lab.invalid",
                    "-addext", "basicConstraints=critical,CA:TRUE",
                    "-addext", "keyUsage=critical,digitalSignature,keyEncipherment,keyCertSign"],
                   stderr=subprocess.PIPE, check=True, timeout=20)
    tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    tls.load_cert_chain(cert, key)
    token = secrets.token_hex(32)
    digest = hashlib.sha256(linux).hexdigest()
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as listener:
        listener.bind((local.addr, 0))
        listener.listen(1)
        listener.settimeout(35)
        config = (local.addr, listener.getsockname()[1], cert.read_text(), token, digest, len(linux),
                  local.sustained)
        source = Path(fixture.__file__).read_text()
        script = "exec python3 -I -u - <<'SD_LAB'\n" + source + "\npeer(*" + repr(config) + ")\nSD_LAB\n"
        require(len(script.encode()) < 32 * 1024, "test peer exceeds the command limit")
        print(f"Starting isolated peer using existing trust, task {task}", flush=True)
        status = control(local.binary, "personal", "run", "--device", device, "--epoch", epoch,
                         "--id", task, "--timeout", "1920", data=script)
        require(status["device"] == device and status["state"] in ("running", "starting", "accepted", "queued"),
                f"personal peer state {status['state']}")
        raw, (ip, _) = listener.accept()
        stack.callback(raw.close)
        require(ip == raw_address, "connection did not originate on the selected peer")
        raw.settimeout(60)
        session = stack.enter_context(tls.wrap_socket(raw, server_side=True))
    stream = stack.enter_context(session.makefile("rwb"))
    require(secrets.compare_digest(recv(stream), token), "unexpected peer")
    stream.write(linux)
    stream.flush()
    hello = recv(stream)
    require(hello["digest"] == digest and set(hello["ids"]) == set(ARCH), "incorrect remote lab")
    return stream, hello["ids"]


class Lab:
    def __init__(self, local, stream, remote_ids, output, collector):
        self.local = local
        self.collector = collector
        self.stream = stream
        self.ids = {**local.ids, **remote_ids}
        self.names = {ident: name for name, ident in self.ids.items()}
        self.output = output
        self.completed = set()
        self.start = CLOCK()

    def record(self, event, **fields):
        row = dict(elapsed_s=round(CLOCK() - self.start, 3), event=event, **fields)
        line = json.dumps(row, separators=(",", ":"))
        with (self.output / "observations.jsonl").open("a") as f:
            print(line, file=f)
        print(line, flush=True)

    def save(self, name, rows):
        (self.output / name).write_text(json.dumps(rows, indent=2, sort_keys=True) + "\n")

    def remote(self, op, role=None, **params):
        send(self.stream, dict(op=op, role=role, **params))
        reply = recv(self.stream)
        require("ok" in reply, f"peer {op} {role}: {reply.get('error')}")
        return reply["ok"]

    def act(self, op, role, **params):
        fn = self.remote if role in ARCH else self.local.action
        return fn(op, role, **params)

    def setup(self):
        local = self.local
        addresses = {"a": local.start("a")}
        for role in ROLES[1:]:
            ticket = local.run("a", "fleet", "invite", "--for", self.ids[role])
            addresses[role] = self.act("join", role, address=addresses["a"], ticket=ticket)
        self.record("paired", nodes=len(addresses))
        for fn in (local.action, self.remote):
            require(fn("configure", ids=self.ids, routes=addresses) == local.digest, "script mismatch")
        self.pool()
        args = ["mission", "create", "--id", MISSION]
        for role in VOTERS[1:]:
            args.extend(["--member", self.ids[role], "--route", self.ids[role] + "=" + addresses[role]])
        local.query("a", *args)
        self.elect("a")
        self.record("ready", voters=list(VOTERS), local=list(MAC), peer=list(ARCH),
                    program=local.digest, sample_ms=local.sample_ms)

    def pool(self, occupied=False):
        check = dict(mission=MISSION, grant="bench", digest=self.local.digest, args=["1"], expect=[OUT],
                     requires={"runtime": "sh"})
        started = CLOCK()
        view = json.loads(self.local.run("a", "pool", "check", "--file", "-", data=json.dumps(check)))
        elapsed = round(CLOCK() - started, 3)
        devices = {self.names[d["device"]]: d for d in view["devices"]}
        eligible = {r for r, d in devices.items() if (d.get("candidate") or {}).get("eligible")}
        self.save(occupied + "-busy-pool.json" if occupied else "pool.json", view)
        self.record("pool", online=view["summary"]["online"], eligible=sorted(eligible),
                    busy=bool(occupied), probe_s=elapsed)
        require(view["summary"]["online"] == len(ROLES) and eligible == set(WORKERS), "pool mismatch")
        for role in eligible:
            row = devices[role]
            os_name = "linux" if role in ARCH else "macos"
            require(row["resources"]["os"] == os_name and row["cluster_protocol"] == 1, "platform mismatch")
            require(row["candidate"]["free"] == int(not occupied), f"slot mismatch for {role}")
            slots = row["resources"]["slots"]["cpu"]
            require(slots["limit"] == 1 and slots["launched"] == int(bool(occupied)) and slots["queued"] == 0,
                    f"unexpected worker usage on {role}")
        if not occupied:
            fields = ("os", "arch", "parallelism", "memory_mib", "load_1m")
            self.record("resources", hosts={
                host: {key: devices[host + "0"]["resources"].get(key) for key in fields}
                for host in ("mac", "arch")})

    def consensus(self, roles):
        states = [self.act("status", role) for role in roles]
        leaders = {s["leader"] for s in states}
        if len(leaders) != 1 or len({s["term"] for s in states}) != 1:
            return None
        state = states[0]
        leader = self.names.get(state["leader"])
        if leader not in roles or any(set(s["voters"]) != {self.ids[v] for v in VOTERS} for s in states):
            return None
        return leader, state["term"]

    def elect(self, role):
        # Only position the initial leader. No handoff during the measured fault.
        previous, _ = until("elect initial leader", lambda: self.consensus(VOTERS))
        if previous != role:
            self.act("handoff", previous, target=role)
        until("prepare requested leader", lambda: (self.consensus(VOTERS) or (None,))[0] == role)

    def starts(self, wave):
        logs = {**self.local.action("events"), **self.remote("events")}
        expected = self.expected(wave)
        result = {}
        for role, entries in logs.items():
            for value in entries:
                if value in expected:
                    require(value not in result, f"duplicate start {value}")
                    result[value] = role
        return result

    @staticmethod
    def expected(wave):
        return {start + i: (key, i) for key, start, n in JOBS[wave] for i in range(n)}

    def submit(self, wave):
        for job, start, size in JOBS[wave]:
            spec = {"program": dict(mission=MISSION, grant="bench", digest=self.local.digest,
                                    expect=[OUT], requires={"runtime": "sh"}),
                    "samples": [[str(i)] for i in range(start, start + size)],
                    "readers": [self.ids["b"], self.ids["c"]],
                    "max_parallel": 3 if wave == "main" else 8,
                    "max_attempts": 1}
            # No device list or route is included in the job. Close every MCP
            # subprocess before the gate can open.
            with client(self.local.binary, self.local.env("a")) as call:
                receipt = call("submit_cluster_job", id=job, spec=spec)
            require(receipt["fresh"] and receipt["replicated"] and receipt["total"] == size,
                    f"unexpected submission receipt for {job}")
            pinned = {self.names[d] for d in receipt["pinned_remote_workers"]}
            require(pinned == set(WORKERS), f"inputs missing on {set(WORKERS) - pinned}")
            self.record("client_closed", wave=wave, job=job, pinned=len(pinned), size=size)

    def totals(self, wave, voter):
        target = {job for job, _, _ in JOBS[wave]}
        page = self.act("list", voter)
        jobs = {j["id"]: j for j in page["jobs"] if j["id"] in target}
        require(set(jobs) == target, f"{voter} missing jobs: {target - set(jobs)}")
        for key, job in jobs.items():
            require(not (job["failed"] or job["needs_review"] or job["cancelled"]),
                    f"sample not successful on {voter}: {job}")
            active = job["assigned"] + job["accepted"] + job["running"]
            require(active <= job["max_parallel"] == (3 if wave == "main" else 8) and
                    job["max_attempts"] == 1 and job["attempts"] == job["succeeded"] + active,
                    f"unexpected concurrency or attempt count on {voter}: {job}")
            require(job["attempts"] <= job["total"], f"unexpected retry on {key}")
        return jobs, page["scheduler"]

    def progress(self, wave, voter, goal, started, timeout=900):
        last = -1
        deadline = CLOCK() + timeout
        while CLOCK() < deadline:
            jobs, scheduler = self.totals(wave, voter)
            ok = sum(j["succeeded"] for j in jobs.values())
            if ok >= goal or last < 0 or ok - last >= min(100, goal // 3):
                self.record("progress", wave=wave, voter=voter, done=ok,
                            per_job={k: j["succeeded"] for k, j in jobs.items()},
                            waiting={k: j["waiting"] for k, j in jobs.items() if j["waiting"]},
                            since_submit_s=round(CLOCK() - started, 3))
                last = ok
            if ok >= goal:
                return jobs
            time.sleep(0.55 if goal > 100 else 0.2)
        raise TimeoutError(f"{wave}: {jobs}, {scheduler}")

    def stop(self, role):
        require(self.act("crash", role) == -9, f"{role} not killed")
        self.record("exited", node=role, signal=9)

    def live(self, absent):
        present = set(self.local.action("live") + self.remote("live"))
        require(present == set(ROLES) - set(absent), f"unexpected live nodes: {present}")

    def wait_for_successor(self, wave, survivors, t0, first, term):
        leader_at = launch_at = None
        cut = CLOCK() + 65
        while CLOCK() < cut:
            state = self.consensus(survivors)
            if leader_at is None and state and (state[1] > term or wave == "quorum" and state[1] == term):
                leader_at = CLOCK()
                self.record("elected" if state[1] > term else "term_retained",
                            wave=wave, term=state[1], leader=state[0],
                            survivors=survivors, after_s=round(leader_at - t0, 3))
            current = self.starts(wave)
            if launch_at is None and set(current) - set(first):
                launch_at = CLOCK()
                self.record("new_start", wave=wave, starts=len(current),
                            after_s=round(launch_at - t0, 3))
            if leader_at and launch_at:
                return
            time.sleep(0.1)
        raise TimeoutError(f"{wave}: no successor or post-election launch")

    def isolate(self, wave, first, term):
        old = "b" if wave == "lan" else "a"
        absent = ["b", "c"] if wave == "quorum" else [old]
        if wave == "host":
            absent.extend(WORKERS[:4])
        t0 = CLOCK()
        if self.local.partition:
            # Only the old voter blocks RPCs with the two other voters. All
            # nodes remain alive, including the old leader's worker links.
            pending = self.local.partition.with_suffix(".tmp")
            pending.write_text(self.ids["b"] + "\n" + self.ids["c"] + "\n")
            pending.replace(self.local.partition)
            self.live([])
            self.record("partitioned", wave=wave, isolated="a", blocked=["b", "c"])
        else:
            for role in absent:
                self.stop(role)
            self.live(absent)
        self.local.action("release", wave=wave)
        self.remote("release", wave=wave)
        self.record("gate_open", wave=wave, offline=[] if self.local.partition else absent,
                    after_s=round(CLOCK() - t0, 3))
        if wave == "quorum":
            # Only A remains. Even after all current scripts exit, it cannot
            # commit more assignments or release their in-flight credits.
            time.sleep(7)
            require(self.starts(wave) == first, "new assignment without a majority")
            jobs, scheduler = self.totals(wave, "a")
            require(jobs["quorum"]["attempts"] == 8, "assignment committed in minority")
            events = {**self.local.events(), **self.remote("events")}
            require(all(-v in events[r] for v, r in first.items()), "original scripts still running")
            self.record("minority_paused", attempts=8, worker_exits=8, scheduler=scheduler,
                        after_s=round(CLOCK() - t0, 3))
            self.act("restart", "b")
            absent.remove("b")
            self.live(absent)
            t0 = CLOCK()
            self.record("restored_quorum", wave=wave)
        survivors = [v for v in VOTERS if v not in absent]
        # A majority restored before a new election may keep the previous term.
        self.wait_for_successor(wave, survivors, t0, first, term)
        return absent, survivors

    def heal_while_busy(self, started):
        live = self.progress("main", "b", 100, started)
        stale, scheduler = self.totals("main", "a")
        self.live([])
        require(sum(j["attempts"] for j in stale.values()) == 8 and
                all(j["succeeded"] == 0 for j in stale.values()), "isolated voter committed progress")
        require(scheduler["state"] in ("electing", "quorum_unconfirmed"), "old voter claims quorum")
        completed = sum(j["succeeded"] for j in live.values())
        queued = sum(j["queued"] for j in live.values())
        require(queued > 0, "queue drained before healing")
        self.record("isolated_voter", stale_attempts=8, state=scheduler["state"],
                    majority_done=completed, majority_queued=queued)
        t0 = CLOCK()
        self.local.partition.unlink()
        next_report = t0 + 3

        def caught_up():
            nonlocal next_report
            agreed = self.consensus(VOTERS)
            jobs, state = self.totals("main", "a")
            done = sum(j["succeeded"] for j in jobs.values())
            if agreed and done >= completed:
                return jobs
            if CLOCK() >= next_report:
                self.record("recovering", voter="a", term=state["term"],
                            leader=self.names.get(state["leader"]), applied=state["applied"],
                            done=done, target=completed)
                next_report = CLOCK() + 3

        caught = until("former leader rejoins during active dispatch", caught_up)
        remaining = sum(j["queued"] for j in caught.values())
        require(remaining > 0, "former leader caught up only after all assignments")
        self.record("healed_while_busy", queued=remaining, after_s=round(CLOCK() - t0, 3))

    def exercise(self, wave):
        old = "b" if wave == "lan" else "a"
        self.elect(old)
        expected = self.expected(wave)
        t0 = CLOCK()
        self.submit(wave)
        until("eight blocked scripts", lambda: len(self.starts(wave)) >= 8)
        first = self.starts(wave)
        require(len(first) == 8 and set(first.values()) == set(WORKERS), "not all slots occupied")
        self.pool(occupied=wave)
        status = self.consensus(VOTERS)
        require(status and status[0] == old, f"leader changed before injection: {status}")
        for v in VOTERS:
            counts, _ = self.totals(wave, v)
            require(sum(j["attempts"] for j in counts.values()) == 8 and
                    all(j["succeeded"] == 0 and j["queued"] > 0 for j in counts.values()),
                    "not exactly eight attempts plus waiting work at the barrier")
        self.record("barrier", wave=wave, leader=old, term=status[1], starts=first,
                    queued=len(expected) - len(first), client_processes=0)
        absent, survivors = self.isolate(wave, first, status[1])
        reader = "b" if "b" in survivors else "a"
        if self.local.partition:
            self.heal_while_busy(t0)
            absent = []
        if wave == "host":
            # All test endpoints on the Mac, including four workers, are down.
            jobs = self.progress(wave, reader, len(expected) - 4, t0)
            self.live(absent)
            require(jobs["host"]["succeeded"] == len(expected) - 4, "missing offline attempts")
            starts = self.starts(wave)
            require(len(starts) == len(expected) and
                    all(starts[v] in ARCH for v in set(starts) - set(first)), "unexpected remote launch")
            self.record("mac_endpoints_offline", wave=wave, pending=4,
                        waiting=jobs["host"]["waiting"], new_starts=len(starts) - len(first))
            for role in WORKERS[:4]:
                self.act("restart", role)
                absent.remove(role)
        self.progress(wave, reader, len(expected), t0)
        self.live(absent)
        self.read_examples(wave, reader, first)
        if wave == "main":
            sizes = {v: self.act("snapshot", v) for v in survivors}
            require(max(sizes.values()) > 96 * 1024, "no chunked snapshot")
            self.record("majority_snapshot", wave=wave, bytes=sizes)
        self.record("finished_after_heal" if self.local.partition else "finished_offline",
                    wave=wave, still_offline=absent, successes=len(expected))
        for role in absent:
            self.act("restart", role)
        self.live([])
        until("membership after restart", lambda: self.consensus(VOTERS))
        until("all replicas agree", lambda: self.synchronized(wave), timeout=120)
        self.record("converged" if self.local.partition else "rejoined",
                    wave=wave, replicas=3, seconds=round(CLOCK() - t0, 3))
        self.verify(wave, t0)

    def check_result(self, value, number, role):
        system = "Linux" if role in ARCH else "Darwin"
        expected = f"{role} {system} {number} {number * number}\n"
        require(value["verified"] and value["device"] == self.ids[role] and
                value["content"] == expected and value["size"] == len(expected) and
                value["digest"] == hashlib.sha256(expected.encode()).hexdigest(),
                f"wrong device or content for sample {number}")

    def read_examples(self, wave, reader, first):
        sample_ids = []
        for side in (MAC, ARCH):
            n = next(n for n, role in first.items() if role in side)
            key, i = self.expected(wave)[n]
            result = self.act("fetch", reader, job=key, index=i)
            self.check_result(result, n, first[n])
            sample_ids.append(n)
        self.record("verified_after_heal" if self.local.partition else "verified_before_rejoin",
                    wave=wave, reader=reader, examples=sample_ids)

    def synchronized(self, wave):
        versions = []
        for role in VOTERS:
            page = self.act("list", role)
            jobs = {j["id"]: j for j in page["jobs"]}
            for key, _, n in JOBS[wave]:
                if key not in jobs or jobs[key]["succeeded"] != n:
                    return False
            versions.append(jobs)
        return versions[0] == versions[1] == versions[2]

    def pages(self, voter, key, size):
        rows = []
        while len(rows) < size:
            reply = self.act("page", voter, job=key, index=len(rows))
            require(reply["state"] == "succeeded" and reply["total"] == reply["attempts"] == size,
                    "incorrect job totals")
            require(reply["samples"], "missing page")
            rows.extend(reply["samples"])
            require(reply["next_offset"] == (len(rows) if len(rows) < size else None), "invalid cursor")
        require([r["index"] for r in rows] == list(range(size)), "wrong sample order")
        return rows

    def read_original(self, read, wave, job, index, role, attempt):
        # Treat transport trouble and failed verification differently. A read
        # can retry the exact receipt. No recovery here may resubmit the job.
        for retry, delay in enumerate((0, 0.75, 2.0)):
            if delay:
                time.sleep(delay)
            started = CLOCK()
            try:
                result = read("read_cluster_result", mission=MISSION, id=job, sample=index, name=OUT)
            except RuntimeError as error:
                transient = ("device unreachable" in str(error) or
                             "collection pending, source disconnected" in str(error))
                self.record("read_error", wave=wave, job=job, index=index, source=role,
                            attempt=attempt, retry=retry, transient=transient,
                            elapsed_read_s=round(CLOCK() - started, 3), error=str(error)[:220])
                if not transient or retry == 2:
                    raise
                continue
            require(result["attempt"] == attempt, "attempt changed while collecting")
            if retry:
                self.record("read_recovered", wave=wave, job=job, index=index,
                            source=role, attempt=attempt, retries=retry)
            return result

    def verify(self, wave, started):
        expected = self.expected(wave)
        starts = self.starts(wave)
        logs = {**self.local.events(), **self.remote("events")}
        self.save(wave + "-events.json", logs)
        require(set(starts) == set(expected), "incomplete start log")
        self.completed.update(expected)
        recorded = [n for entries in logs.values() for n in entries if n > 0]
        require(len(recorded) == len(self.completed) and set(recorded) == self.completed,
                "duplicate or unexpected launch across waves")
        for role, entries in logs.items():
            require(len(entries) % 2 == 0 and
                    all(a > 0 and a == -b for a, b in zip(entries[::2], entries[1::2])),
                    f"{role} overlapping launches, duplicate exit, or absent exit")
        verified = {}
        attempts = set()
        previous, switches = None, 0
        verifying = CLOCK()
        with client(self.collector, self.local.env("a"), read_only=True) as read:
            for key, start, size in JOBS[wave]:
                rows = self.pages("a", key, size)
                for voter in ("b", "c"):
                    require(self.pages(voter, key, size) == rows, f"receipt mismatch on {voter}")
                for i, row in enumerate(rows):
                    n = start + i
                    require(row["state"] == "succeeded" and len(row["attempts"]) == 1, "unexpected retry")
                    attempt, = row["attempts"]
                    role = starts[n]
                    require(attempt["device"] == self.ids[role] and attempt["outcome"]["exit_code"] == 0,
                            "bad execution evidence")
                    receipt, = attempt["outcome"]["artifacts"]
                    switches += int(previous is not None and previous != role)
                    previous = role
                    result = self.read_original(read, wave, key, i, role, attempt["attempt"])
                    self.check_result(result, n, role)
                    require(attempt["attempt"] not in attempts and result["attempt"] == attempt["attempt"]
                            and receipt["name"] == OUT and receipt["digest"] == result["digest"]
                            and receipt["size"] == result["size"], "duplicate attempt or incorrect receipt")
                    attempts.add(result["attempt"])
                    verified[n] = dict(job=key, index=i, node=role, attempt=result["attempt"],
                                       sha256=result["digest"], bytes=result["size"])
                    if len(verified) % 100 == 0:
                        self.save(wave + "-results.json", verified)
                        self.record("downloaded", wave=wave, count=len(verified), switches=switches)
                        self.live([])
                self.record("read_only_verification", job=key, results=size)
        self.save(wave + "-results.json", verified)
        self.live([])
        require({**self.local.events(), **self.remote("events")} == logs, "new launch during verification")
        self.record("verified", wave=wave, starts=len(starts), unique_attempts=len(attempts),
                    verification_s=round(CLOCK() - verifying, 3),
                    results=len(verified), switches=switches, by_worker=dict(Counter(starts.values())),
                    by_job={key: dict(Counter(starts[v] for v, pair in expected.items() if pair[0] == key))
                            for key, _, _ in JOBS[wave]}, seconds=round(CLOCK() - started, 3))


def run(args):
    require(not args.partition or args.scenario == "main", "--partition requires --scenario main")
    peer_ip = str(ipaddress.IPv4Address(args.peer_ip))
    require(ipaddress.ip_address(peer_ip).is_private and not ipaddress.ip_address(peer_ip).is_loopback,
            "select a LAN peer")
    require(re.fullmatch("[a-f0-9]{64}", args.device), "supply the paired peer's full device ID")
    require(not args.out.exists(), "select a fresh evidence directory")
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as route:
        route.connect((peer_ip, 9))
        local_ip = route.getsockname()[0]
    require(local_ip != peer_ip and ipaddress.ip_address(local_ip).is_private, "not a two-host private route")
    mac, mac_sum = binary(args.kit, "macos-arm64")
    linux, linux_sum = binary(args.kit, "linux-x86_64")
    args.out.mkdir(parents=True, mode=0o700)
    task = "cluster-accept-" + secrets.token_hex(6)
    with tempfile.TemporaryDirectory(prefix="sd2-mac-") as tmp:
        root = Path(tmp).resolve()
        exe = root / "sundancer"
        exe.write_bytes(mac)
        exe.chmod(0o700)
        collector = exe
        if args.collector:
            collector = root / "collector"
            collector.write_bytes(args.collector.read_bytes())
            collector.chmod(0o700)
            version = subprocess.check_output([collector, "--version"], text=True, timeout=10,
                                              env={"HOME": tmp, "PATH": "/usr/bin:/bin"})
            require(version.strip() == "sundancer 2.0.0", "wrong MCP collector version")
        caps = control(exe, "task", "--device", args.device, "programs")["capabilities"]
        require(caps["endpoint"] == args.device and caps["os"] == "linux" and caps["arch"] == "x86_64",
                "expected the selected Linux x86-64 worker")
        require(caps.get("personal"), "the selected host has not authorized this controller")
        require(caps["resources"]["running"] == caps["resources"]["queued"] == 0,
                "selected peer has running work")

        def stopped():
            receipt = control(exe, "task", "--device", args.device, "status", "--mission", "personal", task)
            if receipt["terminal"]:
                require(receipt["state"] == "succeeded" and receipt["exit_code"] == 0, "peer failed")
                return True

        host = Host(root, exe, local_ip, MAC, args.sustained, args.partition)
        with contextlib.closing(host) as local, contextlib.ExitStack() as stack:
            stream, ids = connect_peer(local, peer_ip, args.device, task, caps["personal"], linux, root, stack)
            lab = Lab(local, stream, ids, args.out, collector)
            lab.record("archives", macos_arm64=mac_sum, linux_x86_64=linux_sum, task=task,
                       collector_sha256=hashlib.sha256(collector.read_bytes()).hexdigest(),
                       custom_collector=bool(args.collector))
            try:
                lab.setup()
                for wave in JOBS if args.scenario == "all" else [args.scenario]:
                    if wave != "setup":
                        lab.exercise(wave)
            except Exception as error:
                lab.record("incomplete", scenario=args.scenario, error=type(error).__name__)
                raise
            finally:
                send(stream, {"op": "close"})
                require(recv(stream) == {"closed": True}, "cleanup not confirmed")
                until("peer receipt", stopped)
                lab.record("peer_stopped", exit_code=0)
    lab.record("complete", scenario=args.scenario, cleanup=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--kit", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--device", required=True, help="Full trusted Linux x86-64 device ID")
    parser.add_argument("--peer-ip", required=True, help="That device's LAN IPv4 address")
    parser.add_argument("--scenario", choices=["setup", *JOBS, "all"], default="all")
    parser.add_argument("--sustained", action="store_true", help="Hold each slot for 1.5 s instead of 50 ms")
    parser.add_argument("--partition", action="store_true",
                        help="With --scenario main, interrupt voter RPCs and heal mid-job instead of killing A")
    parser.add_argument("--collector", type=Path,
                        help="Use a separate local 2.0 CLI only for bulk read-only MCP verification")
    if not __debug__:
        raise SystemExit("Use Python assertions")
    run(parser.parse_args())
