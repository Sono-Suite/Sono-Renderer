#!/usr/bin/env python3
"""Create a final checksum inventory and machine-readable release index."""
import hashlib
import json
import pathlib
import sys


def main() -> None:
    if len(sys.argv) != 6:
        raise SystemExit("usage: assemble-release-assets.py DISTRIBUTION VERSION TAG CHANNEL COMMIT")
    directory = pathlib.Path(sys.argv[1]).resolve()
    version, tag, channel, commit = sys.argv[2:]
    index = directory / f"Sono-Renderer-{version}-release-assets.json"
    checksums = directory / "RELEASE-SHA256SUMS.txt"
    if index.exists() or checksums.exists():
        raise SystemExit("release inventory already exists; refusing to overwrite it")
    files = sorted(directory.iterdir(), key=lambda path: path.name)
    if not files or any(not path.is_file() or path.is_symlink() for path in files):
        raise SystemExit("release distribution must contain only regular downloadable files")
    records = [
        {
            "file": path.name,
            "bytes": path.stat().st_size,
            "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
        }
        for path in files
    ]
    payload = {
        "schema_version": 1,
        "product": "Sono-Renderer",
        "version": version,
        "release_tag": tag,
        "channel": channel,
        "commit": commit,
        "verification": "All included files were generated and package-smoke-tested by the associated GitHub Actions release workflow.",
        "assets": records,
    }
    index.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    checksum_records = [*records, {
        "file": index.name,
        "bytes": index.stat().st_size,
        "sha256": hashlib.sha256(index.read_bytes()).hexdigest(),
    }]
    checksums.write_text("".join(f"{item['sha256']}  {item['file']}\n" for item in checksum_records), encoding="utf-8")
    print(f"Indexed {len(records)} release downloads in {index.name} and {checksums.name}.")


if __name__ == "__main__":
    main()
