#!/usr/bin/env python3
"""Verify the tracked, commit-pinned Sono-Overlay source reference fixture."""
import hashlib
import json
import pathlib
import re
import sys


ROOT = pathlib.Path(__file__).resolve().parents[1]
DIRECTORY = ROOT / "third_party" / "sono-overlay"
MANIFEST_PATH = DIRECTORY / "manifest.json"


def git_blob_sha1(data: bytes) -> str:
    header = f"blob {len(data)}\0".encode("ascii")
    return hashlib.sha1(header + data).hexdigest()


def main() -> None:
    manifest = json.loads(MANIFEST_PATH.read_text(encoding="utf-8"))
    if manifest.get("schema_version") != 1 or manifest.get("license") != "AGPL-3.0":
        raise SystemExit("unsupported Sono-Overlay reference manifest or license")
    if not re.fullmatch(r"[0-9a-f]{40}", manifest.get("upstream_commit", "")):
        raise SystemExit("Sono-Overlay reference manifest must pin a full upstream commit")
    for filename, expected in manifest["contents"].items():
        path = DIRECTORY / filename
        if path.parent != DIRECTORY or path.is_symlink() or not path.is_file():
            raise SystemExit(f"missing or unsafe Sono-Overlay reference file: {filename}")
        data = path.read_bytes()
        actual_sha256 = hashlib.sha256(data).hexdigest()
        actual_blob_sha1 = git_blob_sha1(data)
        if len(data) != expected["bytes"]:
            raise SystemExit(f"{filename} size mismatch: {len(data)}")
        if actual_sha256 != expected["sha256"]:
            raise SystemExit(f"{filename} SHA-256 mismatch: {actual_sha256}")
        if actual_blob_sha1 != expected["git_blob_sha1"]:
            raise SystemExit(f"{filename} upstream Git blob mismatch: {actual_blob_sha1}")
    source = (DIRECTORY / "sekai.obj2").read_text(encoding="utf-8")
    if not source.startswith("-- Sono-Overlay"):
        raise SystemExit("the reference source no longer identifies Sono-Overlay")
    license_text = (DIRECTORY / "LICENSE").read_text(encoding="utf-8")
    if "GNU AFFERO GENERAL PUBLIC LICENSE" not in license_text or "Version 3" not in license_text:
        raise SystemExit("the retained upstream license is not AGPL version 3")
    print(
        f"Verified Sono-Overlay {manifest['upstream_version']} source fixture at "
        f"{manifest['upstream_commit']} ({manifest['contents']['sekai.obj2']['sha256']})."
    )


if __name__ == "__main__":
    try:
        main()
    except (KeyError, OSError, ValueError) as error:
        print(f"Sono-Overlay reference verification failed: {error}", file=sys.stderr)
        raise SystemExit(1) from error
