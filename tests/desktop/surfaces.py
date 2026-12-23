"""Every surface value, every app surface and every window command of the gallery app."""

import rules
from commands import NS, PD, PNS
from gallery import has, row

MAC = rules.here(("darwin",))
IA = "INVALID_ARGS"
WNF = "WINDOW_NOT_FOUND"
APP = ("--app", "{app}")
WINDOWS = ("list-windows", *APP)
GONE = ("--window-id", "w-999999")
CENTER = ("snapshot", "--surface", "notification-center")
MENU_OK = {"matches": [{"name": "menu ok"}]}
TRAY = "menu-bar-extras" if MAC else "system-tray"
WAYLAND = rules.here(("wayland",))
GNOME = rules.PLATFORM in ("mutter", "wayland")

# surface: what `--surface` gives on macOS and on Linux, a node name or an error code
SURFACES = {
    "window": ("push", "push"), "focused": ("push", IA), "menu": ("menu ok", "menu ok"),
    "menubar": ("Actions", IA), "sheet": ("sheet ok", "sheet ok"), "popover": ("popover ok", IA),
    "alert": ("alert ok", "alert ok"), "desktop": (IA, IA), "taskbar": (IA, IA),
    "system-tray": (IA, PNS if WAYLAND else "System tray" if GNOME else IA),
    "quick-settings": (IA, IA), "notification-center": (WNF, IA), "toolbar": (IA, IA), "dock": ("Finder", IA),
    "spotlight": (IA, IA), "menu-bar-extras": ("tray", IA), "system-tray-overflow": (IA, IA),
    "start-menu": (IA, IA), "action-center": (IA, NS if GNOME else IA),
}
# `open-system-surface` on Linux, where it is not INVALID_ARGS
OPEN_LINUX = {"system-tray": {"linux": PNS, "wayland": PNS, "mutter": "ok"},
              "quick-settings": {"linux": "APP_NOT_FOUND", "mutter": NS, "wayland": NS}}
OPENED_ELSEWHERE = ("dock", "notification-center" if MAC else "action-center")  # in commands.py


def reads(surface, wanted):
    got = wanted[0 if MAC else 1]
    code = got if got.isupper() else None
    setup = (f"open {surface}",) if surface in ("sheet", "popover", "alert", "menu") else ()
    name = "push" if code else got
    expect = {"setup": setup, "headless": code or "ok", "headed": code or "ok"}
    yield row(f"snapshot-{surface}", ("snapshot", *APP, "--surface", surface),
              data={"code": code} if code else {"tree": has(name=name)}, **expect)
    yield row(f"find-{surface}", ("find", *APP, "--surface", surface, "--name", name),
              data={"code": code} if code else {"matches": [{"name": name}]}, **expect)
    if surface not in OPENED_ELSEWHERE:
        refusal = IA if MAC else OPEN_LINUX.get(surface, IA)
        yield row(f"open-{surface}", ("open-system-surface", "--surface", surface),
                  headless=refusal, headed=refusal)


def listed(surface, kind, **more):
    return row(f"list-{surface}", ("list-surfaces", *APP), setup=(f"open {surface}",),
               data={"surfaces": [{"type": kind}]}, **more)


def press(surface, look, **more):
    settle = ("do wait 500",) if surface == "popover" else ()  # the popover animates in after the app answers
    return row(f"press-{surface}", ("click", f"{{ref:{surface} ok}}"), f"{surface} ok", "press",
               setup=(f"open {surface}", *settle), look=look, **more)


def small(windows):  # two windows, and the second one covers only a small part of the first
    areas = sorted(w["bounds"]["width"] * w["bounds"]["height"] for w in windows)
    return len(areas) == 2 and areas[0] * 4 < areas[1]


def second_window(surface):
    setup, button = (f"open {surface}",), f"{surface} ok"
    find = ("find", "--window-id", "{window2}", "--name", button)
    yield row(f"tree-{surface}", ("snapshot", "--window-id", "{window2}"), setup=setup,
              data={"tree": has(name=button)})
    yield row(f"press-{surface}", find, button, "press", setup=setup, then=("click", "{found}"),
              data={"action": "click"})


def changes(command, *flags, setup=(), proof, **more):
    more.setdefault("headless", {"wayland": NS})
    return row(f"{command}-app", (command, *APP, *flags), setup=setup, then=WINDOWS, data=[proof], **more)


def missing(command, *flags, **more):
    more.setdefault("headless", WNF)
    unsent = {"disposition": {"delivery": "not_delivered"}}  # holds for POLICY_DENIED and for WINDOW_NOT_FOUND
    return row(f"{command}-missing", (command, *flags, *GONE), headed=WNF, data=unsent, **more)


