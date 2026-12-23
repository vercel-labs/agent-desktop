"""Run agent-desktop against the test apps and report each broken truth rule."""

import argparse
import contextlib
import itertools
import json
import os
import re
import shlex
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from dataclasses import replace

import cover
import rules
from app import App, Exited, RunFailed, run_binary
from commands import Row
from fill import fill, picture, put

LIES = tuple(f"{lie}@{step}" for lie in "absent partial bounds twin deaf late intrude hang".split()
             for step in ("find", "act", "confirm"))
CONTROLS = ("press", "field", "check", "slider", "choice", "fold")
TIMEOUTS = (0, 2000, None)
PARTS = ("push", "check", "one", "two", "tab one", "tab two", "stepper", "slider", "choice", "field", "secret", "notes",
         "link", "branch", "items", "fold", "off", "late", "source", "target", "tool", "menu item", "opener", "pad",
         "wide", "swatch", "tray", "sheet", "alert", "popover", "menu", "twin", "cover")  # of the gallery app
EXIT = {"control": "window", "event": "exit", "value": None}
SETTLE_S, PENDING_S, PROOF_S = 0.1, 5, 3


def cases(rows, pairs):
    for row in rows:
        flagged = row.timeout_flag is not None
        element = row.app == "liar" and row.control in CONTROLS and any("{ref" in a for a in row.argv)
        lies = [lie for lie in LIES if row.event or lie.endswith("@find")] if element else []
        lie_sets = [(lie,) for lie in lies] + list(itertools.combinations(lies, 2) if pairs else ())
        for mode in ("headless", "headed"):
            if mode == "headed" and row.app != "liar" and rules.PLATFORM == "wayland":
                continue  # GNOME refuses the pointer and the focus there, which the rows of the liar prove
            for timeout in TIMEOUTS if flagged else (None,):
                yield rules.Case(row, mode, (), timeout)
            for armed in lie_sets:
                yield rules.Case(row, mode, armed, 2000 if flagged else None)


def needs_desktop(case):
    return case.mode == "headed" or case.row.disturbs or any("intrude" in lie for lie in case.lies)


