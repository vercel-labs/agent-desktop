"""Each control of the gallery app with each ref command that fits it."""

from commands import NS, PD
from gallery import row

FAILED = "ACTION_FAILED"
GONE = "STALE_REF"
GOES = {"darwin": GONE, "gtk4": GONE, "linux": FAILED}  # GTK 3 and Qt only hide it
NOT_QT = {"headless": {"qt": NS}, "headed": {"qt": NS}}
ON_MAC = {"platforms": ("darwin",)}
ON_X11 = {"platforms": ("linux",)}
X11_HEADED = {"headless": {"linux": PD}}  # Linux has no headless route to the wheel or the keyboard focus
GTK4_HEADED = {"headless": {"gtk4": PD}}  # a check box of GTK 4 offers no action
TABS = {"headless": {"linux": PD, "qt": "ok"}}
CHOICE = "{ref:choice|Alpha}"  # GTK 4 and Qt name a combo box after its value
POPS_UP = {"darwin": PD, "gtk4": PD, "qt": PD}  # there `select` opens the list, which takes the focus
MODAL = {"details": {"cause": "blocked_by_modal_dialog"}}
SCROLLED = {"action": "scroll"}
SCROLLS = ("darwin", "linux")  # no control offers Scroll on Wayland
UNSENT = {"disposition": {"delivery": "not_delivered"}}


def scroll(name, area, argv, control, value=None, event="scroll", platforms=SCROLLS, **more):
    return row(name, ("scroll", area, "--direction", *argv), control, event, value, platforms=platforms, **more)


def there_and_back(name, control, anchor, there, back, **more):  # one scroll effect at 1 proves both ways
    steps = ",".join(f'{{"command":"scroll","args":{{"ref_id":"{{ref:^Scroll:{anchor}}}","direction":"{way}",'
                     '"amount":3}}' for way in (there, back))
    return row(name, ("batch", f"[{steps}]"), control, "scroll", 1, platforms=SCROLLS, **more)


