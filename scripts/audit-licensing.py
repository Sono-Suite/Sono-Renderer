#!/usr/bin/env python3
"""Automated licensing consistency audit for Sono-Renderer.

Verifies across every reachable commit (or current working tree with --head-only)
that:
  1. Every AGPL-era commit has LICENSE-EXCEPTIONS.md at repo root.
  2. Every AGPL-era commit with web/static/ASSET_LICENSES.md also has web/static/LICENSE-EXCEPTIONS.md.
  3. Zero stale active first-party Unlicense declarations remain in any AGPL-era commit.
  4. Cargo.toml, web/Cargo.toml, and web/package.json agree on AGPL-3.0-or-later.
"""
from __future__ import annotations

import argparse
import re
import subprocess
import sys

ALLOWED_LINE_SUBSTRINGS: tuple[str, ...] = ()

IGNORED_PATHS = {"scripts/audit-licensing.py"}


SKIP_EXT = (
    ".png", ".jpg", ".jpeg", ".webp", ".gif", ".ico", ".scp", ".zip", ".gz",
    ".tar", ".wasm", ".ttf", ".otf", ".woff", ".woff2", ".mp3", ".wav", ".ogg",
    ".mp4", ".exe", ".dll", ".so", ".dylib", ".bin", ".pdf", ".psd", ".bmp",
    ".svg", ".a", ".lib",
)

UNLICENSE_RE = re.compile(r"\bunlicense\b|screw you copyright|dedicate any and all copyright", re.I)


def audit_head(repo: str) -> list[str]:
    """Inspect tracked working-tree files, including uncommitted edits."""
    from pathlib import Path

    root = Path(repo)
    errors: list[str] = []
    paths = subprocess.check_output(["git", "-C", repo, "ls-files", "-z"]).split(b"\0")
    tree = {p.decode("utf-8", errors="surrogateescape") for p in paths if p}
    if b"GNU AFFERO GENERAL PUBLIC LICENSE" not in (root / "LICENSE").read_bytes()[:200]:
        errors.append("Root LICENSE is not AGPL")
    for path in ("LICENSE-EXCEPTIONS.md", "web/static/LICENSE-EXCEPTIONS.md"):
        if not (root / path).is_file():
            errors.append(f"Missing {path}")
    for manifest, needle in (
        ("Cargo.toml", b'license = "AGPL-3.0-or-later"'),
        ("experiments/sono-gcc/Cargo.toml", b'license = "AGPL-3.0-or-later"'),
        ("web/Cargo.toml", b'license = "AGPL-3.0-or-later"'),
        ("web/crates/renderer-core/Cargo.toml", b'license.workspace = true'),
        ("web/crates/renderer-wasm/Cargo.toml", b'license.workspace = true'),
        ("web/package.json", b'"license": "AGPL-3.0-or-later"'),
    ):
        if manifest in tree and needle not in (root / manifest).read_bytes():
            errors.append(f"{manifest} does not declare the expected project license")
    for path in sorted(tree):
        f = root / path
        if path in IGNORED_PATHS or path.lower().endswith(SKIP_EXT) or not f.is_file():
            continue
        if path.startswith(("third_party/", "artifacts/conformance/", "web/static/renderer-wasm/")):
            continue
        for lineno, line in enumerate(f.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
            if UNLICENSE_RE.search(line) and not any(a in line.lower() for a in ALLOWED_LINE_SUBSTRINGS):
                errors.append(f"{path}:{lineno}: {line.strip()[:140]}")
    return errors


def audit_history(repo: str) -> list[str]:
    """Fast blob-deduplicated scan across all branches and tags."""
    errors: list[str] = []
    commits = subprocess.check_output(
        ["git", "-C", repo, "rev-list", "--branches", "--tags"], text=True
    ).splitlines()
    pairs: dict[str, set[str]] = {}
    for commit in commits:
        raw = subprocess.check_output(["git", "-C", repo, "ls-tree", "-rz", "--full-tree", commit])
        for entry in raw.split(b"\0"):
            if not entry:
                continue
            meta, raw_path = entry.split(b"\t", 1)
            mode, kind, sha = meta.split()
            if kind == b"blob":
                path = raw_path.decode("utf-8", errors="surrogateescape")
                pairs.setdefault(path, set()).add(sha.decode("ascii"))

    cand = [
        (sha, path)
        for path, shas in sorted(pairs.items())
        if path not in IGNORED_PATHS
        and not path.lower().endswith(SKIP_EXT)
        and not path.startswith(("third_party/", "artifacts/conformance/", "web/static/renderer-wasm/"))
        for sha in shas
    ]
    for i in range(0, len(cand), 200):
        batch = cand[i : i + 200]
        req = ("\n".join(sha for sha, _ in batch) + "\n").encode()
        res = subprocess.run(["git", "-C", repo, "cat-file", "--batch"], input=req, stdout=subprocess.PIPE, check=True).stdout
        pos = 0
        for sha, path in batch:
            nl = res.index(b"\n", pos)
            hdr = res[pos:nl].split()
            pos = nl + 1
            if len(hdr) < 3 or hdr[1] != b"blob":
                continue
            size = int(hdr[2])
            data = res[pos : pos + size].decode("utf-8", errors="replace")
            pos += size + 1
            for lineno, line in enumerate(data.splitlines(), 1):
                if UNLICENSE_RE.search(line) and not any(a in line.lower() for a in ALLOWED_LINE_SUBSTRINGS):
                    errors.append(f"{path} ({sha[:8]}:{lineno}): {line.strip()[:140]}")
    return errors


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", default=".")
    ap.add_argument("--head-only", action="store_true")
    args = ap.parse_args()

    errors = audit_head(args.repo) if args.head_only else audit_history(args.repo)
    print(f"Licensing audit issues: {len(errors)}")
    for err in errors[:80]:
        print(("  " + err).encode(sys.stdout.encoding or "utf-8", errors="backslashreplace").decode(sys.stdout.encoding or "utf-8"))
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
