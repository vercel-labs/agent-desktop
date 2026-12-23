"""The controls of the Linux liar app, as plain GTK 3 widgets."""

import gi

gi.require_version("Atk", "1.0")
gi.require_version("Gdk", "3.0")
gi.require_version("Gtk", "3.0")
from gi.repository import Atk, Gdk, Gtk  # noqa: E402

CHOICES = ("Alpha", "Beta", "Gamma")
NO_PRESS = (0, 0, 0, 0)  # count, x, y, time


def combo():
    widget = Gtk.ComboBoxText()
    for text in CHOICES:
        widget.append_text(text)
    widget.set_active(0)
    return widget


KINDS = {  # constructor, signal, getter, setter
    "press": (lambda: Gtk.Button(label="press"), "clicked", None, None),
    "field": (Gtk.Entry, "changed", Gtk.Entry.get_text, Gtk.Entry.set_text),
    "check": (lambda: Gtk.CheckButton(label="check"), "toggled",
              Gtk.CheckButton.get_active, Gtk.CheckButton.set_active),
    "slider": (lambda: Gtk.Scale(adjustment=Gtk.Adjustment(upper=100, step_increment=1), draw_value=False),
               "value-changed", lambda w: round(w.get_value()), Gtk.Range.set_value),
    "choice": (combo, "changed", Gtk.ComboBoxText.get_active_text, lambda w, v: w.set_active(CHOICES.index(v))),
    "fold": (lambda: Gtk.Expander(label="fold", child=Gtk.Label(label="folded")), "notify::expanded",
             Gtk.Expander.get_expanded, Gtk.Expander.set_expanded),
}


def named(widget, name):
    widget.get_accessible().set_name(name)
    widget.show_all()
    return widget


class Pad:
    """A plain area that takes raw input."""

    def __init__(self, record):
        self.record, self.last_press = record, NO_PRESS
        self.widget = Gtk.EventBox(child=Gtk.Label(label="pad"), can_focus=True)
        self.widget.add_events(Gdk.EventMask.POINTER_MOTION_MASK | Gdk.EventMask.SCROLL_MASK
                               | Gdk.EventMask.ENTER_NOTIFY_MASK | Gdk.EventMask.BUTTON_RELEASE_MASK)
        for signal in ("button-press", "button-release", "motion-notify", "enter-notify", "scroll"):
            self.widget.connect(signal + "-event", self.received)
        self.widget.get_accessible().set_role(Atk.Role.PUSH_BUTTON)  # a role that gets a ref
        named(self.widget, "pad")

    def received(self, _, event):
        kind, types = event.type, Gdk.EventType
        if kind == types.BUTTON_PRESS and event.button == 3:
            self.record.effect("pad", "menu")
        elif kind == types.BUTTON_PRESS:  # count here, because GTK continues the clicks of the last case
            count = self.last_press[0] + 1 if event.time - self.last_press[3] < 400 else 1
            self.last_press = (count, event.x, event.y, event.time)
        elif kind == types.BUTTON_RELEASE:
            count, x, y, _ = self.last_press
            if event.button == 1 and abs(event.x - x) + abs(event.y - y) < 8:
                self.record.effect("pad", "click", count)
        elif kind == types.SCROLL:
            self.record.effect("pad", "wheel")
        elif kind == types.MOTION_NOTIFY and event.state & Gdk.ModifierType.BUTTON1_MASK:
            if not any(e["event"] == "drag" for e in self.record.effects):
                self.record.effect("pad", "drag")
        elif kind in (types.MOTION_NOTIFY, types.ENTER_NOTIFY):
            self.record.effect("pad", "hover")


class List:
    """Fifty rows in a scroll area that shows about five."""

    def __init__(self, record):
        self.record, self.quiet = record, False
        self.box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        for number in range(1, 51):
            row = Gtk.Button(label=f"row {number}")
            row.connect("clicked", lambda _, n=number: record.effect(f"row {n}", "press"))
            self.box.add(row)
        self.widget = Gtk.ScrolledWindow(child=self.box)
        self.widget.get_vadjustment().connect("value-changed", self.scrolled)
        named(self.widget, "list")

    def scrolled(self, adjustment):
        height = max(self.box.get_children()[0].get_allocated_height(), 1)
        first = int(adjustment.get_value() // height) + 1
        if not self.quiet and first != self.record.values["scroll"]:
            self.record.values["scroll"] = first
            self.record.effect("list", "scroll", first)

    def to_top(self):
        self.quiet = True
        self.widget.get_vadjustment().set_value(0)
        self.quiet = False
