"""Compare the help of agent-desktop with the rows: each command, flag and value needs a row that proves something."""

import re
import subprocess

VALUES = {  # values that the help shows only inside its text
    "get --property": "text value title bounds role states url",
    "is --property": "visible enabled checked focused expanded selected",
    "wait --predicate": "exists enabled visible actionable value",
    "wait --action": "click type set-value clear",
    "wait --surface": "popover sheet alert menu any",
    "wait --event": "window-opened window-closed app-launched app-terminated focus-changed surface-appeared "
                    "surface-dismissed",
    "scroll --direction": "up down left right",
    "mouse-click --button": "left right middle",
    "mouse-click --modifiers": "shift meta ctrl alt",
    "clipboard-get --format": "text auto image file-urls",
}
FLAG = re.compile(r"^ {2,6}(?:(-\w), )?(--[a-z][a-z0-9-]*)", re.M)


def listed(binary, env, cwd, path=(), root=frozenset()):
    """Return what the help lists below `path`: `find`, `find --role`, `find --surface dock`, `--headed`."""
    done = subprocess.run([*binary, *path, "--help"], capture_output=True, text=True, env=env, cwd=cwd, timeout=30)
    commands, _, options = done.stdout.partition("Options:\n")
    commands = commands.partition("Commands:\n")[2]
    found = {" ".join(path)} - {""}
    marks = list(FLAG.finditer(options))
    own = {flag for mark in marks for flag in mark.groups() if flag} - root
    for mark, after in zip(marks, [mark.start() for mark in marks[1:]] + [None]):
        name, text = " ".join((*path, mark[2])), options[mark.start():after]
        if mark[2] in own:
            inline = re.search(r"\[possible values: ([^\]]+)", text)
            values = inline[1].split(", ") if inline else re.findall(r"^ +- ([a-z-]+)", text, re.M)
            found |= {f"{name} {value}" for value in values or VALUES.get(name, "").split()}
    found |= {" ".join((*path, flag)) for flag in own}
    for name in re.findall(r"^  ([a-z][a-z-]*)", commands, re.M):
        if name != "help":
            found |= listed(binary, env, cwd, (*path, name), root or frozenset(own))
    return found


def proves(row):
    codes = [code for wanted in (row.headless, row.headed)
             for code in (wanted.values() if isinstance(wanted, dict) else [wanted])]
    return bool(row.event or row.data or row.hides or row.value is not None or set(codes) != {"ok"})


def used(argv, known):
    """Return the items of `known` that one command line uses."""
    pair = " ".join(argv[:2])
    path = pair if pair in known and " -" not in pair else argv[0]
    found = {path, path.split(" ")[0]}
    for word, after in zip(argv, [*argv[1:], ""]):
        flag, _, value = word.partition("=")
        for name in (flag, f"{path} {flag}"):
            found |= {name, f"{name} {value or after}"}
    return found & known


def missing(known, rows, gaps):
    """Return what has no row and no reason in `gaps`, and the reasons that a row makes useless."""
    covered = set()
    for row in filter(proves, rows):
        for argv in (row.argv, row.then):
            if argv:
                covered |= used([*argv, row.timeout_flag or "", "--headed"], known)
    return sorted(known - covered - set(gaps)), sorted(covered & set(gaps))
