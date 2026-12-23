"""Rows for what surrounds the UI: launch, batch, MCP, errors, skills, sandboxes and notifications."""

import json
import os

import rules
from commands import NS, PD
from gallery import row

ECHO = os.path.join(os.path.dirname(os.path.abspath(__file__)), "linux", "echo_window.py")
ECHO_RUNS = (f"run {ECHO}", "do wait 1500")
MAC, LINUX = ("darwin",), ("linux", "wayland")
ARGS, GONE, FAILED = "INVALID_ARGS", "SANDBOX_NOT_FOUND", "ACTION_FAILED"
NOT_SENT = {"delivery": "not_delivered"}


def both(code):
    return {"headless": code, "headed": code}


def refused(name, argv, code, data, **more):
    return row(name, argv, **both(code), data=data, **more)


def says(*words):
    return lambda text: isinstance(text, str) and all(word in text for word in words)


def entries(*commands):
    return json.dumps([{"command": name, "args": args} for name, args in commands])


def mcp(name, method, params, *flags, **more):
    lines = ({"id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                                                          "clientInfo": {"name": "suite", "version": "1"}}},
             {"method": "notifications/initialized"}, {"id": 2, "method": method, "params": params})
    stdin = "".join(json.dumps(dict(line, jsonrpc="2.0")) + "\n" for line in lines)
    return row(name, ("mcp", *flags), stdin=stdin, default_ms=15000, **more)


def serves(present, absent=()):
    def look(tools):
        names = {tool["name"] for tool in tools or ()}
        return set(present) <= names and not names & set(absent)
    return {"tools": look}


def note(title, body="gallery body"):
    if SENDER == "gallery":
        return (f"run {NOTIFY} gallery 0 '' '{title}' '{body}' " """'["open", "Open"]' '{}' 0; sleep 30""")
    return f"""run osascript -e 'display notification "{body}" with title "{title}"'; sleep 30"""


SENDER = "Script Editor" if rules.PLATFORM == "darwin" else "gallery"
NOTIFY = ("gdbus call --session --dest org.freedesktop.Notifications --object-path /org/freedesktop/Notifications "
          "--method org.freedesktop.Notifications.Notify")
CLEAR = f"do dismiss-all-notifications --headed --app '{SENDER}'"
# macOS reads the list headless while a banner shows, and a banner stays as long as the pointer rests on it.
GONE_BANNER = ("do mouse-move --headed --xy=200,500", "do wait 4000", "do wait 4000") if SENDER != "gallery" else (
    "do wait 1000",)
POSTED = (CLEAR, note("gallery note"), *GONE_BANNER)
LIST = ("list-notifications", "--headed", "--text", "gallery note")
LISTED = {"darwin": PD, "mutter": NS}
MINE = ("--expected-title", "gallery note")


def notice(name, argv, headed="ok", setup=POSTED, headless=PD, platforms=("darwin", "mutter"), **more):
    return row(name, argv, setup=setup, headless=headless, headed=headed, platforms=platforms, default_ms=15000, **more)


def on(command, name="check", **args):
    return command, dict(args, ref_id="{ref:%s}" % name)


MISSING = ("snapshot", {"app": "NoSuchApp999"})

ROWS = (
    # launch: against the running app, every flag that needs a new process refuses and sends nothing
    row("launch-app-flag", ("launch", "--app", "{app}"), platforms=MAC, default_ms=30000,
        data={"app": "Gallery", "window": {"title": "Gallery"}, "disposition": NOT_SENT}),
    refused("launch-no-attach", ("launch", "{app}", "--no-attach"), FAILED,
            {"details": {"pid": bool}, "disposition": NOT_SENT}, platforms=MAC),
    refused("launch-env-running", ("launch", "{app}", "--env", "A=1"), FAILED,
            {"details": {"environment": ["A"]}, "disposition": NOT_SENT}, platforms=MAC),
    refused("launch-arg-running", ("launch", "{app}", "--arg=zz"), FAILED,
            {"details": {"arguments": ["zz"]}, "disposition": NOT_SENT}, platforms=MAC),
    refused("launch-cwd-mac", ("launch", "{app}", "--cwd", "/tmp"), "ACTION_NOT_SUPPORTED",
            {"message": says("working directory"), "disposition": NOT_SENT}, platforms=MAC),
    refused("launch-cdp-running", ("launch", "{app}", "--cdp"), FAILED,
            {"details": {"kind": "cdp_requires_fresh_launch"}, "disposition": NOT_SENT}),
    refused("launch-unknown", ("launch", "NoSuchApp999"), "APP_NOT_FOUND",
            {"suggestion": bool, "disposition": NOT_SENT}),
    row("launch-inputs", ("launch", ECHO, "--arg=one", "--arg=-two", "--env", "ECHO_VAR=hi", "--cwd", "/usr"),
        platforms=LINUX, default_ms=30000, data={"window": {"title": "echo args=one,-two env=hi cwd=/usr"}}),
    row("launch-activate-echo", ("launch", ECHO, "--activate"), headless=PD, platforms=LINUX, default_ms=30000,
        data={"window": {"is_focused": not rules.here(("wayland",))}}),  # Wayland lets no app raise another one
    row("launch-app-attach", ("launch", "--app", ECHO), setup=ECHO_RUNS, platforms=LINUX, default_ms=30000,
        data={"disposition": NOT_SENT, "window": {"title": says("echo args= ")}}),
    refused("launch-no-attach-script", ("launch", ECHO, "--no-attach"), FAILED, {"disposition": NOT_SENT},
            setup=ECHO_RUNS, platforms=LINUX, default_ms=30000),
    row("launch-no-window", ("launch", ECHO, "--arg=silent", "--timeout", "3000"),
        data={"pid": lambda pid: isinstance(pid, int) and pid > 0, "window": None}, platforms=LINUX, default_ms=3000),
    # batch: the rules judge its last entry, so `then` judges the whole reply
    row("batch-order", ("version",), "check", "value", False, default_ms=15000,
        then=("batch", entries(on("check"), on("uncheck"), on("is", property="checked"))),
        data={"completed_entries": 3, "results": [{"index": 2, "data": {"result": False}}]}),
    row("batch-goes-on", ("version",), "check", "value", True, default_ms=15000,
        then=("batch", entries(on("is", property="checked"), MISSING, on("check"))),
        data={"completed_entries": 3, "results": [{"index": 1, "ok": False}, {"index": 2, "ok": True}]}),
    row("batch-stop-on-error", ("version",), "check", "value", True, default_ms=15000,
        then=("batch", entries(on("check"), MISSING, on("click", "push")), "--stop-on-error"),
        data={"completed_entries": 2, "not_started_entries": 1,
              "stopped": {"index": 1, "reason": "stop_on_error"}}),
    refused("batch-malformed", ("batch", entries(on("check"), ("click", {"ref_id": "@e1"}))), ARGS,
            {"details": {"batch_index": 1}, "disposition": NOT_SENT}),
    row("batch-timeout", ("version",), default_ms=15000,
        then=("batch", entries(("wait", {"ms": 3000}), on("check")), "--timeout-ms", "500"),
        data={"timeout_ms": 500, "not_started_entries": 1, "results": [{"error": {"code": "TIMEOUT"}}]}),
    # error contract
    refused("error-bare-ref", ("click", "@e1"), ARGS, {"message": says("@e1"), "disposition": NOT_SENT}),
    refused("error-unknown-snapshot", ("click", "@sdeadbeef:e1"), "SNAPSHOT_NOT_FOUND",
            {"recovery": {"requires_fresh_snapshot": True}, "disposition": NOT_SENT}),
    refused("error-unknown-app", ("snapshot", "--app", "NoSuchApp999"), "APP_NOT_FOUND",
            {"suggestion": says("list-apps"), "disposition": NOT_SENT}),
    refused("error-no-argument", ("click",), ARGS, {"message": says("required", "<REF>")}),
    refused("error-unknown-flag", ("click", "{ref:push}", "--bogus"), ARGS, {"message": says("--bogus")}),
    refused("error-closed-alert", ("snapshot", "--app", "{app}", "--surface", "alert"), "ELEMENT_NOT_FOUND",
            {"disposition": NOT_SENT}),
    row("error-dead-app", ("wait", "3000"), "window", "exit", setup=("run sleep 2; kill -9 {pid}; sleep 20",),
        default_ms=3000, then=("click", "{ref:push}"),
        data={"code": lambda code: code in ("STALE_REF", "ELEMENT_NOT_FOUND")}),
    # mcp
    mcp("mcp-tools", "tools/list", {}, data=serves(("desktop_snapshot", "desktop_click"))),
    mcp("mcp-read-only", "tools/list", {}, "--read-only",
        data=serves(("desktop_snapshot",), ("desktop_click", "desktop_set_value"))),
    mcp("mcp-compact", "tools/list", {}, "--compact", data={"tools": lambda tools: sorted(
        tool["name"] for tool in tools) == ["desktop_act", "desktop_batch", "desktop_observe"]}),
    mcp("mcp-allow-headed", "tools/list", {}, "--allow-headed", data=serves(("desktop_mouse_move",))),
    mcp("mcp-call", "tools/call", {"name": "desktop_close_app", "arguments": {"app": "Gallery"}},
        control="window", event="exit", platforms=MAC),  # the gtk3 gallery crashes on close
    # skills, version, status, permissions
    row("skills", ("skills",), data={"skills": [{"name": "agent-desktop-ffi"}]}),
    row("skills-list-names", ("skills", "list"), data={"skills": [{"name": "agent-desktop", "summary": bool}]}),
    row("skills-get-main", ("skills", "get", "desktop"), data={"content": says("# agent-desktop")}),
    row("skills-get-full", ("skills", "get", "ffi", "--full"), data={"content": says("# Pointer ownership")}),
    row("skills-get-reference", ("skills", "get", "ffi", "ownership"),
        data={"content": says("# Pointer ownership")}),
    row("skills-path-embedded", ("skills", "path"), data={"location": "embedded"}),
    row("version-data", ("version",), data={"version": says("."), "os": bool, "target": bool}),
    row("status-data", ("status",), data={"platform": lambda name: name in ("macos", "linux"),
                                          "supported_surfaces": bool}),
    row("permissions-data", ("permissions",), data={"accessibility": {"state": "granted"}}),
    refused("permissions-guide", ("permissions", "--guide"), "PLATFORM_NOT_SUPPORTED",
            {"disposition": NOT_SENT}, platforms=LINUX),
    row("permissions-request", ("permissions", "--request"), data={"accessibility": {"state": "granted"}},
        platforms=LINUX),
    # sandbox: only forms that install and create nothing
    row("sandbox-list", ("sandbox", "list"), data={"sandboxes": []}),
    *(refused(f"sandbox-{verb}", ("sandbox", verb, "nope-x"), GONE, {"message": says("nope-x")})
      for verb in ("status", "stop", "start", "rm")),
    row("sandbox-exec", ("sandbox", "exec", "nope-x", "--", "version"), headless=GONE, headed=ARGS,  # no option
        data={"disposition": NOT_SENT}),
    refused("sandbox-start-set", ("sandbox", "start", "nope-x", "--set", "bad"), ARGS,
            {"message": says("key=value")}),
    refused("sandbox-create", ("sandbox", "create", "nope-x", "--provider", "nope"), ARGS,
            {"message": says("Unknown sandbox provider nope")}),
    refused("sandbox-install", ("sandbox", "install", "nope"), ARGS,
            {"message": says("Unknown sandbox provider nope")}),
    # notifications: CLEAR names the sender of the notes; GNOME shows its list only while it is open
    notice("note-list", ("list-notifications", "--text", "gallery note"), data={"notifications": [
        {"title": "gallery note", "app_name": SENDER}]}, headless={"mutter": NS}),
    notice("note-list-text", ("list-notifications", "--text", "gallery-nothing"), data={"count": 0},
           headless={"mutter": NS}),
    notice("note-list-limit", ("list-notifications", "--limit", "0"), data={"count": 0}, headless={"mutter": NS}),
    notice("note-list-app", ("list-notifications", "--app", "gallery-nobody"), data={"count": 0}, headless=LISTED),
    notice("note-wait", ("wait", "--notification", "--text", "gallery late", "--timeout", "12000"),
           setup=(CLEAR, "run sleep 2; " + note("gallery late")[4:]), headless=LISTED,
           data={"matched": True, "notification": {"title": "gallery late"}}),
    notice("note-dismiss-app", ("dismiss-notification", "1", *MINE, "--app", "gallery-nobody"),
           "NOTIFICATION_NOT_FOUND"),
    notice("note-dismiss-sender", ("dismiss-notification", "1", *MINE, "--expected-app", "gallery-nobody"),
           "NOTIFICATION_NOT_FOUND"),
    notice("note-dismiss", ("dismiss-notification", "1", *MINE), then=LIST, data={"count": 0}),
    notice("note-action-sender", ("notification-action", "1", "Open", *MINE, "--expected-app", "gallery-nobody"),
           "NOTIFICATION_NOT_FOUND"),
    notice("note-action", ("notification-action", "1", "Open", *MINE), then=LIST, data={"count": 0},
           platforms=("mutter",)),
    notice("note-action-name", ("notification-action", "1", "gallery-none", *MINE), {"darwin": FAILED, "mutter": NS},
           data={"disposition": NOT_SENT}),
    notice("note-clear", ("dismiss-all-notifications", "--app", SENDER), then=LIST, data={"count": 0}),
)
