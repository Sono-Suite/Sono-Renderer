#!/usr/bin/env python3
"""Headless export protocol (v1) compatibility check for CI.

Runs the built renderer executable against isolated temporary fixtures and
checks the documented contract in docs/HEADLESS_EXPORT_API.md:

- `capabilities --json` prints one JSON object with protocol_version 1 and the
  documented event and exit-code tables.
- With `--json-events`, every stdout line is a standalone JSON object with
  protocol_version 1, and the event sequence and exit code match the case.
- Invalid inputs are refused with exit code 2 and an `invalid_config` error.
- A render that cannot start writes an `error` event with exit code 1.

No user data is read or written: fixtures live in a fresh temporary directory,
per-user roots (LOCALAPPDATA, XDG_*, HOME) point into that directory, and
profile lookups use an isolated `--profile-store`.
Only the standard library is used.

Usage: python3 scripts/test_headless_protocol.py <path-to-renderer-executable>
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

TIMEOUT_SECONDS = 180
EXPECTED_EVENTS = ["started", "progress", "warning", "completed", "cancelled", "error"]
EXPECTED_EXIT_CODES = {"ok": 0, "error": 1, "invalid_config": 2, "cancelled": 130}


class Failure(Exception):
    pass


# Per-user roots are redirected into the scratch directory so failed renders
# cannot write diagnostics or profiles into the real user's data.
ISOLATED_ENV: dict[str, str] = {}


def isolated_environment(home: Path) -> dict[str, str]:
    roots = {
        "LOCALAPPDATA": home / "local-app-data",
        "APPDATA": home / "app-data",
        "XDG_DATA_HOME": home / "xdg-data",
        "XDG_CONFIG_HOME": home / "xdg-config",
        "XDG_CACHE_HOME": home / "xdg-cache",
        "HOME": home / "home",
    }
    for root in roots.values():
        root.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ)
    env.update({key: str(value) for key, value in roots.items()})
    return env


def run(binary: Path, args: list[str], cwd: Path) -> tuple[int, str, str]:
    completed = subprocess.run(
        [str(binary), *args],
        cwd=str(cwd),
        env=ISOLATED_ENV or None,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        timeout=TIMEOUT_SECONDS,
        check=False,
    )
    return (
        completed.returncode,
        completed.stdout.decode("utf-8"),
        completed.stderr.decode("utf-8", errors="replace"),
    )


def parse_event_lines(stdout: str) -> list[dict]:
    events = []
    for number, line in enumerate(stdout.splitlines(), start=1):
        if not line.strip():
            raise Failure(f"stdout line {number} is blank; NDJSON must not contain blank lines")
        try:
            event = json.loads(line)
        except json.JSONDecodeError as error:
            raise Failure(f"stdout line {number} is not JSON ({error}): {line[:200]!r}") from error
        if not isinstance(event, dict):
            raise Failure(f"stdout line {number} is not a JSON object")
        if event.get("protocol_version") != 1:
            raise Failure(f"stdout line {number} lacks protocol_version 1: {line[:200]!r}")
        if not isinstance(event.get("event"), str):
            raise Failure(f"stdout line {number} lacks an event name: {line[:200]!r}")
        events.append(event)
    return events


def expect(condition: bool, message: str) -> None:
    if not condition:
        raise Failure(message)


def check_capabilities(binary: Path, work: Path) -> None:
    code, stdout, _ = run(binary, ["capabilities", "--json"], work)
    expect(code == 0, f"capabilities --json exited {code}")
    try:
        payload = json.loads(stdout)
    except json.JSONDecodeError as error:
        raise Failure(f"capabilities --json is not one JSON document: {error}") from error
    expect(payload.get("protocol_version") == 1, "capabilities protocol_version is not 1")
    expect(payload.get("events") == EXPECTED_EVENTS, f"capabilities events differ: {payload.get('events')}")
    expect(
        payload.get("exit_codes") == EXPECTED_EXIT_CODES,
        f"capabilities exit_codes differ: {payload.get('exit_codes')}",
    )
    expect(
        payload.get("watermark_modes") == ["default", "custom_with_default", "custom_only", "none"],
        f"capabilities watermark_modes differ: {payload.get('watermark_modes')}",
    )


def write_json(path: Path, value: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=1), encoding="utf-8")


def make_template(binary: Path, work: Path) -> dict:
    template = work / "template.json"
    code, _, stderr = run(binary, ["default-config", str(template)], work)
    expect(code == 0, f"default-config exited {code}: {stderr[:300]}")
    return json.loads(template.read_text(encoding="utf-8"))


def expect_refusal(binary: Path, work: Path, args: list[str], label: str) -> None:
    code, stdout, _ = run(binary, args, work)
    events = parse_event_lines(stdout)
    expect(code == 2, f"{label}: expected exit 2, got {code}")
    expect(len(events) == 1, f"{label}: expected one event line, got {len(events)}")
    expect(
        events[0]["event"] == "error" and events[0].get("code") == "invalid_config",
        f"{label}: expected invalid_config error, got {events[0]}",
    )


def check_refusals(binary: Path, work: Path) -> None:
    expect_refusal(binary, work, ["render-config", "missing.json", "--json-events"], "missing file")
    expect_refusal(binary, work, ["render-config", "--json-events"], "no config or profile")
    (work / "malformed.json").write_text("{not json", encoding="utf-8")
    expect_refusal(binary, work, ["render-config", "malformed.json", "--json-events"], "malformed JSON")
    store = work / "isolated-profiles"
    store.mkdir()
    expect_refusal(
        binary,
        work,
        ["--profile-store", str(store), "render-config", "--profile", "NoSuchProfile", "--json-events"],
        "unknown profile",
    )
    template = make_template(binary, work)
    template["output"] = None
    write_json(work / "no-output.json", template)
    expect_refusal(binary, work, ["render-config", "no-output.json", "--json-events"], "missing output")


def check_render_failures(binary: Path, work: Path, template: dict) -> None:
    """Dummy inputs pass the existence checks, so the export starts and then fails."""
    inputs = work / "inputs"
    inputs.mkdir()
    dummy = inputs / "dummy.bin"
    dummy.write_bytes(b"x")
    base = dict(template)
    base.update(
        {
            "engine": dummy.as_posix(),
            "resources": dummy.as_posix(),
            "level": dummy.as_posix(),
            "music": None,
            "mv": None,
            "mv_enabled": False,
            "layers": {"bgm": False, "particles": True, "sfx": True},
        }
    )

    blocker = work / "blocker.txt"
    blocker.write_text("not a directory", encoding="utf-8")
    write_json(work / "blocked-output.json", dict(base, output=(blocker / "out.mp4").as_posix()))
    code, stdout, _ = run(binary, ["render-config", "blocked-output.json", "--json-events"], work)
    events = parse_event_lines(stdout)
    expect(code == 1, f"unavailable output directory: expected exit 1, got {code}")
    expect(events[0]["event"] == "started", "unavailable output directory: first event is not started")
    expect(events[-1]["event"] == "error", "unavailable output directory: last event is not error")
    expect(events[-1].get("code") == "render_failed", "unavailable output directory: wrong error code")
    expect(
        not any(event["event"] == "completed" for event in events),
        "unavailable output directory: completed event emitted for a failed export",
    )

    unicode_dir = work / "出力 テスト ü"
    unicode_dir.mkdir()
    long_name = "結果 動画 " + "y" * 120 + ".mp4"
    write_json(work / "unicode-output.json", dict(base, output=(unicode_dir / long_name).as_posix()))
    code, stdout, _ = run(binary, ["render-config", "unicode-output.json", "--json-events"], work)
    events = parse_event_lines(stdout)
    expect(code == 1, f"unicode output path: expected exit 1, got {code}")
    expect(events[0]["event"] == "started", "unicode output path: first event is not started")
    expect(
        events[0].get("output", "").endswith(long_name),
        "unicode output path: started event does not carry the output path",
    )
    expect(events[-1].get("code") == "render_failed", "unicode output path: wrong error code")
    leftovers = [p.name for p in unicode_dir.iterdir() if p.name.startswith("sono-final-")]
    expect(not leftovers, f"failed export left staging files behind: {leftovers}")


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    binary = Path(argv[1]).resolve()
    if not binary.is_file():
        print(f"renderer executable not found: {binary}", file=sys.stderr)
        return 2

    checks = [
        ("capabilities", lambda work, template: check_capabilities(binary, work)),
        ("refusals", lambda work, template: check_refusals(binary, work)),
        ("render failures", lambda work, template: check_render_failures(binary, work, template)),
    ]
    failures = []
    with tempfile.TemporaryDirectory(prefix="sono-protocol-") as scratch:
        base_work = Path(scratch)
        ISOLATED_ENV.update(isolated_environment(base_work / "user-roots"))
        template_dir = base_work / "template"
        template_dir.mkdir()
        template = make_template(binary, template_dir)
        for name, check in checks:
            work = base_work / name.replace(" ", "-")
            work.mkdir()
            try:
                check(work, template)
                print(f"PASS {name}")
            except (Failure, subprocess.TimeoutExpired) as error:
                failures.append(f"{name}: {error}")
                print(f"FAIL {name}: {error}")
    if failures:
        print(f"{len(failures)} protocol check group(s) failed", file=sys.stderr)
        return 1
    print(f"headless protocol v1 checks passed ({len(checks)} groups)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
