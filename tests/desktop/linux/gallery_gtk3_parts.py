"""The custom area, the scroll areas, the drag pair and the cover window of the GTK 3 gallery."""

import gi

for library in ("Gdk", "GdkPixbuf", "Gtk"):
    gi.require_version(library, "3.0" if library != "GdkPixbuf" else "2.0")
from gi.repository import Gdk, GdkPixbuf, Gtk  # noqa: E402

DRAG = [Gtk.TargetEntry.new("text/plain", Gtk.TargetFlags.SAME_APP, 0)]
MODS = (("ctrl", Gdk.ModifierType.CONTROL_MASK), ("alt", Gdk.ModifierType.MOD1_MASK),
        ("shift", Gdk.ModifierType.SHIFT_MASK), ("cmd", Gdk.ModifierType.SUPER_MASK | Gdk.ModifierType.MOD4_MASK))
STEPS = {Gdk.ScrollDirection.UP: (0, 1), Gdk.ScrollDirection.DOWN: (0, -1),
         Gdk.ScrollDirection.LEFT: (-1, 0), Gdk.ScrollDirection.RIGHT: (1, 0)}


def named(widget, name):
    widget.get_accessible().set_name(name)
    return widget


def pad(protocol):
    """A focusable area of 200 x 100 that records keys, clicks and the wheel."""

    def received(widget, event):
        held = "".join(f"{name}+" for name, mask in MODS if event.state & mask)
        if event.type == Gdk.EventType.SCROLL:
            protocol.wheel(held, *STEPS[event.direction])
        elif event.type == Gdk.EventType.BUTTON_PRESS:
            widget.grab_focus()
            protocol.effect("pad", "click", held + ("left", "middle", "right")[event.button - 1])
        elif event.type == Gdk.EventType.KEY_PRESS and not Gdk.keyval_name(event.keyval).endswith(("_L", "_R")):
            char = chr(Gdk.keyval_to_unicode(event.keyval))
            key = char if char.isprintable() and char.strip() else Gdk.keyval_name(event.keyval)
            protocol.effect("pad", "key", held + key.lower().replace("iso_left_", ""))
        return True

    area = Gtk.EventBox(can_focus=True, halign=Gtk.Align.START, width_request=200, height_request=100)
    area.add_events(Gdk.EventMask.SCROLL_MASK)
    for signal in ("button-press-event", "scroll-event", "key-press-event"):
        area.connect(signal, received)
    return area


def drag_pair(effect, source, target):
    source.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, DRAG, Gdk.DragAction.COPY)
    source.connect("drag-data-get", lambda _, __, data, *___: data.set_text("source", -1))
    target.drag_dest_set(Gtk.DestDefaults.ALL, DRAG, Gdk.DragAction.COPY)
    target.connect("drag-data-received", lambda *a: effect("target", "drop", a[4].get_text()))


class Scrolls:
    """Scroll areas that record the first child that shows."""

    def __init__(self, effect):
        self.effect, self.firsts, self.adjustments = effect, {}, []

    def add(self, column, name, content, child, side, height):
        area = Gtk.ScrolledWindow(child=content, min_content_height=height, max_content_height=height)
        adjustment = area.get_vadjustment() if side == "height" else area.get_hadjustment()
        adjustment.connect("value-changed", self.scrolled, name, child, side)
        self.adjustments.append(adjustment)
        column.add(area)

    def scrolled(self, adjustment, name, child, side):
        first = int(adjustment.get_value() // max(getattr(child.get_allocation(), side), 1)) + 1
        if first != self.firsts.get(name, 1):
            self.firsts[name] = first
            self.effect(name, "scroll", first)

    def reset(self):
        for adjustment in self.adjustments:
            adjustment.set_value(0)
        self.firsts.clear()


def swatch():
    color = GdkPixbuf.Pixbuf.new(GdkPixbuf.Colorspace.RGB, False, 8, 60, 40)
    color.fill(0xC81EC8FF)
    return Gtk.Image(pixbuf=color, halign=Gtk.Align.START)


def cover(window, anchor, button):
    """A popup window, which stays above, with the place and size of `anchor`."""
    surface = Gtk.Window(type=Gtk.WindowType.POPUP, transient_for=window, child=button)
    (x, y), size = anchor.translate_coordinates(window, 0, 0), anchor.get_allocation()
    surface.set_size_request(size.width, size.height)
    surface.move(window.get_position()[0] + x, window.get_position()[1] + y)
    return surface
