"""Run with python3 benchmarks/perf_ab_probe_test.py."""
import io
import os
import subprocess
import sys
import tempfile
from pathlib import Path
from unittest.mock import patch

import perf_ab_probe as probe
import perf_report_html as renderer


def check_balanced_order_and_percentile():
    calls = []
    with patch.object(probe, "run", side_effect=lambda binary, case: (
        calls.append((binary, case)) or 1, None
    )), patch.object(probe, "envelope", return_value={"ok": True}):
        results, shapes = probe.collect(
            {"HEAD": "new", "BASE": "old"},
            lambda _: [("first", ["first"]), ("second", ["second"])],
            2,
        )
    assert calls == [
        ("new", "first"), ("old", "first"),
        ("new", "second"), ("old", "second"),
        ("old", "first"), ("new", "first"),
        ("old", "second"), ("new", "second"),
    ]
    results["HEAD"]["first"] = [(n, True) for n in range(1, 11)] + [(999, False)]
    summary = probe.summarize(results, shapes)["first"]["HEAD"]
    assert summary["p50_ms"] == 5.5
    assert summary["p95_ms"] == 10
    assert summary["ok_rate"] == 10 / 11


def check_report_and_cases():
    assert probe.app_cases("fixture")[-1][1] == [
        "find", "--app", "fixture", "--role", "button", "--first"
    ]
    assert probe.tree_stats({"data": {"tree": {"children": [{}]}, "ref_count": 1}}) == (2, 2, 1)
    payload = {"app": "<script>", "cases": {"find": {
        "HEAD": {"p50_ms": None, "p95_ms": None, "ok_rate": 0},
        "BASE": {"p50_ms": 2, "p95_ms": 3, "ok_rate": 1},
    }}}
    html = renderer.live_report(payload)
    assert "&lt;script&gt;" in html and "<script>" not in html
    assert "not comparable" in html and ">0.00<" in html and ">3.00<" in html
    html = renderer.synthetic_report({"scenarios": [{"legacy_snapshot": {"correct_all_runs": False}}]})
    assert "FAIL" in html and "not revision A/B" in html and "Refs re-resolvable" in html


def check_all_snapshot_shapes_and_completeness():
    results = {"HEAD": {"snapshot": [(1, True), (2, True)]}}
    for observed, expected, complete in [
        ([(2, 1, 1), (2, 1, 1)], (2, 1, 1), 1.0),
        ([(2, 1, 1), (3, 1, 2)], None, 1.0),
        ([(2, 1, 1), None], None, 0.5),
    ]:
        summary = probe.summarize(results, {"HEAD": {"snapshot": observed}})["snapshot"]["HEAD"]
        assert summary["shape"] == expected
        assert summary["complete_rate"] == complete
        assert summary["observed_shapes"] == observed


def check_state_lifetime():
    argv = ["probe", "--mode", "app", "--app", "fixture",
            "--head-bin", "new", "--base-bin", "old", "--rounds", "2"]
    homes = {}

    def sample(args, *, env, **kwargs):
        home = Path(env["AGENT_DESKTOP_HOME"])
        assert home.is_dir()
        assert "AGENT_DESKTOP_SESSION" not in env
        homes.setdefault(args[0], home)
        assert homes[args[0]] == home
        (home / "state").write_text("sample")
        return subprocess.CompletedProcess(args, 0, '{"ok":true,"data":{"complete":true,"tree":{}}}')

    with tempfile.TemporaryDirectory() as root, patch.object(tempfile, "tempdir", root):
        with patch.object(sys, "argv", argv), patch.dict(os.environ, AGENT_DESKTOP_SESSION="parent"):
            with patch.object(sys, "stdout", io.StringIO()), patch.object(subprocess, "run", side_effect=sample):
                probe.main()
            assert homes["new"] != homes["old"]
            assert not list(Path(root).iterdir())

            with patch.object(subprocess, "run", side_effect=subprocess.TimeoutExpired("new", 90)):
                try:
                    probe.main()
                except subprocess.TimeoutExpired:
                    pass
                else:
                    raise AssertionError("probe swallowed the timeout")
            assert not list(Path(root).iterdir())


if __name__ == "__main__":
    check_state_lifetime()
    check_balanced_order_and_percentile()
    check_report_and_cases()
    check_all_snapshot_shapes_and_completeness()
