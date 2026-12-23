"""Sessions, trace, the cursor overlay and the global flags."""

import json

from commands import HEADED_ONLY, ROUTE
from gallery import row

S = ("--session", "{session}")
SECRET = "s3cr3t-zx81"
OWN = ("find", "--app", "{app}", "--name", "push", "--first", *S)  # a snapshot that belongs to the session
CLICK_FOUND = ("click", "{found}", *S)
ENABLE = ("cursor-overlay", "enable", *S)
MULTI = "do session start --cursor --multi-agent"
LOOK = "do find --app {app} --name push --first --session {session}"
DONE = {"disposition": bool}
TYPE_THEN_SHOW = ('[{"command":"type","args":{"ref_id":"{found}","text":"' + SECRET + '"}},'
                  '{"command":"trace","args":{"action":"show","limit":0}}]')
CLICK_THEN_EXPORT = ('[{"command":"click","args":{"ref_id":"{found}"}},'
                     '{"command":"trace","args":{"action":"export","out":"{tmp}/s.html","limit":0}}]')


def silent(trace):  # the reply of `type` shows the field, so only the trace must hide the text
    names = [event.get("event") for event in (trace or {}).get("events", ())]
    return SECRET not in json.dumps(trace) and "command.start" in names and "ref.resolve.ok" in names


def said(*words, code="INVALID_ARGS"):
    return {"code": code, "message": lambda m: all(word in (m or "") for word in words)}


def wrong(name, flags, *words):
    return row(f"cursor-wrong-{name}", (*ENABLE, *flags), headless="INVALID_ARGS", headed="INVALID_ARGS",
               data=said(*words))


def written(path):  # only reads: a missing file "cannot be read", a file that is there is not a PNG
    return {"then": (*ENABLE, "--image", path), "data": said("must be PNG")}


def listed(name, flags, **wanted):
    return row(f"session-start-{name}", ("session", "start", "--name", f"e2e-{name}", *flags),
               then=("session", "list"), data={"sessions": [dict(wanted, name=f"e2e-{name}")]})


