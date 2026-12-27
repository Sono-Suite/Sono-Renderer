"""Regression tests for scripts/sono_artifacts.py cleanup behaviour.

Run with: python3 scripts/test_sono_artifacts.py
"""
from __future__ import annotations

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import sono_artifacts as artifacts  # noqa: E402
from sono_artifacts import Workspace, sweep_abandoned  # noqa: E402

KIND = "unit-test"


def _dead_pid() -> int:
    """Return the pid of a process that has exited."""
    process = subprocess.Popen([sys.executable, "-c", "pass"])
    process.wait()
    return process.pid


class WorkspaceCleanupTests(unittest.TestCase):
    def setUp(self) -> None:
        self._base = tempfile.TemporaryDirectory(prefix="sono-artifacts-test-")
        self.base = Path(self._base.name)
        self._env = mock.patch.dict(os.environ, {}, clear=False)
        self._env.start()
        os.environ.pop(artifacts.RETAIN_ENV, None)

    def tearDown(self) -> None:
        self._env.stop()
        self._base.cleanup()

    def test_success_removes_workspace_and_its_files(self) -> None:
        with Workspace(KIND, base=self.base) as ws:
            (ws.path / "output.txt").write_text("data", encoding="utf-8")
            (ws.path / "nested").mkdir()
            (ws.path / "nested" / "deep.bin").write_bytes(b"\0" * 64)
            path = ws.path
        self.assertFalse(path.exists())

    def test_failure_removes_workspace_and_propagates_error(self) -> None:
        path = None
        with self.assertRaisesRegex(RuntimeError, "boom"):
            with Workspace(KIND, base=self.base) as ws:
                path = ws.path
                (ws.path / "partial.txt").write_text("x", encoding="utf-8")
                raise RuntimeError("boom")
        self.assertIsNotNone(path)
        self.assertFalse(path.exists())

    def test_cancellation_stops_tracked_process_then_removes_workspace(self) -> None:
        path = None
        process = None
        with self.assertRaises(KeyboardInterrupt):
            with Workspace(KIND, base=self.base) as ws:
                path = ws.path
                process = ws.track(
                    subprocess.Popen([sys.executable, "-c", "import time; time.sleep(120)"])
                )
                raise KeyboardInterrupt
        self.assertIsNotNone(process)
        self.assertIsNotNone(process.poll(), "tracked subprocess must be stopped before cleanup")
        self.assertFalse(path.exists())

    def test_close_is_idempotent(self) -> None:
        ws = Workspace(KIND, base=self.base)
        self.assertTrue(ws.close())
        self.assertTrue(ws.close())
        self.assertFalse(ws.path.exists())

    def test_retain_is_off_by_default(self) -> None:
        with Workspace(KIND, base=self.base) as ws:
            path = ws.path
        self.assertFalse(path.exists())

    def test_retain_argument_keeps_workspace(self) -> None:
        with Workspace(KIND, base=self.base, retain=True) as ws:
            path = ws.path
        self.assertTrue((path / artifacts.MARKER_NAME).is_file())

    def test_retain_environment_variable_keeps_workspace(self) -> None:
        os.environ[artifacts.RETAIN_ENV] = "1"
        with Workspace(KIND, base=self.base) as ws:
            path = ws.path
        self.assertTrue(path.exists())

    def test_explicit_retain_false_overrides_environment(self) -> None:
        os.environ[artifacts.RETAIN_ENV] = "1"
        with Workspace(KIND, base=self.base, retain=False) as ws:
            path = ws.path
        self.assertFalse(path.exists())

    def test_junction_is_unlinked_not_followed(self) -> None:
        outside = self.base / "outside-owner-data"
        outside.mkdir()
        keep = outside / "shared-cache.bin"
        keep.write_bytes(b"cache")
        with Workspace(KIND, base=self.base) as ws:
            link = ws.path / "linked"
            if os.name == "nt":
                made = subprocess.run(
                    ["cmd", "/c", "mklink", "/J", str(link), str(outside)],
                    capture_output=True,
                    check=False,
                )
                if made.returncode != 0:
                    self.skipTest("junction creation unavailable")
            else:
                link.symlink_to(outside, target_is_directory=True)
        self.assertTrue(keep.is_file(), "link target must survive workspace cleanup")
        self.assertFalse(ws.path.exists())

    def test_failed_removal_is_reported_not_raised(self) -> None:
        ws = Workspace(KIND, base=self.base)
        with mock.patch.object(artifacts, "remove_tree", return_value=False):
            self.assertFalse(ws.close())
        self.assertEqual(ws.leftovers, [ws.path])
        artifacts.remove_tree(ws.path)

    def test_invalid_kind_is_rejected(self) -> None:
        with self.assertRaises(ValueError):
            Workspace("bad/kind", base=self.base)


