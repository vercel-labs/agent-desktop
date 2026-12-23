"""All rows, one reason for each item without a row, and the known defects."""

import importlib
from dataclasses import replace

import commands
import inputs
import rules

EACH = [importlib.import_module(name) for name in ("observe", "controls", "surfaces")]  # for each toolkit
FIRST = [importlib.import_module(name) for name in ("waits", "inputs", "sessions", "system")]  # for the first one
ROWS = (*commands.ROWS, *(row for module in EACH for row in module.ROWS),
        *(row if row.name in inputs.IN_EACH else replace(row, app="first") for module in FIRST for row in module.ROWS))
if rules.PLATFORM == "sway":  # it offers the keyboard, the pointer and the screen, so only the rows for these run there
    names = {row.name for row in inputs.ROWS if row.name.startswith(("named-", "key-", "click-", "wheel-"))}
    names = names - {"click-count"} | {"obs-displays", "obs-shot-screen"}  # `click-count` needs the place of the window
    ROWS = tuple(replace(row, app="first") for row in ROWS if row.name in names)

HELP = "cover.py reads it at the start of each run"
GAPS = {  # item: why no row proves it, or {platform: why}
    "--help": HELP, "-h": HELP, "--version": "it prints plain text; the command `version` has a row", "-V": HELP,
    "permissions --request": {"darwin": "it asks a person"},
    "permissions --guide": {"darwin": "it opens the System Settings of this Mac"},
    **dict.fromkeys(("sandbox create --set", "sandbox start --window"), "it needs an installed provider"),
    "snapshot --force-electron-a11y": "only the Windows adapter reads it",
    "screenshot --screen": {"wayland": "the portal asks a person"},
    "snapshot --compact": {"darwin": "the tree of the gallery has no group that it can remove"},
    **dict.fromkeys(("drag --wait-for-scope", "drag --wait-for-scope from", "drag --wait-for-scope to"),
                    "a drop in the gallery opens no window"),
}

