"""The protocol of the gallery apps, without a toolkit."""

import json
import os
import queue
import sys
import threading


class Protocol:
    """Runs the requests of the runner on the UI thread and records the effects.

    `app` has the name of its `toolkit` and these methods: `reset(done)`, `set(control, value, done)`,
    `open(surface, done)`, `close(surface, done)`, `later(ms, work)` for work on the UI thread, and `window()`
    for the place of the window. Each one with `done` calls it when the screen shows the change.
    """

    def __init__(self, app, controls, surfaces):
        self.app, self.names = app, {"controls": controls, "surfaces": surfaces}
        self.effects, self.values = [], {}
        self.pending, self.generation, self.quiet = 0, 0, 1

    def effect(self, control, event, value=None):
        """The signals of the widgets call this. A change by the app itself is no effect."""
        if event == "value":
            self.values[control] = value
        if self.quiet:
            return
        last = self.effects[-1] if self.effects else {}
        if event in ("scroll", "hover") and (last.get("control"), last.get("event")) == (control, event):
            self.effects.pop()
        self.effects.append({"control": control, "event": event, "value": value})

    def wheel(self, held, columns, lines):
        """One turn of the wheel arrives as some events, and they add up to one effect."""
        last = self.effects[-1] if self.effects else {}
        if (last.get("control"), last.get("event")) == ("pad", "wheel"):
            before = self.effects.pop()["value"].rpartition("+")[2].split(",")
            columns, lines = columns + int(before[0]), lines + int(before[1])
        self.effect("pad", "wheel", f"{held}{round(columns)},{round(lines)}")

    def state(self):
        return {"pending": self.pending, "effects": self.effects, "values": self.values, "window": self.app.window()}

    def perform(self, line, answer):
        name, *rest = line.split(" ", 2)
        try:
            if name == "state":
                answer(self.state())
            elif name == "later":
                self.schedule(int(rest[0]), rest[1])
                answer(self.state())
            elif name == "reset":
                self.generation += 1
                self.quietly(self.app.reset, lambda: self.cleared(answer))
            elif name in ("set", "open", "close"):
                self.quietly(getattr(self.app, name), *rest, lambda: answer(self.state()))
            else:
                answer({"error": f"unknown request: {line}"})
        except (KeyError, ValueError, TypeError, IndexError) as problem:
            answer({"error": f"{line}: {problem!r}"})

    def quietly(self, work, *arguments):
        *values, answer = arguments
        self.quiet += 1
        completed = False

        def release():
            nonlocal completed
            if not completed:
                completed = True
                self.quiet -= 1

        def done():
            release()
            answer()

        try:
            work(*values, done)
        except Exception:
            release()
            raise

    def cleared(self, answer):
        self.effects, self.pending = [], 0
        answer(self.state())

    def schedule(self, milliseconds, request):
        self.pending += 1
        born = self.generation

        def work():
            if born == self.generation:  # a reset drops the work of the last case
                self.perform(request, lambda _: setattr(self, "pending", max(0, self.pending - 1)))
        self.app.later(milliseconds, work)

    def serve(self):
        """The app calls this once, when its window is on the screen."""
        self.quiet -= 1
        about = {"ready": True, "app": "Gallery", "toolkit": self.app.toolkit, "pid": os.getpid()}
        print(json.dumps({**about, **self.names}), flush=True)
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in sys.stdin:
            answer = queue.Queue()
            self.app.later(0, lambda line=line.strip(): self.perform(line, answer.put))
            print(json.dumps(answer.get()), flush=True)
        os._exit(0)