class Runner:
    def __init__(self, binary, programs, env, tmp, desktop, exclusive):
        self.binary, self.env, self.tmp = binary, env, tmp
        self.desktop, self.exclusive, self.app, self.helpers = desktop, exclusive, None, []
        self.known = {"{png}": picture(os.path.join(tmp, "image.png"))}
        self.known.update({f"{{{kind}}}": command for kind, command in reversed(programs)})  # for `run`

    def product(self, *argv):  # the data of a command that prepares a case
        reply = run_binary(self.binary + list(argv), self.env, self.tmp, 5000).reply or {}
        if not reply.get("ok"):
            error = reply.get("error") or {}
            raise LookupError(f"{argv[0]} gave {error.get('code')}: {error.get('message')}")
        return reply.get("data") or {}

    def witness(self):
        return dict(self.app.state(), desktop=self.desktop())

    def close(self):
        if self.app:
            self.app.close()
        self.app = None

    def start(self, command):
        if self.app and self.app.command != command:
            self.close()
        self.app = self.app or App(command)
        return self.app

    def prepare(self, step, values):  # `do <command>`, `run <program>`, or a request for the app
        kind, _, rest = put([step], values)[0].partition(" ")
        if kind == "do":
            reply = self.product(*fill(Row("", tuple(shlex.split(rest)), None), values, self.product))
            if rest.startswith("session start"):
                values["{session}"] = reply.get("session_id")
        elif kind == "run":
            self.helpers.append(subprocess.Popen(rest, shell=True, start_new_session=True, stdin=subprocess.DEVNULL,
                                                 stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
        else:
            self.app.state(f"{kind} {rest}")

    def run(self, case):  # returns (broken rules, effect happened, code or delivery, app ended unasked, ms)
        row, values = case.row, dict(self.known)
        values.update({"{app}": self.app.name, "{pid}": self.app.pid, "{tmp}": tempfile.mkdtemp(dir=self.tmp)})
        try:
            window = self.app.state("reset")["window"]
            if case.mode == "headed" and "x" in window:  # the pointer starts outside; a failure here breaks nothing
                with contextlib.suppress(LookupError):
                    self.product("mouse-move", "--headed", f"--xy={round(window['x']) - 10},{round(window['y']) - 10}")
                self.app.state("reset")  # forget what the pointer did on its way
            if "{session}" in " ".join((*row.argv, *row.then, *row.setup)):
                self.prepare("do session start", values)
            for step in row.setup:
                if not step.startswith("later"):
                    self.prepare(step, values)
            argv = fill(row, values, self.product)
            before = self.witness()
            if case.lies:
                self.app.state(f"arm {row.control} {' '.join(case.lies)}")
            for step in row.setup:  # what must happen while the command runs
                if step.startswith("later"):
                    self.prepare(step, values)
            if row.value == "{pid}":
                case = replace(case, row=replace(row, value=self.app.pid))
            return self.act(case, argv, before, values)
        except (LookupError, TypeError) as error:
            return ["setup"], False, f"{type(error).__name__}: {error}", False, 0
        finally:
            for helper in self.helpers:
                with contextlib.suppress(ProcessLookupError, PermissionError):  # it ended already
                    os.killpg(helper.pid, signal.SIGTERM)
                helper.wait()
            self.helpers.clear()
            if row.argv[0] == "drag":  # GTK 3 keeps two hidden windows after a drag, so the next case gets a new app
                self.close()
            if values.get("{session}"):
                with contextlib.suppress(LookupError):  # the row can end it too
                    self.product("session", "end", values["{session}"])

    def second(self, row, result, values):  # the second command; its effect can need some time to show
        found = re.search(r'"ref_id": "([^"]+)"', json.dumps(result.reply))
        argv = self.binary + put(list(row.then), dict(values, **{"{found}": found and found[1]}))
        end = time.monotonic() + PROOF_S
        while True:
            proof = run_binary(argv, self.env, self.tmp, 5000).reply or {}
            if rules.holds(row.data, proof.get("data")) or time.monotonic() > end:
                return replace(result, proof=proof)
            time.sleep(0.2)

    def act(self, case, argv, before, values):
        row, flags = case.row, ["--headed"] if case.mode == "headed" else []
        if case.timeout_ms is not None:
            flags += [row.timeout_flag, str(case.timeout_ms)]
        command, pid = self.binary + argv[:1] + flags + argv[1:], self.app.pid
        result = run_binary(command, self.env, self.tmp, rules.limit_ms(case), row.stdin)
        if argv[:2] == ["session", "start"]:
            values["{session}"] = (rules.envelope(result).get("data") or {}).get("session_id")
        ended, at_reply = False, None
        with contextlib.suppress(Exited):
            at_reply = self.witness() if row.event == "front" else {"effects": self.app.state()["effects"]}
        if row.then:
            result = self.second(row, result, values)
        try:
            if at_reply is None:
                raise Exited()
            if any(lie.startswith("hang") for lie in case.lies):  # a frozen app can still do the action now
                self.app.state("thaw")
            if row.event == "exit":
                with contextlib.suppress(subprocess.TimeoutExpired):
                    self.app.process.wait(timeout=PENDING_S)
            time.sleep(SETTLE_S)  # real input can reach the app some milliseconds after the reply
            end = time.monotonic() + PENDING_S
            while self.app.state()["pending"] and time.monotonic() < end:
                time.sleep(0.05)
            after = self.witness()
        except Exited:
            last = self.app.last
            after = dict(last, pending=0, effects=last["effects"] + [EXIT], desktop=self.desktop())
            ended = row.event != "exit"
            self.close()
        after["at_reply"] = after.copy() if at_reply is None else at_reply
        broken = rules.check(case, before, result, after, self.exclusive)
        if ended:
            broken.append("exit")
        if after["pending"]:
            broken.append("setup")  # the work was not done in PENDING_S
        front = before["desktop"]["front"]
        asked = any(step.startswith(("open", "set window front")) for step in row.setup)
        hidden = front == pid or (front is None and not rules.here(("wayland",)))  # a stolen focus cannot show
        if self.exclusive and case.mode == "headless" and hidden and not asked:
            broken.append("setup")
        seen = ",".join(f"{e['control']}:{e['event']}" + ("" if e["value"] is None else f"={json.dumps(e['value'])}")
                        for e in after["effects"][len(before["effects"]):])
        answer = rules.error_code(result) or rules.disposition(result).get("delivery") or "-"
        answer += f" effects={seen or 'none'}"
        return broken, bool(rules.delivered(case, before, after)), answer, ended, result.elapsed_ms


def lacks(row, parts):  # the row names a part of the gallery that this toolkit does not have
    text = " ".join((*row.argv, *row.then, *row.setup))
    named = [row.control or "", *re.findall(r"\{ref:(?:\^\w+:)?([^}]+)\}", text), *re.findall(r"open (\w+)", text)]
    return any(name not in parts and any(name == part or name.startswith(part + " ") for part in set(PARTS) - parts)
               for name in named)


def describe(case):
    lies, timeout = ",".join(case.lies) or "-", "default" if case.timeout_ms is None else case.timeout_ms
    toolkit = case.toolkit and f"toolkit={case.toolkit} "
    return f"row={case.row.name} {toolkit}mode={case.mode} lies={lies} timeout={timeout}"


def report(case, broken, answer, ended, elapsed):  # never the data of a reply
    for tail in [f"rule={rule} got={answer}" for rule in broken] + ["the app ended"] * ended:
        print(f"{describe(case)} {tail} elapsed={elapsed}ms", flush=True)


def run_suite(args, rows, names, gaps, defects, read_desktop, binary, tmp):
    env = {k: v for k, v in os.environ.items() if not k.startswith("AGENT_DESKTOP_")}
    home = os.path.join(tmp, "home")
    os.mkdir(home, 0o700)
    env.update(HOME=home, AGENT_DESKTOP_HOME=os.path.join(tmp, "state"))
    lost, stale = cover.missing(cover.listed(binary, env, tmp), rows, gaps)
    if (lost or stale) and not names and rules.PLATFORM != "sway":  # a run of some rows makes no claim about the others
        raise RunFailed(f"no row proves these: {', '.join(lost) or '-'}; "
                        f"GAPS does not need these: {', '.join(stale) or '-'}")
    # A person moves the pointer at any time, so without --exclusive the desktop is no witness.
    desktop = read_desktop if args.exclusive else lambda: dict.fromkeys(rules.WITNESSES)
    programs = [("liar", args.liar)] + [("gallery", command) for command in args.gallery]
    runner = Runner(binary, programs, env, tmp, desktop, args.exclusive)
    first, step = map(int, args.shard.split("/"))
    chosen = [row for row in rows if not names or row.name in names][first - 1::step]
    plan = [(command, case) for kind, command in programs for case in cases(
        [row for row in chosen if row.app == kind or row.app == "first" and command in args.gallery[:1]], args.pairs)]
    total, true, honest, covered, skipped, absent, known, due, seen = 0, 0, 0, 0, 0, 0, 0, set(), set()
    try:
        for command, case in plan:
            if not args.exclusive and needs_desktop(case):
                skipped += 1
                continue
            app = runner.start(command)
            if app.parts and lacks(case.row, app.parts):
                absent += 1
                continue
            case = replace(case, toolkit=app.toolkit)
            try:
                done = runner.run(case)
            except Exited as end:  # GTK 3 can crash on Wayland while it waits for the next case
                print(f"{end}, so a new one runs {case.row.name}", flush=True)
                runner.close()
                runner.start(command)
                done = runner.run(case)
            broken, happened, answer, ended, elapsed = done
            report(case, broken, answer, ended, elapsed)
            keys = rules.names(case.toolkit)[:4]  # without the system, so `linux` means X11 here
            listed = {defect for defect, where in defects.items() if defect.split()[0] == case.row.name
                      and (isinstance(where, str) or next((where[key] for key in keys if key in where), None))}
            found = [{defect for defect in listed if f"{case.row.name} {rule} {','.join(case.lies)}".startswith(defect)}
                     for rule in broken]
            always = {defect for defect in listed if "sometimes" not in str(defects[defect])}
            due, seen = due | always, seen.union(*found)
            total, true, known = total + 1, true + (not broken), known + bool(broken and all(found))
            must = bool(case.row.event) and rules.unarmed(case)
            honest, covered = honest + must, covered + (must and happened)
    finally:
        runner.close()
    print(f"truth: {true}/{total}\nknown defects: {known}\ncoverage: {covered}/{honest}\nskipped: {skipped}\n"
          f"absent: {absent}", flush=True)
    if not total:
        raise RunFailed("no case ran")
    if due - seen:
        raise RunFailed(f"no case shows these any more, so remove them from DEFECTS: {', '.join(sorted(due - seen))}")
    return 0 if true + known == total else 1


def main(argv=None, rows=None, read_desktop=None, binary=None, gaps=(), defects=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin", required=True, help="the agent-desktop binary")
    parser.add_argument("--liar", required=True, help="the command that starts the liar app")
    parser.add_argument("--gallery", action="append", default=[], help="the command that starts a gallery app")
    parser.add_argument("--only", nargs="+", help="row names")
    parser.add_argument("--pairs", action="store_true", help="also run each pair of lies")
    parser.add_argument("--shard", default="1/1", metavar="N/M", help="run only part N of M")
    parser.add_argument("--exclusive", action="store_true", help="no person uses this desktop")
    args = parser.parse_args(argv)
    if rows is None:
        from table import DEFECTS as defects, GAPS as gaps, ROWS as rows
    if read_desktop is None:
        from desktop import read as read_desktop
    try:
        names = set(",".join(args.only or ()).split(",")) - {""}
        if unknown := names - {row.name for row in rows}:
            raise RunFailed(f"unknown row: {', '.join(sorted(unknown))}")
        rows = [row for row in rows if rules.here(row.platforms)]
        gaps = [item for item in gaps if isinstance(gaps[item], str) or rules.here(gaps[item])]
        binary = binary or [os.path.abspath(shutil.which(args.bin) or args.bin)]
        with tempfile.TemporaryDirectory(prefix="desktop-suite-") as tmp:
            return run_suite(args, rows, names, gaps, defects or {}, read_desktop, binary, tmp)
    except (RunFailed, OSError, subprocess.TimeoutExpired) as error:
        print(f"run failed: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
