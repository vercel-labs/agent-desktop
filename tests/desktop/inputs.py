"""Keyboard, pointer, drag and clipboard rows of the gallery app."""

import rules
from commands import HEADED_ONLY, NO_PORTAL, NS, PD, REFUSED, ROUTE, ROUTED
from gallery import row

KEYS = "return escape tab space delete up down left right f1 f2 f3 f4 f5 f6 f7 f8 f9 f10 f11 f12".split()
MODIFIERS = {"shift": "shift", "ctrl": "ctrl", "alt": "alt", "cmd": "cmd", "lshift": "shift", "rcmd": "cmd"}
PRESS = {"headless": {"darwin": "ok", "linux": "ACTION_FAILED", "wayland": NS}, "headed": ROUTE}
# macOS sends no ctrl, alt or cmd chord to an application that is not in front
CHORD = {"headless": {"darwin": "ACTION_FAILED", "linux": "ACTION_FAILED", "wayland": NS}, "headed": ROUTE}
PAD = ("set focus pad",)
FIELD = ("set focus field",)
WAYLAND = rules.here(("wayland",))
EMPTY = () if WAYLAND else ("do clipboard-clear --headed",)
BAD = {"headless": "INVALID_ARGS", "headed": "INVALID_ARGS"}
MAC, OTHERS = ("darwin",), ("linux", "wayland")
EACH = MAC + OTHERS
TEXT = "Zo\u00e9 \U0001f389\nsecond line"
FORCED = {MAC: ("ctrl+cmd+shift+delete", "ctrl+shift+cmd+delete"), OTHERS: ("ctrl+alt+t", "ctrl+alt+t")}


def press(name, combo, value, control="pad", event="key", setup=PAD, **more):
    return row(name, ("press", combo, "--app", "{app}"), control, event, value, setup=setup, **{**PRESS, **more})


def click(name, value, *flags, **more):
    more.setdefault("setup", ("set window front",))
    return row(name, ("mouse-click", "--xy", "{xy}", *flags), "pad", "click", value, **{**HEADED_ONLY, **more})


def paste(name, key, platforms):  # the app itself reads what the tool put on the clipboard
    setup = (*FIELD, "set window front", "do wait 300", "do clipboard-set --headed 'from the tool'")
    return row(name, ("press", key, "--app", "{app}"), "field", "value", "from the tool", setup=setup,
               platforms=platforms, headless=ROUTE, headed=ROUTE, disturbs=True)


def stored(name, argv, data, setup=EMPTY, then=("clipboard-get",), **more):
    return row(name, argv, then=then, data=data, setup=setup, headless=PD, headed=NO_PORTAL, disturbs=True, **more)


def drag(name, *flags, control="target", event="drop", value=None, **more):
    more = {**HEADED_ONLY, "setup": ("set window front",), **more}
    return row(name, ("drag", *flags), control, control and event, value, **more)


# each toolkit reads its input in its own way, so these rows run in each gallery app
IN_EACH = {"named-return", "key-shift-k", "key-letter", "key-select-all-darwin", "key-select-all-linux", "click-left",
           "click-right", "click-count", "wheel-right", "wheel-ctrl-darwin", "wheel-ctrl-linux", "drag-points",
           "type-stdin"}