ROWS = (
    *(made for surface, wanted in SURFACES.items() for made in reads(surface, wanted)),
    # app surfaces
    listed("sheet", "sheet"),
    listed("alert", "alert"),
    listed("popover", "popover", platforms=("darwin",)),
    listed("menu", "context_menu" if MAC else "menu"),
    row("list-of-window", ("list-surfaces", "--window-id", "{window}"), setup=("open sheet",),
        data={"surfaces": [{"type": "sheet"}]}),
    row("list-twin", WINDOWS, setup=("open twin",), data=lambda windows: len(windows) == 2),
    row("list-cover", WINDOWS, setup=("open cover",), data=small),
    press("menu", "menu"),
    *second_window("twin"),
    *second_window("cover"),
    row("point-cover", ("mouse-click", "--window-id", "{window2}", "--window-xy", "20,10"), "cover ok", "press",
        setup=("open cover",), platforms=("darwin",)),
    # menu bar and context menu
    row("menubar-click", ("click", "{ref:menu item}"), "menu item", "press", look="menubar" if MAC else None,
        headless={"linux": "ACTION_FAILED", "qt": "ok"},  # its menu is closed, but Qt does the action all the same
        headed={"linux": "ACTION_FAILED", "qt": "TIMEOUT"}),
    row("menubar-open", ("click", "{ref:Actions}"), then=("find", *APP, "--surface", "menu", "--name", "menu item"),
        data={"matches": [{"name": "menu item"}]}, platforms=("linux",), headless={"gtk4": PD, "qt": PD}),
    row("menubar-item", ("click", "{ref:menu item}"), "menu item", "press", look="menu", platforms=("linux",),
        setup=("set window front", "do click {ref:Actions} --headed")),
    row("menubar-hidden", ("click", "{ref:menu item}"), "menu item", "press", setup=("set window hidden",),
        look="menubar", platforms=("darwin",)),
    row("context-menu", ("right-click", "{ref:push}"), "menu", "open", headless=PD,
        then=("find", *APP, "--surface", "menu", "--name", "menu ok"), data=MENU_OK),
    # the tray, where GNOME Shell names an item after its program
    row("tray-press", ("click", "{ref:tray|gallery_qt.py}"), "tray", "press", look=TRAY,
        platforms=("darwin", "mutter"), headless={"darwin": PD}),
    row("tray-item", ("click", "{ref:tray item}"), "tray item", "press", look=TRAY, platforms=("mutter",)),
    row("tray-dead-owner", ("wait", "1500"), "window", "exit", look=TRAY, platforms=("mutter",),
        setup=("run sleep 1; kill -9 {pid}; sleep 20",), then=("click", "{ref:tray item}"),
        data={"code": "STALE_REF"}),
    # focus
    row("focus-app", ("focus-window", *APP),
        *(("desktop", "front", "{pid}") if rules.here(("linux",)) else ("window", "focus")), headless=PD),
    row("focus-title", ("focus-window", *APP, "--title", "Gallery"), "window", "focus", headless=PD),
    row("focus-twin", ("focus-window", "--window-id", "{window2}"), "twin", "focus", setup=("open twin",),
        headless=PD),
    row("focus-two-titles", ("focus-window", *APP, "--title", "Gallery"), setup=("open twin",), headless=PD,
        headed="AMBIGUOUS_TARGET", data={"disposition": {"delivery": "not_delivered"}}),
    row("focus-absent-title", ("focus-window", *APP, "--title", "absent"), headless=PD, headed=WNF,
        data={"disposition": {"delivery": "not_delivered"}}),
    missing("focus-window", headless=PD),
    # window commands
    changes("move-window", "--x", "120", "--y", "140", proof={"bounds": {"x": 120, "y": 140}}),
    changes("resize-window", "--width", "900", "--height", "560", proof={"bounds": {"width": 900, "height": 560}}),
    changes("maximize", proof={"bounds": {"height": lambda height: height > 700}}),
    changes("minimize", proof={"minimized": True}),
    changes("restore", setup=() if WAYLAND else ("do minimize --app {app} --headed",), proof={"minimized": False},
            headless={"darwin": PD, "linux": PD, "wayland": NS}),
    row("minimize-front", ("minimize", *APP), setup=("set window front", "do wait 300"), headless=PD, then=WINDOWS,
        data=[{"minimized": True}], platforms=("linux",)),  # the focus would go to another window
    row("close-app-flag", ("close-app", *APP), "window", "exit", headless={"wayland": NS}),
    missing("move-window", "--x", "1", "--y", "1"),
    missing("resize-window", "--width", "700", "--height", "560"),
    missing("maximize"),
    missing("minimize"),
    missing("restore"),
    missing("close-app", "{app}"),
    # system surfaces
    row("center-open", ("open-system-surface", "--surface", "notification-center"), headless=PD, then=CENTER,
        data={"tree": has(name="Notification Center", role="heading")}, platforms=("darwin",)),
    row("center-close", ("press", "escape"), headless=PD, then=CENTER, data={"code": WNF},
        setup=("do open-system-surface --headed --surface notification-center",), disturbs=True, platforms=("darwin",)),
    row("system-item-refused", ("find", "--surface", "menu-bar-extras", "--name", "Clock"),
        then=("click", "{found}"), data={"code": PD, "disposition": {"delivery": "not_delivered"}},
        platforms=("darwin",)),
    row("dock-without-app", ("snapshot", "--surface", "dock"), data={"tree": has(name="Finder")},
        platforms=("darwin",)),
    row("extras-without-app", ("snapshot", "--surface", "menu-bar-extras"), data={"tree": has(name="Clock")},
        platforms=("darwin",)),
    row("dock-by-app", ("snapshot", "--app", "Dock"), data={"tree": has(name="Finder")}, platforms=("darwin",)),
    row("extras-by-app", ("snapshot", "--app", "ControlCenter", "--surface", "menu-bar-extras"),
        data={"tree": has(name="Clock")}, platforms=("darwin",)),
    # macOS: a click may take the focus; Linux: the hit test cannot prove which of two siblings is on top
    press("popover", "popover" if MAC else None, headless={"darwin": PD},
          headed={"linux+gtk4": ("TIMEOUT", "ACTION_FAILED"), "linux": "TIMEOUT"}),
    # Last: on X11 the headless click on a dialog button ends the window manager of the session.
    press("sheet", "sheet"),
    press("alert", "alert"),
)