FRAME = "the window takes the place of another X11 window of its process (frame_match.rs)"
CLIPPED = "a list longer than its scroll area counts as off screen (visibility.rs)"
CLOSED = "limit: no item of a closed menu is in the tree"
UNSEEN = "limit: Qt leaves an open context menu out of the tree"
NO_AREA = "limit: a scroll area of Qt offers no Scroll"
TREE = "limit: a tree row of Qt offers no Expand"
POPUP = "a menu or a list of Qt opens in its own window, which counts as an obstacle for a headed click on its item"
ENDS = "the click ends openbox with a request for a closed window (focus_front.rs)"
UNFOCUSED = "a SwiftUI field shows the value, but its app does not get it without the focus (chain_defs.rs)"
UNMOVED = "`scroll_content_unmoved`, although the table scrolled (scroll_read.rs)"
LEFT = "a headed `--direction right` scrolls to the left (scroll.rs)"
GONE = "AMBIGUOUS_TARGET for a lost element of a window with a long table (ref_capture_proof.rs)"
IN_SHEET = "a headed action in a sheet is refused (window_resolve.rs)"
STAYS_DOWN = "the modifier stays down until the next plain click (mouse/mod.rs, mouse_scroll.rs)"
DEAD = "on Wayland, a button of GTK 4 gets no click, although AT-SPI can do it, and no element has bounds"
NO_LIST = "on Wayland, the list of Qt has no ref"
OTHER_SIDE = "limit: GTK 3 reads the horizontal wheel of Wayland the other way round, and GTK 4 does not"
DEFECTS = {  # "row", "row rule" or "row rule lies": what is wrong there, or {platform or toolkit: what, or None}
    "obs-compact": "`snapshot --compact` removes nothing (ref_alloc.rs)",
    "trace-strict-unwritable": "INTERNAL without the path, where INVALID_ARGS is right",
    "type once": "types the text again when the app shows it later than 400 ms (typing/driver.rs)",
    **{f"{row.name} deadline {lie}": {"darwin": "sometimes: AX waits 1.5 s when less than 1 ms is left (ax_ipc.rs)"}
       for row in commands.ROWS for lie in ("hang", "late")},
    # Linux
    "list-cover": {"linux": FRAME}, "drag-then-snapshot": {"linux": FRAME},
    "focus-twin": {"linux": FRAME, "mutter+gtk3": None, "darwin": "the main window also gets the focus for a moment"},
    "press-alert manager": {"linux": "sometimes: " + ENDS}, "press-sheet manager": {"linux": "sometimes: " + ENDS},
    "press-alert honest": {"linux": FRAME, "darwin": "an alert never becomes the main window (focus.rs)"},
    **{f"items-{name}": {"gtk4": CLIPPED} for name in ("down-up", "one-unit", "up-at-top")},
    "items-down": {"gtk4": CLIPPED, "darwin": UNMOVED},
    "items-select": {"gtk3": CLIPPED, "gtk4": CLIPPED, "wayland+qt": NO_LIST},
    **{f"branch-{name}": {"gtk3": "the action `expand or contract` is unknown (action_names.rs)", "qt": TREE}
       for name in ("open", "close")},
    "menu-item-open-x11": {"gtk3": "STALE_REF for an item of a menu that opens later", "gtk4": CLOSED, "qt": POPUP},
    "menubar-click": {"gtk4": CLOSED}, "obs-is-menu-hidden": {"gtk4": CLOSED},
    "obs-find-native-none": {"qt": "sometimes: reading a missing AccessibleId times out (node_read.rs)"},
    **{name: {"qt": UNSEEN} for name in ("list-menu", "find-menu", "snapshot-menu", "press-menu")},
    "press-menu honest": {"linux+gtk4": "sometimes: the pointer hit test cannot prove delivery to the open menu"},
    "context-menu": {"wayland+qt": None, "qt": UNSEEN, "darwin": "not found below a wide group (surface_search.rs)"},
    "obs-ref-closed-menu": {"qt": UNSEEN, "darwin": "an item of a closed menu still answers (retained_window.rs)"},
    "choice": {"wayland+qt": None, "qt": POPUP}, "menubar-item": {"qt": POPUP},
    "sheet-behind": {"qt": "a headless click passes a modal dialog that Qt does not mark as modal (modal_gate.rs)",
                     "darwin": "no command looks for an open sheet before it acts"},
    "items-one-unit honest": {"gtk4": CLIPPED, "qt": "limit: one wheel step of Qt is three rows"},
    "obs-is-selected-true": {"qt": "limit: Qt marks the current tab as focused, not as selected"},
    "click-meta": {"mutter": "limit: GNOME Shell takes the meta key with a click"},
    "hover honest": {"mutter": "sometimes: the app sees no move of the pointer"},
    "minimize": {"mutter": "a second one says `delivered_verified`, but the app sees no change of its window"},
    **{name: {"mutter": "sometimes: limit: GNOME Shell does not give the focus to a window that asks for it"}
       for name in ("wait-focus-changed", "wait-focus-changed-unscoped", "minimize-front")},
    **{name: {"qt": "limit: a link in a label of Qt has no ref"} for name in ("link", "obs-get-url-refused")},
    "wide-left-at-start": {"qt": NO_AREA, "darwin": LEFT},
    **{f"wide-{name}": {"qt": NO_AREA, "darwin": LEFT} for name in ("right", "right-left")},
    "obs-root": {"wayland+qt": NO_LIST}, "obs-find-root": {"wayland+qt": NO_LIST},
    **{name: {"wayland+qt": "sometimes: limit: a new window of Qt has the focus there"}
       for name in ("obs-twin-app", "minimize-app")},
    **{f"named-f{n}": {"sway": "the virtual keyboard has no function keys (wayland/layout.rs)"} for n in range(1, 13)},
    "wheel-left": {"sway": OTHER_SIDE}, "wheel-right": {"sway": OTHER_SIDE},
    "opener": {"wayland+qt": "sometimes: the reply does not name the sheet that the click opened"},
    # macOS
    **{f"{name}-{verb}": {"darwin": UNFOCUSED} for name in ("field", "secret") for verb in ("set", "clear")},
    **{f"items-{name}": {"darwin": UNMOVED} for name in ("to-end", "scroll-to")},
    **{name: {"darwin": GONE} for name in ("late-gone", "late-back", "wait-el-exists", "wait-el-visible")},
    "choice-unknown": {"darwin": "waits until the time limit for an item that is not there (select_menu.rs)"},
    "obs-placeholder": {"darwin": "no `placeholder` in the reply (node_read.rs)"},
    "press-sheet": {"darwin": IN_SHEET, "wayland+gtk4": "sometimes: " + DEAD},
    "click-wait-for-gone": {"darwin": f"{IN_SHEET}, and `--wait-for-gone` does not see that the sheet closed"},
    "wait-el-type": {"darwin": "`wait --action` judges a headed command as a headless one"},
    "tray-press": {"darwin": "the menu bar of the app counts as an obstacle for a headed click on its own item"},
    "note-action-name": {"darwin": "a wrong action name gives no `not_delivered`"},
    "clip-copy-darwin": {"darwin": "the second `cmd+c` of the app leaves the clipboard empty, cause unknown"},
    **{f"{name} held": {"darwin": STAYS_DOWN} for name in ("click-shift", "click-meta", "click-ctrl", "click-alt",
       "click-two-modifiers", "wheel-ctrl-darwin", "wheel-alt-darwin")},
}
for name in ("push", "tool", "link", "opener", "late-back", "late-wait", "twin-gone", "toggle-on",
             "toggle-off", "check-off-box", "uncheck-on-box", "check-twice", "uncheck-twice", "obs-find-all",
             "obs-find-default", "obs-bounds", "obs-get-bounds", "click-left", "click-right", "click-count",
             "wheel-right", "wheel-ctrl-linux", "drag-points", "obs-windows-wayland"):
    DEFECTS[name] = {**DEFECTS.get(name, {}), "wayland+gtk4": DEAD}
