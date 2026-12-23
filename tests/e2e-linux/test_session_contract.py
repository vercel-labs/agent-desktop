from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

PRIVATE_SESSION = Path(__file__).resolve().parent / "session" / "private-session.sh"


def make_proc(root: Path, entries: dict[int, tuple[bytes, int]]) -> Path:
    for pid, (environ, start) in entries.items():
        pid_dir = root / str(pid)
        pid_dir.mkdir(parents=True, exist_ok=True)
        (pid_dir / "environ").write_bytes(environ)
        fields = " ".join(["S"] + ["0"] * 18 + [str(start)])
        (pid_dir / "stat").write_text(f"{pid} (comm) {fields}\n")
    return root


class CleanupTests(unittest.TestCase):
    def setUp(self):
        self.root = tempfile.TemporaryDirectory()
        self.addCleanup(self.root.cleanup)
        self.proc = Path(self.root.name) / "proc"
        self.runtime = Path(self.root.name) / "rt.sweep"
        self.runtime.mkdir()

    def member_env(self) -> bytes:
        return f"XDG_RUNTIME_DIR={self.runtime}\x00".encode()

    def test_shell_cleanup_revalidates_generation_and_exact_runtime(self):
        source = PRIVATE_SESSION.read_text()
        functions = source[source.index("session_members() {"):source.index("cleanup() {")]
        log = self.runtime / "signals"
        script = functions + '\nkill() { printf "%s\\n" "$*" >> "$signal_log"; }\n' + 'session_signal 50 5 TERM "$proc_root"\n'
        for env, start, expected in (
            (self.member_env(), 6, ""),
            (f"XDG_RUNTIME_DIR={self.runtime}-other\x00".encode(), 5, ""),
            (self.member_env(), 5, "-TERM 50\n"),
        ):
            with self.subTest(start=start, env=env):
                make_proc(self.proc, {50: (env, start)})
                log.write_text("")
                result = subprocess.run(["bash", "-c", script], env=dict(os.environ,
                    rt=str(self.runtime), signal_log=str(log), proc_root=str(self.proc)),
                    capture_output=True, text=True)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(log.read_text(), expected)

    def test_tracked_pid_cleanup_does_not_signal_a_foreign_runtime(self):
        source = PRIVATE_SESSION.read_text()
        functions = source[source.index("session_members() {"):source.index("trap cleanup EXIT")]
        log = self.runtime / "tracked-signals"
        script = functions + '\npids=(50)\n' + r'''
process_start() { echo 5; }
grep() { return 1; }
sleep() { :; }
seq() { :; }
fusermount() { :; }
kill() { printf '%s\n' "$*" >> "$signal_log"; }
cleanup
'''
        result = subprocess.run(["bash", "-c", script], capture_output=True, text=True,
                                env=dict(os.environ, rt=str(self.runtime),
                                         base=str(self.runtime.parent), signal_log=str(log)))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse(log.exists(), log.read_text() if log.exists() else "")


if __name__ == "__main__":
    unittest.main()
