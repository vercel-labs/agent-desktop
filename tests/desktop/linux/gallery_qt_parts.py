"""The widgets of the Qt gallery that need code of their own."""

from PyQt6.QtCore import QMimeData, Qt
from PyQt6.QtGui import QColor, QDrag, QIcon, QKeySequence, QPixmap
from PyQt6.QtWidgets import QLabel, QMenu, QPushButton, QSystemTrayIcon, QWidget


class Drag(QLabel):
    """The drag source, or with `dropped` the drop target."""

    def __init__(self, text, dropped=None):
        super().__init__(text)
        self.dropped = dropped
        self.setAcceptDrops(bool(dropped))

    def mouseMoveEvent(self, event):
        if not self.dropped and event.buttons() & Qt.MouseButton.LeftButton:
            drag, data = QDrag(self), QMimeData()
            data.setText(self.text())
            drag.setMimeData(data)
            drag.exec(Qt.DropAction.CopyAction)  # its event loop still serves the timers of the protocol

    def dragEnterEvent(self, event):
        event.acceptProposedAction()

    def dropEvent(self, event):
        event.acceptProposedAction()
        self.dropped(event.mimeData().text())


class Pad(QWidget):
    """Records the raw input that arrives here."""
    KEYS = {"Return": "return", "Enter": "return", "Esc": "escape", "Tab": "tab", "Backtab": "tab", "Del": "delete"}
    HELD = (("ctrl", "Control"), ("alt", "Alt"), ("shift", "Shift"), ("cmd", "Meta"))

    def __init__(self, protocol):
        super().__init__()
        self.protocol = protocol
        self.setFocusPolicy(Qt.FocusPolicy.StrongFocus)

    def held(self, event):
        return "".join(f"{name}+" for name, key in self.HELD
                       if event.modifiers() & getattr(Qt.KeyboardModifier, f"{key}Modifier"))

    def focusNextPrevChild(self, forward):
        return False  # Tab is a key for the pad

    def keyPressEvent(self, event):
        key = QKeySequence(event.key()).toString()
        if key and not 0x01000020 <= event.key() <= 0x01000026:  # a modifier or a lock is no press
            self.protocol.effect("pad", "key", self.held(event) + self.KEYS.get(key, key.lower()))

    def mousePressEvent(self, event):
        self.protocol.effect("pad", "click", self.held(event) + event.button().name.removesuffix("Button").lower())

    def wheelEvent(self, event):
        delta = event.angleDelta()
        self.protocol.wheel(self.held(event), -delta.x() / 120, delta.y() / 120)  # Qt counts left as positive


def tray_icon(window, effect):
    color = QPixmap(32, 32)
    color.fill(QColor("#C81EC8"))
    tray, menu = QSystemTrayIcon(QIcon(color), window), QMenu(window)
    menu.addAction("tray item", lambda: effect("tray item", "press"))
    tray.setContextMenu(menu)
    tray.setToolTip("tray")
    tray.activated.connect(lambda _: effect("tray", "press"))
    tray.show()
    return tray


def cover_window(under, button):
    """A window without a title that stays on top and covers `under` completely."""
    cover = QWidget(None, Qt.WindowType.FramelessWindowHint | Qt.WindowType.WindowStaysOnTopHint)
    cover.setAttribute(Qt.WidgetAttribute.WA_ShowWithoutActivating)
    cover.setGeometry(under.rect().translated(under.mapToGlobal(under.rect().topLeft())))
    button(QPushButton("cover ok", cover), "cover ok").setGeometry(under.rect())
    return cover