ROWS = (
    # click
    row("push", ("click", "{ref}"), "push", "press"),
    row("radio-two", ("click", "{ref:two}"), "radio", "value", "two", **GTK4_HEADED),
    row("radio-one", ("click", "{ref:one}"), "radio", "value", "one", setup=("set radio two",), **GTK4_HEADED),
    row("tab-two", ("click", "{ref:tab two}"), "tabs", "value", "tab two", **TABS),
    row("tab-one", ("click", "{ref:tab one}"), "tabs", "value", "tab one", setup=("set tabs tab two",), **TABS),
    row("link", ("click", "{ref}"), "link", "press"),
    row("tool", ("click", "{ref}"), "tool", "press"),
    row("menu-item-open-x11", ("batch", '[{"command":"click","args":{"ref_id":"{ref:Actions}"}},'
                              '{"command":"click","args":{"ref_id":"{ref:menu item}"}}]'),
        "menu item", "press", **ON_X11),
    row("opener", ("click", "{ref}"), "opener", "press", data={"surfaces": [{"type": "sheet"}]}),
    # check box
    row("toggle-on", ("toggle", "{ref}"), "check", "value", True, **GTK4_HEADED),
    row("toggle-off", ("toggle", "{ref}"), "check", "value", False, setup=("set check true",), **GTK4_HEADED),
    row("click-check", ("click", "{ref}"), "check", "value", True, **GTK4_HEADED),
    row("check-off-box", ("check", "{ref}"), "check", "value", True, **GTK4_HEADED),
    row("uncheck-on-box", ("uncheck", "{ref}"), "check", "value", False, setup=("set check true",), **GTK4_HEADED),
    row("check-twice", ("check", "{ref:check}"), setup=("set check true",), data={"action": "check"}),
    row("uncheck-twice", ("uncheck", "{ref:check}"), data={"action": "uncheck"}),
    # values and text
    row("stepper", ("set-value", "{ref}", "4"), "stepper", "value", 4),
    row("slider", ("set-value", "{ref}", "40"), "slider", "value", 40),
    row("slider-over", ("set-value", "{ref}", "150"), "slider", "value", 100, headless=FAILED, headed=FAILED,
        data={"details": {"kind": "post_action_verification"}}),
    row("choice", ("select", CHOICE, "Gamma"), "choice", "value", "Gamma", headless=POPS_UP),
    row("choice-unknown", ("select", CHOICE, "Delta"), headless={**POPS_UP, "linux": "ELEMENT_NOT_FOUND"},
        headed="ELEMENT_NOT_FOUND", data=UNSENT),
    row("field-set", ("set-value", "{ref}", "abc"), "field", "value", "abc"),
    row("field-type", ("type", "{ref}", "abc"), "field", "value", "abc", headless={"darwin": PD}),
    row("field-clear", ("clear", "{ref}"), "field", "value", "", setup=("set field seed",)),
    row("field-focus", ("focus", "{ref}"), "field", then=("is", "{ref}", "--property", "focused"),
        data={"result": True}, **X11_HEADED),
    row("secret-set", ("set-value", "{ref}", "s3cr3t"), "secret", "value", "s3cr3t", hides=("s3cr3t",)),
    row("secret-type", ("type", "{ref}", "s3cr3t"), "secret", "value", "s3cr3t", hides=("s3cr3t",),
        headless={"darwin": PD}),
    row("secret-clear", ("clear", "{ref}"), "secret", "value", "", setup=("set secret seed",)),
    row("notes-set", ("set-value", "{ref}", "two words"), "notes", "value", "two words"),
    row("notes-type", ("type", "{ref}", "abc"), "notes", "value", "abc"),
    row("notes-clear", ("clear", "{ref}"), "notes", "value", "", setup=("set notes seed",)),
    # disclosure
    row("branch-open", ("expand", "{ref:^Expand:branch}"), "branch", "value", True,
        then=("find", "--app", "{app}", "--text", "leaf", "--count"), data={"count": lambda n: n > 0}),
    row("branch-close", ("collapse", "{ref:^Collapse:branch}"), "branch", "value", False, setup=("set branch true",),
        then=("find", "--app", "{app}", "--text", "leaf", "--count"), data={"count": 0}),
    row("fold-open", ("expand", "{ref}"), "fold", "value", True),
    row("fold-close", ("collapse", "{ref}"), "fold", "value", False, setup=("set fold true",)),
    row("fold-click", ("click", "{ref}"), "fold", "value", True),
    # list and scroll areas
    row("items-select", ("select", "{ref}", "item 3"), "items", "value", "item 3", **NOT_QT),
    row("item-select", ("select", "{ref:item 3}", "item 3"), "items", "value", "item 3",
        headless={"gtk4": NS, "darwin": NS}, headed={"darwin": NS}),
    row("items-click", ("click", "{ref:item 2}"), "items", "value", "item 2",
        headless={"linux": PD}),
    *(row(f"scroll-refused-{way}",
          ("scroll", "{ref:push}", "--direction", way, "--amount", "2", "--timeout-ms", "3000"),
          headless=NS, headed=NS, data=UNSENT, platforms=("wayland",)) for way in ("up", "down", "left", "right")),
    scroll("items-down", "{ref:^Scroll:items}", ("down",), "items", data=SCROLLED, **X11_HEADED),
    # 50 units reach the end, where the default amount of 3 does not
    scroll("items-to-end", "{ref:^Scroll:items}", ("down", "--amount", "50"), "items", 44, data=SCROLLED, **ON_MAC),
    scroll("items-one-unit", "{ref:^Scroll:items}", ("down", "--amount", "1"), "items", 2, data=SCROLLED,
           **X11_HEADED, **ON_X11),
    scroll("wide-right", "{ref:^Scroll:cell 1}", ("right",), "wide", data=SCROLLED, **X11_HEADED),
    # at the start of the area, a direction that the command drops would scroll down
    scroll("items-up-at-top", "{ref:^Scroll:items}", ("up",), None, event=None, data=SCROLLED,
           **X11_HEADED),
    scroll("wide-left-at-start", "{ref:^Scroll:cell 1}", ("left",), None, event=None, data=SCROLLED,
           **X11_HEADED),
    there_and_back("items-down-up", "items", "items", "down", "up", **X11_HEADED),
    there_and_back("wide-right-left", "wide", "cell 1", "right", "left", **X11_HEADED),
    # AppKit lists only the rows that show, so the farthest one with a ref is the cut-off row 7
    row("items-scroll-to", ("scroll-to", "{ref:item 7}"), "items", "scroll",
        data={"action": "scroll-to"}, **ON_MAC),
    row("items-scroll-to-x11", ("scroll-to", "{ref:item 40}"), "items", "scroll", headless={"qt": FAILED},
        headed={"qt": FAILED}, **ON_X11),  # Qt hides an item that is outside the view
    row("wide-scroll-to", ("scroll-to", "{ref:cell 30}"), "wide", "scroll", **NOT_QT),
    # disabled, late and replaced
    row("off-wait", ("click", "{ref:off}"), headless={"darwin": FAILED, "linux": "TIMEOUT"}, headed="TIMEOUT",
        data=UNSENT, timeout_flag="--timeout-ms", default_ms=5000),
    row("off-now", ("click", "{ref:off}", "--timeout-ms", "0"), headless=FAILED, headed=FAILED, data=UNSENT,
        default_ms=500),
    row("late-wait", ("click", "{ref}"), "late", "press",
        setup=("set late shown", "set late disabled", "later 1000 set late enabled")),
    row("late-gone", ("click", "{ref:late}"), setup=("set late shown", "later 0 set late hidden"),
        headless=GOES, headed=GOES,
        data=UNSENT),
    row("late-back", ("click", "{ref}"), "late", "press",
        setup=("set late shown", "later 0 set late hidden", "later 1 set late shown")),
    row("field-survives", ("get", "{ref}", "--property", "value"), "field", value="seed",
        setup=("set field seed", "set late shown", "later 0 set late hidden")),
    # covered
    row("cover-click", ("click", "{ref:push}"), "push", "press", setup=("open cover",), headed=FAILED),
    row("cover-gone", ("click", "{ref:push}"), "push", "press", setup=("open cover", "close cover")),
    row("twin-gone", ("click", "{ref:push}"), "push", "press", setup=("open twin", "close twin")),
    row("sheet-behind", ("click", "{ref:push}"), setup=("open sheet",), headless=FAILED, headed=FAILED,
        data=MODAL),
)
