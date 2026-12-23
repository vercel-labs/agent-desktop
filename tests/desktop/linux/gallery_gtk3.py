#!/usr/bin/env python3
"""The gallery app for Linux with GTK 3: one real widget for each control and surface."""

import os
import shutil
import subprocess
import sys
import tempfile

# agent-desktop names an application after its executable, so run from a copy of Python with that name.
if __name__ == "__main__" and os.path.basename(os.readlink("/proc/self/exe")) != "Gallery":
    copy = os.path.join(os.environ.get("XDG_RUNTIME_DIR") or tempfile.mkdtemp(), "Gallery")
    if not os.path.exists(copy):
        shutil.copy(sys.executable, copy)
    os.execv(copy, [copy, os.path.abspath(__file__)])

import gi  # noqa: E402

for library in ("Gdk", "GdkX11", "Gtk"):
    gi.require_version(library, "3.0")
from gi.repository import Gdk, GdkX11, GLib, Gtk  # noqa: E402

from gallery_gtk3_parts import Scrolls, cover, drag_pair, named, pad, swatch  # noqa: E402
from protocol import Protocol  # noqa: E402

CHOICES, TABS = ("Alpha", "Beta", "Gamma"), ("tab one", "tab two")
CONTROLS = ("push,check,one,two,tab one,tab two,stepper,slider,choice,field,secret,notes,link,branch,items,"
            "fold,off,late,source,target,tool,menu item,opener,pad,wide,swatch").split(",")
SURFACES = ["sheet", "alert", "popover", "menu", "twin", "cover"]
HOME, SIZE, SETTLE_MS = (80, 80), (900, 600), 500
TRUE = "true".__eq__


