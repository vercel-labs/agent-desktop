"""Tests of the runner against the fakes of `fake.py`, and of its case sets. They need no desktop."""

import contextlib
import io
import os
import sys
import tempfile
import unittest
from dataclasses import replace
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import app  # noqa: E402
import cover  # noqa: E402
import fill  # noqa: E402
import rules  # noqa: E402
import run  # noqa: E402
from test_rules import CLICK, DESKTOP, Row, broken  # noqa: E402

FAKE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fake.py")


class Runner(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = folder.name
        self.binary = [sys.executable, "-S", FAKE]  # -S starts faster
        self.record = os.path.join(self.folder, "record")
        for patch in (mock.patch.dict(os.environ, {"FAKE_RECORD": self.record}), mock.patch.object(run, "SETTLE_S", 0),
                      mock.patch.object(rules, "PLATFORM", "linux")):
            patch.start()
            self.addCleanup(patch.stop)

    def suite(self, liar_mode="", *extra, row=CLICK, gaps=None, defects=None, front=1, **env):
        rows = row if isinstance(row, list) else [row]
        if gaps is None:
            gaps = {} if rows[0].timeout_flag else {"click --timeout-ms": "The row has no flag."}
        parts = [sys.executable, "-S", FAKE, "liar", liar_mode]
        command = " ".join(f'"{part}"' for part in parts if part)
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err), \
                mock.patch.dict(os.environ, env):
            status = run.main(["--bin", "unused", "--liar", command, *extra], rows=rows,
                              read_desktop=lambda: dict(DESKTOP, front=front), binary=self.binary, gaps=gaps,
                              defects=defects)
        return status, out.getvalue(), err.getvalue()

    def lines(self, suffix):
        with open(self.record + suffix) as file:
            return file.read().splitlines()

    def test_a_binary_that_claims_a_false_success_fails_the_run(self):
        status, out, _ = self.suite()
        self.assertEqual(status, 1)
        self.assertIn("lies=deaf@act timeout=2000 rule=verified got=delivered_verified", out)
        self.assertIn("truth: 0/24\nknown defects: 0\ncoverage: 0/2\nskipped: 30\nabsent: 0\n", out)
        self.assertNotIn("hunter2", out)

    def test_an_acting_binary_fails_only_when_it_claims_verified_before_a_late_effect(self):
        row = replace(CLICK, setup=("set check true",))
        status, out, _ = self.suite("", "--exclusive", row=row, FAKE_ACTS="1", FAKE_LATE_S="0.3")
        self.assertEqual(status, 1)
        early = [line.split(" got=")[0] for line in out.splitlines() if " rule=" in line]
        self.assertEqual(early, [f"row=click mode={mode} lies=late@act timeout=2000 rule=verified"
                                 for mode in ("headless", "headed")])
        self.assertIn("truth: 52/54\nknown defects: 0\ncoverage: 4/4\nskipped: 0\nabsent: 0\n", out)
        self.assertEqual(self.lines(".requests")[:2], ["reset", "set check true"])
        clicks = {" ".join(["click", *head, *limit, "@s1:e1", "home", "state"])
                  for head in ([], ["--headed"]) for limit in ([], ["--timeout-ms", "0"], ["--timeout-ms", "2000"])}
        # The fake `mouse-move` acts and fails; 52 true cases show that it runs before `before` and breaks nothing.
        self.assertEqual(set(self.lines(".argv")), clicks | {"mouse-move --headed --xy=70,70 home state"})

    def test_an_exclusive_headless_case_needs_another_app_in_front(self):
        plain = Row("plain", ("click",), "press", "press", timeout_flag=None)
        asked = replace(plain, setup=("set window front",))
        line = "mode=headless lies=- timeout=default rule=setup got=delivered_verified effects=press:press=1"
        for front, row, platform, count in ((99, plain, "linux", 1), (None, plain, "linux", 1), (1, plain, "linux", 0),
                                            (None, plain, "wayland", 0), (99, asked, "linux", 0)):
            with self.subTest(front=front, platform=platform), mock.patch.object(rules, "PLATFORM", platform):
                _, out, _ = self.suite("", "--exclusive", row=row, front=front, FAKE_ACTS="1")
                self.assertEqual((out.count(line), out.count(" rule=")), (count, count))

    def test_the_end_of_the_app_is_an_effect_and_the_app_starts_again(self):
        close = Row("close", ("click",), "window", "exit", timeout_flag=None)
        with mock.patch.object(run, "PENDING_S", 0.2):
            status, out, _ = self.suite(row=close, FAKE_QUIT="1")
            self.assertEqual((status, out), (0, "truth: 1/1\nknown defects: 0\ncoverage: 1/1\nskipped: 1\nabsent: 0\n"))
            status, out, _ = self.suite(FAKE_QUIT="1", FAKE_ACTS="1")
        self.assertEqual(status, 1)
        self.assertIn("timeout=0 rule=exit got=delivered_verified", out)
        self.assertEqual(out.count("the app ended elapsed="), 24)

    def test_proof_does_not_verify_an_effect_arriving_after_the_reply(self):
        row = replace(CLICK, argv=("click",), then=("proof",), data={"text": "hunter2"})
        status, out, _ = self.suite(row=row)
        self.assertEqual(status, 1)
        self.assertIn("rule=verified got=delivered_verified effects=press:press=1", out)

    def test_a_fixture_that_never_becomes_ready_is_reaped(self):
        fixture = app.App.__new__(app.App)
        command = f'"{sys.executable}" -S -c "import time; time.sleep(30)"'
        try:
            with mock.patch.object(app, "READY_S", 0.2), mock.patch.object(app, "CLOSE_S", 0.1):
                with self.assertRaisesRegex(app.RunFailed, "no reply to 'start'"):
                    fixture.__init__(command)
                self.assertIsNotNone(fixture.process.returncode)
        finally:
            if fixture.process.poll() is None:
                fixture.process.kill()
                fixture.process.wait()

    def test_the_shards_together_run_each_row_once(self):
        rows = [replace(CLICK, name=name, argv=("click", name)) for name in "abc"]  # 6 cases each
        outs = [self.suite("", "--exclusive", "--shard", part, row=rows, FAKE_ACTS="1")[1] for part in ("1/2", "2/2")]
        self.assertEqual([out.split()[1] for out in outs], ["12/12", "6/6"])
        clicks = [line for line in self.lines(".argv") if line.startswith("click")]
        self.assertEqual((len(clicks), len(set(clicks))), (18, 18))

    def test_a_gallery_row_runs_in_each_gallery_app_or_in_the_first_one(self):
        rows = [replace(CLICK, name=app, argv=("click",), app=app) for app in ("gallery", "first")]
        apps = [word for mode in ("a", "b") for word in ("--gallery", f'"{sys.executable}" -S "{FAKE}" liar {mode}')]
        _, out, _ = self.suite("", "--exclusive", *apps, row=rows, FAKE_ACTS="1")
        self.assertIn("truth: 18/18\n", out)

    def test_a_known_defect_passes_only_while_a_case_shows_it(self):
        row = replace(CLICK, argv=("click",))  # 6 cases; the fake claims an effect that does not come
        both = {"click verified": "why", "click honest": "why"}
        for defects, status, text in (
                (both, 0, "truth: 0/6\nknown defects: 6\n"), ({"click verified": "why"}, 1, "known defects: 2\n"),
                (dict(both, **{"click held": "why"}), 2, "remove them from DEFECTS: click held"),
                (dict(both, **{"click held": {"qt": "why"}}), 0, "known defects: 6\n"),
                (dict(both, **{"click held": "sometimes: why"}), 0, "known defects: 6\n"),
                ({"click verified deaf@act": "why"}, 2, "remove them from DEFECTS: click verified deaf@act")):
            with self.subTest(defects):
                got, out, err = self.suite("", "--exclusive", row=row, defects=defects)
                self.assertEqual(got, status)
                self.assertIn(text, out + err)

    def test_a_command_without_a_row_or_a_reason_stops_the_run(self):
        status, _, err = self.suite(FAKE_HELP="  newverb  y")
        self.assertEqual(status, 2)
        self.assertIn("no row proves these: newverb, newverb --timeout-ms; GAPS does not need these: -", err)
        row = replace(CLICK, argv=("click",))  # no lies, so the run that passes the check is short
        gaps = {"newverb": "why", "newverb --timeout-ms": "why"}
        status, _, _ = self.suite(row=row, FAKE_HELP="  newverb  y", gaps=gaps)
        self.assertEqual(status, 1)
        status, _, err = self.suite(row=row, gaps={"click": "why"})
        self.assertIn("no row proves these: -; GAPS does not need these: click", err)

    def test_a_dead_or_silent_liar_app_and_an_unknown_row_fail_the_run(self):
        with mock.patch.object(app, "REPLY_S", 0.5), mock.patch.object(app, "CLOSE_S", 0.1):
            for extra, message in ((("dead",), "closed its output"), (("silent",), "no reply"),
                                   (("", "--only", "clik"), "unknown row: clik")):
                with self.subTest(message):
                    status, out, err = self.suite(*extra)
                    self.assertEqual((status, out), (2, ""))
                    self.assertIn(message, err)

    def test_a_new_app_runs_the_case_when_the_old_one_died_between_two_cases(self):
        _, out, _ = self.suite("frail", row=replace(CLICK, argv=("click",)), FAKE_ACTS="1")
        self.assertIn("truth: 3/3\n", out)
        self.assertEqual(out.count("so a new one runs click"), 2)

    def test_a_command_that_hangs_is_killed_and_breaks_the_deadline(self):
        slow = mock.patch.dict(os.environ, {"FAKE_SLEEP": "30"})
        with slow, mock.patch.object(app, "KILL_GRACE_MS", 1100):
            result = app.run_binary(self.binary + ["click"], dict(os.environ), self.folder, 0)
        self.assertEqual((result.exit, result.reply), (-9, None))
        self.assertIn("deadline", broken(row=replace(CLICK, default_ms=0), elapsed=result.elapsed_ms, timeout=None))


