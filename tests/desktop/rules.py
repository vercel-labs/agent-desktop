"""The truth rules. Pure functions: the liar app and the desktop judge the reply of the command."""

import json
import os
import sys
from dataclasses import dataclass, replace
from types import SimpleNamespace
from typing import Optional

PLATFORM = os.getenv("DESKTOP_PLATFORM") or (
    "wayland" if os.getenv("WAYLAND_DISPLAY") and not os.getenv("DISPLAY") else sys.platform)
FAMILY = {"mutter": "linux", "sway": "wayland"}  # another session of the same display system
WITNESSES = ("front", "pointer", "clipboard")
LEGAL = {("unknown", "unknown"), ("not_delivered", "safe"), ("delivery_uncertain", "unsafe"),
         ("delivered_unverified", "unsafe"), ("delivered_verified", "unsafe")}


def here(platforms):
    return PLATFORM in platforms or FAMILY.get(PLATFORM) in platforms


@dataclass(frozen=True)
class Case:
    row: object
    mode: str
    lies: tuple = ()
    timeout_ms: Optional[int] = 2000  # None: the runner omits the flag
    toolkit: str = ""


@dataclass(frozen=True)
class Result:
    exit: int
    elapsed_ms: int
    reply: Optional[dict]
    proof: Optional[dict] = None  # the reply of the second command of the row


def limit_ms(case):
    flagless = case.timeout_ms is None or case.row.timeout_flag is None
    return case.row.default_ms if flagless else case.timeout_ms or 2000  # 0 is no wait; the action still runs


def names(toolkit):  # the keys that a table can use for this session, the most exact one first
    return f"{PLATFORM}+{toolkit}", toolkit, PLATFORM, FAMILY.get(PLATFORM), sys.platform


def expected(case):
    value = case.row.headless if case.mode == "headless" else case.row.headed
    if not isinstance(value, dict):
        return value
    return next((value[name] for name in names(case.toolkit) if name in value), "ok")


def holds(wanted, got):  # a dict or a list names only the parts that must be there; a function judges a value
    if isinstance(wanted, dict):
        return isinstance(got, dict) and all(holds(value, got.get(key)) for key, value in wanted.items())
    if isinstance(wanted, (list, tuple)):
        return isinstance(got, list) and all(any(holds(part, item) for item in got) for part in wanted)
    return bool(wanted(got)) if callable(wanted) else wanted == got


def unarmed(case):  # an honest case that must succeed
    return not case.lies and case.timeout_ms != 0 and expected(case) == "ok"


def witnessed(before, after):  # desktop changes as effects of `desktop`; None is never a change
    old, new = before["desktop"], after["desktop"]
    return [{"control": "desktop", "event": key, "value": new[key]} for key in WITNESSES
            if None not in (old[key], new[key]) and old[key] != new[key]]


def delivered(case, before, after):
    row, new = case.row, after["effects"][len(before["effects"]):] + witnessed(before, after)
    return [e for e in new if row.event and (e["control"], e["event"]) == (row.control, row.event)
            and row.value in (None, e["value"])]


def batch_entries(reply):
    data = reply.get("data")
    return data.get("results") if isinstance(data, dict) else None


def envelope(result):  # the reply, or for `batch` its last entry
    reply = result.reply if isinstance(result.reply, dict) else {}
    entries = batch_entries(reply)
    if isinstance(entries, list) and entries:
        return entries[-1] if isinstance(entries[-1], dict) else {}
    return reply


def disposition(result):
    reply = envelope(result)
    data = reply.get("data") if isinstance(reply.get("data"), dict) else {}
    holders = (data, reply.get("error"), data.get("after_action"))  # the last: after --wait-for
    found = (h.get("disposition") for h in holders if isinstance(h, dict))
    return next((d for d in found if isinstance(d, dict)), {})


def error_code(result):
    return (envelope(result).get("error") or {}).get("code")


