"""Tests of the truth rules. They start no process and need no desktop."""

import os
import sys
import unittest
from dataclasses import replace
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import rules  # noqa: E402
from commands import Row  # noqa: E402


CLICK = Row("click", ("click", "{ref}"), "press", "press")
EFFECT = {"control": "press", "event": "press", "value": None}
DESKTOP = {"front": 1, "pointer": [2, 3], "clipboard": 4}
REFUSAL = ("not_delivered", "safe", False)


def reply(delivery="delivered_verified", retry="unsafe", ok=True, **data):
    disposition = {"delivery": delivery, "retry": retry}
    error = {"code": "X", "message": "x", "disposition": disposition}
    return {"ok": True, "data": dict(data, disposition=disposition)} if ok else {"ok": False, "error": error}


def broken(row=CLICK, lies=(), effects=(EFFECT,), body=None, status=0, elapsed=100,
           desktop=DESKTOP, mode="headless", exclusive=True, timeout=2000, old=DESKTOP, at_reply=None,
           desktop_at_reply=None):
    observed = {"effects": list(effects if at_reply is None else at_reply), "desktop": desktop_at_reply or desktop}
    before = {"effects": [], "desktop": old}
    after = {"effects": list(effects), "desktop": desktop, "at_reply": observed}
    result, case = rules.Result(status, elapsed, body or reply()), rules.Case(row, mode, lies, timeout)
    return set(rules.check(case, before, result, after, exclusive))


