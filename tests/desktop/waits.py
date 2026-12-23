"""Rows for every form of `wait`, and for the waits that other commands carry."""

import sys

from gallery import has, row

APP = ("--app", "{app}")
LATE = ("set late shown", "set late disabled", "later 800 set late enabled")
HIDDEN = ("set late shown", "later 0 set late hidden", "later 800 set late shown")
CHANGED = 400  # a wait that answers sooner than this did not see the change come


def waited(**wanted):
    return dict(found=True, elapsed_ms=lambda ms: ms >= CHANGED, **wanted)


def wait(name, argv, setup=(), data=None, ms=8000, **more):
    return row(name, ("wait", *argv, "--timeout", str(ms)), setup=setup, data=data, default_ms=ms, **more)


def quiet(name, argv, setup=(), ms=900, code="TIMEOUT", details=None, **more):
    data = {"code": code, "details": details} if details else {"code": code}
    return wait(name, argv, setup, data, ms, headless=code, headed=code, **more)


def element(name, control, predicate, setup, observed, **more):
    argv = ("--element", "{ref:%s}" % control, "--predicate", predicate, *more.pop("extra", ()))
    return wait(name, argv, setup, waited(predicate=predicate, observed=observed), **more)


def event(name, kind, setup, scope=APP, **more):
    found = waited(event={"kind": "focus_changed_window" if kind == "focus-changed" else kind.replace("-", "_")})
    return wait(name, ("--event", kind, *scope), setup, more.pop("data", found), **more)


def silent(kind, scope=APP):
    name = f"wait-quiet-{kind}" + ("" if scope else "-unscoped")
    return quiet(name, ("--event", kind, *scope), details={"kind": "wait_timeout", "event": kind})


def surface(kind, opened, listed, **more):
    return wait(f"wait-surface-{kind}", ("--surface", kind, *APP), (f"later 800 open {opened}",),
                waited(surface={"type": listed}), **more)


def action(name, control, verb, **more):
    argv = ("--element", "{ref:%s}" % control, "--predicate", "actionable", "--action", verb)
    return wait(name, argv, data={"found": True, "observed": {"actionable": True}}, **more)


OPENER = ("click", "{ref:opener}")
SHEET_OK = "button:sheet ok"
LIAR_COMES = "run sleep 1; sleep 20 | {liar}"
# a helper stays alive until the runner stops it: macOS refuses to signal a group that has ended
LIAR_KILLED = "run sleep 30 | {liar} & sleep %s; kill -9 $!; wait $!; sleep 30"
LIAR_GOES = (LIAR_KILLED % 4, "do wait 1500")
FOCUS = ("later 800 set window front", "later 2500 reset")  # reset gives the focus back
STARTS = {"disturbs": sys.platform != "darwin"}  # on X11 the window beside a new liar takes the focus