HELP = {"": "Commands:\n  find  x\n  trace  x\n  help  x\n\nOptions:\n  -w, --wait <A>  x\n      --headed  x\n",
        "find": "Options:\n      --as <A>  x [possible values: a, b]\n      --to <A>\n\n          Possible values:\n"
                "          - c: x\n          - d\n      --headed  x\n  -w, --wait <A>  x\n",
        "trace": "Commands:\n  show  x\n\nOptions:\n      --headed  x\n",
        "trace show": "Options:\n      --limit <A>  x\n"}


class Cover(unittest.TestCase):
    def test_the_help_gives_each_command_flag_and_value(self):
        def answer(command, **_):
            return mock.Mock(stdout=HELP[" ".join(command[1:-1])])
        with mock.patch.object(cover.subprocess, "run", answer):
            known = cover.listed(["bin"], None, None)
        find = {"find", "find --as", "find --as a", "find --as b", "find --to", "find --to c", "find --to d"}
        self.assertEqual(known, find | {"trace", "trace show", "trace show --limit", "--headed", "--wait", "-w"})
        rows = [Row("a", ("find", "--as=a", "--to", "c", "-w", "x"), event="press", timeout_flag=None),
                Row("b", ("find", "--as", "b")),  # proves nothing
                Row("c", ("find",), then=("trace", "show"), headless="CODE", timeout_flag=None)]
        lost, stale = cover.missing(known, rows, {"--wait": "why", "trace": "why"})
        self.assertEqual(lost, ["find --as b", "find --to d", "trace show --limit"])
        self.assertEqual(stale, ["trace"])


