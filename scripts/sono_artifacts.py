"""Owned, isolated temporary workspaces for test and benchmark scripts.

Policy (see AGENTS.md, "Test artifacts and temporary directories"):

* Every run gets its own uniquely named directory that carries an owner marker
  (``.sono-test-owner.json``) recording the creating process id.
* Disposable workspaces are removed on success, failure, cancellation and
  timeout. Subprocesses started through :meth:`Workspace.track` are stopped
  before the directory is removed.
* Removal never follows links or junctions, so a junction to a shared cache
  (for example ``node_modules``) is unlinked, not emptied.
* :func:`sweep_abandoned` removes only directories whose marker names this
  workspace kind and a process that is no longer running. Unmarked directories,
  live owners and the current process are always kept.
* Retaining artifacts is opt-in. It is off by default and is enabled with
  ``retain=True`` or the ``SONO_RETAIN_TEST_ARTIFACTS=1`` environment variable.
"""
from __future__ import annotations

import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile
import time
from datetime import datetime, timezone

MARKER_NAME = ".sono-test-owner.json"
RETAIN_ENV = "SONO_RETAIN_TEST_ARTIFACTS"
MARKER_SCHEMA = 1
MARKER_OWNER = "sono-renderer-test"
_TRUTHY = {"1", "true", "yes", "on"}
_WINDOWS_STILL_ACTIVE = 259
_WINDOWS_ACCESS_DENIED = 5
_WINDOWS_REPARSE_POINT = 0x400


def retain_requested(explicit: bool | None = None) -> bool:
    """Return whether artifacts should be kept. Default is ``False``."""
    if explicit is not None:
        return bool(explicit)
    return os.environ.get(RETAIN_ENV, "").strip().lower() in _TRUTHY


