"""Fixed two-host lab operations, also run under existing Personal trust on the peer.

Only test nodes launched by this process can be stopped. The peer connects back
to one pinned coordinator. Pairing, Raft, scheduling and results use Sundancer.
There is no generic remote command or file operation.
"""
import contextlib
import hashlib
import ipaddress
import json
from pathlib import Path
import re
import selectors
import socket
import sqlite3
import ssl
import subprocess
import tempfile
import time

VOTERS = ("a", "b", "c")
WORKERS = tuple(f"{side}{i}" for side in ("mac", "arch") for i in range(4))
ROLES = VOTERS + WORKERS
ARCH = ("b", "c", *WORKERS[4:])
MAC = ("a", *WORKERS[:4])
MISSION = "lab"
OUT = "report.txt"
# The same script on both platforms. Keep the independent launch log and
# one-slot guard in the disposable test directory, outside the output folder.
SCRIPT = r"""set -eu
base=${SUNDANCER_OUTPUT_DIR%%/sdworker-*}
role=${SUNDANCER_OUTPUT_DIR#*/sdworker-}
role=${role%%/*}
case "$role" in mac[0-3]|arch[0-3]) ;; *) exit 122 ;; esac
[ -f "$base/active" ] || exit 123
log="$base/$role.log"
slot="$base/$role.slot"
if ! mkdir "$slot"; then
    printf '!%s\n' "$1" >> "$log"
    exit 124
fi
trap 'rmdir "$slot"' EXIT
printf '+%s\n' "$1" >> "$log"
if [ "$1" -le 1000 ]; then wave=main
elif [ "$1" -le 1048 ]; then wave=lan
elif [ "$1" -le 1072 ]; then wave=quorum
else wave=host
fi
while [ ! -f "$base/go-$wave" ]; do
    [ -f "$base/active" ] || exit 125
    sleep 0.05
done
sleep SAMPLE_SECONDS
printf '%s %s %s %s\n' "$role" "$(uname -s)" "$1" "$(($1 * $1))" > "$SUNDANCER_OUTPUT_DIR/report.txt"
printf '%s\n' "-$1" >> "$log"
"""


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def send(stream, value):
    stream.write(json.dumps(value, separators=(",", ":")).encode() + b"\n")
    stream.flush()


def recv(stream):
    line = stream.readline(1024 * 1024)
    require(line and line.endswith(b"\n"), "lab link closed or response too large")
    return json.loads(line)


