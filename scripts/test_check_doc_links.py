#!/usr/bin/env python3
"""Regression tests for scripts/check_doc_links.py (run by harness-validation)."""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import check_doc_links as checker  # noqa: E402


def write(root: Path, relative: str, text: str) -> None:
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


class DocLinkTests(unittest.TestCase):
    def test_scope_excludes_archive_and_includes_active_docs(self) -> None:
        with tempfile.TemporaryDirectory(prefix="doc-links-") as directory:
            root = Path(directory)
            write(root, "README.md", "# r\n")
            write(root, "docs/ACTIVE.md", "# a\n")
            write(root, "docs/archive/OLD.md", "# old\n")
            write(root, "web/docs/WEB.md", "# w\n")
            names = sorted(f.relative_to(root).as_posix() for f in checker.active_markdown_files(root))
            self.assertEqual(names, ["README.md", "docs/ACTIVE.md", "web/docs/WEB.md"])

    def test_broken_active_link_is_reported(self) -> None:
        with tempfile.TemporaryDirectory(prefix="doc-links-") as directory:
            root = Path(directory)
            write(root, "docs/ACTIVE.md", "[ok](OTHER.md) [bad](MISSING.md) [anchor](#x) [web](https://example.invalid/a)\n")
            write(root, "docs/OTHER.md", "# other\n")
            missing = checker.missing_links(root, checker.active_markdown_files(root))
            self.assertEqual(missing, ["docs/ACTIVE.md: MISSING.md"])

    def test_archive_broken_links_do_not_fail_the_check(self) -> None:
        with tempfile.TemporaryDirectory(prefix="doc-links-") as directory:
            root = Path(directory)
            write(root, "docs/archive/OLD.md", "[gone](../artifacts/gone.json)\n")
            self.assertEqual(checker.missing_links(root, checker.active_markdown_files(root)), [])

    def test_repository_active_docs_have_no_broken_links(self) -> None:
        root = Path(__file__).resolve().parent.parent
        missing = checker.missing_links(root, checker.active_markdown_files(root))
        self.assertEqual(missing, [], "\n".join(missing))


if __name__ == "__main__":
    unittest.main(verbosity=2)