ROWS = (
    listed("named", (), trace="on", artifacts="events", ended_at=None),
    listed("quiet", ("--no-trace",), trace="off"),
    listed("shots", ("--screenshots",), artifacts="full"),
    # On X11 the pixels of a covered window cannot be read, so the window goes to the front first.
    row("session-screenshots-kept", OWN, "push", "press",
        setup=("do session start --screenshots", "set window front"), disturbs=True, platforms=("darwin", "linux"),
        then=("batch", CLICK_THEN_EXPORT, *S),
        data={"results": [{"ok": True}, {"data": {"screenshots_embedded": lambda n: (n or 0) > 0}}]}),
    row("session-no-trace-empty", ("trace", "show", *S), setup=("do session start --no-trace", LOOK),
        headless="INVALID_ARGS", headed="INVALID_ARGS", data=said("trace")),
    row("session-start-cursor", ("session", "start", "--cursor", "--multi-agent"),
        data={"cursor_overlay": {"enabled": True, "multi_agent": True}, "rendered": False}),
    row("session-end-seals", ("session", "end", "{session}"), then=ENABLE, data=said("has ended")),
    row("session-end-flag", ("session", "end", *S), then=ENABLE, data=said("has ended")),
    row("session-gc-young", ("session", "gc", "--ended", "--older-than", "999999999"),
        setup=("do session end {session}",), data={"removed": lambda r: r == []}),
    row("session-gc-ended", ("session", "gc", "--ended", "--older-than", "0"),
        setup=(LOOK, "do session end {session}"), data={"removed": bool}),
    row("session-ref-own", OWN, "push", "press", then=CLICK_FOUND, data=DONE),
    row("session-ref-other", OWN, then=("click", "{found}", "--session", "other-scope"),
        data={"code": "SNAPSHOT_NOT_FOUND"}),
    row("trace-hides-typed", ("find", "--app", "{app}", "--name", "field", "--first", *S), "field", "value", SECRET,
        setup=("set focus field",), then=("batch", TYPE_THEN_SHOW, *S),
        data={"results": [{"command": "type", "ok": True}, {"command": "trace", "data": silent}]}),
    row("trace-show-limit", ("trace", "show", *S, "--limit", "2"), setup=(LOOK,),
        data={"returned_events": 2, "truncated": True, "events": lambda e: len(e) == 2}),
    row("trace-show-event", ("trace", "show", *S, "--event", "command.st"), setup=(LOOK,),
        data={"events": lambda e: bool(e) and all(x["event"] == "command.start" for x in e)}),
    row("trace-export-limit", ("trace", "export", *S, "--out", "{tmp}/x.html", "--limit", "5"), setup=(LOOK,),
        data={"path": lambda p: p.endswith("x.html"), "returned_events": 5, "truncated": True, "bytes": bool}),
    row("trace-file", ("click", "{ref}", "--trace", "{tmp}/t.jsonl"), "push", "press", headed=ROUTE,
        **written("{tmp}/t.jsonl")),
    row("trace-strict-unwritable", ("click", "{ref:push}", "--trace", "/dev/null/t.jsonl", "--trace-strict"),
        headless="INVALID_ARGS", headed="INVALID_ARGS", data={"disposition": {"delivery": "not_delivered"}}),
    row("trace-strict-no-sink", ("click", "{ref:push}", "--trace-strict"),
        headless="INVALID_ARGS", headed="INVALID_ARGS", data=said("--trace-strict")),
    # On X11 the pixels of a covered window cannot be read, so the window goes to the front first.
    row("debug-screenshot", ("click", "{ref}", "--debug", "--screenshot", "{tmp}/c.html"), "push", "press",
        setup=("set window front",), disturbs=True, platforms=("darwin", "linux"), **written("{tmp}/c.html")),
    row("debug-alone", ("click", "{ref:push}", "--debug"), headless="INVALID_ARGS", headed="INVALID_ARGS",
        data=said("--screenshot")),
    row("screenshot-alone", ("click", "{ref:push}", "--screenshot", "{tmp}/c.html"),
        headless="INVALID_ARGS", headed="INVALID_ARGS", data=said("--debug")),
    row("verbose-short", ("get", "{ref}", "--property", "title", "-v"), "push", value="push"),
    row("verbose-long", ("click", "{ref}", "--verbose"), "push", "press", headed=ROUTE,
        data={"action": "click", "disposition": bool}),
    row("cursor-enable-style", (
        *ENABLE, "--accent", "#FF0000", "--fill", "#000000", "--rim", "#FFFFFF", "--size", "2",
        "--pointer-image", "{png}", "--pointer-hotspot", "1,2", "--no-ripple", "--no-highlight",
        "--label", "one two three", "--max-words", "2", "--rest-ms", "500"), disturbs=True,
        data={"cursor_overlay": {"enabled": True, "label": "one two…", "max_words": 2, "rest_ms": 500, "style": {
            "accent": "#FF0000", "fill": "#000000", "rim": "#FFFFFF", "size": 2.0, "ripple": False,
            "highlight": False, "images": {"pointer": {"hotspot": {"x": 1.0, "y": 2.0}}}}}}),
    row("cursor-enable-motion", (
        *ENABLE, "--multi-agent", "--image", "{png}", "--hotspot", "4,2", "--travel-ms", "100,200", "--bow", "2",
        "--overshoot", "0.1", "--tremor", "3", "--dwell-ms", "50", "--motion-seed", "7"),
        data={"cursor_overlay": {"multi_agent": True, "motion": {
            "travel_min_ms": 100, "travel_max_ms": 200, "bow": 2.0, "overshoot": 0.1, "tremor": 3.0, "dwell_ms": 50,
            "seed": 7}, "style": {"images": {"arrow": {"hotspot": {"x": 4.0, "y": 2.0}}}}}}),
    row("cursor-enable-agent", (*ENABLE, "--agent-id", "worker-1", "--label", "mine"), setup=(MULTI,),
        data={"agent_id": "worker-1", "cursor_overlay": {"label": "mine"}}),
    wrong("color", ("--accent", "red"), "color"),
    wrong("size", ("--size", "9"), "size"),
    wrong("image", ("--image", "{tmp}/none.png"), "cannot be read"),
    wrong("hotspot", ("--image", "{png}", "--hotspot", "600,0"), "--hotspot"),
    wrong("hotspot-alone", ("--hotspot", "1,1"), "--image"),
    wrong("fill-with-image", ("--image", "{png}", "--fill", "#000000"), "--fill"),
    wrong("travel", ("--travel-ms", "10,20"), "--travel-ms"),
    wrong("bow", ("--bow", "5"), "--bow"),
    wrong("words", ("--max-words", "13"), "word limit"),
    wrong("rest", ("--rest-ms", "soon"), "--rest-ms"),
    row("cursor-no-session", ("cursor-overlay", "enable"), headless="INVALID_ARGS", headed="INVALID_ARGS",
        data=said("session")),
    row("cursor-disable", ("cursor-overlay", "disable", *S), setup=(MULTI,),
        data={"cursor_overlay": {"enabled": False}}),
    row("cursor-disabled-click", OWN, "push", "press",
        setup=(MULTI, "do cursor-overlay disable --session {session}"), then=CLICK_FOUND, data=DONE),
    row("agent-id-required", OWN, setup=(MULTI,), then=CLICK_FOUND, data=said("--agent-id")),
    row("agent-id-given", OWN, "push", "press", setup=(MULTI,), disturbs=True,
        then=(*CLICK_FOUND, "--agent-id", "worker-1"), data=DONE),
    row("agent-id-mouse", ("mouse-click", "--xy", "{xy}", "--agent-id", "worker-1", *S), "push", "press",
        setup=(MULTI, "set window front"), disturbs=True, **HEADED_ONLY),
)