class Host:
    def __init__(self, root, binary, addr, roles, sustained, partition=False):
        self.root = root
        self.binary = binary
        self.addr = str(ipaddress.IPv4Address(addr))
        self.roles = roles
        self.live = {}
        self.net = {}
        self.partition = root / "partition" if partition else None
        self.program = root / "measure.sh"
        self.sustained = sustained
        self.sample_ms = 1500 if sustained else 50
        script = SCRIPT.replace("SAMPLE_SECONDS", str(self.sample_ms / 1000))
        self.program.write_text(script, encoding="ascii")
        self.digest = hashlib.sha256(script.encode()).hexdigest()
        (root / "active").touch()
        self.homes = {r: root / (("voter-" if r in VOTERS else "sdworker-") + r) for r in roles}
        self.base = {"HOME": str(root), "PATH": "/usr/bin:/bin:/usr/sbin:/sbin"}
        self.ids = {r: self.run(r, "node", "id") for r in roles}
        require(self.run(roles[0], "--version") == "sundancer 2.0.0", "wrong executable version")

    def env(self, role):
        return dict(self.base, SUNDANCER_HOME=str(self.homes[role]))

    def run(self, role, *args, data=None):
        result = subprocess.run([self.binary, *args], env=self.env(role), cwd=self.root,
                                text=True, capture_output=True, input=data, timeout=45)
        if result.returncode:
            raise RuntimeError(f"{role} {' '.join(map(str, args[:2]))}: {result.stderr[:480]}")
        return result.stdout.strip()

    def query(self, role, *args):
        return json.loads(self.run(role, *args))

    def start(self, role):
        require(role not in self.live, f"{role} already running")
        address = self.net.get(role, self.addr + ":0")
        args = [self.binary, "node", "serve", "--no-mdns", "--bind", address, "--slots", "cpu=1"]
        env = self.env(role)
        if role == "a" and self.partition:
            env["SUNDANCER_TEST_PARTITION"] = str(self.partition)
        with (self.root / (role + ".err")).open("ab") as err:
            node = subprocess.Popen(args, env=env, cwd=self.root, stdin=subprocess.DEVNULL,
                                    stdout=subprocess.PIPE, stderr=err, text=True)
        self.live[role] = node
        with selectors.DefaultSelector() as wait:
            wait.register(node.stdout, selectors.EVENT_READ)
            require(wait.select(15), f"{role} never became ready")
        line = node.stdout.readline()
        if not line:
            tail = (self.root / (role + ".err")).read_text(errors="replace")[-400:]
            raise RuntimeError(f"{role} did not start: {tail}")
        ready = json.loads(line)
        require(ready["endpoint"] == self.ids[role], f"{role} identity changed")
        route = next(a for a in ready["addresses"] if a.startswith(self.addr + ":"))
        require(role not in self.net or route == address, f"{role} port changed")
        self.net[role] = route
        return route

    def stop(self, role, abrupt=False):
        node = self.live[role]
        if abrupt:
            require(node.poll() is None, f"{role} already exited")
            node.kill()
        else:
            node.terminate()
        try:
            rc = node.wait(8)
        except subprocess.TimeoutExpired:
            node.kill()
            rc = node.wait(8)
        node.stdout.close()
        del self.live[role]
        return rc

    def close(self):
        (self.root / "active").unlink(missing_ok=True)
        for role in list(self.live):
            self.stop(role)

    def connect(self, role, target):
        response = self.query(role, "task", "--device", self.ids[target], "--via", self.net[target],
                              "--no-mdns", "programs")
        cap = response["capabilities"]
        require(cap["endpoint"] == self.ids[target] and cap["cluster_protocol"] == 1,
                f"{role} connected to an unexpected worker")

    def configure(self, ids, routes):
        require(set(ids) == set(routes) == set(ROLES), "incomplete roster")
        require(len(set(ids.values())) == len(ROLES), "duplicate identity")
        for role in ROLES:
            require(re.fullmatch("[a-f0-9]{64}", ids[role]), "invalid identity")
            host, port = routes[role].rsplit(":", 1)
            require(ipaddress.IPv4Address(host).is_private and 0 < int(port) < 65536, "invalid route")
            if role in self.roles:
                require(self.ids[role] == ids[role] and self.net[role] == routes[role], "route mismatch")
        self.ids, self.net = ids, routes
        # Exchange the owner's final signed membership before looking up other members.
        for r in self.roles:
            if r != "a":
                self.connect(r, "a")
        for r in self.roles:
            if r in WORKERS:
                self.run(r, "grant", "add", "--mission", MISSION, "--id", "bench",
                         "--peer", self.ids["a"], "--script", self.program, "--interpreter", "/bin/sh",
                         "--arg", "1..1120", "--pool", "cpu", "--output", OUT, "--max-runs", "1120",
                         "--ttl", "2700", "--timeout", "180")
                self.run(r, "cluster", "allow-read", "--grant", "bench", "--reader", self.ids["b"])
            elif r != "a":
                self.run(r, "mission", "allow", "--mission", MISSION, "--peer", self.ids["a"])
        for r in self.roles:
            for target in (ROLES if r in VOTERS else VOTERS):
                if target != r and target != "a":
                    self.connect(r, target)
        return self.digest

    def events(self):
        result = {}
        for r in self.roles:
            if r in WORKERS:
                log = self.root / (r + ".log")
                lines = log.read_text().splitlines() if log.exists() else []
                require(not any(v.startswith("!") for v in lines), f"overlap detected on {r}")
                result[r] = [int(v) for v in lines]
        return result

    def action(self, op, role=None, **params):
        if op == "events":
            return self.events()
        if op == "live":
            return sorted(name for name, p in self.live.items() if p.poll() is None)
        if op == "release":
            wave = params["wave"]
            require(wave in ("main", "lan", "quorum", "host"), "unknown wave")
            (self.root / ("go-" + wave)).touch()
            return True
        if op == "configure":
            return self.configure(params["ids"], params["routes"])
        require(role in self.roles, "not our test node")
        if op == "join":
            route = params["address"]
            require(ipaddress.IPv4Address(route.rsplit(":", 1)[0]).is_private, "non-private owner")
            self.run(role, "fleet", "join", "--via", route, "--no-mdns", data=params["ticket"])
            return self.start(role)
        if op == "restart":
            return self.start(role)
        if op == "crash":
            return self.stop(role, abrupt=True)
        require(role in VOTERS, "expected voter")
        if op == "status":
            return self.query(role, "mission", "status", MISSION)
        if op == "handoff":
            target = params["target"]
            require(target in VOTERS, "unknown target")
            self.run(role, "mission", "handoff", MISSION, "--to", self.ids[target])
            return True
        if op == "list":
            return self.query(role, "cluster", "list", "--mission", MISSION, "--by", self.ids["a"])
        if op == "snapshot":
            db = self.homes[role] / "runtime/missions/lab.db"
            with contextlib.closing(sqlite3.connect(db.as_uri() + "?mode=ro", uri=True)) as conn:
                return conn.execute("SELECT coalesce(max(json_array_length(value,'$.data')),0) "
                                    "FROM meta WHERE key='snapshot'").fetchone()[0]
        require(op in ("page", "fetch"), "unknown test operation")
        job = params["job"]
        require(job in ("one", "two", "three", "lan", "quorum", "host"), "unknown test job")
        position = params["index"]
        require(type(position) is int and 0 <= position < 1000, "invalid index")
        common = [job, "--mission", MISSION, "--by", self.ids["a"]]
        if op == "page":
            return self.query(role, "cluster", "inspect", *common, "--offset", str(position))
        return self.query(role, "cluster", "fetch", *common, "--sample", str(position), "--name", OUT)


