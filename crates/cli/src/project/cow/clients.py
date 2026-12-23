"""One long-lived coding client that takes instructions while it is working.

The controller's node writes to a private inbox. This runner is the only
process that talks to the client. Provider session IDs, raw tool output and
credentials stay on this device.
"""
import fcntl
import queue
import shutil
import subprocess
import tempfile
import threading
import time
import uuid


MAX_LINE = 32 * 1024 * 1024
MAX_REPLY = 2048
POLL = 0.2


class ClientError(Exception):
    """A reason written by this runner, safe to show to the controller."""


def short(text, limit=MAX_REPLY):
    text = "".join(c for c in str(text) if c in "\n\t" or c.isprintable())
    data = text.strip().encode("utf-8")
    return data[:limit].decode("utf-8", "ignore") + ("…" if len(data) > limit else "")


def read_state(path):
    with open(os.open(path, os.O_RDONLY | os.O_NOFOLLOW), "rb") as stream:
        return json.loads(stream.read(1024 * 1024))


def write_state(path, value):
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as file:
        file.write(encode(value))
        file.flush()
        os.fsync(file.fileno())
    os.replace(file.name, path)
    fd = os.open(path.parent, DIRECTORY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


class Inbox:
    """Shared with the node. Every transition holds the same advisory lock."""

    def __init__(self, directory):
        self.path = Path(directory) / "inbox.json"
        self.guard = open(Path(directory) / "lock", "rb")

    @contextlib.contextmanager
    def edit(self):
        fcntl.flock(self.guard, fcntl.LOCK_EX)
        try:
            state = read_state(self.path)
            before = encode(state)
            yield state
            if encode(state) != before:
                write_state(self.path, state)
        finally:
            fcntl.flock(self.guard, fcntl.LOCK_UN)

    def update(self, **fields):
        with self.edit() as state:
            state.update(fields)

    def mark(self, ident, status, detail=None):
        with self.edit() as state:
            for message in state["messages"]:
                if message["id"] == ident and message["state"] not in ("completed", "failed"):
                    message["state"] = status
                    message["detail"] = detail

    def next(self):
        """The oldest message the client has not been given."""
        with self.edit() as state:
            if time.time() * 1000 >= state["expires_ms"]:
                for message in state["messages"]:
                    if message["state"] == "queued":
                        message.update(state="failed", detail="authorization expired")
                if state["gate"] == "open":
                    state["gate"] = "closing"
            for message in state["messages"]:
                if message["state"] == "queued":
                    return dict(message)

    def close(self, idle):
        """Close only if nothing was accepted since the last check."""
        with self.edit() as state:
            if any(m["state"] == "queued" for m in state["messages"]):
                return False
            if not idle and state["gate"] == "open":
                return False
            state.update(gate="closed", stage="closed")
            return True

    def abandon(self, reason):
        with self.edit() as state:
            for message in state["messages"]:
                if message["state"] == "queued":
                    message.update(state="failed", detail="not delivered")
                elif message["state"] in ("sent", "acknowledged"):
                    message.update(state="needs_review", detail="the client stopped first")
            state.update(gate="closed", stage="failed", error=reason)


class Client:
    """JSON lines over pipes, read and written by separate threads."""

    def __init__(self, argv, tree, env, inbox):
        self.inbox, self.tree = inbox, tree
        self.turns, self.reply, self.native = 0, None, None
        # Stay in the supervisor's process group. Its cancellation and timeout
        # reach the client as well as this runner. stderr is a worker-only log.
        try:
            self.process = subprocess.Popen(argv, cwd=tree, env=env, stdin=subprocess.PIPE,
                                            stdout=subprocess.PIPE)
        except OSError:
            raise ClientError(f"cannot start {argv[0]}") from None
        self.lines, self.outgoing = queue.Queue(256), queue.Queue()
        for target in (self.reader, self.writer):
            threading.Thread(target=target, daemon=True).start()

    def reader(self):
        try:
            while True:
                line = self.process.stdout.readline(MAX_LINE + 1)
                if not line:
                    return
                if len(line) > MAX_LINE:
                    self.lines.put(ClientError("client response is too large"))
                    return
                if line.strip():
                    self.lines.put(line)
        except (OSError, ValueError):
            pass
        finally:
            self.lines.put(None)

    def writer(self):
        try:
            while True:
                value = self.outgoing.get()
                if value is None:
                    break
                self.process.stdin.write(encode(value) + b"\n")
                self.process.stdin.flush()
        except (OSError, ValueError):
            pass  # The reader reports an exited client.
        finally:
            try:
                self.process.stdin.close()
            except OSError:
                pass

    def poll(self, wait):
        """Handle available events, waiting only for the first one. Return
        regularly so a busy client cannot starve the inbox or the deadline."""
        for _ in range(256):
            try:
                line = self.lines.get(timeout=wait) if wait else self.lines.get_nowait()
            except queue.Empty:
                return
            wait = 0
            if line is None:
                try:
                    code = self.process.wait(5)
                except subprocess.TimeoutExpired:
                    code = "unknown"
                raise ClientError(f"client stopped before finishing (exit {code})")
            if isinstance(line, Exception):
                raise line
            try:
                event = json.loads(line)
            except ValueError:
                raise ClientError("client returned invalid JSON") from None
            if isinstance(event, dict):
                self.receive(event)

    def public(self, text, limit=MAX_REPLY):
        """Client text for the controller, without the ID that could resume it."""
        for ident in {self.native, getattr(self, "expected", None)} - {None}:
            text = str(text).replace(ident, "[session]")
        return short(text, limit)

    def finished_turn(self, reply):
        self.turns += 1
        self.reply = self.public(reply) if reply else self.reply
        self.inbox.update(turns=self.turns, reply=self.reply)

    def stop(self, wait=10):
        self.outgoing.put(None)
        for action in (None, self.process.terminate, self.process.kill):
            if action:
                action()
            try:
                self.process.wait(wait)
                return
            except subprocess.TimeoutExpired:
                wait = 3


class Codex(Client):
    """Codex App Server. A steered message joins the active turn. Only after a
    definite refusal and the end of that turn may the message start another."""

    ARGV = ["codex", "app-server"]

    def __init__(self, tree, env, inbox, native, test):
        super().__init__(self.ARGV, tree, env, inbox)
        self.resume, self.serial = native, 0
        self.calls = {}
        self.turn, self.done, self.answer = None, {}, None
        self.members = {}  # Message ID -> turn that contains it.
        self.waiting = None  # The one message with an unresolved request.
        self.held = None  # Turn that refused a message still in the inbox.
        self.prompt = None
        self.call("initialize", {"clientInfo": {
            "name": "sundancer", "title": "Sundancer", "version": "1"}}, self.initialized)

    def call(self, method, params, then):
        self.serial += 1
        self.calls[self.serial] = then
        self.outgoing.put({"id": self.serial, "method": method, "params": params})

    def initialized(self, result, error):
        if error:
            raise ClientError("Codex refused to initialize")
        self.outgoing.put({"method": "initialized"})
        params = {"cwd": str(self.tree), "approvalPolicy": "never", "sandbox": "workspace-write"}
        if self.resume:
            params.update(threadId=self.resume, excludeTurns=True)
        self.call("thread/resume" if self.resume else "thread/start", params, self.opened)

    def opened(self, result, error):
        if error and self.resume:
            raise ClientError("Codex can no longer resume this conversation")
        native = None if error else result.get("thread", {}).get("id")
        if not isinstance(native, str) or (self.resume and native != self.resume):
            raise ClientError("Codex did not open the expected conversation")
        self.native = native
        self.begin(None, self.prompt)

    def open(self, prompt):
        self.prompt = prompt

    def begin(self, ident, text):
        """Start a turn. The initial goal has no message ID."""
        self.waiting, self.answer = ident or "", None
        params = {"threadId": self.native, "input": [{"type": "text", "text": text}]}
        if ident:
            params["clientUserMessageId"] = ident

        def started(result, error):
            turn = None if error else result.get("turn", {}).get("id")
            if not isinstance(turn, str):
                raise ClientError("Codex refused to start a turn")
            self.waiting = None
            self.turn = turn
            if ident:
                self.confirm(ident, turn)
            self.settle()
        self.call("turn/start", params, started)

    def confirm(self, ident, turn):
        if ident not in self.members:
            self.members[ident] = turn
            self.inbox.mark(ident, "acknowledged")

    def deliver(self, message):
        ident, text = message["id"], message["text"]
        if self.turn is None:
            self.inbox.mark(ident, "sent")
            self.begin(ident, text)
            return
        turn, self.waiting = self.turn, ident
        self.inbox.mark(ident, "sent")

        def steered(result, error):
            self.waiting = None
            if error is None and result.get("turnId") == turn:
                self.confirm(ident, turn)
            elif error is None:
                raise ClientError("Codex steered an unexpected turn")
            elif ident not in self.members:
                # Not accepted. Leave it first in line for the next turn.
                self.held = turn
                self.inbox.mark(ident, "queued", "waiting for the next turn")
            self.settle()
        self.call("turn/steer", {
            "threadId": self.native, "expectedTurnId": turn, "clientUserMessageId": ident,
            "input": [{"type": "text", "text": text}]}, steered)

    def can_deliver(self):
        return self.native and self.waiting is None and self.held is None

    def quiet(self):
        return self.native and self.waiting is None and self.turn is None

    def settle(self):
        """Apply a completion that may precede the reply naming its turn."""
        if self.waiting is not None or self.turn not in self.done:
            return
        turn, self.turn = self.turn, None
        status = self.done.pop(turn)
        if self.held == turn:
            self.held = None
        if status != "completed":
            raise ClientError(f"Codex turn ended as {short(status, 40)}")
        for ident, owner in self.members.items():
            if owner == turn:
                self.inbox.mark(ident, "completed")
        self.finished_turn(self.answer)

    def receive(self, event):
        method, params = event.get("method"), event.get("params") or {}
        if method and "id" in event:
            # Nobody is present to widen the approved access.
            if method.endswith("/requestApproval"):
                self.outgoing.put({"id": event["id"], "result": {"decision": "decline"}})
            else:
                self.outgoing.put({"id": event["id"], "error": {
                    "code": -32601, "message": "not available in this workspace"}})
        elif not method:
            then = self.calls.pop(event.get("id"), None)
            if then:
                then(event.get("result") or {}, event.get("error"))
        elif params.get("threadId") == self.native and self.native:
            item = params.get("item") or {}
            if method in ("item/started", "item/completed"):
                if (self.waiting and item.get("type") == "userMessage"
                        and item.get("clientId") == self.waiting):
                    self.confirm(self.waiting, params.get("turnId"))
                if item.get("type") == "agentMessage" and method == "item/completed":
                    self.answer = item.get("text")
            elif method == "turn/completed":
                turn = params.get("turn") or {}
                self.done[turn.get("id")] = turn.get("status")
                self.settle()


class Claude(Client):
    """Claude Code stream-json. The client decides whether a message joins the
    current turn or the next one. Its echo of our UUID is the confirmation."""

    ARGV = ["claude", "-p", "--input-format", "stream-json", "--output-format", "stream-json",
            "--verbose", "--replay-user-messages", "--permission-mode", "acceptEdits"]

    def __init__(self, tree, env, inbox, native, test):
        self.expected = native or str(uuid.uuid4())
        super().__init__([*self.ARGV, *claude_options(test),
                          "--resume" if native else "--session-id", self.expected],
                         tree, env, inbox)
        self.open_messages = {}  # UUID -> message ID, or None for the goal.
        self.seen, self.confirmed = set(), set()

    def open(self, prompt):
        self.write(None, prompt)

    def write(self, ident, text):
        key = str(uuid.uuid4())
        self.open_messages[key] = ident
        self.outgoing.put({"type": "user", "uuid": key, "session_id": self.expected,
                           "parent_tool_use_id": None, "message": {
                               "role": "user", "content": [{"type": "text", "text": text}]}})

    def deliver(self, message):
        self.inbox.mark(message["id"], "sent")
        self.write(message["id"], message["text"])

    def can_deliver(self):
        # One unconfirmed message at a time preserves the operator's order.
        return self.native and all(k in self.confirmed for k in self.open_messages)

    def quiet(self):
        return self.native and not self.open_messages

    def confirm(self, key, detail=None):
        if key in self.open_messages:
            self.confirmed.add(key)
            if self.open_messages[key]:
                self.inbox.mark(self.open_messages[key], "acknowledged", detail)

    def receive(self, event):
        kind = event.get("type")
        if kind == "control_request":
            self.outgoing.put({"type": "control_response", "response": {
                "subtype": "error", "request_id": event.get("request_id"),
                "error": "not available in this workspace"}})
        elif kind == "system" and event.get("subtype") == "init":
            if event.get("session_id") != self.expected:
                raise ClientError("Claude Code did not open the expected conversation")
            self.native = self.expected
        elif kind == "command_lifecycle":
            key = event.get("command_uuid")
            if event.get("state") == "queued" and key not in self.seen:
                self.confirm(key, "queued by the client for its next step")
        elif kind == "user" and event.get("uuid") in self.open_messages:
            self.seen.add(event["uuid"])
            self.confirm(event["uuid"])
        elif kind == "result":
            if event.get("is_error") or event.get("subtype") != "success":
                reason = self.public(event.get("result") or event.get("subtype") or "", 200)
                raise ClientError(f"Claude Code could not finish: {reason}")
            for key in [k for k in self.open_messages if k in self.seen]:
                ident = self.open_messages.pop(key)
                self.confirmed.discard(key)
                if ident:
                    self.inbox.mark(ident, "completed")
            self.finished_turn(event.get("result"))


class Conversation:
    """The worker's record of one conversation, held by one round at a time."""

    CLIENTS = {"codex": Codex, "claude": Claude}
    reminder = ""

    def __init__(self, scope, task, test):
        self.scope, self.task, self.test = scope, task, test
        self.started = time.monotonic()
        self.home = Path(os.environ["SUNDANCER_SESSION_DIR"])
        self.guard = os.open(self.home / "run.lock",
                             os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
        try:
            fcntl.flock(self.guard, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError:
            os.close(self.guard)
            raise ValueError("another client is using this conversation") from None
        self.inbox = Inbox(os.environ["SUNDANCER_SESSION_INBOX"])
        self.record = read_state(self.home / "session.json")
        if (self.record["reference"], self.record["agent"], self.record["current"]) != (
                scope["reference"], scope["agent"], task):
            raise ValueError("this conversation belongs to a different task")
        if (self.record.get("last") if scope.get("after") else None) != scope.get("after"):
            raise ValueError("this conversation has moved on")
        self.tree = self.home / "project"
        self.discard_tree()
        if scope.get("after"):
            self.reminder = ("This continues your earlier conversation on this device. The project "
                             "copy was rebuilt from the current candidate and may contain other "
                             "devices' changes. Read files again before editing.\n")

    def discard_tree(self):
        # Only the generated copy at this fixed private path.
        if self.tree.is_symlink():
            self.tree.unlink()
        elif self.tree.exists():
            shutil.rmtree(self.tree)

    def remember(self, **fields):
        self.record.update(fields)
        write_state(self.home / "session.json", self.record)

    def run(self, tree, env, prompt):
        budget = self.scope["timeout_secs"]
        # Report a timeout before the supervisor ends this process group.
        deadline = self.started + budget - min(30, budget / 5)
        self.inbox.update(stage="starting")
        native = self.record.get("native") if self.scope.get("after") else None
        client = self.CLIENTS[self.scope["agent"]](tree, env, self.inbox, native, self.test)
        try:
            client.open(prompt)
            opened, stage, quiet_since = False, "starting", None
            while True:
                client.poll(POLL)
                now = time.monotonic()
                if client.native and not opened:
                    opened = True
                    if client.native != native:
                        self.remember(native=client.native)
                if client.can_deliver():
                    message = self.inbox.next()
                    if message:
                        client.deliver(message)
                quiet = client.quiet()
                if now >= deadline and not quiet:
                    raise ClientError("the approved time ran out")
                quiet_since = (quiet_since or now) if quiet else None
                current = "waiting" if quiet else "working" if opened else "starting"
                if current != stage:
                    stage = current
                    self.inbox.update(stage=stage)
                idle = quiet and (now >= deadline or now - quiet_since >= self.scope["idle_secs"])
                if quiet and self.inbox.close(idle):
                    break
        except BaseException as error:
            # Record the outcome first. Stopping a stuck client takes time.
            self.fail(error)
            client.stop(2)
            raise
        client.stop()

    def fail(self, error):
        reason = str(error) if isinstance(error, ClientError) else "the worker runner failed"
        self.inbox.abandon(reason)

    def complete(self, output, device):
        state = read_state(self.inbox.path)
        receipt = {"schema": 1, "device": device, "task": self.task,
                   "agent": self.scope["agent"], "reference": self.scope["reference"],
                   "resumed_from": self.scope.get("after"),
                   # Proves continuity without disclosing a resumable ID.
                   "conversation": sha(self.record["native"].encode("utf-8")),
                   "turns": state["turns"], "reply": state["reply"],
                   "messages": [{"id": m["id"], "state": m["state"],
                                 "bytes": len(m["text"].encode("utf-8")),
                                 "sha256": sha(m["text"].encode("utf-8"))}
                                for m in state["messages"]]}
        with open(output / "session.json", "xb") as file:
            file.write(encode(receipt))
        # Only a complete round can be continued.
        self.remember(last=self.task)

    def release(self):
        try:
            self.discard_tree()
        finally:
            os.close(self.guard)
