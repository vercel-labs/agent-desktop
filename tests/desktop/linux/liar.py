#!/usr/bin/env python3
"""The liar app for Linux: real GTK 3 controls, and each lie is a real change of the app."""

import json
import os
import queue
import shutil
import sys
import tempfile
import threading
import time

# agent-desktop names an application after its executable, so run from a copy of Python with that name.
if __name__ == "__main__" and os.path.basename(os.readlink("/proc/self/exe")) != "Liar":
    copy = os.path.join(os.environ.get("XDG_RUNTIME_DIR") or tempfile.mkdtemp(), "Liar")
    if not os.path.exists(copy):
        shutil.copy(sys.executable, copy)
    os.execv(copy, [copy, os.path.abspath(__file__)])

import gi  # noqa: E402

gi.require_version("Gdk", "3.0")
gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, GLib, Gtk  # noqa: E402

from controls import KINDS, NO_PRESS, List, Pad, named  # noqa: E402
from record import CONTROLS, LIES, ZERO, Record  # noqa: E402
from window import Window  # noqa: E402

LATE_MS, HANG_S, SLOW_READ_S = 1500, 5.0, 0.3
PLACES = {name: (20, 20 + 44 * row, 240, 32) for row, name in enumerate(CONTROLS)}
PAD_PLACE, LIST_PLACE = (320, 220, 200, 100), (320, 20, 240, 170)


