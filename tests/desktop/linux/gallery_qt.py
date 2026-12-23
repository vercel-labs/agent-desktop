#!/usr/bin/env python3
"""The gallery app in Qt 6. It has no popover and no disclosure widget, because Qt Widgets has none."""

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

os.environ.setdefault("QT_LINUX_ACCESSIBILITY_ALWAYS_ON", "1")
os.environ.pop("AT_SPI_BUS_ADDRESS", None)  # with it, Qt 6.4 never turns accessibility on; without it, Qt asks

from PyQt6.QtCore import QEvent, Qt, QTimer, pyqtSignal  # noqa: E402
from PyQt6.QtWidgets import (  # noqa: E402
    QApplication, QCheckBox, QComboBox, QDialog, QLabel, QLineEdit, QListWidget, QMainWindow, QMenu,
    QMessageBox, QPlainTextEdit, QPushButton, QRadioButton, QScrollArea, QSlider, QSpinBox, QSystemTrayIcon,
    QTabWidget, QToolBar, QTreeWidget, QTreeWidgetItem, QVBoxLayout, QWidget)

from gallery_qt_parts import Drag, Pad, cover_window, tray_icon  # noqa: E402
from protocol import Protocol  # noqa: E402

CONTROLS = ["push", "check", "one", "two", "tab one", "tab two", "stepper", "slider", "choice", "field",
            "secret", "notes", "link", "branch", "items", "off", "late", "source", "target", "tool", "menu item",
            "opener", "pad", "wide", "swatch"]
SURFACES = ["sheet", "alert", "menu", "twin", "cover"]
START = {"check": False, "radio": "one", "tabs": "tab one", "stepper": 0, "slider": 0, "choice": "Alpha",
         "field": "", "secret": "", "notes": "", "branch": False, "items": ""}
CHOICES = ["Alpha", "Beta", "Gamma"]
X, Y, WIDTH, HEIGHT, SETTLE_MS = 80, 80, 900, 600, 300


