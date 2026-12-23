"""The window of the Linux liar app: its place, its state, and who has the focus."""

import os
import shutil
import subprocess
import time

import gi

gi.require_version("Gdk", "3.0")
gi.require_version("Gtk", "3.0")
gi.require_version("GdkX11", "3.0")
from gi.repository import Gdk, GdkX11, GLib, Gtk  # noqa: E402

from record import GEOMETRY  # noqa: E402

X11 = isinstance(Gdk.Display.get_default(), GdkX11.X11Display)
PLACE = tuple(GEOMETRY) if X11 else ("width", "height")  # Wayland tells no app where its window is
SETTLE_MS, GIVE_UP_S = 100, 3


class Window(Gtk.Window):
    def __init__(self, record):
        super().__init__(title="Liar", focus_on_map=False, decorated=False)
        self.record = record
        self.listening = False  # only then a change of the window is an effect, and not work of the app itself
        self.stubborn = False
        self.set_default_size(GEOMETRY["width"], GEOMETRY["height"])
        self.move(GEOMETRY["x"], GEOMETRY["y"])
        self.connect("configure-event", self.configured)
        self.connect("window-state-event", self.restated)
        self.connect("delete-event", self.closing)
        if X11:  # with the normal Python, because this one has the name of the app
            script = os.path.join(os.path.dirname(os.path.abspath(__file__)), "bystander.py")
            self.bystander = subprocess.Popen([shutil.which("python3"), script], text=True,
                                              stdin=subprocess.PIPE, stdout=subprocess.PIPE)
            self.bystander.stdout.readline()  # it has the focus now

    def configured(self, *_):
        now = dict(zip(GEOMETRY, (*self.get_position(), *self.get_size())))
        old, self.record.window = self.record.window, dict(self.record.window, **now)
        for event, keys in (("move", ("x", "y")), ("resize", ("width", "height"))):
            if self.listening and any(old[key] != now[key] for key in keys):
                self.record.effect("window", event)

    def restated(self, _, event):
        for flag, name in ((Gdk.WindowState.ICONIFIED, "minimize"), (Gdk.WindowState.MAXIMIZED, "maximize")):
            if event.changed_mask & flag:
                on = bool(event.new_window_state & flag)
                if name == "minimize":
                    self.record.window["minimized"] = on
                if self.listening:
                    self.record.effect("window", name if on else "restore")

    def closing(self, *_):
        if self.stubborn:
            self.record.effect("window", "close")
            return True
        Gtk.main_quit()

    def take_focus(self):
        """Do what a rude app does. Wayland does not let an app do this."""
        if X11:
            self.present_with_time(GdkX11.x11_get_server_time(self.get_window()))

    def at_home(self):
        now = self.record.window
        placed = all(now[key] == GEOMETRY[key] for key in PLACE)
        return placed and not now["minimized"] and not self.is_maximized() and not (X11 and self.is_active())

    def go_home(self, done):
        """Return to the first place and state without the focus, then call `done`."""
        self.stubborn = False
        if self.at_home():
            done()
            return
        if self.record.window["minimized"]:
            self.deiconify()
        if self.is_maximized():
            self.unmaximize()
        self.resize(GEOMETRY["width"], GEOMETRY["height"])
        self.move(GEOMETRY["x"], GEOMETRY["y"])
        if X11:
            self.bystander.stdin.write("\n")
            self.bystander.stdin.flush()
        end = time.monotonic() + GIVE_UP_S

        def poll():
            if not self.at_home() and time.monotonic() < end:
                return True
            GLib.timeout_add(SETTLE_MS, done)  # the last events of the window manager come before this
            return False
        GLib.timeout_add(20, poll)