class Liar:
    def __init__(self):
        self.record = Record()
        self.window = Window(self.record)
        self.generation = 0  # scheduled work of an older generation does nothing
        self.quiet = 1  # above 0, a change comes from the app itself and is no effect
        self.fixed = Gtk.Fixed()
        self.window.add(self.fixed)
        self.widgets = {(name, name): self.build(name, name) for name in CONTROLS}
        self.pad, self.list = Pad(self.record), List(self.record)
        self.layout()

    def build(self, name, who):  # `who` is the name in the record, "twin" for a second control
        make, signal, getter, _ = KINDS[name]
        widget = named(make(), name)
        widget.shown = getter(widget) if getter else None
        widget.connect(signal, lambda *_: self.changed(name, who, widget))
        if name == "field":
            widget.connect("grab-focus", lambda _: self.quiet or self.record.effect(who, "focus"))
            widget.connect("key-press-event", lambda _, event: self.key(who, widget, event))
        return widget

    # The tree, with the lies that change it

    def put(self, widget, present, place):
        widget.set_size_request(*place[2:])
        if widget.get_parent() and not present:
            self.fixed.remove(widget)
        elif widget.get_parent():
            self.fixed.move(widget, *place[:2])
        elif present:
            self.fixed.put(widget, *place[:2])

    def layout(self):
        told, pad_place = self.record.told, PAD_PLACE
        for row, name in enumerate(CONTROLS):
            widget, place = self.widgets[name, name], PLACES[name]
            if told("bounds", name):
                pad_place, place = place, PAD_PLACE
            self.put(widget, not told("absent", name), place)
            widget.set_sensitive(not told("deaf", name))
            if told("twin", name):
                if (name, "twin") not in self.widgets:
                    self.widgets[name, "twin"] = self.build(name, "twin")
                self.put(self.widgets[name, "twin"], True, (20 + 130 * (row % 2), 300 + 44 * (row // 2), 120, 32))
            elif (name, "twin") in self.widgets:
                self.widgets.pop((name, "twin")).destroy()
        self.put(self.pad.widget, True, pad_place)
        self.put(self.list.widget, True, LIST_PLACE)
        partial = any(told("partial", name) for name in CONTROLS)
        if partial and self.fixed.get_parent():
            self.window.remove(self.fixed)
        elif not partial and not self.fixed.get_parent():
            self.window.add(self.fixed)
        self.window.show_all()

    # An action arrives

    def write(self, widget, name, value):
        """A change by the app itself. `shown` also stops a signal that GTK sends again later."""
        setter = KINDS[name][3]
        if setter:
            self.quiet += 1
            widget.shown = value
            setter(widget, value)
            self.quiet -= 1

    def changed(self, name, who, widget):
        getter = KINDS[name][2]
        value = getter(widget) if getter else None
        if not self.quiet and (not getter or value != widget.shown):
            self.arrive(name, who, widget, "value" if getter else "press", value)

    def key(self, who, widget, event):
        if not event.is_modifier and not chr(Gdk.keyval_to_unicode(event.keyval)).isprintable():
            self.arrive("field", who, widget, "key", Gdk.keyval_name(event.keyval).lower())

    def later(self, milliseconds, work):
        """Run `work` once, later. It counts as pending, and a reset drops it."""
        generation = self.generation
        self.record.hold(1)

        def run():
            if generation == self.generation:
                work()
                self.record.hold(-1)
        GLib.timeout_add(milliseconds, run)

    def arrive(self, name, who, widget, event, value):
        record, old, aimed = self.record, widget.shown, who == name
        lies = record.lies.get(name, set()) if aimed else set()
        first = name not in record.acted  # five typed keys hang the app only once
        record.step = "act"
        record.acted.update([name] if aimed else [])
        self.layout()
        if "intrude@act" in lies:
            self.window.take_focus()
        if event == "value" and lies & {"deaf@act", "late@act", "hang@act"}:
            self.write(widget, name, old)  # GTK changed the control before this signal
        if "deaf@act" in lies:
            return

        def apply():
            record.effect(who, event, value)
            record.step = "confirm"
            record.confirmed.update([name] if aimed else [])
            if event == "value":
                self.show(name, widget, old, value, lies)
                record.values.update({name: value} if aimed else {})
            self.layout()
            if first and "hang@confirm" in lies:
                self.later(50, lambda: record.thawed.wait(HANG_S))
            if "intrude@confirm" in lies:
                self.later(300, self.window.take_focus)
        if first and "hang@act" in lies:
            record.hold(1)
            record.thawed.wait(HANG_S)
            record.hold(-1)
        if "late@act" in lies:
            self.later(LATE_MS, apply)
        else:
            apply()

    def show(self, name, widget, old, value, lies):
        """Let the tree show the new value, or the old one for `deaf@confirm` and `late@confirm`."""
        widget.shown = value
        keep = bool(lies & {"deaf@confirm", "late@confirm"})
        if keep or lies & {"late@act", "hang@act"}:
            self.write(widget, name, old if keep else value)
        if "late@confirm" in lies:
            self.later(LATE_MS, lambda: self.write(widget, name, value))

    # The requests of the runner

    def reset(self, done):
        self.generation += 1
        self.pad.last_press = NO_PRESS
        self.record.clear()
        self.layout()
        self.quiet += 1
        if self.widgets["choice", "choice"].props.popup_shown:
            self.widgets["choice", "choice"].popdown()
        self.pad.widget.grab_focus()  # set_focus(None) leaves the old control `focused` in the tree
        self.quiet -= 1
        for name in CONTROLS:
            self.write(self.widgets[name, name], name, ZERO.get(name))
        self.list.to_top()
        self.window.go_home(done)

    def arm(self, name, lies):
        self.record.lies[name], self.record.step = set(lies), "find"
        self.record.thawed.clear()
        self.layout()
        if "intrude@find" in lies:
            self.window.take_focus()
        if "hang@find" in lies:
            self.later(1, lambda: self.record.thawed.wait(HANG_S))
        if "late@find" in lies:
            generation = self.generation

            def stall():  # the UI thread sleeps again and again, until an action arrives
                if generation != self.generation or self.record.step != "find":
                    return False
                time.sleep(SLOW_READ_S)
                return True
            GLib.timeout_add(1, stall)

    def set(self, target, value, done):
        """A start state for a case. It is no effect."""
        if target == "focus":
            self.quiet += 1
            self.widgets[value, value].grab_focus()
            self.quiet -= 1
        elif target == "window" and value == "stubborn":
            self.window.stubborn = True
        elif target == "window":
            {"front": self.window.take_focus, "maximized": self.window.maximize,
             "minimized": self.window.iconify}[value]()
            GLib.timeout_add(700, done)
            return
        else:
            parse = {"check": "true".__eq__, "fold": "true".__eq__, "slider": int}.get(target, str)
            self.record.values[target] = parse(value)
            self.write(self.widgets[target, target], target, parse(value))
        done()

    def handle(self, words, answer):
        self.window.listening = False

        def done(error=None):
            self.window.listening = True
            answer.put(error)
        try:
            if words[0] == "reset":
                self.reset(done)
            elif words[0] == "arm" and words[1] in CONTROLS and set(words[2:]) <= LIES:
                self.arm(words[1], words[2:])
                done()
            elif words[0] == "set":
                self.set(words[1], " ".join(words[2:]), done)
            else:
                done("unknown request: " + " ".join(words))
        except (IndexError, KeyError, ValueError) as problem:
            done(f"bad request: {problem!r}")

    def serve(self):
        """The stdin thread. `state` and `thaw` never wait for the UI thread."""
        for line in sys.stdin:
            words, error = line.split() or [""], None
            if words == ["quit"]:
                break
            if words == ["thaw"]:
                self.record.thawed.set()
            elif words != ["state"]:
                answer = queue.Queue()
                GLib.idle_add(self.handle, words, answer, priority=GLib.PRIORITY_HIGH)
                error = answer.get()
            print(json.dumps({"error": error} if error else self.record.state()), flush=True)
        os._exit(0)

    def ready(self):
        self.pad.widget.grab_focus()
        self.quiet, self.window.listening = 0, True
        print(json.dumps({"ready": True, "app": "Liar", "pid": os.getpid()}), flush=True)
        threading.Thread(target=self.serve, daemon=True).start()


def install():
    """Let `launch` find the app. It runs already, so a second start ends at once, as in a single-instance app."""
    if folder := os.environ.get("XDG_DATA_HOME"):  # only a private session sets it
        os.makedirs(os.path.join(folder, "applications"), exist_ok=True)
        with open(os.path.join(folder, "applications", "Liar.desktop"), "w", encoding="utf-8") as entry:
            entry.write("[Desktop Entry]\nType=Application\nName=Liar\nExec=true\n")


if __name__ == "__main__":
    install()
    liar = Liar()
    GLib.timeout_add(500, liar.ready)
    Gtk.main()
    os._exit(0)
