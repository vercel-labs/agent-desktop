"""Rows for the commands that only read."""

import base64
import struct
import zlib

from gallery import has, row


def swatch_shows(data):  # decode the PNG of the reply: its size is the reported one and the swatch color is in it
    png = base64.b64decode(data["data"])
    width, height, depth, color = struct.unpack(">IIBB", png[16:26])
    idat, at = b"", 8
    while at < len(png):
        size = int.from_bytes(png[at:at + 4], "big")
        idat += png[at + 8:at + 8 + size] if png[at + 4:at + 8] == b"IDAT" else b""
        at += size + 12
    step, raw = {2: 3, 6: 4}[color], zlib.decompress(idat)
    line, above = width * step, bytearray(width * step)
    for y in range(height):
        kind, now = raw[y * (line + 1)], bytearray(raw[y * (line + 1) + 1:(y + 1) * (line + 1)])
        for i in range(line if kind else 0):
            a, b, c = now[i - step] if i >= step else 0, above[i], above[i - step] if i >= step else 0
            paeth = min((a, b, c), key=lambda near: abs(a + b - c - near))
            now[i] = (now[i] + (0, a, b, (a + b) // 2, paeth)[kind]) & 255
        # a range, not one value: macOS converts the color to the profile of the display
        if any(now[x] > 150 and now[x + 1] < 90 and now[x + 2] > 150 for x in range(0, line, step)):
            return (width, height, depth) == (data["width"], data["height"], 8)
        above = now
    return False


def lacks(**unwanted):  # the tree holds `push`, so it is not empty, and no node with these attributes
    return lambda tree: has(name="push")(tree) and not has(**unwanted)(tree)


def found(*names):
    return lambda matches: [match.get("name") for match in matches] == list(names)


def every(name, holds):  # `name` is a match, and each match fits
    return lambda matches: name in [match.get("name") for match in matches] and all(map(holds, matches))


def see(name, argv, data, **more):
    return row(name, argv, data=data, **more)


def read(name, argv, control, value, **more):
    return row(name, argv, control, value=value, **more)


def fails(name, argv, code, **more):
    more.setdefault("data", {"code": code})
    return row(name, argv, headless=code, headed=code, **more)


SNAP = ("snapshot", "--app", "{app}")
FULL = (*SNAP, "--max-depth", "30", "--include-bounds")  # the flags of the baseline that `{snapshot}` names
FIND = ("find", "--app", "{app}")
BUTTON = (*FIND, "--role", "button")
TWIN = ("open twin",)
GONE = ("STALE_REF", "ELEMENT_NOT_FOUND", "APP_NOT_FOUND")
ROLES = [has(name=name, role=role) for name, role in (
    ("push", "button"), ("check", "checkbox"), ("one", "radiobutton"), ("two", "radiobutton"), ("field", "textfield"),
    ("notes", "textfield"), ("secret", "textfield"), ("slider", "slider"), ("stepper", "incrementor"),
    (bool, "combobox"), ("tool", "button"), ("off", "button"))]
STATES = (has(name="off", states=["disabled"]), has(name="one", states=["checked"]),
          has(name="check", states=lambda states: "checked" not in (states or [])), has(name="push", bounds=None))


def all_of(*checks):
    return lambda tree: all(check(tree) for check in checks)


ROWS = (
    see("obs-roles", (*SNAP, "--max-depth", "30"), {"tree": all_of(*ROLES, *STATES)}),
    see("obs-placeholder", SNAP, {"tree": all_of(
        has(name="field", placeholder="type here"), lacks(name="secret", placeholder=bool))}),
    see("obs-depth", (*SNAP, "--max-depth", "2"), {"tree": lacks(name="item 1")}),
    see("obs-bounds", (*SNAP, "--include-bounds"), {"tree": has(name="push", bounds=lambda b: b["width"] > 10)}),
    see("obs-interactive", (*SNAP, "--interactive-only"), {"tree": lacks(role="statictext")}),
    see("obs-interactive-short", (*SNAP, "-i"), {"tree": lacks(role="statictext")}),
    # only the Linux tree has an unnamed group with one child that compact can remove
    see("obs-compact", (*SNAP, "--compact"), {"tree": has(
        role="toolbar", children=lambda nodes: [node.get("name") for node in nodes] == ["tool"])},
        platforms=("linux", "wayland")),
    see("obs-skeleton", (*SNAP, "--skeleton"), {"tree": all_of(
        has(children_count=lambda count: (count or 0) > 0), lacks(role="statictext", name="item 1"))}),
    see("obs-window-id", ("snapshot", "--window-id", "{window2}"), {"tree": all_of(
        has(name="twin ok"), lambda tree: not has(name="push")(tree))}, setup=TWIN),
    fails("obs-twin-app", SNAP, "AMBIGUOUS_TARGET", setup=TWIN,
          data={"code": "AMBIGUOUS_TARGET", "details": {"candidate_count": 2}}),
    see("obs-root", ("snapshot", "--root", "{ref:items}"), {"tree": all_of(
        has(name="item 1"), lambda tree: not has(name="push")(tree))}),
    see("obs-since", ("wait", "100"), {"since": bool, "delta": {
        "updated": lambda nodes: [(n.get("name"), n.get("value")) for n in nodes] == [("field", "abc")],
        # macOS can add an unnamed group to a title bar button between two reads
        "added": lambda nodes: not any(n.get("name") for n in nodes), "removed": lambda nodes: not nodes}},
        then=(*FULL, "--since", "{snapshot}"), setup=("later 0 set field abc",)),
    # an incomplete read, as on macOS here, gives an empty delta and omits `unchanged`
    see("obs-since-same", (*FULL, "--since", "{snapshot}"), lambda data: bool(data.get("since")) and (
        data.get("unchanged") is True or data.get("delta") == {"added": [], "removed": [], "updated": []})),
    fails("obs-timeout", (*SNAP, "--timeout-ms", "1"), "TIMEOUT"),
    see("obs-two-seconds", (*FULL, "--timeout-ms", "2000"), {"tree": has(name="push")}),
    fails("obs-other-session", ("get", "{ref:push}", "--session", "{session}"), "SNAPSHOT_NOT_FOUND"),
    see("obs-ref-later", SNAP, {"value": "push"}, then=("get", "{ref:push}", "--property", "title")),
    see("obs-ref-closed-menu", ("wait", "700"), {"code": "STALE_REF"}, look="menu",
        setup=("open menu", "later 100 close menu"), then=("get", "{ref:menu ok}")),
    row("obs-ref-dead-app", ("close-app", "{app}", "--force"), "window", "exit",
        then=("get", "{ref:push}"), data={"code": lambda code: code in GONE}),
    row("obs-dead-window", ("close-app", "{app}", "--window-id", "{window}", "--force"), "window", "exit",
        then=("snapshot", "--window-id", "{window}"), data={"code": "WINDOW_NOT_FOUND"}),

    see("obs-find-role", (*FIND, "--role", "slider", "--count"), {"count": 1}),
    see("obs-find-alias", (*FIND, "--role", "textarea", "--name", "field"),
        {"matches": [{"name": "field", "role": "textfield"}]}),
    see("obs-find-absent", (*FIND, "--role", "progressbar"),
        {"matches": lambda m: m == [], "roles_present": lambda roles: "button" in roles}),
    see("obs-find-name", (*FIND, "--name", "push"), {"matches": every(  # GTK 4 also shows the text of the button
        "push", lambda match: match["name"] == "push")}),
    see("obs-find-value", (*FIND, "--value", "needle"), {"matches": found("field")}, setup=("set field needle",)),
    # `--text` also returns each container of a match, so only the other controls show that it filters
    see("obs-find-text", (*FIND, "--text", "pushes once"), {"matches": lambda matches: [
        m.get("name") for m in matches if m.get("name") in ("push", "check")] == ["push"]}),
    see("obs-find-description", (*FIND, "--description", "pushes once"), {"matches": found("push")}),
    see("obs-find-native-id", (*FIND, "--native-id", "push-id"), {"matches": found("push")}, platforms=("darwin",)),
    see("obs-find-native-none", (*FIND, "--native-id", "push-id"), {"total_matches": 0},
        platforms=("linux", "wayland")),  # GTK 3 publishes no native id
    see("obs-find-exact", (*BUTTON, "--name", "cell 1", "--exact", "--count"), {"count": 1}),
    see("obs-find-root", ("find", "--root", "{ref:items}", "--name", "push"), {"total_matches": 0}),
    *(see(name, (*BUTTON, "--state", state), {"matches": every("off", lambda match: "disabled" in match["states"])})
      for name, state in (("obs-find-state", "disabled"), ("obs-find-state-true", "disabled=true"))),
    see("obs-find-state-false", (*BUTTON, "--name", "off", "--state", "disabled=false"), {"total_matches": 0}),
    see("obs-find-first", (*BUTTON, "--name", "cell ", "--first"), {"match": {"name": "cell 1"}}),
    see("obs-find-last", (*BUTTON, "--name", "cell ", "--last"), {"match": {"name": "cell 30"}}),
    see("obs-find-nth", (*BUTTON, "--name", "cell ", "--nth", "2"), {"match": {"name": "cell 3"}}),
    see("obs-find-limit", (*BUTTON, "--name", "cell ", "--limit", "2"),
        {"truncated": True, "matches": found("cell 1", "cell 2")}),
    see("obs-find-default", FIND, {"truncated": True, "matches": lambda m: len(m) == 50}),
    see("obs-find-all", (*FIND, "--limit", "0"), {"truncated": False, "matches": lambda m: len(m) > 50}),
    see("obs-find-window", ("find", "--window-id", "{window2}", "--role", "button", "--name", "ok"),
        {"matches": found("twin ok")}, setup=TWIN),
    fails("obs-find-timeout", (*FIND, "--timeout-ms", "1"), "TIMEOUT"),
    fails("obs-find-wait", (*FIND, "-w", "button:push"), "INVALID_ARGS"),

    read("obs-get-value", ("get", "{ref}", "--property", "value"), "field", "seed", setup=("set field seed",)),
    read("obs-get-text", ("get", "{ref}", "--property", "text"), "push", "push"),
    read("obs-get-title", ("get", "{ref}", "--property", "title"), "push", "push"),
    read("obs-get-role", ("get", "{ref}", "--property", "role"), "check", "checkbox"),
    see("obs-get-bounds", ("get", "{ref:field}", "--property", "bounds"),
        {"value": lambda box: box["width"] > 50 and box["height"] > 10 and box["x"] > 80}),
    see("obs-get-states", ("get", "{ref:check}", "--property", "states"),
        {"value": lambda states: "checked" in states}, setup=("set check true",)),
    see("obs-get-url", ("get", "{ref:link}", "--property", "url"), {"value": "https://example.com/gallery"},
        platforms=("darwin",)),
    fails("obs-get-url-refused", ("get", "{ref:link}", "--property", "url"), "PLATFORM_NOT_SUPPORTED",
          platforms=("linux", "wayland")),

    *(read(f"obs-is-{state}-{str(value).lower()}", ("is", "{ref}", "--property", state), control, value, setup=setup)
      for state, control, value, setup in (
          ("visible", "push", True, ()), ("visible", "cell 30", False, ()),
          ("enabled", "push", True, ()), ("enabled", "off", False, ()),
          ("checked", "check", True, ("set check true",)), ("checked", "check", False, ()),
          ("focused", "field", False, ()),
          ("expanded", "fold", True, ("set fold true",)), ("expanded", "fold", False, ()),
          ("selected", "tab one", True, ()), ("selected", "tab two", False, ()))),
    read("obs-is-focused-true", ("is", "{ref}", "--property", "focused"), "field", True,
         setup=("set window front", "set focus field"), platforms=("darwin", "linux")),  # on Wayland no app can take it
    read("obs-is-menu-hidden", ("is", "{ref}"), "menu item", False, platforms=("linux", "wayland")),

    see("obs-shot-pixels", ("screenshot", "--app", "{app}"), swatch_shows, setup=("set window front",),
        headless={"wayland": "PLATFORM_NOT_SUPPORTED"}, headed={"wayland": "PLATFORM_NOT_SUPPORTED"}),
    # macOS adds the shadow around the window, so the picture is at least the window of 900 x 600 points
    see("obs-shot-window", ("screenshot", "--window-id", "{window}", "{tmp}/window.png"),
        {"format": "png", "path": bool, "width": lambda w: w >= 900, "height": lambda h: h >= 600},
        setup=("set window front",),
        headless={"wayland": "PLATFORM_NOT_SUPPORTED"}, headed={"wayland": "PLATFORM_NOT_SUPPORTED"}),
    see("obs-shot-screen", ("screenshot", "--screen", "0", "{tmp}/screen.png"),
        {"path": bool, "width": lambda w: w >= 1280, "height": lambda h: h >= 800},
        platforms=("darwin", "linux", "sway"),
        headless={"mutter": "PLATFORM_NOT_SUPPORTED"}, headed={"mutter": "PLATFORM_NOT_SUPPORTED"}),

    see("obs-apps", ("list-apps", "--app", "gALLERY"),
        {"apps": lambda apps: [(a["name"], a["pid"] > 0) for a in apps] == [("Gallery", True)]}),
    fails("obs-apps-timeout", ("list-apps", "--timeout-ms", "1"), "TIMEOUT"),
    see("obs-windows", ("list-windows", "--app", "{app}"), lambda windows: [
        (w["title"], w["bounds"]) for w in windows] == [("Gallery", {"x": 80, "y": 80, "width": 900, "height": 600})],
        platforms=("darwin", "linux")),
    see("obs-windows-wayland", ("list-windows", "--app", "{app}"),
        lambda windows: [w["bounds"]["width"] for w in windows] == [900], platforms=("wayland",)),
    see("obs-windows-twin", ("list-windows", "--app", "{app}"),
        lambda windows: len({w["id"] for w in windows}) == 2, setup=TWIN),
    fails("obs-windows-timeout", ("list-windows", "--timeout-ms", "1"), "TIMEOUT"),
    see("obs-displays", ("list-displays",), lambda displays: any(
        d["is_primary"] and d["scale"] >= 1 and d["bounds"]["width"] >= 1280 for d in displays)),
    see("obs-surfaces", ("list-surfaces", "--app", "{app}"), {"surfaces": [{"type": "sheet"}]},
        setup=("open sheet",)),
    see("obs-surfaces-window-id", ("list-surfaces", "--window-id", "{window}"), {"surfaces": [{"type": "sheet"}]},
        setup=("open sheet",)),
)