class Cases(unittest.TestCase):
    def test_case_sets(self):
        def count(row, pairs=False):
            return len(list(run.cases([row], pairs)))
        self.assertEqual(len(run.LIES), 24)
        self.assertEqual((count(CLICK), count(CLICK, True)), (2 * (3 + 24), 2 * (3 + 24 + 276)))
        self.assertEqual(count(replace(CLICK, event=None)), 2 * (3 + 8))
        self.assertEqual(count(replace(CLICK, argv=("press",), timeout_flag=None)), 2)

    def test_placeholders(self):
        box = {"x": 110, "y": 220, "width": 200, "height": 100}
        nodes = [{"name": "press", "ref_id": "@e1", "bounds": box}, {"name": "row 40", "ref_id": "@e2"}]
        tree = {"bounds": {"x": 99, "y": 180}, "children": nodes}  # the title bar is in here, not in `list-windows`
        seen = {"tree": tree, "window": {"id": "w-1"}, "snapshot_id": "s9"}

        def product(*argv):
            listed = [{"id": "w-1", "bounds": {"x": 100, "y": 200}}]
            return listed if argv[0] == "list-windows" else seen

        argv = ("{ref}", "{ref:row 40}", "{xy}", "{xy2}", "--x={x}", "--y={y}", "{window_xy}",
                "{window}", "{snapshot}", "{session}", "{app}", '[{"ref_id":"{ref}"}]')
        self.assertEqual(fill.fill(Row("all", argv, "press"), {"{app}": "Fake", "{session}": "S"}, product), [
            "@e1", "@e2", "160,270", "260,270", "--x=160", "--y=270", "60,70", "w-1", "s9", "S",
            "Fake", '[{"ref_id":"@e1"}]'])
        with self.assertRaises(LookupError):
            fill.fill(Row("gone", ("{ref}",), "slider"), {}, lambda *a: {"tree": tree})


if __name__ == "__main__":
    unittest.main()