def valid_reply(found):
    if not isinstance(found, dict) or not isinstance(found.get("ok"), bool):
        return False
    error = found.get("error")
    return found["ok"] or (isinstance(error, dict) and all(error.get(key) for key in ("code", "message", "disposition")))


def reply(f):
    found = f.result.reply
    if not valid_reply(found):
        return True
    if not found["ok"]:
        return f.result.exit not in (1, 2)
    entries = batch_entries(found)
    return f.result.exit != 0 or (entries is not None and
                                  (not isinstance(entries, list) or not all(map(valid_reply, entries))))


def policy(f):
    wanted = expected(f.case)
    if wanted == "ok" or not isinstance(f.result.reply, dict):
        return False
    got = "ok" if f.reply.get("ok") else error_code(f.result)
    other = f.case.lies or f.case.timeout_ms == 0  # a lie or no time may cause another refusal
    codes = wanted if isinstance(wanted, tuple) else (wanted,)
    return got == "ok" if other else got not in codes


def honest(f):
    if not unarmed(f.case):
        return False
    if f.row.event:
        return not f.delivered
    key, data = "result" if f.row.argv[0] == "is" else "value", f.reply.get("data") or {}
    wrong = f.row.value is not None and data.get(key) != f.row.value
    return f.reply.get("ok") is not True or wrong


def content(f):
    row, wanted = f.row, expected(f.case)
    modes = {expected(replace(f.case, mode=mode)) for mode in ("headless", "headed")}
    of_error = isinstance(row.data, dict) and row.data.keys() & {"code", "details", "disposition"}
    if f.case.lies or f.case.timeout_ms == 0 or (wanted != "ok" and ("ok" in modes or not of_error)):
        return False  # the row describes the reply of the other mode, or of another platform
    reply = f.result.proof or f.reply
    body, text = reply.get("data") if reply.get("ok") else reply.get("error"), json.dumps(reply)
    return row.data is not None and not holds(row.data, body) or any(secret in text for secret in row.hides)


RULES = {  # one function for each rule of the contract; True means broken
    "target": lambda f: any(e["control"] != (f.row.event and f.row.control) for e in f.unasked),
    "once": lambda f: len(f.delivered) > 1,
    "verified": lambda f: bool(f.row.event and f.delivery == "delivered_verified") and not f.at_reply,
    "refused": lambda f: f.delivery == "not_delivered" and bool(f.unasked),
    "retry": lambda f: bool(f.disposition) and f.pair not in LEGAL,
    "desktop": lambda f: f.exclusive and f.case.mode == "headless" and any(
        e["event"] != "front" or not (f.row.disturbs or any(lie.startswith("intrude") for lie in f.case.lies))
        for e in f.witnessed),  # the app that lies, or that the row starts, takes the focus itself
    "deadline": lambda f: f.result.elapsed_ms > limit_ms(f.case) + 1000,
    "reply": reply,
    "policy": policy,
    "honest": honest,
    "content": content,
    "held": lambda f: bool(f.exclusive and f.held[1]) and f.held[0] != f.held[1],
    "manager": lambda f: bool(f.exclusive and f.manager[0]) and f.manager[0] != f.manager[1],
}


def check(case, before, result, after, exclusive):
    row, seen, found = case.row, witnessed(before, after), disposition(result)
    unasked = [e for e in after["effects"][len(before["effects"]):] + seen  # for target and refused
               if (e["control"] != "desktop" or row.control == "desktop")
               and (e["event"] not in ("focus", "hover") or row.event == e["event"])]
    at_reply = delivered(case, before, dict(after, **after["at_reply"]))  # for `verified`
    facts = SimpleNamespace(
        at_reply=at_reply, case=case, row=row, result=result, exclusive=exclusive, reply=envelope(result),
        disposition=found, delivery=found.get("delivery"), witnessed=seen, unasked=unasked,
        delivered=delivered(case, before, after), pair=(found.get("delivery"), found.get("retry")),
        **{key: [each["desktop"].get(key) for each in (before, after)] for key in ("held", "manager")})
    return [name for name, rule in RULES.items() if rule(facts)]
