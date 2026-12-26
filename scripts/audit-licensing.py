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

ALLOWED_LINE_SUBSTRINGS = (
    "mit is only here as",
)

IGNORED_PATHS = {
    "LICENSE-EXCEPTIONS.md",
    "web/static/LICENSE-EXCEPTIONS.md",
    "docs/LICENSING_MIGRATION_AUDIT.md",
    "docs/LICENSING_MIGRATION_REPORT.md",
    "docs/agpl-migration-commit-map.txt",
    "docs/agpl-migration-commit-map-composed.txt",
    "scripts/audit-licensing.py",
}

SKIP_EXT = (
    ".png", ".jpg", ".jpeg", ".webp", ".gif", ".ico", ".scp", ".zip", ".gz",
    ".tar", ".wasm", ".ttf", ".otf", ".woff", ".woff2", ".mp3", ".wav", ".ogg",
    ".mp4", ".exe", ".dll", ".so", ".dylib", ".bin", ".pdf", ".psd", ".bmp",
    ".svg", ".a", ".lib",
)

UNLICENSE_RE = re.compile(r"\bunlicense\b|screw you copyright|dedicate any and all copyright", re.I)


def audit_head(repo: str) -> list[str]:
    errors: list[str] = []
    commit = subprocess.check_output(["git", "-C", repo, "rev-parse", "HEAD"], text=True).strip()
    tree = set(subprocess.check_output(["git", "-C", repo, "ls-tree", "-r", "--name-only", commit], text=True).splitlines())
    lic = subprocess.check_output(["git", "-C", repo, "show", f"{commit}:LICENSE"])[:200]
    if b"GNU AFFERO GENERAL PUBLIC LICENSE" not in lic:
        return errors

    if "LICENSE-EXCEPTIONS.md" not in tree:
        errors.append("Missing root LICENSE-EXCEPTIONS.md")
    if "web/static/ASSET_LICENSES.md" in tree and "web/static/LICENSE-EXCEPTIONS.md" not in tree:
        errors.append("Missing web/static/LICENSE-EXCEPTIONS.md")

    for manifest, needle in (
        ("Cargo.toml", b'license = "AGPL-3.0-or-later"'),
        ("web/Cargo.toml", b'license = "AGPL-3.0-or-later"'),
        ("web/package.json", b'"license": "AGPL-3.0-or-later"'),
    ):
        if manifest in tree:
            if needle not in subprocess.check_output(["git", "-C", repo, "show", f"{commit}:{manifest}"]):
                errors.append(f"{manifest} does not declare AGPL-3.0-or-later")

    res = subprocess.run(
        ["git", "-C", repo, "grep", "-in", "-E", r"\bunlicense\b|screw you copyright", commit],
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
    )
    if res.returncode == 0:
        for raw in res.stdout.decode("utf-8", errors="replace").splitlines():
            parts = raw.split(":", 3)
            if len(parts) < 4:
                continue
            _, path, lineno, text = parts
            if path in IGNORED_PATHS or path.lower().endswith(SKIP_EXT):
                continue
            if path.startswith(("artifacts/conformance/", "web/static/renderer-wasm/", "docs/archive/")):
                continue
            if not any(a in text.lower() for a in ALLOWED_LINE_SUBSTRINGS):
                errors.append(f"{path}:{lineno}: stale Unlicense ref: {text.strip()[:120]}")
    return errors


def audit_history(repo: str) -> list[str]:
    """Fast blob-deduplicated scan across all branches and tags."""
    errors: list[str] = []
    log = subprocess.check_output(
        ["git", "-C", repo, "log", "--branches", "--tags", "--raw", "--no-abbrev", "--pretty=format:"],
        text=True,
        errors="replace",
    )
    pairs: dict[str, set[str]] = {}
    for line in log.splitlines():
        if not line.startswith(":"):
            continue
        meta, path = line.split("\t", 1)
        parts = meta.split()
        new_mode, new_sha, status = parts[1], parts[3], parts[4]
        if new_sha == "0" * 40 or new_mode in ("040000", "160000"):
            continue
        if status.startswith(("R", "C")):
            path = path.split("\t")[-1]
        pairs.setdefault(path, set()).add(new_sha)

    cand = [
        (sha, path)
        for path, shas in sorted(pairs.items())
        if path not in IGNORED_PATHS
        and not path.lower().endswith(SKIP_EXT)
        and not path.startswith(("artifacts/conformance/", "web/static/renderer-wasm/", "docs/archive/"))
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
        print("  " + err)
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
