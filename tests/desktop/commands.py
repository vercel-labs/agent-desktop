"""One row for each command form that the liar app can prove."""

from dataclasses import dataclass
from typing import Optional


@dataclass(frozen=True)
class Row:
    name: str
    argv: tuple
    control: Optional[str] = None
    event: Optional[str] = None
    value: object = None
    setup: tuple = ()
    timeout_flag: Optional[str] = "--timeout-ms"
    default_ms: int = 5000
    headless: object = "ok"
    headed: object = "ok"
    disturbs: bool = False
    platforms: tuple = ("darwin", "linux", "wayland")  # "linux" is X11
    app: str = "liar"  # or "gallery": each gallery app, or "first": only the first one
    data: object = None  # a part that the data of the reply must hold
    hides: tuple = ()  # texts that must not be in the reply
    then: tuple = ()  # a second command; then `data` and `hides` judge its reply
    look: Optional[str] = None  # the surface of the snapshot that gives the refs
    stdin: str = ""


PD = "POLICY_DENIED"
NS = "ACTION_NOT_SUPPORTED"
NF = "NOTIFICATION_NOT_FOUND"
PNS = "PLATFORM_NOT_SUPPORTED"
FAILED = "ACTION_FAILED"
# Only GNOME Shell runs a notification service, and on Wayland it lets no app open its list.
NOTIFY = {"headless": PD, "headed": {"darwin": NF, "mutter": NF, "wayland": FAILED, "sway": PNS, "linux": PNS}}
LISTED = {"darwin": "ok", "mutter": "ok", "wayland": FAILED, "sway": PNS, "linux": PNS}
SHOWN = {"darwin": PD, "mutter": NS, "wayland": NS, "sway": PNS, "linux": PNS}  # headless
NOFLAG = {"timeout_flag": None}
WAIT = {"timeout_flag": "--timeout", "default_ms": 30000}
REFUSED = {"headless": NS, "headed": NS, "timeout_flag": None}
# On Wayland, GNOME gives no app a route to the pointer, the keyboard, or the window of another app.
# Sway gives the first two.
ROUTE = {"darwin": "ok", "linux": "ok", "sway": "ok", "wayland": NS}
ROUTED = {"headless": ROUTE, "headed": ROUTE}
HEADED_ONLY = {"headless": PD, "headed": ROUTE}
# The private Wayland session has no portal for the screen and the clipboard.
NO_PORTAL = {"darwin": "ok", "linux": "ok", "wayland": PNS}
SEED = ("set field seed",)
FOCUSED = ("set focus field",)
NO_ROUTE = {"darwin": "ACTION_FAILED", "linux": "ACTION_FAILED", "wayland": NS}
STUBBORN = {"darwin": "TIMEOUT", "linux": "TIMEOUT", "wayland": NS}

