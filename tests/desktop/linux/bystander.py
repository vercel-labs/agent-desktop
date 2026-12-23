"""A second window for X11. It takes the focus for each input line, so that a stolen focus shows."""

import sys

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("GdkX11", "3.0")
from gi.repository import GdkX11, GLib, Gtk  # noqa: E402


def take_focus(*_):
    if not sys.stdin.readline():
        Gtk.main_quit()
        return False
    window.present_with_time(GdkX11.x11_get_server_time(window.get_window()))
    return True


def ready(*_):
    window.disconnect(first_focus)
    print("ready", flush=True)


window = Gtk.Window(title="Bystander")
window.move(900, 640)
first_focus = window.connect("focus-in-event", ready)
window.show()
GLib.io_add_watch(sys.stdin.fileno(), GLib.IO_IN | GLib.IO_HUP, take_focus)
Gtk.main()
