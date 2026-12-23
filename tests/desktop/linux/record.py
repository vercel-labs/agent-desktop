"""What the Linux liar app received, and which lies are armed. Plain data, no GTK."""

import threading

CONTROLS = ("press", "field", "check", "slider", "choice", "fold")
TREE = ("absent", "partial", "bounds", "twin")  # a change of the tree stays until reset
STEPS = ("find", "act", "confirm")
LIES = {f"{lie}@{step}" for lie in (*TREE, "deaf", "late", "intrude", "hang") for step in STEPS}
ZERO = {"field": "", "check": False, "slider": 0, "choice": "Alpha", "fold": False, "scroll": 1}
GEOMETRY = {"x": 80, "y": 80, "width": 640, "height": 520}
REPEATED = ("move", "resize", "scroll", "wheel", "hover", "click")


class Record:
    """The lock lets the stdin thread answer while the UI thread is blocked."""

    def __init__(self):
        self.lock = threading.RLock()
        self.thawed = threading.Event()  # ends a `hang`; the runner asks for it when the command has ended
        self.window = dict(GEOMETRY, minimized=False)
        self.clear()

    def clear(self):
        with self.lock:
            self.step, self.pending = "find", 0
            self.effects, self.values = [], dict(ZERO)
            self.lies, self.acted, self.confirmed = {}, set(), set()

    def state(self):
        with self.lock:
            return {"step": self.step, "pending": self.pending, "effects": [dict(e) for e in self.effects],
                    "values": dict(self.values), "window": dict(self.window)}

    def hold(self, count):
        with self.lock:
            self.pending += count

    def effect(self, control, event, value=None):
        with self.lock:
            for old in self.effects:  # repeated events of one kind become one effect with the last value
                if event in REPEATED and (old["control"], old["event"]) == (control, event):
                    old["value"] = value
                    return
            self.effects.append({"control": control, "event": event, "value": value})

    def told(self, lie, name):
        """True when `lie` changes what the tree says about `name` now."""
        lies = self.lies.get(name, ())
        if self.step == "find" and f"{lie}@find" in lies:
            return True
        return lie in TREE and (name in self.acted and f"{lie}@act" in lies
                                or name in self.confirmed and f"{lie}@confirm" in lies)
