#!/usr/bin/env python3
"""Refresh the Sono-Overlay fixture from an explicitly selected immutable commit."""
import argparse
import hashlib
import json
import pathlib
import re
import urllib.error
import urllib.request


ROOT = pathlib.Path(__file__).resolve().parents[1]
DIRECTORY = ROOT / "third_party" / "sono-overlay"
REPOSITORY = "https://github.com/Sono-Suite/Sono-Overlay"
RAW_BASE = "https://raw.githubusercontent.com/Sono-Suite/Sono-Overlay"


def git_blob_sha1(data: bytes) -> str:
    header = f"blob {len(data)}\0".encode("ascii")
    return hashlib.sha1(header + data).hexdigest()


def fetch(commit: str, path: str) -> bytes:
    request = urllib.request.Request(
        f"{RAW_BASE}/{commit}/{path}",
        headers={"User-Agent": "Sono-Renderer-reference-update"},
    )
    with urllib.request.urlopen(request, timeout=30) as response:
        if response.status != 200:
            raise RuntimeError(f"upstream returned HTTP {response.status} for {path}")
        return response.read()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--commit", required=True, help="reviewed 40-character upstream commit SHA")
    parser.add_argument("--version", required=True, help="version declared at that commit")
    args = parser.parse_args()
    if not re.fullmatch(r"[0-9a-f]{40}", args.commit):
        parser.error("--commit must be a full lowercase 40-character SHA")
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", args.version):
        parser.error("--version must be a semantic x.y.z version")

    files = {
        "LICENSE": "LICENSE",
        "sekai.obj2": "pkg/sono-overlay/sekai.obj2",
    }
    payloads = {name: fetch(args.commit, path) for name, path in files.items()}
    version_source = fetch(args.commit, "pkg/sono-overlay/version.go").decode("utf-8")
    match = re.search(r'const Version = "([^"]+)"', version_source)
    if not match or match.group(1) != args.version:
        raise SystemExit(
            f"requested version {args.version} does not match pinned source version "
            f"{match.group(1) if match else 'not found'}"
        )
    license_text = payloads["LICENSE"].decode("utf-8")
    if "GNU AFFERO GENERAL PUBLIC LICENSE" not in license_text or "Version 3" not in license_text:
        raise SystemExit("upstream LICENSE is not AGPL version 3; review licensing before updating")

    manifest = {
        "schema_version": 1,
        "upstream_repository": REPOSITORY,
        "upstream_version": args.version,
        "version_source": "pkg/sono-overlay/version.go",
        "version_status": "declared at the pinned upstream commit; a release tag is not implied",
        "upstream_commit": args.commit,
        "license": "AGPL-3.0",
        "contents": {},
        "runtime_assets_included": False,
    }
    for name, upstream_path in files.items():
        data = payloads[name]
        manifest["contents"][name] = {
            "upstream_path": upstream_path,
            "git_blob_sha1": git_blob_sha1(data),
            "sha256": hashlib.sha256(data).hexdigest(),
            "bytes": len(data),
        }

    DIRECTORY.mkdir(parents=True, exist_ok=True)
    for name, data in payloads.items():
        (DIRECTORY / name).write_bytes(data)
    (DIRECTORY / "manifest.json").write_text(
        json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    print(f"Updated the Sono-Overlay reference fixture from {args.commit} ({args.version}).")


if __name__ == "__main__":
    try:
        main()
    except (OSError, UnicodeError, urllib.error.URLError, TimeoutError) as error:
        raise SystemExit(f"could not update the Sono-Overlay reference fixture: {error}") from error
