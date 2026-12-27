#!/usr/bin/env python3
"""Guard against tracked text that makes a production backend the semantic authority.

Policy: the Testing VM is the independent semantic reference. No production
backend (including the WatchVm::eval interpreter) is authoritative. Lines that
claim otherwise are reported unless the same line states the opposite, withdraws
the claim, or marks it as stale.

Usage:
    python scripts/check_reference_direction.py          # scan the repository
    python scripts/check_reference_direction.py --self-test
"""
from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# Files and folders that govern semantics, tests, comments and worker briefs.
SCAN_GLOBS = [
    "AGENTS.md",
    "docs/*.md",
    ".agents/**/*.md",
    "tests/**/*.rs",
    "src/**/*.rs",
    "web/crates/renderer-core/src/**/*.rs",
]
EXCLUDE_PARTS = {"archive", "node_modules", "target", "build", "__pycache__"}

# A production term and an authority claim on the same line.
PRODUCTION_TERM = re.compile(
    r"\b(WatchVm(::eval|::execute)?|interpreter|production|sono_gcc|CompiledWatchGraph|"
    r"wasm jit|WASM JIT)\b",
    re.IGNORECASE,
)
AUTHORITY_CLAIM = re.compile(
    r"(\bauthoritative (oracle|reference|semantic|interpreter|correctness)\b"
    r"|\bsole oracle\b|\bsemantic oracle\b|\bsemantic reference\b"
    r"|\bcorrectness oracle\b|\bthe oracle\b"
    r"|\b(remains|is) authoritative\b|\bremains the reference\b|\bis the reference\b)",
    re.IGNORECASE,
)
# Lines that state the correct policy, withdraw an old claim or label it stale.
MITIGATION = re.compile(
    r"\b(not|never|no|nor|neither|isn't|cannot|withdrawn|superseded|stale|obsolete|consistency|only|"
    r"earlier wording|previous wording|historical|must not|does not|is not|are not)\b"
    r"|n't\b",
    re.IGNORECASE,
)


def is_violation(line: str, following: str = "") -> bool:
    """Return True when a line asserts production authority without a correction.

    `following` is the next line, so a sentence split across two lines is judged whole.
    """
    if not PRODUCTION_TERM.search(line):
        return False
    if not AUTHORITY_CLAIM.search(line):
        return False
    if MITIGATION.search(line) or MITIGATION.search(following):
        return False
    return True


def scan_text(text: str) -> list[tuple[int, str]]:
    hits = []
    lines = text.splitlines()
    for index, line in enumerate(lines):
        following = lines[index + 1] if index + 1 < len(lines) else ""
        if is_violation(line, following):
            hits.append((index + 1, line.strip()))
    return hits


def iter_files(root: Path):
    seen = set()
    for pattern in SCAN_GLOBS:
        for path in sorted(root.glob(pattern)):
            if not path.is_file() or path in seen:
                continue
            if EXCLUDE_PARTS & set(path.relative_to(root).parts):
                continue
            seen.add(path)
            yield path


def scan_repository(root: Path) -> list[tuple[Path, int, str]]:
    findings = []
    for path in iter_files(root):
        text = path.read_text(encoding="utf-8", errors="replace")
        for number, line in scan_text(text):
            findings.append((path.relative_to(root), number, line))
    return findings


def self_test() -> int:
    cases = [
        # (line, expected_violation)
        ("//! WatchVm remains authoritative. Direct native scalar operations", True),
        ("The Watch interpreter is the sole authoritative oracle for Watch.", True),
        ("Production interpreter is the semantic reference for Testing VM results.", True),
        ("WatchVm::eval is the semantic oracle for this backend.", True),
        ("The Testing VM is the independent semantic reference. No production backend is authoritative.", False),
        ("Production implementations are never the reference for Testing VM semantics.", False),
        ("The interpreter is not a semantic reference.", False),
        ("Earlier wording called WatchVm::eval the authoritative oracle; withdrawn.", False),
        ("The stale cached copy named WatchVm the sole authoritative oracle.", False),
        ("Production agreement is a consistency check, not independent evidence.", False),
        ("The Testing VM is the independent semantic reference.", False),
        ("Sono VM authoritative state source for the engine metric provider.", False),
        ("Chart Studio uses the authoritative Watch runtime as its state source.", False),
        ("The Testing VM is the semantic reference; production is only checked for consistency.", False),
        ("Production", False),
        ("An unrelated line about rendering colours.", False),
    ]
    failures = 0
    for line, expected in cases:
        got = is_violation(line)
        if got != expected:
            failures += 1
            print(f"SELF-TEST FAIL expected={expected} got={got}: {line}")
    # Scan must skip archived paths and must find a planted violation in a temp tree.
    import tempfile

    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        (base / "docs" / "archive").mkdir(parents=True)
        (base / "docs" / "archive" / "old.md").write_text(
            "WatchVm is the sole authoritative oracle.\n", encoding="utf-8")
        (base / "docs" / "live.md").write_text(
            "WatchVm is the sole authoritative oracle.\n", encoding="utf-8")
        found = scan_repository(base)
        names = [str(p).replace("\\", "/") for p, _, _ in found]
        if names != ["docs/live.md"]:
            failures += 1
            print(f"SELF-TEST FAIL repository scan returned {names}")
    if failures:
        print(f"self-test: {failures} failure(s)")
        return 1
    print(f"self-test: all {len(cases) + 1} checks passed")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[1])
    parser.add_argument("--self-test", action="store_true", help="run the built-in checks")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    findings = scan_repository(ROOT)
    for path, number, line in findings:
        print(f"{path}:{number}: {line}")
    print(f"reference-direction check: {len(findings)} finding(s)")
    return 1 if findings else 0


if __name__ == "__main__":
    sys.exit(main())
