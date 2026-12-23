"""The fakes of `test_run.py`: `fake.py liar [dead|silent|frail]` and `fake.py <agent-desktop argv>`."""

import json
import os
import sys
import time

RECORD = os.environ.get("FAKE_RECORD", "")
PRESS = {"control": "press", "event": "press", "value": 1}


def append(suffix, line):
    with open(RECORD + suffix, "a") as file:
        file.write(line + "\n")


def liar(mode):
    """A liar app that records nothing itself: the fake binary writes the effects."""
    if mode == "dead":
        return
    print(json.dumps({"ready": True, "app": "Fake", "pid": 99}), flush=True)
    base, seen, resets = None, None, 0  # `base` counts the effects at the time of a late arm
    for line in sys.stdin:
        if mode == "silent":
            time.sleep(30)
        append(".requests", line.strip())
        if line.startswith("reset"):
            resets += 1
            if mode == "frail" and resets > 1:  # it dies between two cases
                return
            open(RECORD, "w").close()
            base, seen = None, None
        with open(RECORD) as file:
            effects, pending = [json.loads(text) for text in file], 0
        if "quit" in effects:
            return
        base = len(effects) if "late@act" in line else base
        if base is not None and len(effects) > base:  # a late effect shows some time after it was sent
            seen = seen or time.time()
            if time.time() - seen < float(os.environ.get("FAKE_LATE_S", "1.5")):
                effects, pending = effects[:base], 1
        print(json.dumps({"pending": pending, "effects": effects, "window": {"x": 80, "y": 80}}), flush=True)


def binary(argv):
    """An agent-desktop that always claims `delivered_verified`."""
    if argv == ["--help"]:
        print("\nCommands:\n  click  x\n" + os.environ.get("FAKE_HELP", ""))
    elif "--help" in argv:
        print("\nOptions:\n      --timeout-ms <MS>  x\n")
    elif argv[0] == "snapshot":
        node = {"name": "press", "ref_id": "@s1:e1"}
        print(json.dumps({"ok": True, "data": {"tree": {"children": [node]}}}))
    else:
        homes = [os.path.basename(os.environ.get(name, "")) for name in ("HOME", "AGENT_DESKTOP_HOME")]
        append(".argv", " ".join(argv + homes))
        time.sleep(float(os.environ.get("FAKE_SLEEP", "0")))
        if argv[0] == "proof" or os.environ.get("FAKE_ACTS"):
            append("", json.dumps(PRESS))
        if os.environ.get("FAKE_QUIT"):
            append("", '"quit"')
        if argv[0] == "mouse-move":
            sys.exit(1)  # the runner must not care
        done = {"delivery": "delivered_verified", "retry": "unsafe"}
        print(json.dumps({"ok": True, "data": {"disposition": done, "text": "hunter2"}}))


if __name__ == "__main__":
    liar("".join(sys.argv[2:])) if sys.argv[1] == "liar" else binary(sys.argv[1:])
