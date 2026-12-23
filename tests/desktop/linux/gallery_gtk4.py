#!/usr/bin/env python3
"""The gallery app for Linux with GTK 4: one real widget for each control and surface."""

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

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
gi.require_version("GdkX11", "4.0")
from gi.repository import Gdk, GdkX11, Gio, GLib, Gtk  # noqa: E402

from gallery_gtk4_parts import Items, Pad, Wide, drag_and_drop  # noqa: E402
from protocol import Protocol  # noqa: E402

CHOICES = ["Alpha", "Beta", "Gamma"]
CONTROLS = ("push,check,one,two,tab one,tab two,stepper,slider,choice,field,secret,notes,link,branch,items,fold,off,"
            "late,source,target,tool,menu item,opener,pad,wide,swatch").split(",")
SURFACES = ["sheet", "alert", "popover", "menu", "twin"]
HOME, SIZE, SETTLE_MS = "80 80", (900, 600), 500
DIALOGS = {"sheet": Gtk.AccessibleRole.DIALOG, "alert": Gtk.AccessibleRole.ALERT_DIALOG}
HERE = os.path.dirname(os.path.abspath(__file__))
CSS = b".swatch { background: #C81EC8; }"


def popovers(widget):
    child = widget.get_first_child()
    while child:
        yield from [child] if isinstance(child, Gtk.Popover) else popovers(child)
        child = child.get_next_sibling()