def peer(address, port, pem, token, digest, length, sustained):
    # One outbound connection with an ephemeral certificate supplied through
    # Personal. The only accepted binary is pinned before opening the connection.
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    ctx.load_verify_locations(cadata=pem)
    with socket.create_connection((address, port), timeout=15) as raw:
        with ctx.wrap_socket(raw, server_hostname="sd-lab.invalid") as link:
            link.settimeout(180)
            with link.makefile("rwb") as stream, tempfile.TemporaryDirectory(prefix="sd2-arch-") as tmp:
                send(stream, token)
                data = stream.read(length)
                require(hashlib.sha256(data).hexdigest() == digest, "incorrect Linux binary")
                root = Path(tmp).resolve()
                binary = root / "sundancer"
                binary.write_bytes(data)
                binary.chmod(0o700)
                with contextlib.closing(Host(root, binary, link.getsockname()[0], ARCH, sustained)) as host:
                    send(stream, {"ids": host.ids, "digest": digest})
                    deadline = time.monotonic() + 1800
                    while time.monotonic() < deadline:
                        request = recv(stream)
                        if request["op"] == "close":
                            break
                        try:
                            result = host.action(**request)
                        except Exception as error:
                            send(stream, {"error": str(error)[:500]})
                        else:
                            send(stream, {"ok": result})
                send(stream, {"closed": True})
    print("Sundancer acceptance peer stopped. Temporary identities and nodes removed.")