def process_alive(pid: int) -> bool:
    """Return ``True`` when ``pid`` names a running process.

    Uncertain answers are reported as alive so that nothing is removed on doubt.
    """
    if pid <= 0:
        return False
    if os.name == "nt":
        import ctypes
        from ctypes import wintypes

        kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
        kernel32.OpenProcess.restype = wintypes.HANDLE
        kernel32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
        handle = kernel32.OpenProcess(0x1000, False, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
        if not handle:
            return ctypes.get_last_error() == _WINDOWS_ACCESS_DENIED
        try:
            code = wintypes.DWORD()
            if not kernel32.GetExitCodeProcess(handle, ctypes.byref(code)):
                return True
            return code.value == _WINDOWS_STILL_ACTIVE
        finally:
            kernel32.CloseHandle(handle)
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def _is_link(path: Path) -> bool:
    """True for symbolic links and Windows junctions (reparse points)."""
    if path.is_symlink():
        return True
    try:
        attributes = getattr(os.lstat(path), "st_file_attributes", 0)
    except OSError:
        return False
    return bool(attributes & _WINDOWS_REPARSE_POINT)



    try:
        os.chmod(failed_path, stat.S_IWRITE)
        function(failed_path)
    except OSError:
        pass


def _delete(path: Path) -> None:
    if _is_link(path):
        # Unlink the link itself; never descend into its target.
        if path.is_dir() and os.name == "nt":
            os.rmdir(path)
        else:
            os.unlink(path)
        return
    if path.is_dir():
        with os.scandir(path) as entries:
            children = [Path(entry.path) for entry in entries]
        for child in children:
            _delete(child)
        os.rmdir(path)
        return
    try:
        os.unlink(path)
    except PermissionError:
        os.chmod(path, stat.S_IWRITE)
        os.unlink(path)


def remove_tree(path: Path, attempts: int = 6) -> bool:
    """Remove ``path`` without following links. Return ``True`` when it is gone."""
    path = Path(path)
    if not path.exists() and not path.is_symlink():
        return True
    for attempt in range(attempts):
        try:
            _delete(path)
            return True
        except OSError:
            # Windows may hold a handle briefly after a child process exits.
            time.sleep(0.2 * (attempt + 1))
    return not (path.exists() or path.is_symlink())


def stop_process(process: subprocess.Popen) -> None:
    """Stop a process and, on Windows, its child tree. Safe on finished processes."""
    if process.poll() is not None:
        return
    if os.name == "nt":
        subprocess.run(
            ["taskkill", "/PID", str(process.pid), "/T", "/F"],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            check=False,
        )
    else:
        try:
            process.kill()
        except ProcessLookupError:
            pass
    try:
        process.wait(timeout=5)
    except subprocess.TimeoutExpired:
        pass


class Workspace:
    """One run's owned temporary directory.

    Use as a context manager. Cleanup runs on every exit path, including
    exceptions and ``KeyboardInterrupt`` (cancellation).
    """

    def __init__(self, kind: str, *, base: Path | None = None, retain: bool | None = None):
        if not kind or not kind.replace("-", "").isalnum():
            raise ValueError(f"invalid workspace kind: {kind!r}")
        self.kind = kind
        self.retain = retain_requested(retain)
        self.base = Path(base) if base is not None else Path(tempfile.gettempdir())
        self.path = Path(tempfile.mkdtemp(prefix=workspace_prefix(kind), dir=self.base))
        self._processes: list[subprocess.Popen] = []
        self.leftovers: list[Path] = []
        self.closed = False
        marker = {
            "schema": MARKER_SCHEMA,
            "owner": MARKER_OWNER,
            "kind": kind,
            "pid": os.getpid(),
            "created_utc": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        }
        (self.path / MARKER_NAME).write_text(json.dumps(marker, indent=2), encoding="utf-8")

    def __enter__(self) -> "Workspace":
        return self

    def __exit__(self, exc_type, exc, tb) -> bool:
        self.close()
        return False

    def track(self, process: subprocess.Popen) -> subprocess.Popen:
        """Register a subprocess that must be stopped before cleanup."""
        self._processes.append(process)
        return process

    def close(self) -> bool:
        """Stop tracked processes, then remove the directory unless retained.

        Returns ``True`` when the workspace is gone or intentionally retained.
        A failed removal is recorded in :attr:`leftovers` and reported on stderr;
        it does not replace the caller's own result.
        """
        if self.closed:
            return True
        self.closed = True
        for process in self._processes:
            stop_process(process)
        if self.retain:
            print(f"retained test artifacts: {self.path}", file=sys.stderr)
            return True
        if remove_tree(self.path):
            return True
        self.leftovers.append(self.path)
        print(f"could not remove test workspace: {self.path}", file=sys.stderr)
        return False


def workspace_prefix(kind: str) -> str:
    return f"sono-{kind}-{os.getpid()}-"


def read_marker(path: Path) -> dict | None:
    try:
        data = json.loads((path / MARKER_NAME).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    if not isinstance(data, dict) or data.get("owner") != MARKER_OWNER or data.get("schema") != MARKER_SCHEMA:
        return None
    if not isinstance(data.get("pid"), int) or not isinstance(data.get("kind"), str):
        return None
    return data


def sweep_abandoned(kind: str, base: Path | None = None) -> list[Path]:
    """Remove workspaces of ``kind`` left by processes that are no longer running.

    A directory is removed only when its name has the workspace prefix, its owner
    marker is valid for ``kind``, and the recorded pid is neither the current
    process nor alive. Returns the directories removed.
    """
    root = Path(base) if base is not None else Path(tempfile.gettempdir())
    prefix = f"sono-{kind}-"
    removed: list[Path] = []
    if not root.is_dir():
        return removed
    for entry in root.iterdir():
        if not entry.name.startswith(prefix) or _is_link(entry) or not entry.is_dir():
            continue
        marker = read_marker(entry)
        if marker is None or marker["kind"] != kind:
            continue
        pid = marker["pid"]
        if pid == os.getpid() or process_alive(pid):
            continue
        if remove_tree(entry):
            removed.append(entry)
    return removed