class Gallery(QMainWindow):
    toolkit = "qt"

    asked = pyqtSignal(int, object)  # any thread can start a timer on the UI thread with it

    def __init__(self):
        super().__init__()
        self.setWindowTitle("Gallery")
        self.setWindowFlag(Qt.WindowType.FramelessWindowHint)
        self.setAttribute(Qt.WidgetAttribute.WA_ShowWithoutActivating)
        self.asked.connect(lambda ms, work: QTimer.singleShot(ms, work))
        self.later = self.asked.emit
        tray = ["tray"] if QSystemTrayIcon.isSystemTrayAvailable() else []
        self.protocol = Protocol(self, CONTROLS + tray, SURFACES)
        self.protocol.values.update(START)
        self.surfaces, self.bystander, self.widgets = {}, None, {}
        self.first, self.settling = {}, False
        self.body = QWidget()
        self.body.setFocusPolicy(Qt.FocusPolicy.StrongFocus)
        self.setCentralWidget(self.body)
        self.build()
        self.installEventFilter(self)
        if tray:
            self.tray = tray_icon(self, self.protocol.effect)
        if QApplication.platformName() == "xcb":  # it has the focus, and takes it back on reset
            script = os.path.join(os.path.dirname(os.path.abspath(__file__)), "bystander.py")
            self.bystander = subprocess.Popen([shutil.which("python3"), script], text=True,
                                              stdin=subprocess.PIPE, stdout=subprocess.PIPE)
            self.bystander.stdout.readline()

    def put(self, widget, name, x, y, width=240, height=32):
        widget.setParent(self.body)
        widget.setGeometry(x, y, width, height)
        widget.setAccessibleName(name)
        self.widgets[name] = widget
        return widget

    def eventFilter(self, watched, event):
        if event.type() == QEvent.Type.WindowActivate and not self.settling:
            self.protocol.effect("window" if watched is self else "twin", "focus")
        return False

    def scrolled(self, name, first):
        if first != self.first.get(name, 1):
            self.first[name] = first
            self.protocol.effect(name, "scroll", first)

    def button(self, button, name):
        button.clicked.connect(lambda: self.protocol.effect(name, "press"))
        if name in ("sheet ok", "alert ok"):  # the window that becomes active next is the work of the app
            button.clicked.connect(lambda: (setattr(self, "settling", True), self.settle(lambda: None)))
        button.setAccessibleName(name)
        return button

    def value(self, control, signal, read):
        signal.connect(lambda *_: self.protocol.effect(control, "value", read()))

    def build(self):
        effect = self.protocol.effect
        bar, toolbar = self.menuBar(), QToolBar()
        bar.setNativeMenuBar(False)
        bar.addMenu("Actions").addAction("menu item", lambda: effect("menu item", "press"))
        self.addToolBar(toolbar)
        toolbar.addAction("tool", lambda: effect("tool", "press"))

        self.push = self.button(self.put(QPushButton("push"), "push", 20, 10), "push")
        self.push.setAccessibleDescription("pushes once")
        self.push.setObjectName("push-id")
        self.push.setContextMenuPolicy(Qt.ContextMenuPolicy.CustomContextMenu)
        self.push.customContextMenuRequested.connect(lambda _: (effect("menu", "open"), self.show_surface("menu")))
        self.check = self.put(QCheckBox("check"), "check", 20, 50)
        self.value("check", self.check.toggled, self.check.isChecked)
        self.radios = {name: self.put(QRadioButton(name), name, 20, y) for name, y in (("one", 90), ("two", 130))}
        self.radios["one"].setChecked(True)
        for name, radio in self.radios.items():
            radio.toggled.connect(lambda on, name=name: on and effect("radio", "value", name))
        self.tabs = self.put(QTabWidget(), "tabs", 20, 170, 240, 100)
        for name, text in (("tab one", "page one"), ("tab two", "page two")):
            self.tabs.tabBar().setAccessibleTabName(self.tabs.addTab(QLabel(text), name), name)
        self.value("tabs", self.tabs.currentChanged, lambda: self.tabs.tabText(self.tabs.currentIndex()))
        self.stepper = self.put(QSpinBox(), "stepper", 20, 280)
        self.stepper.setRange(0, 10)
        self.value("stepper", self.stepper.valueChanged, self.stepper.value)
        self.slider = self.put(QSlider(Qt.Orientation.Horizontal), "slider", 20, 320)
        self.slider.setRange(0, 100)
        self.value("slider", self.slider.valueChanged, self.slider.value)
        self.choice = self.put(QComboBox(), "choice", 20, 360)
        self.choice.addItems(CHOICES)
        self.value("choice", self.choice.currentTextChanged, self.choice.currentText)

        self.field = self.put(QLineEdit(), "field", 300, 10)
        self.field.setPlaceholderText("type here")
        self.field.returnPressed.connect(lambda: effect("field", "key", "return"))
        self.secret = self.put(QLineEdit(), "secret", 300, 50)
        self.secret.setEchoMode(QLineEdit.EchoMode.Password)
        for name, edit in (("field", self.field), ("secret", self.secret)):
            self.value(name, edit.textChanged, edit.text)
        self.notes = self.put(QPlainTextEdit(), "notes", 300, 90, 240, 80)
        self.value("notes", self.notes.textChanged, self.notes.toPlainText)
        link = self.put(QLabel('<a href="https://example.com/gallery">link</a>'), "link", 300, 180)
        link.setTextInteractionFlags(Qt.TextInteractionFlag.TextBrowserInteraction)
        link.linkActivated.connect(lambda _: effect("link", "press"))
        self.tree = self.put(QTreeWidget(), "tree", 300, 220, 240, 90)
        self.tree.setHeaderHidden(True)
        QTreeWidgetItem(QTreeWidgetItem(self.tree, ["branch"]), ["leaf"])
        self.tree.itemExpanded.connect(lambda _: effect("branch", "value", True))
        self.tree.itemCollapsed.connect(lambda _: effect("branch", "value", False))
        self.items = self.put(QListWidget(), "items", 580, 10, 240, 130)
        self.items.addItems([f"item {number}" for number in range(1, 51)])
        self.items.itemSelectionChanged.connect(
            lambda: effect("items", "value", " ".join(item.text() for item in self.items.selectedItems())))
        self.items.verticalScrollBar().valueChanged.connect(lambda row: self.scrolled("items", row + 1))

        self.button(self.put(QPushButton("off"), "off", 300, 320), "off").setEnabled(False)
        self.late = self.button(self.put(QPushButton("late"), "late", 300, 360), "late")
        self.late.hide()
        self.put(Drag("source"), "source", 580, 160, 100, 60)
        self.put(Drag("target", lambda text: effect("target", "drop", text)), "target", 720, 160, 100, 60)

        opener = self.button(self.put(QPushButton("opener"), "opener", 580, 230), "opener")
        opener.clicked.connect(lambda: self.show_surface("sheet"))
        self.put(Pad(self.protocol), "pad", 580, 270, 200, 100)
        self.put(QLabel(), "", 580, 380, 60, 40).setStyleSheet("background: #C81EC8")
        self.wide, row = self.put(QScrollArea(), "wide", 20, 420, 502, 60), QWidget()
        row.resize(3000, 34)
        for number in range(30):
            cell = QPushButton(f"cell {number + 1}", row)
            cell.setGeometry(number * 100, 0, 100, 34)
        self.wide.setWidget(row)
        self.wide.horizontalScrollBar().valueChanged.connect(lambda left: self.scrolled("wide", left // 100 + 1))

    # The requests of the runner

    def window(self):
        place = {"x": self.x(), "y": self.y(), "width": self.width(), "height": self.height()}
        return {**place, "minimized": self.isMinimized()}

    def make_surface(self, name):
        if name == "menu":
            menu = QMenu(self)
            menu.addAction("menu ok", lambda: self.protocol.effect("menu ok", "press"))
            return menu
        if name == "alert":
            box = QMessageBox(self)
            box.setText("alert")
            self.button(box.addButton("alert ok", QMessageBox.ButtonRole.AcceptRole), "alert ok")
            return box
        if name == "cover":
            return cover_window(self.push, self.button)
        surface = QDialog(self) if name == "sheet" else QWidget()
        surface.setWindowTitle("sheet" if name == "sheet" else "Gallery")
        ok = self.button(QPushButton(f"{name} ok"), f"{name} ok")
        QVBoxLayout(surface).addWidget(ok)
        surface.resize(240, 80)
        if name == "sheet":
            surface.setModal(True)
            ok.clicked.connect(surface.accept)
        else:
            surface.setAttribute(Qt.WidgetAttribute.WA_ShowWithoutActivating)
            surface.move(X + 600, Y + 490)
            surface.installEventFilter(self)
        return surface

    def show_surface(self, name):
        if name not in self.surfaces:
            self.surfaces[name] = self.make_surface(name)
        surface = self.surfaces[name]
        if name == "menu":
            surface.popup(self.push.mapToGlobal(self.push.rect().bottomLeft()))
        elif name in ("twin", "cover"):
            surface.show()
        else:
            surface.open()

    def hide_surface(self, name):
        if surface := self.surfaces.pop(name, None):
            surface.close()
            surface.deleteLater()

    def open(self, name, done):
        self.settling = True
        self.show_surface(SURFACES[SURFACES.index(name)])  # an unknown name is a ValueError
        self.settle(done)

    def close(self, name=None, done=None):
        if done is None:  # Qt calls this name too
            return super().close()
        self.settling = True
        self.hide_surface(SURFACES[SURFACES.index(name)])
        self.settle(done)

    def settle(self, done):
        """Answer when the window manager is done; until then an activation is the work of the app."""
        self.later(SETTLE_MS, lambda: (setattr(self, "settling", False), done()))

    def set(self, control, value="", done=None):
        if done is None:  # the request had no value
            value, done = "", value
        if control == "late":
            apply = self.late.setVisible if value in ("shown", "hidden") else self.late.setEnabled
            apply({"shown": True, "hidden": False, "enabled": True, "disabled": False}[value])
            return done()
        self.settling = True
        if control == "focus":
            tabs = dict.fromkeys(("tab one", "tab two"), self.tabs.tabBar())
            {**self.widgets, **tabs, "branch": self.tree}[value].setFocus()
        elif control == "window":
            {"front": lambda: (self.raise_(), self.activateWindow())}[value]()
        else:
            self.restore(control, value)
        self.settle(done)

    def restore(self, control, value):
        on = value in (True, "true")
        if control == "items":
            self.items.clearSelection()
            self.items.setCurrentRow(-1)
            for item in self.items.findItems(value, Qt.MatchFlag.MatchExactly):
                self.items.setCurrentItem(item)
            return
        {"check": lambda: self.check.setChecked(on), "radio": lambda: self.radios[value].setChecked(True),
         "tabs": lambda: self.tabs.setCurrentIndex(["tab one", "tab two"].index(value)),
         "stepper": lambda: self.stepper.setValue(int(value)), "slider": lambda: self.slider.setValue(int(value)),
         "choice": lambda: self.choice.setCurrentIndex(CHOICES.index(value)),
         "field": lambda: self.field.setText(value), "secret": lambda: self.secret.setText(value),
         "notes": lambda: self.notes.setPlainText(value),
         "branch": lambda: self.tree.topLevelItem(0).setExpanded(on)}[control]()

    def reset(self, done):
        self.settling = True
        for name in list(self.surfaces):
            self.hide_surface(name)
        self.choice.hidePopup()
        if popup := QApplication.activePopupWidget():
            popup.close()
        for control, value in START.items():
            self.restore(control, value)
        self.items.scrollToTop()
        self.wide.horizontalScrollBar().setValue(0)
        self.tree.clearSelection()
        self.late.hide()
        self.late.setEnabled(True)
        self.body.setFocus()
        self.showNormal()
        self.setGeometry(X, Y, WIDTH, HEIGHT)
        if self.bystander:
            self.bystander.stdin.write("\n")
            self.bystander.stdin.flush()
        self.settle(done)


if __name__ == "__main__":
    application = QApplication(sys.argv)
    gallery = Gallery()
    gallery.setGeometry(X, Y, WIDTH, HEIGHT)
    gallery.show()
    QTimer.singleShot(700, gallery.protocol.serve)
    application.exec()
    os._exit(0)