class SweepAbandonedTests(unittest.TestCase):
    def setUp(self) -> None:
        self._base = tempfile.TemporaryDirectory(prefix="sono-artifacts-sweep-")
        self.base = Path(self._base.name)

    def tearDown(self) -> None:
        self._base.cleanup()

    def _owned(self, name: str, pid: int, kind: str = KIND) -> Path:
        directory = self.base / name
        directory.mkdir()
        marker = {"schema": 1, "owner": "sono-renderer-test", "kind": kind, "pid": pid}
        (directory / artifacts.MARKER_NAME).write_text(json.dumps(marker), encoding="utf-8")
        (directory / "left-behind.txt").write_text("x", encoding="utf-8")
        return directory

    def test_removes_only_confirmed_inactive_owned_directories(self) -> None:
        dead = self._owned(f"sono-{KIND}-1-abandoned", _dead_pid())
        live = self._owned(f"sono-{KIND}-2-active", os.getpid())
        other_kind = self._owned(f"sono-{KIND}-3-other", _dead_pid(), kind="other-kind")
        unmarked = self.base / f"sono-{KIND}-4-unmarked"
        unmarked.mkdir()
        (unmarked / "user-file.txt").write_text("keep", encoding="utf-8")
        wrong_prefix = self._owned("unrelated-dir", _dead_pid())
        bad_marker = self.base / f"sono-{KIND}-5-badmarker"
        bad_marker.mkdir()
        (bad_marker / artifacts.MARKER_NAME).write_text("not json", encoding="utf-8")

        removed = sweep_abandoned(KIND, base=self.base)

        self.assertEqual(removed, [dead])
        self.assertFalse(dead.exists())
        self.assertTrue(live.exists(), "live owner must be kept")
        self.assertTrue(other_kind.exists(), "other kinds must be kept")
        self.assertTrue(unmarked.exists(), "unmarked directories must be kept")
        self.assertTrue(wrong_prefix.exists())
        self.assertTrue(bad_marker.exists())

    def test_missing_base_is_not_an_error(self) -> None:
        self.assertEqual(sweep_abandoned(KIND, base=self.base / "absent"), [])

    def test_sweep_of_abandoned_workspace_from_crashed_run(self) -> None:
        # Simulate a run that died without cleanup: marker written, no close().
        child = subprocess.run(
            [
                sys.executable,
                "-c",
                "import sys; sys.path.insert(0, sys.argv[1]); import sono_artifacts as a;"
                "w = a.Workspace('unit-test', base=sys.argv[2], retain=True); print(w.path)",
                str(Path(__file__).resolve().parent),
                str(self.base),
            ],
            capture_output=True,
            text=True,
            check=True,
        )
        leftover = Path(child.stdout.strip())
        self.assertTrue(leftover.is_dir())
        self.assertEqual(sweep_abandoned(KIND, base=self.base), [leftover])
        self.assertFalse(leftover.exists())


if __name__ == "__main__":
    unittest.main()
