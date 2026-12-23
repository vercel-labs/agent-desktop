"""Start the programs of a run and talk to them: the test app over its pipes, agent-desktop through its JSON."""

import contextlib
import json
import queue
import shlex
import subprocess
import threading
import time

import rules

READY_S, REPLY_S, CLOSE_S, KILL_GRACE_MS = 30, 10, 3, 10000


class RunFailed(Exception): pass  # the run cannot continue, so no result of it counts as a pass
class Exited(RunFailed): pass  # the test app ended


def parse(text):  # one JSON object, or None
    with contextlib.suppress(ValueError):
        message = json.loads(text)
        return message if isinstance(message, dict) else None


class App:
    def __init__(self, command):
        self.command = command
        self.process = subprocess.Popen(shlex.split(command), stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        encoding="utf-8", errors="replace")
        self.lines, self.last = queue.Queue(), {"effects": []}
        threading.Thread(target=self.pump, daemon=True).start()
        try:
            ready = self.read(READY_S)
            if not ready.get("ready") or not ready.get("app"):
                raise RunFailed(f"the test app did not say it is ready: {str(ready)[:160]}")
            self.name, self.pid, self.toolkit = ready["app"], ready.get("pid"), ready.get("toolkit", "")
            self.parts = set(ready.get("controls", ())) | set(ready.get("surfaces", ()))
        except BaseException:
            self.close()
            raise

    def pump(self):
        with self.process.stdout as stdout:
            for line in stdout:
                self.lines.put(line)
        self.lines.put(None)

    def read(self, seconds, request="start"):
        try:
            line = self.lines.get(timeout=seconds)
        except queue.Empty:
            raise RunFailed(f"the test app gave no reply to {request!r} in {seconds} s") from None
        if line is None:
            raise Exited(f"the test app closed its output (exit status {self.process.poll()})")
        if (message := parse(line)) is None:
            raise RunFailed(f"the test app replied with no JSON object: {line.strip()[:120]!r}")
        return message

    def state(self, request="state"):  # any request that must answer with the state
        try:
            self.process.stdin.write(request + "\n")
            self.process.stdin.flush()
        except OSError as error:
            raise Exited(f"the test app is gone: {error}") from None
        state = self.read(REPLY_S, request)
        if "error" in state:
            raise LookupError(f"{request!r}: {state['error']}")
        if "effects" not in state or "pending" not in state:
            raise RunFailed(f"the test app gave no state for {request!r}: {str(state)[:160]}")
        self.last = state
        return state

    def close(self):
        try:
            self.process.stdin.close()
            self.process.wait(timeout=CLOSE_S)
        except (OSError, subprocess.TimeoutExpired):
            self.process.kill()
            self.process.wait()


def envelope(text):  # the reply of a command; for `mcp` the last message, in the form of a reply
    message = parse(text.strip().rpartition("\n")[2] if '"jsonrpc"' in text else text)
    if message and "jsonrpc" in message:
        result = message.get("result") or {}
        if not result.get("content"):
            return {"ok": bool(result), "data": result}
        return parse(result["content"][0].get("text", ""))
    return message


def run_binary(command, env, cwd, limit_ms, stdin=""):
    start = time.monotonic()
    try:
        done = subprocess.run(command, input=stdin.encode(), capture_output=True, env=env,
                              cwd=cwd, timeout=(limit_ms + KILL_GRACE_MS) / 1000)
        status, out = done.returncode, done.stdout
    except subprocess.TimeoutExpired:
        status, out = -9, b""  # killed; the elapsed time breaks `deadline`
    elapsed = int((time.monotonic() - start) * 1000)
    return rules.Result(status, elapsed, envelope(out.decode("utf-8", "replace")))
