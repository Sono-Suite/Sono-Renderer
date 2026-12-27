#!/usr/bin/env python3
"""Check that relative Markdown links in active documentation resolve.

Scope: README.md, docs/**/*.md (excluding docs/archive/, which holds
non-authoritative historical records per AGENTS.md), and web/docs/**/*.md.
Tests for this checker live in scripts/test_check_doc_links.py.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

LINK_PATTERN = re.compile(r"\[[^]]*\]\(([^)]+)\)")
EXCLUDED_PREFIXES = ("docs/archive/",)


def active_markdown_files(root: Path) -> list[Path]:
    candidates = [root / "README.md", *sorted((root / "docs").rglob("*.md")), *sorted((root / "web" / "docs").rglob("*.md"))]
    files: list[Path] = []
    for file in candidates:
        if not file.is_file():
            continue
        relative = file.relative_to(root).as_posix()
        if any(relative.startswith(prefix) for prefix in EXCLUDED_PREFIXES):
            continue
        files.append(file)
    return files


def missing_links(root: Path, files: list[Path]) -> list[str]:
    missing: list[str] = []
    for file in files:
        for target in LINK_PATTERN.findall(file.read_text(encoding="utf-8")):
            target = target.split("#", 1)[0]
            if not target or "://" in target or target.startswith(("mailto:", "#")):
                continue
            if (file.parent / target).resolve().exists() or (root / target.lstrip("/ ")).exists():
                continue
            missing.append(f"{file.relative_to(root).as_posix()}: {target}")
    return missing


def main(argv: list[str] | None = None) -> int:
    root = Path(argv[0]).resolve() if argv else Path(".").resolve()
    files = active_markdown_files(root)
    missing = missing_links(root, files)
    if missing:
        print("Missing local documentation links:\n" + "\n".join(missing), file=sys.stderr)
        return 1
    print(f"Checked links in {len(files)} active Markdown files (docs/archive excluded)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