ROWS = (
    # observe
    Row("snapshot", ("snapshot", "--app", "{app}"), default_ms=3000),
    Row("snapshot-since", (
        "snapshot", "--app", "{app}", "--max-depth", "30", "--include-bounds", "--since", "{snapshot}"),
        default_ms=3000),
    Row("find", ("find", "--app", "{app}", "--name", "press", "--count"), "press"),
    # reads that a lie can falsify
    Row("get", ("get", "{ref}", "--property", "value"), "field", value="seed", setup=SEED),
    Row("get-text", ("get", "{ref}", "--property", "text"), "field", value="seed", setup=SEED),
    Row("get-title", ("get", "{ref}", "--property", "title"), "press", value="press"),
    Row("get-role", ("get", "{ref}", "--property", "role"), "press", value="button"),
    Row("is", ("is", "{ref}", "--property", "checked"), "check", value=True, setup=("set check true",)),
    Row("is-enabled", ("is", "{ref}", "--property", "enabled"), "press", value=True),
    Row("is-visible", ("is", "{ref}", "--property", "visible"), "press", value=True),
    Row("is-focused", ("is", "{ref}", "--property", "focused"), "press", value=False),
    Row("is-expanded", ("is", "{ref}", "--property", "expanded"), "fold", value=True, setup=("set fold true",)),
    Row("is-selected", ("is", "{ref}", "--property", "selected"), "press", value=False),
    Row("screenshot", ("screenshot", "--app", "{app}", "{tmp}/liar.png"),
        headless=NO_PORTAL, headed=NO_PORTAL, **NOFLAG),
    Row("list-windows", ("list-windows", "--app", "{app}")),
    Row("list-apps", ("list-apps", "--app", "{app}")),
    Row("list-displays", ("list-displays",), **NOFLAG),
    Row("list-surfaces", ("list-surfaces", "--app", "{app}"), **NOFLAG),
    Row("wait-ms", ("wait", "100"), default_ms=100, **NOFLAG),
    Row("wait-element", ("wait", "--element", "{ref}"), "press", **WAIT),
    Row("wait-actionable", ("wait", "--element", "{ref}", "--predicate", "actionable"), "press", **WAIT),
    Row("wait-value", ("wait", "--element", "{ref}", "--predicate", "value", "--value", "seed"), "field",
        setup=SEED, **WAIT),
    Row("wait-window", ("wait", "--window", "Liar", "--app", "{app}"), **WAIT),
    Row("wait-text", ("wait", "--text", "folded", "--app", "{app}"), "fold", setup=("set fold true",), **WAIT),
    Row("wait-menu-closed", ("wait", "--menu-closed", "--app", "{app}"), **WAIT),
    # element actions
    Row("click", ("click", "{ref}"), "press", "press", headed=ROUTE),
    Row("click-row", ("click", "{ref}"), "row 1", "press", headed=ROUTE),
    Row("right-click", ("right-click", "{ref}"), "pad", "menu", **HEADED_ONLY),
    Row("double-click", ("double-click", "{ref}"), "pad", "click", 2, **HEADED_ONLY),
    Row("triple-click", ("triple-click", "{ref}"), "pad", "click", 3, **HEADED_ONLY),
    Row("toggle", ("toggle", "{ref}"), "check", "value", True),
    Row("check", ("check", "{ref}"), "check", "value", True),
    Row("uncheck", ("uncheck", "{ref}"), "check", "value", False, setup=("set check true",)),
    Row("expand", ("expand", "{ref}"), "fold", "value", True),
    Row("collapse", ("collapse", "{ref}"), "fold", "value", False, setup=("set fold true",)),
    Row("select", ("select", "{ref}", "Beta"), "choice", "value", "Beta",
        headless={"darwin": PD, "linux": "ok"}, headed=ROUTE),
    Row("scroll", ("scroll", "{ref}", "--direction", "down"), "list", "scroll",
        headless={"darwin": "ok", "linux": PD}, platforms=("darwin", "linux")),
    Row("scroll-to", ("scroll-to", "{ref:row 40}"), "list", "scroll"),
    Row("focus", ("focus", "{ref}"), "field", "focus", headless={"darwin": "ok", "linux": PD}),
    # text and keyboard
    Row("set-value", ("set-value", "{ref}", "hello"), "field", "value", "hello"),
    Row("set-value-slider", ("set-value", "{ref}", "40"), "slider", "value", 40),
    Row("clear", ("clear", "{ref}"), "field", "value", "", setup=SEED),
    Row("type", ("type", "{ref}", "hello"), "field", "value", "hello", headed=ROUTE, default_ms=5150),
    Row("type-interval", ("type", "{ref}", "x", "--interval-ms", "50"), "field", "value", "x",
        headed=ROUTE, default_ms=5030),
    Row("press", ("press", "return"), "field", "key", setup=(*FOCUSED, "set window front"),
        headless=PD, disturbs=True, **NOFLAG),
    Row("press-app", ("press", "return", "--app", "{app}"), "field", "key", setup=FOCUSED,
        headless={"darwin": "ok", "linux": "ACTION_FAILED", "wayland": NS}, headed=ROUTE, **NOFLAG),
    Row("press-window", ("press", "return", "--window-id", "{window}"), "field", "key", setup=FOCUSED,
        headless=NO_ROUTE, headed=ROUTE, **NOFLAG),
    Row("key-down", ("key-down", "shift"), "field", **REFUSED),
    Row("key-up", ("key-up", "shift"), "field", **REFUSED),
    # pointer
    Row("hover", ("hover", "{ref}"), "pad", "hover", **HEADED_ONLY),
    Row("hover-xy", ("hover", "--xy", "{xy}"), "pad", "hover", **HEADED_ONLY),
    Row("drag", ("drag", "--from-xy", "{xy}", "--to-xy", "{xy2}"), "pad", "drag", **HEADED_ONLY),
    Row("drag-ref", ("drag", "--from", "{ref}", "--to-xy", "{xy2}"), "pad", "drag", **HEADED_ONLY),
    Row("mouse-move", ("mouse-move", "--xy", "{xy}"), "pad", "hover", **HEADED_ONLY, **NOFLAG),
    Row("mouse-click", ("mouse-click", "--xy", "{xy}"), "pad", "click", 1, **HEADED_ONLY, **NOFLAG),
    Row("mouse-click-window", ("mouse-click", "--window-id", "{window}", "--window-xy", "{window_xy}"),
        "press", "press", **NOFLAG),
    Row("mouse-down", ("mouse-down", "--xy", "{xy}"), "pad", **REFUSED),
    Row("mouse-up", ("mouse-up", "--xy", "{xy}"), "pad", **REFUSED),
    Row("mouse-wheel", ("mouse-wheel", "--x={x}", "--y={y}", "--dy", "-3"), "pad", "wheel", **HEADED_ONLY, **NOFLAG),
    # window and application
    Row("launch", ("launch", "{app}"), disturbs=True, timeout_flag="--timeout", default_ms=30000),
    Row("launch-activate", ("launch", "{app}", "--activate"), "desktop", "front",
        timeout_flag="--timeout", default_ms=30000, platforms=("darwin",), **HEADED_ONLY),
    Row("close-app", ("close-app", "{app}", "--window-id", "{window}"), "window", "exit",
        **ROUTED, **NOFLAG),
    Row("close-app-force", ("close-app", "{app}", "--window-id", "{window}", "--force"), "window", "exit", **NOFLAG),
    Row("close-app-stubborn", ("close-app", "{app}", "--window-id", "{window}"), "window", "close",
        setup=("set window stubborn",), headless=STUBBORN, headed=STUBBORN, **NOFLAG),
    Row("focus-window", ("focus-window", "--window-id", "{window}"), "desktop", "front", **HEADED_ONLY, **NOFLAG),
    Row("resize-window", ("resize-window", "--window-id", "{window}", "--width", "700", "--height", "560"),
        "window", "resize", **ROUTED, **NOFLAG),
    Row("move-window", ("move-window", "--window-id", "{window}", "--x", "120", "--y", "140"),
        "window", "move", **ROUTED, **NOFLAG),
    Row("minimize", ("minimize", "--window-id", "{window}"), "window", "minimize", **ROUTED, **NOFLAG),
    Row("restore-maximized", ("restore", "--window-id", "{window}"), "window", "restore",
        setup=("set window maximized",),
        headless=dict(ROUTE, darwin="ACTION_FAILED"), headed=dict(ROUTE, darwin="ACTION_FAILED"), **NOFLAG),
    Row("maximize", ("maximize", "--window-id", "{window}"), "window", "maximize", **ROUTED, **NOFLAG),
    Row("restore", ("restore", "--window-id", "{window}"), "window", "restore", setup=("set window minimized",),
        headless={"darwin": PD, "linux": PD, "wayland": NS}, headed=ROUTE, **NOFLAG),
    # clipboard
    # disturbs: it reads the clipboard of the person, and macOS can show a paste prompt
    Row("clipboard-get", ("clipboard-get",), headless=NO_PORTAL, headed=NO_PORTAL, disturbs=True, **NOFLAG),
    Row("clipboard-set", ("clipboard-set", "liar"), "desktop", "clipboard", headless=PD, headed=NO_PORTAL, **NOFLAG),
    Row("clipboard-clear", ("clipboard-clear",), "desktop", "clipboard", platforms=("darwin",),
        **HEADED_ONLY, **NOFLAG),
    # notifications and system surfaces
    Row("list-notifications", ("list-notifications", "--app", "liar-none", "--text", "none", "--limit", "1"),
        headless=SHOWN, headed=LISTED, **NOFLAG),
    Row("dismiss-notification", ("dismiss-notification", "999999", "--expected-title", "liar-none", "--app", "none",
                                 "--expected-app", "none"), **NOTIFY, **NOFLAG),
    Row("notification-action", ("notification-action", "999999", "Open", "--expected-title", "liar-none",
                                "--expected-app", "none"), **NOTIFY, **NOFLAG),
    Row("wait-notification", ("wait", "--notification", "--app", "liar-none", "--timeout", "800"), default_ms=800,
        headless=SHOWN, headed={**LISTED, "darwin": "TIMEOUT", "mutter": "TIMEOUT"}, **NOFLAG),
    Row("dismiss-all-notifications", ("dismiss-all-notifications", "--app", "liar-none"),
        headless=PD, headed=LISTED, **NOFLAG),
    Row("open-system-surface-dock", ("open-system-surface", "--surface", "dock"),
        headless="INVALID_ARGS", headed="INVALID_ARGS", **NOFLAG),
    # session, trace, batch and other
    Row("status", ("status",), **NOFLAG),
    Row("permissions", ("permissions",), **NOFLAG),
    Row("version", ("version",), **NOFLAG),
    Row("skills-list", ("skills", "list"), **NOFLAG),
    Row("skills-get", ("skills", "get", "desktop"), **NOFLAG),
    Row("skills-path", ("skills", "path"), **NOFLAG),
    Row("session-start", ("session", "start", "--no-trace"), **NOFLAG),
    Row("session-list", ("session", "list"), **NOFLAG),
    Row("session-gc", ("session", "gc", "--older-than", "999999999"), **NOFLAG),
    Row("cursor-overlay-enable", ("cursor-overlay", "enable", "--session", "{session}"), disturbs=True, **NOFLAG),
    Row("cursor-overlay-disable", ("cursor-overlay", "disable", "--session", "{session}"), **NOFLAG),
    Row("trace-show", ("trace", "show", "--session", "{session}"), **NOFLAG),
    Row("trace-export", ("trace", "export", "--session", "{session}", "--out", "{tmp}/trace.html"), **NOFLAG),
    Row("batch", ("batch", '[{"command":"click","args":{"ref_id":"{ref}"}}]'), "press", "press",
        headed=ROUTE, default_ms=60000),
    # After every row that needs the session.
    Row("session-end", ("session", "end", "{session}"), **NOFLAG),
    # At the end, because each one leaves a system surface open.
    Row("open-system-surface-mac", ("open-system-surface", "--surface", "notification-center"),
        platforms=("darwin",), **HEADED_ONLY, **NOFLAG),
    Row("open-system-surface-linux", ("open-system-surface", "--surface", "action-center"),
        platforms=("linux", "wayland"),
        headless={"mutter": PD, "linux": "APP_NOT_FOUND", "wayland": PD},
        headed={"mutter": "ok", "linux": "APP_NOT_FOUND", "wayland": "ACTION_FAILED"}, **NOFLAG),
)
