"""The widgets of the GTK 4 gallery that need code of their own: the pad, the drag, and the scrolled rows.

Import this after `gi.require_version`. `named(widget, name)` sets the accessible name of a widget and returns it.
"""

from gi.repository import Gdk, GObject, Gtk

MODIFIERS = {"ctrl": Gdk.ModifierType.CONTROL_MASK, "alt": Gdk.ModifierType.ALT_MASK,
             "shift": Gdk.ModifierType.SHIFT_MASK, "cmd": Gdk.ModifierType.SUPER_MASK | Gdk.ModifierType.META_MASK}
BUTTONS = {1: "left", 2: "middle", 3: "right"}


def held(controller):
    state = controller.get_current_event_state()
    return "".join(f"{name}+" for name, mask in MODIFIERS.items() if state & mask)


class Pad(Gtk.Box):
    def __init__(self, protocol):
        super().__init__(accessible_role=Gtk.AccessibleRole.GROUP, focusable=True, halign=Gtk.Align.START,
                         width_request=200, height_request=100, css_classes=["frame"])
        self.protocol = protocol
        keys, click = Gtk.EventControllerKey(), Gtk.GestureClick(button=0)
        wheel = Gtk.EventControllerScroll(flags=Gtk.EventControllerScrollFlags.BOTH_AXES)
        keys.connect("key-pressed", self.key)
        click.connect("pressed", self.click)
        wheel.connect("scroll", self.wheel)
        for controller in (keys, click, wheel):
            self.add_controller(controller)

    def key(self, controller, keyval, *_):
        if not controller.get_current_event().is_modifier():
            name = Gdk.keyval_name(keyval).lower().replace("iso_left_tab", "tab")
            char = chr(Gdk.keyval_to_unicode(keyval))
            key = char.lower() if char.isprintable() and char != " " else name
            self.protocol.effect("pad", "key", held(controller) + key)
        return True

    def click(self, gesture, *_):
        self.grab_focus()
        self.protocol.effect("pad", "click", held(gesture) + BUTTONS[gesture.get_current_button()])

    def wheel(self, controller, columns, lines):
        self.protocol.wheel(held(controller), columns, -lines)  # GTK counts down as positive
        return True


def drag_and_drop(source, target, effect):
    drag = Gtk.DragSource(propagation_phase=Gtk.PropagationPhase.CAPTURE)  # before the click of the button
    drag.connect("prepare", lambda *_: Gdk.ContentProvider.new_for_value("source"))
    source.add_controller(drag)
    drop = Gtk.DropTarget.new(GObject.TYPE_STRING, Gdk.DragAction.COPY)
    drop.connect("drop", lambda _, value, *__: effect("target", "drop", value) or True)
    target.add_controller(drop)


class Scrolled(Gtk.ScrolledWindow):
    """A scroll area of `count` equal parts. A new first visible part is an effect."""

    def __init__(self, control, count, effect, **options):
        super().__init__(**options)
        self.control, self.count, self.effect, self.first = control, count, effect, 1
        across = control == "wide"
        self.adjustment = self.get_hadjustment() if across else self.get_vadjustment()
        self.adjustment.connect("value-changed", self.scrolled)

    def scrolled(self, adjustment):
        first = int(adjustment.get_value() // max(adjustment.get_upper() / self.count, 1)) + 1
        if first != self.first:
            self.first = first
            self.effect(self.control, "scroll", first)

    def to_start(self):
        self.adjustment.set_value(0)
        self.first = 1


class Items(Scrolled):
    def __init__(self, named, effect):
        super().__init__("items", 50, effect, min_content_height=200, max_content_height=200)
        self.rows = named(Gtk.ListBox(), "items")
        for number in range(1, 51):
            self.rows.append(named(Gtk.ListBoxRow(child=Gtk.Label(label=f"item {number}")), f"item {number}"))
        self.rows.connect("row-selected",
                          lambda _, row: row and effect("items", "value", f"item {row.get_index() + 1}"))
        self.set_child(self.rows)

    def select(self, value):
        self.rows.select_row(self.rows.get_row_at_index(int(value.split()[-1]) - 1))


class Wide(Scrolled):
    def __init__(self, named, effect):
        super().__init__("wide", 30, effect, max_content_width=280, halign=Gtk.Align.START,
                         propagate_natural_width=True)
        # a scroll area takes no name in the tree; its content, as a group, does
        cells = named(Gtk.Box(accessible_role=Gtk.AccessibleRole.GROUP, homogeneous=True), "wide")
        for number in range(1, 31):
            cells.append(named(Gtk.Button(label=f"cell {number}", width_request=56), f"cell {number}"))
        self.set_child(cells)