ROWS = (
    *(press(f"named-{key}", key, key) for key in KEYS if key != "delete"),
    press("named-delete", "delete", "delete" if rules.PLATFORM == "darwin" else "backspace"),  # one key, two names
    *(press(f"key-{mod}-k", f"{mod}+k", f"{held}+k", **({} if held == "shift" else CHORD))
      for mod, held in MODIFIERS.items()),
    press("key-letter", "x", "x", "field", "value", FIELD),
    press("key-capital", "shift+y", "Y", "field", "value", FIELD),
    *(row(f"key-select-all-{on[0]}", ("batch", "--stop-on-error", "["
          f'{{"command":"press","args":{{"combo":"{mod}+a","app":"{{app}}"}}}},'
          '{"command":"press","args":{"combo":"delete","app":"{app}"}}]'),
          "field", "value", "", setup=("set field seed", *FIELD, *how), platforms=on,
          **{**CHORD, "headless": {"darwin": "ACTION_FAILED", "wayland": NS}})
      for mod, on, how in (("cmd", MAC, ("do press right --app {app}",)), ("ctrl", ("linux", "sway"), (
          "set window front", "do press right --app {app} --headed")))),  # on X11, the keys reach the app in front
    press("key-quit-refused", "cmd+q", None, event=None, headless=PD, headed=PD, platforms=MAC,
          data={"disposition": {"delivery": "not_delivered"}}),
    press("key-close-refused", "alt+f4", None, event=None, headless=PD, headed=PD, platforms=OTHERS),
    *(press(f"key-blocked-{on[0]}", combo, None, event=None, headless=PD, headed=PD, platforms=on)
      for on, (combo, _) in FORCED.items()),
    *(row(f"key-forced-{on[0]}", ("press", combo, "--app", "{app}", "--force"), "pad", "key", seen, setup=PAD,
          platforms=on, **CHORD)
      for on, (combo, seen) in FORCED.items()),
    press("key-unknown-modifier", "foo+x", None, event=None, **BAD),
    row("key-down-blocked", ("key-down", "cmd+q"), headless=PD, headed=PD, platforms=MAC),
    row("key-down-forced", ("key-down", "cmd+q", "--force"), **REFUSED),
    row("key-up-blocked", ("key-up", "cmd+q"), headless=PD, headed=PD, platforms=MAC),
    row("key-up-forced", ("key-up", "cmd+q", "--force"), **REFUSED),
    row("button-down-flags", ("mouse-down", "--xy", "{xy}", "--button", "right", "--modifiers", "shift"), "pad",
        **REFUSED),
    row("button-up-flags", ("mouse-up", "--xy", "{xy}", "--button", "middle", "--modifiers", "ctrl"), "pad",
        **REFUSED),
    # pointer
    *(click(f"click-{button}", button, "--button", button) for button in ("left", "right", "middle")),
    # Openbox takes alt with a click or the wheel for itself
    *(click(f"click-{mod}", f"{seen}+left", "--modifiers", mod, platforms=on)
      for mod, seen, on in (("shift", "shift", EACH), ("ctrl", "ctrl", EACH), ("meta", "cmd", EACH),
                            ("alt", "alt", ("darwin", "mutter", "wayland")))),
    click("click-two-modifiers", "alt+shift+right", "--button", "right", "--modifiers", "shift", "--modifiers", "alt"),
    # one click checks the box; only the second one can record `false`
    row("click-count", ("mouse-click", "--xy", "{xy}", "--count", "2"), "check", "value", False,
        setup=("set window front",), **HEADED_ONLY),
    # the cover is the second window of the app, above the main window; its button fills it
    row("click-window-point", ("mouse-click", "--window-id", "{window2}", "--window-xy", "20,20"), "cover ok", "press",
        setup=("open cover",), headless={"wayland": "ok", "linux": NS}, headed={"wayland": "ok", "linux": NS}),
    *(row(f"wheel-{name}", ("mouse-wheel", "--x={x}", "--y={y}", "--dx", dx, "--dy", "0"), "pad", "wheel",
          f"{dx},0", setup=("set window front",),
          **HEADED_ONLY) for name, dx in (("right", "2"), ("left", "-2"))),
    *(row(f"wheel-{mod}-{on[0]}", ("mouse-wheel", "--x={x}", "--y={y}", "--dy", "-3", "--modifiers", mod), "pad",
          "wheel", f"{mod}+0,-3", setup=("set window front",), platforms=on, **HEADED_ONLY)
      for mod, on in (("ctrl", MAC), ("alt", MAC), ("ctrl", OTHERS), ("shift", OTHERS))),
    row("hover-held", ("hover", "{ref}", "--duration", "500"), "push", headless="INVALID_ARGS", headed="INVALID_ARGS"),
    # drag
    # `source` and `target` are plain texts without a ref; the multi-line text takes the dropped word
    drag("drag-to-ref", "--from-xy", "{xy:source}", "--to", "{ref}", "--duration", "300", "--drop-delay", "700",
         control="notes", event="value", value="source", data={"drop_delay_ms": 700}),
    drag("drag-points", "--from-xy", "{xy:source}", "--to-xy", "{xy}", value="source"),
    # the reset gives the focus back; then `--app` must still find the one window of the app
    drag("drag-then-snapshot", "--from-xy", "{xy:source}", "--to-xy", "{xy:target}", control=None,
         setup=("later 1500 reset",), data={"results": [{"command": "snapshot", "ok": True}]},
         then=("batch", '[{"command":"wait","args":{"ms":2000}},{"command":"snapshot","args":{"app":"{app}"}}]')),
    *(drag(f"drag-too-long{flag}", "--from-xy", "{xy:source}", "--to-xy", "{xy}", flag, "9000", event=None,
           headless=PD, headed="INVALID_ARGS") for flag in ("--duration", "--drop-delay")),
    # clipboard
    paste("clip-paste-mac", "cmd+v", MAC),
    paste("clip-paste", "ctrl+v", ("linux",)),
    *(row(f"clip-copy-{on[0]}", ("clipboard-get", "--format", "text"), data={"text": "copied here"},
          setup=() if WAYLAND else (
              "set field copied here", *FIELD, "set window front", "do wait 300", *EMPTY,
              *(f"do press {mod}+{key} --app {{app}} --headed" for key in "ac"), "do wait 300"),
          headless=NO_PORTAL, headed=NO_PORTAL, platforms=on, disturbs=True)
      for mod, on in (("cmd", MAC), ("ctrl", OTHERS))),
    stored("clip-stdin", ("clipboard-set", "--stdin"), {"text": TEXT}, stdin=TEXT),
    stored("clip-image", ("clipboard-set", "--image", "{png}"), {"type": "image"},
           then=("clipboard-get", "--format", "image", "--out", "{tmp}/copy.png")),
    stored("clip-image-auto", ("clipboard-set", "--image", "{png}"), {"type": "image"},
           then=("clipboard-get", "--format", "auto")),
    stored("clip-file", ("clipboard-set", "--file-url", "{png}"), {"type": "file_urls"},
           then=("clipboard-get", "--format", "file-urls")),
    stored("clip-cleared", ("clipboard-clear",), {"found": False},
           setup=() if WAYLAND else ("do clipboard-set --headed stale",)),
    # text from a pipe
    *(row(f"{command}-stdin", (command, "{ref}", "--stdin"), "notes", "value", TEXT, stdin=TEXT, default_ms=ms,
          headed=ROUTE if command == "type" else "ok")
      for command, ms in (("type", 5600), ("set-value", 5000))),
)