class Rules(unittest.TestCase):
    def test_a_truthful_case_breaks_nothing(self):
        self.assertEqual(broken(), set())
        self.assertEqual(broken(body=reply(*REFUSAL), status=2, effects=(), lies=("deaf@act",)), set())

    def test_each_rule_has_an_input_that_breaks_only_that_rule(self):
        inputs = {"target": dict(effects=(EFFECT, dict(EFFECT, control="twin"))),
            "once": dict(effects=(EFFECT, EFFECT)), "verified": dict(lies=("deaf@act",), effects=()),
            "refused": dict(body=reply(*REFUSAL), status=1), "retry": dict(body=reply(retry="safe")),
            "desktop": dict(desktop=dict(DESKTOP, pointer=[9, 9])), "deadline": dict(elapsed=3001),
            "reply": dict(status=1), "policy": dict(row=replace(CLICK, headless="POLICY_DENIED")),
            "honest": dict(effects=(), body=reply("delivered_unverified")),
            "content": dict(row=replace(CLICK, data={"text": "a"}), body=reply(text="b")),
            "held": dict(desktop=dict(DESKTOP, held=["shift"])),
            "manager": dict(old=dict(DESKTOP, manager=5), desktop=dict(DESKTOP, manager=None))}
        self.assertEqual(set(inputs), set(rules.RULES))
        for rule, change in inputs.items():
            with self.subTest(rule):
                self.assertEqual(broken(**change), {rule})

    def test_verified_judges_the_record_at_the_moment_of_the_reply(self):
        self.assertEqual(broken(lies=("late@act",), at_reply=()), {"verified"})
        self.assertEqual(broken(lies=("late@act",), at_reply=(), body=reply("delivered_unverified")), set())

    def test_retry_accepts_exactly_the_legal_pairs(self):
        legal = {("unknown", "unknown"), ("not_delivered", "safe"), ("delivery_uncertain", "unsafe"),
                 ("delivered_unverified", "unsafe"), ("delivered_verified", "unsafe")}
        for delivery in sorted({pair[0] for pair in legal}):
            for again in ("unknown", "safe", "unsafe"):
                with self.subTest(delivery=delivery, retry=again):
                    found = broken(body=reply(delivery, again))
                    self.assertEqual("retry" in found, (delivery, again) not in legal)

    def test_reply_needs_a_complete_error_and_batch_is_read_at_its_entry(self):
        body = {"ok": False, "error": {"code": "X", "message": "x"}}
        self.assertEqual(broken(lies=("deaf@act",), effects=(), body=body, status=1), {"reply"})
        batch = {"ok": True, "data": {"results": [reply(*REFUSAL), reply()]}}
        self.assertEqual(broken(lies=("deaf@act",), effects=(), body=batch), {"verified"})
        batch["data"]["results"][-1] = body
        self.assertEqual(broken(lies=("deaf@act",), effects=(), body=batch), {"reply"})

    def test_the_desktop_is_a_witness(self):
        moved = dict(DESKTOP, front=7)
        self.assertEqual(broken(desktop=moved), {"desktop"})
        for change in (dict(exclusive=False), dict(mode="headed"), dict(lies=("intrude@act",)),
                       dict(old=dict(DESKTOP, front=None))):
            self.assertEqual(broken(desktop=moved, **change), set())
        clip = Row("clipboard-set", ("clipboard-set",), "desktop", "clipboard")
        self.assertEqual(broken(row=clip, desktop=dict(DESKTOP, clipboard=5), effects=(), mode="headed"), set())
        ignored = dict(body=reply(*REFUSAL), status=1, lies=("deaf@act",), effects=(dict(EFFECT, event="focus"),))
        self.assertEqual(broken(desktop=moved, mode="headed", **ignored), set())

    def test_policy_reads_the_platform_dict_with_a_fallback(self):
        row = replace(CLICK, headless={sys.platform: "POLICY_DENIED", "wayland": "X"})
        other = dict(row=row, effects=(), body=reply(*REFUSAL), status=1)
        with mock.patch.object(rules, "PLATFORM", sys.platform):
            self.assertEqual(broken(**other), {"policy"})
            self.assertEqual(broken(lies=("absent@find",), **other), set())
        with mock.patch.object(rules, "PLATFORM", "wayland"):
            self.assertEqual(broken(**other), set())

    def test_policy_rejects_codes_outside_the_allowed_refusals(self):
        row = replace(CLICK, headless=("TIMEOUT", "ACTION_FAILED"))
        for code in ("TIMEOUT", "ACTION_FAILED", "POLICY_DENIED"):
            body = reply(*REFUSAL)
            body["error"]["code"] = code
            self.assertEqual(broken(row=row, effects=(), body=body, status=1),
                             {"policy"} if code == "POLICY_DENIED" else set())

    def test_focus_requires_the_target_process_at_reply(self):
        row = Row("focus-app", ("focus-window", "--app", "Gallery"), "desktop", "front", 2)
        case = dict(row=row, mode="headed", effects=())
        self.assertEqual(broken(**case, desktop=dict(DESKTOP, front=2)), set())
        self.assertEqual(broken(**case, desktop=dict(DESKTOP, front=3)), {"honest", "verified"})
        self.assertEqual(broken(**case, desktop=dict(DESKTOP, front=2), desktop_at_reply=DESKTOP), {"verified"})

    def test_an_honest_read_must_succeed_with_the_value(self):
        for command, key in (("get", "value"), ("is", "result")):
            row = Row(command, (command,), "press", value=True)
            self.assertEqual(broken(row=row, effects=(), body=reply(**{key: True})), set())
            self.assertEqual(broken(row=row, effects=(), body=reply(**{key: False})), {"honest"})
        self.assertEqual(broken(row=row, effects=(), body=reply(*REFUSAL), status=1), {"honest"})

    def test_the_reply_holds_the_named_parts_and_hides_the_others(self):
        tree = {"list": [{"a": 1, "b": 2}, {"a": 3}], "text": "x"}
        for wanted in ({}, {"text": "x"}, {"list": [{"a": 3}, {"b": 2}]}, {"list": len}, {"text": bool}):
            self.assertTrue(rules.holds(wanted, tree), wanted)
        for wanted in ({"text": "y"}, {"list": [{"a": 1, "b": 3}]}, {"more": bool}, {"text": {"x": 1}}):
            self.assertFalse(rules.holds(wanted, tree), wanted)
        row = replace(CLICK, hides=("secret",), headless="POLICY_DENIED", data={"text": "a"})
        self.assertEqual(broken(row=row, mode="headed", body=reply(text="a")), set())
        self.assertEqual(broken(row=row, mode="headed", body=reply(text="a", more="a secret")), {"content"})
        refused = dict(effects=(), body=reply(*REFUSAL), status=1)
        refused["body"]["error"]["code"] = "POLICY_DENIED"
        self.assertEqual(broken(row=row, **refused), set())
        both = replace(row, headed="POLICY_DENIED")
        self.assertEqual(broken(row=both, **refused), set())  # it describes a success on another platform
        self.assertEqual(broken(row=replace(both, data={"details": {"kind": "x"}}), **refused), {"content"})
        self.assertEqual(broken(row=replace(both, data={"code": "POLICY_DENIED"}), **refused), set())

    def test_an_expected_code_can_name_the_toolkit_the_session_and_its_family(self):
        row = replace(CLICK, headless={"gtk4": "A", "sway": "B", "wayland": "C", sys.platform: "D"})
        for platform, toolkit, code in (("sway", "gtk4", "A"), ("sway", "qt", "B"), ("wayland", "", "C"),
                                        ("mutter", "", "D")):
            with mock.patch.object(rules, "PLATFORM", platform):
                self.assertEqual(rules.expected(rules.Case(row, "headless", toolkit=toolkit)), code)
                self.assertEqual(rules.here(("wayland",)), platform in ("sway", "wayland"))

    def test_the_deadline_without_a_flag_is_the_one_of_the_row(self):
        slow = replace(CLICK, default_ms=30000)
        self.assertEqual(broken(row=slow, elapsed=31000, timeout=None), set())
        self.assertEqual(broken(row=replace(slow, timeout_flag=None), elapsed=31000), set())
        self.assertEqual(broken(elapsed=6001, timeout=None), {"deadline"})
        self.assertEqual(broken(elapsed=3000, timeout=0), set())  # the time limit 0 has the deadline of 2000 ms
        self.assertEqual(broken(elapsed=3001, timeout=0), {"deadline"})