class Gallery:
    toolkit = "gtk3"

    def __init__(self):
        self.protocol = Protocol(self, CONTROLS, SURFACES)
        self.effect, self.open_surfaces, self.values = self.protocol.effect, {}, {}
        self.widgets, self.scrolls, self.quiet_until = {}, Scrolls(self.effect), 0
        self.win = Gtk.Window(title="Gallery", decorated=False, focus_on_map=False)
        self.x11 = isinstance(self.win.get_display(), GdkX11.X11Display)
        Gtk.Settings.get_default().set_property("gtk-menu-bar-accel", "")  # F10 is a key for the pad
        self.build()
        self.win.connect("notify::is-active", self.focused, "window")
        self.win.connect("destroy", lambda *_: os._exit(0))  # the app ends with its window

    def button(self, name):
        return self.pressed(named(Gtk.Button(label=name), name), "clicked", name)

    def item(self, name):
        return self.pressed(named(Gtk.MenuItem(label=name), name), "activate", name)

    def pressed(self, widget, signal, name):
        widget.connect(signal, lambda *_: self.effect(name, "press"))
        return widget

    def changed(self, control):
        """A signal of a widget. GTK can send one twice, so only a new value counts."""
        value = self.values[control][0]()
        if control not in self.protocol.values or value != self.protocol.values[control]:
            self.effect(control, "value", value)

    def value(self, control, read, write, start, *signals):
        for widget, signal in signals:
            widget.connect(signal, lambda *_: self.changed(control))
        self.values[control] = (read, write, start)
        self.changed(control)

    def add(self, column, name, widget):
        self.widgets[name] = named(widget, name)
        column.add(widget)
        return widget

    def build(self):
        root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        bar, actions, menu = Gtk.MenuBar(), Gtk.MenuItem(label="Actions"), Gtk.Menu()
        menu.add(self.item("menu item"))
        actions.set_submenu(menu)
        bar.add(actions)
        root.add(bar)
        toolbar, tool = Gtk.Toolbar(toolbar_style=Gtk.ToolbarStyle.TEXT), Gtk.ToolButton(label="tool")
        named(tool.get_child(), "tool")
        toolbar.insert(self.pressed(tool, "clicked", "tool"), -1)
        root.add(toolbar)
        columns = Gtk.Box(spacing=20, homogeneous=True, border_width=10)
        root.add(columns)
        left, middle, right = (Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6) for _ in range(3))
        for column, fill in ((left, self.build_left), (middle, self.build_middle), (right, self.build_right)):
            columns.add(column)
            fill(column)
        self.win.add(root)

    def build_left(self, column):
        push = self.add(column, "push", self.button("push"))
        push.get_accessible().set_description("pushes once")
        self.context = Gtk.Menu()
        self.context.connect("hide", lambda *_: self.open_surfaces.pop("menu", None))
        self.context.add(self.item("menu ok"))
        self.context.show_all()
        def popup(event):
            return self.effect("menu", "open") or self.context.popup_at_pointer(event) or True
        push.connect("button-press-event", lambda _, event: event.button == 3 and popup(event))
        push.connect("popup-menu", lambda *_: popup(None))
        check = self.add(column, "check", Gtk.CheckButton(label="check"))
        self.value("check", check.get_active, lambda v: check.set_active(TRUE(v)), "false", (check, "toggled"))
        one = self.add(column, "one", Gtk.RadioButton.new_with_label(None, "one"))
        two = self.add(column, "two", Gtk.RadioButton.new_with_label_from_widget(one, "two"))
        self.value("radio", lambda: "two" if two.get_active() else "one",
                   lambda v: (two if v == "two" else one).set_active(True), "one", (two, "toggled"))
        tabs = Gtk.Notebook()
        for name in TABS:
            tabs.append_page(Gtk.Label(label=name.replace("tab", "page")), named(Gtk.Label(label=name), name))
        column.add(tabs)
        self.value("tabs", lambda: TABS[max(tabs.get_current_page(), 0)],
                   lambda v: tabs.set_current_page(TABS.index(v)), "tab one")
        tabs.connect_after("switch-page", lambda *_: self.changed("tabs"))
        stepper = self.add(column, "stepper", Gtk.SpinButton.new_with_range(0, 10, 1))
        slider = self.add(column, "slider", Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL, 0, 100, 1))
        for name, widget in (("stepper", stepper), ("slider", slider)):
            read, write = (lambda w=widget: round(w.get_value())), (lambda v, w=widget: w.set_value(int(v)))
            self.value(name, read, write, "0", (widget, "value-changed"))
        choice = self.add(column, "choice", Gtk.ComboBoxText())
        for text in CHOICES:
            choice.append_text(text)
        choice.set_active(0)
        self.value("choice", choice.get_active_text, lambda v: choice.set_active(CHOICES.index(v)), "Alpha",
                   (choice, "changed"))
        self.add(column, "off", self.button("off")).set_sensitive(False)
        self.late = self.add(column, "late", self.button("late"))
        self.late.set_no_show_all(True)
        opener = self.add(column, "opener", self.button("opener"))
        opener.connect("clicked", lambda *_: self.open("sheet", lambda: False))

    def build_middle(self, column):
        for name in ("field", "secret"):
            entry = self.add(column, name, Gtk.Entry(visibility=name == "field"))
            self.value(name, entry.get_text, entry.set_text, "", (entry, "changed"))
        self.widgets["field"].set_placeholder_text("type here")
        self.widgets["field"].connect("activate", lambda *_: self.effect("field", "key", "return"))
        notes = self.widgets["notes"] = named(Gtk.TextView(), "notes")
        column.add(Gtk.ScrolledWindow(child=notes, min_content_height=60, shadow_type=Gtk.ShadowType.IN))
        text = notes.get_buffer()
        self.value("notes", lambda: text.get_text(*text.get_bounds(), True), text.set_text, "", (text, "changed"))
        link = self.add(column, "link", Gtk.LinkButton.new_with_label("https://example.com/gallery", "link"))
        link.connect("activate-link", lambda *_: self.effect("link", "press") or True)
        fold = self.add(column, "fold", Gtk.Expander(label="fold", child=Gtk.Label(label="folded")))
        fold.set_halign(Gtk.Align.START)  # GTK 3 takes a click only on the title
        self.value("fold", fold.get_expanded, lambda v: fold.set_expanded(TRUE(v)), "false",
                   (fold, "notify::expanded"))
        drag_pair(self.effect, *(self.add(column, name, self.button(name)) for name in ("source", "target")))
        self.add(column, "pad", pad(self.protocol))

    def build_right(self, column):
        store = Gtk.TreeStore(str)
        store.append(store.append(None, ["branch"]), ["leaf"])
        tree = Gtk.TreeView(model=store, headers_visible=False)
        tree.append_column(Gtk.TreeViewColumn("name", Gtk.CellRendererText(), text=0))
        column.add(tree)
        first = Gtk.TreePath.new_first()
        self.value("branch", lambda: tree.row_expanded(first),
                   lambda v: tree.expand_row(first, False) if TRUE(v) else tree.collapse_row(first), "false",
                   (tree, "row-expanded"), (tree, "row-collapsed"))
        self.widgets["branch"] = tree
        self.items = named(Gtk.ListBox(), "items")
        for number in range(1, 51):
            self.items.add(named(Gtk.ListBoxRow(child=Gtk.Label(label=f"item {number}")), f"item {number}"))
        self.value("items", lambda: (row := self.items.get_selected_row()) and f"item {row.get_index() + 1}" or "",
                   lambda v: self.items.select_row(self.items.get_row_at_index(int(v.split()[-1]) - 1) if v else None),
                   "", (self.items, "row-selected"))
        self.scrolls.add(column, "items", self.items, self.items.get_row_at_index(0), "height", 150)
        cells = Gtk.Box()
        for number in range(1, 31):
            cells.add(named(Gtk.Button(label=f"cell {number}", width_request=56), f"cell {number}"))
        self.widgets["wide"] = named(cells, "wide")
        self.scrolls.add(column, "wide", cells, cells.get_children()[0], "width", 50)
        column.add(swatch())

    def focused(self, window, _, name):
        if window.is_active() and GLib.get_monotonic_time() > self.quiet_until:
            self.effect(name, "focus")

    def settle(self, done):
        """Answer when the screen is ready. A focus change before then is work of the app."""
        self.quiet_until = GLib.get_monotonic_time() + SETTLE_MS * 1000
        GLib.timeout_add(SETTLE_MS, done)

    def start(self):
        # On X11 a second window holds the focus.
        if self.x11:
            script = os.path.join(os.path.dirname(os.path.abspath(__file__)), "bystander.py")
            self.bystander = subprocess.Popen([shutil.which("python3"), script], text=True,
                                              stdin=subprocess.PIPE, stdout=subprocess.PIPE)
            self.bystander.stdout.readline()
        self.win.show_all()
        self.later(SETTLE_MS, lambda: self.home() or self.later(SETTLE_MS, self.protocol.serve))

    def home(self):
        self.win.deiconify()
        self.win.unmaximize()
        self.win.resize(*SIZE)
        self.win.move(*HOME)
        if self.x11:  # the other window takes the focus
            self.bystander.stdin.write("\n")
            self.bystander.stdin.flush()

    def window(self):
        (width, height), state = self.win.get_size(), self.win.get_window().get_state()
        place = {"width": width, "height": height, "minimized": bool(state & Gdk.WindowState.ICONIFIED)}
        if self.x11:  # Wayland tells no app where its window is
            place.update(zip(("x", "y"), self.win.get_position()))
        return place

    def later(self, milliseconds, work):
        GLib.timeout_add(milliseconds, lambda: work() and False)

    def set(self, control, value, done):
        if control == "late":
            apply = self.late.set_visible if value in ("shown", "hidden") else self.late.set_sensitive
            apply({"shown": True, "hidden": False, "enabled": True, "disabled": False}[value])
            return done()
        if control == "focus":
            self.widgets[value].grab_focus()
        elif control == "window" and value == "front":
            self.win.present()
        else:
            self.values[control][1](value)
        self.settle(done)

    def reset(self, done):
        for name in list(self.open_surfaces):
            self.dismiss(name)
        self.context.popdown()
        self.widgets["choice"].popdown()
        self.win.get_children()[0].get_children()[0].cancel()  # the menu bar
        for _, write, start in self.values.values():
            write(start)
        self.late.hide()
        self.late.set_sensitive(True)
        self.scrolls.reset()
        self.win.set_focus(None)
        self.home()
        self.settle(done)

    def open(self, name, done):
        if name not in self.open_surfaces:
            self.open_surfaces[name] = self.show(name)
        self.settle(done)

    def close(self, name, done):
        if name not in SURFACES:
            raise KeyError(name)
        self.dismiss(name)
        self.settle(done)

    def dismiss(self, name):
        self.open_surfaces.pop(name, lambda: None)()

    def show(self, name):
        if name not in SURFACES:
            raise KeyError(name)
        if name == "menu":
            self.context.popup_at_widget(self.widgets["push"], Gdk.Gravity.SOUTH_WEST, Gdk.Gravity.NORTH_WEST, None)
            return self.context.popdown
        button = self.button(f"{name} ok")
        if name == "popover":
            surface = Gtk.Popover(relative_to=self.widgets["link"], child=button)
            surface.connect("closed", lambda *_: self.dismiss("popover"))
            button.show()
            surface.popup()
            return surface.destroy
        if name == "cover":
            surface = cover(self.win, self.widgets["push"], button)
        elif name == "twin":
            surface = Gtk.Window(title="Gallery", transient_for=self.win, child=button, default_width=300)
            surface.connect("notify::is-active", self.focused, "twin")
        else:
            make = (lambda **k: Gtk.MessageDialog(text="alert", **k)) if name == "alert" else Gtk.Dialog
            surface = make(transient_for=self.win, modal=True, title=name)
            surface.get_content_area().add(button)
            button.connect("clicked", lambda *_: self.dismiss(name))
        surface.connect("delete-event", lambda *_: self.dismiss(name))
        surface.set_focus_on_map(False)
        surface.show_all()
        return surface.destroy


if __name__ == "__main__":
    Gallery().start()
    Gtk.main()
