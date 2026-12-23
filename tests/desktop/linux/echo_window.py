#!/usr/bin/env python3
"""Show in the window title what a launch passed to this program. The program ends by itself."""

import os
import sys

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import GLib, Gtk  # noqa: E402

args = sys.argv[1:]
seen = f"echo args={','.join(args)} env={os.getenv('ECHO_VAR', '-')} cwd={os.getcwd()}"
if "silent" not in args:  # "silent": no window, so that the launch has to reach its time limit
    window = Gtk.Window(title=seen)
    window.add(Gtk.Label(label=seen))
    window.show_all()
GLib.timeout_add(4000, Gtk.main_quit)
Gtk.main()