class Gallery:
    toolkit = "gtk4"

    def __init__(self):
        self.protocol = Protocol(self, CONTROLS, SURFACES)
        self.effect = self.protocol.effect
        self.open_surfaces, self.setters, self.widgets = {}, {}, {}
        self.hushed = 0
        self.win = Gtk.Window(title="Gallery", decorated=False)
        self.win.set_default_size(*SIZE)
        self.win.connect("close-request", lambda *_: os._exit(0))  # the app ends with its window
        self.x11 = isinstance(self.win.get_display(), GdkX11.X11Display)
        self.build()
        self.watch(self.win, "window")

    def hush(self):
        """The app itself moves the focus now, so an active window is no effect for a moment."""
        self.hushed = GLib.get_monotonic_time() + SETTLE_MS * 1000

    def watch(self, window, control):
        window.connect("notify::is-active", lambda *_: window.is_active() and GLib.get_monotonic_time() > self.hushed
                       and self.effect(control, "focus"))

    def named(self, widget, name):
        widget.update_property([Gtk.AccessibleProperty.LABEL], [name])
        self.widgets[name] = widget
        return widget

    def button(self, name, **options):
        widget = self.named(Gtk.Button(label=name, **options), name)
        widget.connect("clicked", lambda *_: self.effect(name, "press"))
        return widget

    def value(self, widget, control, signal, read, write, start):
        widget.connect(signal, lambda *_: self.effect(control, "value", read()))
        self.setters[control] = (write, start)
        return widget

    def build(self):
        root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        actions, bar, submenu = Gio.SimpleActionGroup(), Gio.Menu(), Gio.Menu()
        for action, name in (("item", "menu item"), ("menu", "menu ok")):
            entry = Gio.SimpleAction.new(action, None)
            entry.connect("activate", lambda _, __, n=name: self.effect(n, "press"))
            actions.add_action(entry)
        self.win.insert_action_group("gallery", actions)
        submenu.append("menu item", "gallery.item")
        bar.append_submenu("Actions", submenu)
        root.append(Gtk.PopoverMenuBar.new_from_model(bar))
        toolbar = Gtk.Box(css_classes=["toolbar"])  # GTK 4 has no toolbar widget; this is its toolbar
        toolbar.append(self.button("tool"))
        root.append(toolbar)
        root.append(columns := Gtk.Box(spacing=20, margin_start=10, margin_end=10))
        for fill in (self.build_left, self.build_middle, self.build_right):
            columns.append(column := Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6, hexpand=True))
            fill(column)
        self.win.set_child(root)

    def build_left(self, column):
        self.push = self.button("push")
        self.push.update_property([Gtk.AccessibleProperty.DESCRIPTION], ["pushes once"])
        (menu := Gio.Menu()).append("menu ok", "gallery.menu")
        self.context = Gtk.PopoverMenu.new_from_model(menu)
        self.context.set_parent(self.push)
        self.context.connect("closed", lambda *_: self.open_surfaces.pop("menu", None))
        click = Gtk.GestureClick(button=3)
        click.connect("pressed", lambda *_: (self.effect("menu", "open"), self.context.popup()))
        self.push.add_controller(click)
        check = self.named(Gtk.CheckButton(label="check"), "check")
        self.value(check, "check", "toggled", check.get_active, lambda v: check.set_active(v == "true"), "false")
        one, two = (self.named(Gtk.CheckButton(label=n, accessible_role=Gtk.AccessibleRole.RADIO), n)
                    for n in ("one", "two"))
        two.set_group(one)
        for name, radio in (("one", one), ("two", two)):
            radio.connect("toggled", lambda w, n=name: w.get_active() and self.effect("radio", "value", n))
        self.setters["radio"] = (lambda v: (two if v == "two" else one).set_active(True), "one")
        tabs = Gtk.Notebook()
        for number in ("one", "two"):
            label = self.named(Gtk.Label(label=f"tab {number}"), f"tab {number}")
            tabs.append_page(Gtk.Label(label=f"page {number}"), label)
        tabs.connect("switch-page", lambda _, __, i: self.effect("tabs", "value", ("tab one", "tab two")[i]))
        self.setters["tabs"] = (lambda v: tabs.set_current_page(("tab one", "tab two").index(v)), "tab one")
        stepper = self.named(Gtk.SpinButton.new_with_range(0, 10, 1), "stepper")
        self.value(stepper, "stepper", "value-changed", stepper.get_value_as_int,
                   lambda v: stepper.set_value(int(v)), 0)
        slider = self.named(Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL, 0, 100, 1), "slider")
        self.value(slider, "slider", "value-changed", lambda: round(slider.get_value()),
                   lambda v: slider.set_value(int(v)), 0)
        choice = self.named(Gtk.DropDown.new_from_strings(CHOICES), "choice")
        self.value(choice, "choice", "notify::selected", lambda: CHOICES[choice.get_selected()],
                   lambda v: choice.set_selected(CHOICES.index(v)), "Alpha")
        off, self.late = self.button("off", sensitive=False), self.button("late", visible=False)
        for widget in (self.push, check, one, two, tabs, stepper, slider, choice, off, self.late):
            column.append(widget)

    def build_middle(self, column):
        for name, widget in (("field", Gtk.Entry(placeholder_text="type here")), ("secret", Gtk.PasswordEntry())):
            self.named(widget, name)
            self.value(widget, name, "notify::text", widget.get_text, widget.set_text, "")
            widget.connect("activate", lambda _, n=name: n == "field" and self.effect(n, "key", "return"))
            column.append(widget)
        notes = self.named(Gtk.TextView(height_request=60), "notes")
        buffer = notes.get_buffer()
        self.value(buffer, "notes", "changed", lambda: buffer.get_text(*buffer.get_bounds(), True), buffer.set_text, "")
        link = self.named(Gtk.LinkButton.new_with_label("https://example.com/gallery", "link"), "link")
        link.connect("activate-link", lambda *_: self.effect("link", "press") or True)
        fold = self.named(Gtk.Expander(label="fold", child=Gtk.Label(label="folded")), "fold")
        self.value(fold, "fold", "notify::expanded", fold.get_expanded,
                   lambda v: fold.set_expanded(v == "true"), "false")
        source, target = self.button("source"), self.button("target")
        drag_and_drop(source, target, self.effect)
        for widget in (notes, link, fold, source, target, self.named(Pad(self.protocol), "pad")):
            column.append(widget)

    def build_right(self, column):
        roots, leaves = Gtk.StringList.new(["branch"]), lambda: Gtk.StringList.new(["leaf"])
        tree = Gtk.TreeListModel.new(roots, False, False,
                                     lambda item: leaves() if item.get_string() == "branch" else None)
        factory = Gtk.SignalListItemFactory()
        factory.connect("setup", lambda _, item: item.set_child(Gtk.TreeExpander(child=Gtk.Label(xalign=0))))
        def bind(_, item):
            expander, name = item.get_child(), item.get_item().get_item().get_string()
            expander.set_list_row(item.get_item())
            expander.get_child().set_label(name)
            self.named(expander, name)
        factory.connect("bind", bind)
        branch = tree.get_row(0)
        self.value(branch, "branch", "notify::expanded", branch.get_expanded,
                   lambda v: branch.set_expanded(v == "true"), "false")
        column.append(Gtk.ListView.new(Gtk.SingleSelection(model=tree, autoselect=False), factory))
        self.items = Items(self.named, self.effect)
        opener = self.button("opener")
        opener.connect("clicked", lambda *_: self.hush() or self.open_surfaces.setdefault("sheet", self.show("sheet")))
        (provider := Gtk.CssProvider()).load_from_data(CSS)
        Gtk.StyleContext.add_provider_for_display(self.win.get_display(), provider, 600)
        swatch = Gtk.Box(css_classes=["swatch"], width_request=60, height_request=40, halign=Gtk.Align.START)
        self.wide = Wide(self.named, self.effect)
        for widget in (self.items, opener, self.wide, swatch):
            column.append(widget)

    def start(self):
        if self.x11:  # no focus on map, and a second window of the runner holds the focus
            self.bystander = subprocess.Popen([shutil.which("python3"), os.path.join(HERE, "bystander.py")], text=True,
                                              stdin=subprocess.PIPE, stdout=subprocess.PIPE)
            self.bystander.stdout.readline()
        self.show_quietly(self.win)
        GLib.timeout_add(SETTLE_MS, self.home, self.protocol.serve)

    def show_quietly(self, window):
        if self.x11:  # the window manager gives a new window with this user time no focus
            window.realize()
            subprocess.run(["xprop", "-id", str(window.get_surface().get_xid()), "-f",
                            "_NET_WM_USER_TIME", "32c", "-set", "_NET_WM_USER_TIME", "0"], check=False)
        window.set_visible(True)

    def home(self, done):
        def restore():
            self.win.set_default_size(*SIZE)
            if self.x11:
                xid = str(self.win.get_surface().get_xid())
                subprocess.run(["xdotool", "windowsize", xid, *map(str, SIZE), "windowmove", xid, *HOME.split()], check=False)
                self.bystander.stdin.write("\n")
                self.bystander.stdin.flush()
            GLib.timeout_add(SETTLE_MS, done)

        def unmaximized(window, _):
            if not window.is_maximized():
                window.disconnect(handler)
                GLib.idle_add(restore)

        if self.win.get_surface().get_state() & Gdk.ToplevelState.MINIMIZED:
            self.win.unminimize()
        if self.win.is_maximized():
            handler = self.win.connect("notify::maximized", unmaximized)
            self.win.unmaximize()
        else:
            restore()

    def window(self):
        surface = self.win.get_surface()
        state = {"width": self.win.get_width(), "height": self.win.get_height(),
                 "minimized": bool(surface.get_state() & Gdk.ToplevelState.MINIMIZED)}
        if self.x11:  # Wayland tells no app where its window is
            found = subprocess.check_output(f"xdotool getwindowgeometry --shell {surface.get_xid()}".split(), text=True)
            place = dict(line.split("=") for line in found.split())
            state.update(x=int(place["X"]), y=int(place["Y"]))
        return state

    def later(self, milliseconds, work):
        GLib.timeout_add(milliseconds, lambda: work() and False)

    def set(self, control, value, done):
        if control == "late":
            apply = self.late.set_visible if value in ("shown", "hidden") else self.late.set_sensitive
            apply({"shown": True, "hidden": False, "enabled": True, "disabled": False}[value])
            return done()
        self.hush()
        if control == "focus":
            self.widgets[value].grab_focus()
        elif control == "window" and value == "front":
            self.win.present()
        elif control == "items":
            self.items.select(value)
        else:
            self.setters[control][0](value)
        GLib.timeout_add(100, done)

    def reset(self, done):
        self.hush()
        for name in list(self.open_surfaces):
            self.open_surfaces.pop(name)()
        for popover in list(popovers(self.win)):
            popover.popdown()
        for write, start in self.setters.values():
            write(start)
        self.late.set_visible(False)
        self.late.set_sensitive(True)
        self.items.rows.unselect_all()
        self.items.to_start()
        self.wide.to_start()
        self.protocol.values.clear()
        self.win.set_focus(None)
        self.home(done)

    def open(self, name, done):
        self.hush()
        if name not in self.open_surfaces:
            self.open_surfaces[name] = self.show(name)
        GLib.timeout_add(SETTLE_MS, done)

    def show(self, name):
        if name == "menu":
            self.context.popup()
            return self.context.popdown
        if name == "popover":
            (popover := Gtk.Popover(child=self.button("popover ok"))).set_parent(self.widgets["link"])
            popover.connect("closed", lambda *_: self.open_surfaces.pop(name, None) and GLib.idle_add(popover.unparent))
            popover.popup()
            return popover.unparent
        if name == "twin":
            surface = Gtk.Window(title="Gallery", default_width=300, default_height=150, child=self.button("twin ok"))
            self.watch(surface, "twin")
            surface.connect("close-request", lambda *_: self.open_surfaces.pop(name, None) and False)
            self.show_quietly(surface)
            return surface.destroy
        # the sheet and the alert are dialogs that their button closes
        surface = Gtk.Dialog(title=name, transient_for=self.win, modal=True, accessible_role=DIALOGS[name])
        surface.add_button(f"{name} ok", Gtk.ResponseType.OK)

        def answered(_, code):
            if code == Gtk.ResponseType.OK:
                self.effect(f"{name} ok", "press")
            self.hush()
            self.open_surfaces.pop(name, lambda: None)()
        surface.connect("response", answered)
        surface.set_visible(True)
        return surface.destroy

    def close(self, name, done):
        SURFACES.index(name)  # an unknown surface is an error
        self.hush()
        self.open_surfaces.pop(name, lambda: None)()
        GLib.timeout_add(SETTLE_MS, done)


if __name__ == "__main__":
    Gallery().start()
    GLib.MainLoop().run()
