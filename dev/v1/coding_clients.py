"""Offline stand-ins for the two coding clients' streaming protocols.

They keep their own private history under HOME, as the real clients do, and
follow small commands in the prompt. They never contact a model.

    HOLD name     keep the turn active until the test creates that file
    REMEMBER x    keep x in this conversation only
    RECALL        reply with everything remembered here
    WRITE p text  write one file below the working directory
    JOIN          (Claude) let this message join the current turn
    REFUSE        (Codex) refuse to steer this message into the active turn
    CRASH         exit without completing the turn
"""
import json
import os
from pathlib import Path
import queue
import sys
import threading
import time
import uuid

ROOT = Path(os.environ["HOME"]) / "standin"
CONTROL = Path(os.environ["STANDIN_CONTROL"])
DEVICE = os.environ["SUNDANCER_COW_DEVICE"]
AGENT = Path(sys.argv[0]).name
SEND = threading.Lock()


def log(kind, **fields):
    with open(CONTROL / "clients.log", "a") as file:
        file.write(json.dumps(dict(kind=kind, device=DEVICE, agent=AGENT, **fields)) + "\n")


def say(value):
    with SEND:
        print(json.dumps(value), flush=True)


class History:
    def __init__(self, ident, resume):
        self.path = ROOT / AGENT / (ident + ".json")
        if resume:
            self.texts = json.loads(self.path.read_text())
        else:
            self.path.parent.mkdir(parents=True, exist_ok=True)
            assert not self.path.exists()
            self.texts = []

    def add(self, text):
        self.texts.append(text)
        self.path.write_text(json.dumps(self.texts))

    def memory(self):
        return [line.split(" ", 1)[1] for text in self.texts for line in text.splitlines()
                if line.startswith("REMEMBER ")]


def follow(history, text):
    """Carry out the commands in one message and return its reply."""
    history.add(text)
    log("message", text=text)
    reply = ["done"]
    for line in text.splitlines():
        word, _, rest = line.partition(" ")
        if word == "HOLD":
            (CONTROL / f"at-{rest}-{DEVICE}").touch()
            deadline = time.monotonic() + 60
            while not (CONTROL / rest).exists():
                assert time.monotonic() < deadline, "the test never released this turn"
                time.sleep(0.02)
        elif word == "WRITE":
            path, _, content = rest.partition(" ")
            Path(path).write_text(content)
        elif word == "RECALL":
            reply.append("recalled " + ",".join(history.memory()))
        elif word == "CRASH":
            os._exit(9)
    return " ".join(reply)


def codex():
    assert sys.argv[1:] == ["app-server"]
    state = dict(history=None, thread=None, turn=None, joined=None, ready=False)
    guard = threading.Lock()

    def item(kind, method="item/completed", turn=None, **fields):
        say(dict(method=method, params=dict(threadId=state["thread"], turnId=turn,
                                           item=dict(type=kind, id=str(uuid.uuid4()), **fields))))

    def run(turn, first):
        pending, reply = [first], ""
        while True:
            for text, ident in pending:
                item("userMessage", turn=turn, clientId=ident)
                reply = follow(state["history"], text)
            with guard:
                pending = state["joined"]
                state["joined"] = []
                if not pending:
                    state["turn"] = None
                    break
        item("agentMessage", turn=turn, text=reply)
        # Another agent's events on this connection must not end our turn.
        say(dict(method="turn/completed", params=dict(threadId="other", turn=dict(
            id=turn, status="failed"))))
        say(dict(method="turn/completed", params=dict(threadId=state["thread"], turn=dict(
            id=turn, status="completed"))))

    for line in sys.stdin:
        msg = json.loads(line)
        method, params = msg.get("method"), msg.get("params")
        if method is None:
            assert msg.get("result") == {"decision": "decline"}, msg
            continue
        if method == "initialized":
            state["ready"] = True
            continue
        result, error, after = {}, None, None
        if method == "thread/start" or method == "thread/resume":
            assert state["ready"] and params["approvalPolicy"] == "never"
            assert params["sandbox"] == "workspace-write" and Path(params["cwd"]).samefile(".")
            resume = method == "thread/resume"
            ident = params["threadId"] if resume else str(uuid.uuid4())
            try:
                state.update(history=History(ident, resume), thread=ident)
            except FileNotFoundError:
                error = dict(code=-32600, message="no rollout found for " + ident)
            log("open", resume=resume, native=ident)
            result = dict(thread=dict(id=ident))
        elif method in ("turn/start", "turn/steer"):
            assert params["threadId"] == state["thread"]
            entry = params["input"][0]["text"], params.get("clientUserMessageId")
            with guard:
                if method == "turn/start":
                    assert state["turn"] is None, "two turns were started at once"
                    turn = state["turn"] = str(uuid.uuid4())
                    state["joined"] = []
                    result = dict(turn=dict(id=turn))
                    after = threading.Thread(target=run, args=(turn, entry), daemon=True)
                elif state["turn"] is None or "REFUSE" in entry[0]:
                    error = dict(code=-32600, message="no active turn to steer")
                else:
                    assert params["expectedTurnId"] == state["turn"]
                    state["joined"].append(entry)
                    result = dict(turnId=state["turn"])
        else:
            assert method == "initialize"
            say(dict(id=99, method="item/commandExecution/requestApproval", params={}))
        say(dict(id=msg["id"], error=error) if error else dict(id=msg["id"], result=result))
        if after:
            after.start()


def claude():
    head = ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose",
            "--replay-user-messages", "--permission-mode", "acceptEdits",
            "--settings", '{"permissions":{"allow":["Bash(python3 -B check.py)"]}}']
    assert sys.argv[1:-2] == head and sys.argv[-2] in ("--session-id", "--resume")
    resume, native = sys.argv[-2] == "--resume", str(uuid.UUID(sys.argv[-1]))
    log("open", resume=resume, native=native)
    try:
        history = History(native, resume)
    except FileNotFoundError:
        say(dict(type="result", subtype="error_during_execution", is_error=True,
                 result="No conversation found with session ID: " + native, session_id=native))
        sys.exit(1)
    waiting = queue.Queue()

    def read():
        for line in sys.stdin:
            msg = json.loads(line)
            assert msg["type"] == "user" and msg["session_id"] == native
            say(dict(type="command_lifecycle", command_uuid=msg["uuid"], state="queued",
                     session_id=native))
            waiting.put(msg)
        waiting.put(None)

    threading.Thread(target=read, daemon=True).start()
    held = None
    while True:
        msg = held or waiting.get()
        held = None
        if msg is None:
            return
        say(dict(type="system", subtype="init", session_id=native))
        while msg:
            text = msg["message"]["content"][0]["text"]
            say(dict(type="user", uuid=msg["uuid"], session_id=native, message=msg["message"]))
            reply = follow(history, text)
            try:
                msg = waiting.get_nowait()
            except queue.Empty:
                break
            if msg is None or "JOIN" not in msg["message"]["content"][0]["text"]:
                held, msg = msg, None
        say(dict(type="result", subtype="success", is_error=False, result=reply,
                 session_id=native))


if __name__ == "__main__":
    # Instructions must arrive on stdin, never on a command line.
    assert not any("SECRET" in arg or "HOLD" in arg for arg in sys.argv)
    assert not any(k.startswith("SUNDANCER_SESSION") for k in os.environ)
    dict(codex=codex, claude=claude)[AGENT]()