ROWS = (
    row("wait-sleep", ("wait", "200"), default_ms=200, data={"waited_ms": 200}),
    element("wait-el-exists", "late", "exists", HIDDEN, {"exists": True}, platforms=("darwin",)),
    wait("wait-el-exists-now", ("--element", "{ref:push}", "--predicate", "exists"),
         data={"found": True, "observed": {"exists": True}}),
    element("wait-el-visible", "late", "visible", HIDDEN, {"visible": True}),
    element("wait-el-enabled", "late", "enabled", LATE, {"enabled": True}),
    element("wait-el-actionable", "late", "actionable", LATE, {"actionable": True}),
    element("wait-el-click", "late", "actionable", LATE, {"actionable": True}, extra=("--action", "click")),
    element("wait-el-value", "field", "value", ("later 800 set field abc",), {"matched": True},
            extra=("--value", "abc")),
    action("wait-el-type", "field", "type", headless={"darwin": "POLICY_DENIED"}),  # as `type` itself
    action("wait-el-set-value", "field", "set-value"),
    action("wait-el-clear", "field", "clear"),
    quiet("wait-el-type-button", ("--element", "{ref:push}", "--predicate", "actionable", "--action", "type"),
          code="ACTION_NOT_SUPPORTED"),
    quiet("wait-el-timeout", ("--element", "{ref:late}", "--predicate", "enabled"),
          ("set late shown", "set late disabled"), details={"kind": "wait_timeout"}),
    wait("wait-text-comes", ("--text", "abc", *APP), ("later 800 set field abc",), waited(text="abc")),
    wait("wait-text-count", ("--text", "tab ", *APP, "--count", "2"), data={"found": True, "count": 2}),
    quiet("wait-text-count-more", ("--text", "tab ", *APP, "--count", "3")),
    wait("wait-text-window-id", ("--text", "twin ok", "--window-id", "{window2}"), ("open twin",), {"found": True}),
    quiet("wait-text-other-window", ("--text", "twin ok", "--window-id", "{window}"), ("open twin",)),
    wait("wait-window-comes", ("--window", "Liar", "--app", "Liar"), (LIAR_COMES,),
         waited(window={"title": "Liar"}), **STARTS),
    # the id of a window stays the same when another app starts
    row("wait-other-launch", ("wait", "2500"), setup=(LIAR_COMES,), default_ms=2500,
        then=("snapshot", "--window-id", "{window}"), data={"tree": has(name="push")}, **STARTS),
    quiet("wait-window-other-app", ("--window", "Gallery", "--app", "desktop-none")),
    surface("popover", "popover", "popover", platforms=("darwin",)),
    quiet("wait-surface-unsupported", ("--surface", "popover", *APP), code="INVALID_ARGS",
          platforms=("linux", "wayland")),
    surface("sheet", "sheet", "sheet"),
    surface("alert", "alert", "alert"),
    surface("menu", "menu", lambda kind: kind in ("menu", "context_menu")),
    surface("any", "sheet", "sheet"),
    quiet("wait-surface-other-kind", ("--surface", "alert", *APP), ("open sheet",)),
    wait("wait-menu-opens", ("--menu", *APP), ("later 800 open menu",), waited()),
    wait("wait-menu-is-open", ("--menu", *APP), ("open menu",), {"found": True}),
    quiet("wait-menu-never", ("--menu", *APP)),
    wait("wait-menu-closes", ("--menu-closed", *APP), ("open menu", "later 800 close menu"), waited()),
    quiet("wait-menu-stays", ("--menu-closed", *APP), ("open menu",)),
    wait("wait-menu-window-id", ("--menu", "--window-id", "{window}"), ("later 800 open menu",), waited()),
    event("wait-window-opened", "window-opened", ("later 800 open twin",)),
    event("wait-window-opened-unscoped", "window-opened", ("later 800 open twin",), ()),
    event("wait-window-opened-title", "window-opened", ("later 800 open twin",), (*APP, "--window", "Gallery")),
    quiet("wait-window-opened-other-title", ("--event", "window-opened", *APP, "--window", "none"),
          ("later 200 open twin",), ms=1500),
    event("wait-window-closed", "window-closed", ("open twin", "later 800 close twin")),
    event("wait-window-closed-id", "window-closed", ("open twin", "later 800 close twin"),
          ("--window-id", "{window2}")),
    quiet("wait-window-closed-other-id", ("--event", "window-closed", "--window-id", "{window}"),
          ("open twin", "later 200 close twin"), ms=1500),
    event("wait-open-and-close", "window-closed", ("later 800 open twin", "later 2000 close twin")),
    event("wait-surface-appeared", "surface-appeared", ("later 800 open sheet",)),
    event("wait-surface-dismissed", "surface-dismissed", ("open sheet", "later 800 close sheet")),
    quiet("wait-appeared-after-open", ("--event", "surface-appeared", *APP), ("open sheet",)),
    quiet("wait-appeared-unscoped", ("--event", "surface-appeared"), code="INVALID_ARGS"),
    quiet("wait-dismissed-unscoped", ("--event", "surface-dismissed"), code="INVALID_ARGS"),
    event("wait-app-launched", "app-launched", (LIAR_COMES,), ("--app", "Liar"), **STARTS),
    event("wait-app-launched-unscoped", "app-launched", (LIAR_COMES,), (), **STARTS),
    event("wait-app-terminated", "app-terminated", LIAR_GOES, ("--app", "Liar"), **STARTS,
          data=lambda d: d.get("event", {}).get("kind") == "app_terminated" and "target_unresolved" not in d),
    event("wait-app-terminated-unscoped", "app-terminated", LIAR_GOES, (), **STARTS,
          data={"found": True, "event": {"kind": "app_terminated", "app": "Liar"}}),
    event("wait-focus-changed", "focus-changed", FOCUS, platforms=("darwin", "linux")),
    event("wait-focus-changed-unscoped", "focus-changed", FOCUS, (), platforms=("darwin", "linux")),
    *(silent(kind) for kind in ("window-opened", "window-closed", "app-launched", "app-terminated",
                                "focus-changed", "surface-appeared", "surface-dismissed")),
    *(silent(kind, ()) for kind in ("window-opened", "window-closed", "app-launched", "app-terminated",
                                    "focus-changed")),
    event("wait-target-killed", "window-closed", LIAR_GOES, ("--app", "Liar"), **STARTS,
          data=waited(event={"kind": "window_closed", "app": "Liar"})),
    # the wait of a batch also sees the surface that the entry before it opened
    row("batch-surface-appeared", ("batch", '[{"command":"click","args":{"ref_id":"{ref:opener}"}},{"command":"wait",'
                                   '"args":{"event":"surface-appeared","app":"{app}","timeout":4000}}]'),
        "opener", "press", data={"event": {"kind": "surface_appeared"}}, default_ms=8000),
    row("click-wait-for", (*OPENER, "-w", SHEET_OK, "--wait-timeout", "3000"), "opener", "press",
        data={"tree": has(name="sheet ok")}, platforms=("darwin",)),  # a Linux dialog is another window
    row("click-wait-for-same-window", ("click", "{ref:tab two}", "-w", ":page two", "--wait-timeout", "3000"), "tabs",
        "value", "tab two", data={"tree": has(name="page two")}, headless={"linux": "POLICY_DENIED"}),
    row("click-wait-for-gone", ("click", "{ref:sheet ok}", "--wait-for-gone", SHEET_OK, "--wait-timeout", "3000"),
        "sheet ok", "press", setup=("open sheet",), look="sheet", data={"gone": True}, platforms=("darwin",)),
    row("click-wait-never", (*OPENER, "--wait-for", "button:desktop-none", "--wait-timeout", "800"), "opener",
        "press", headless="TIMEOUT", headed="TIMEOUT",
        data={"code": "TIMEOUT", "details": {"kind": "wait_timeout", "predicate": "selector"}}),
    row("snapshot-wait-for", ("snapshot", *APP, "-w", "button:late", "--wait-timeout", "4000"),
        setup=("later 800 set late shown",), data={"tree": has(name="late")}, default_ms=4000),
    row("snapshot-wait-for-gone", ("snapshot", *APP, "--wait-for-gone", "button:late", "--wait-timeout", "4000"),
        setup=HIDDEN[:1] + ("later 800 set late hidden",), data={"gone": True, "elapsed_ms": lambda ms: ms >= 400},
        default_ms=4000, platforms=("darwin",)),  # GTK keeps a hidden widget in the tree
    row("snapshot-wait-for-gone-popover", ("snapshot", *APP, "--wait-for-gone", "button:popover ok",
                                           "--wait-timeout", "4000"),
        setup=("open popover", "later 800 close popover"), data={"gone": True, "elapsed_ms": lambda ms: ms >= 400},
        default_ms=4000, platforms=("linux", "wayland")),
    row("find-wait-for", ("find", *APP, "-w", SHEET_OK), headless="INVALID_ARGS", headed="INVALID_ARGS"),
)
