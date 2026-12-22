#!/usr/bin/env python3
"""Generate dependency notices for one platform from Cargo's locked graph."""

from __future__ import annotations

import argparse
import html
import json
import re
import subprocess
from pathlib import Path


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--target",
        required=True,
        choices=["x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu"],
        help="Cargo release target triple",
    )
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()

    try:
        metadata = subprocess.run(
            [
                "cargo",
                "metadata",
                "--locked",
                "--filter-platform",
                args.target,
                "--format-version",
                "1",
            ],
            check=True,
            capture_output=True,
            text=True,
            encoding="utf-8",
        )
    except subprocess.CalledProcessError as error:
        detail = (error.stderr or "").strip()
        raise SystemExit(
            f"Cargo metadata failed for {args.target}: {detail or error}"
        ) from None
    packages = json.loads(metadata.stdout)["packages"]
    packages = sorted(
        (p for p in packages if p["source"] and p["source"].startswith("registry+")),
        key=lambda p: (p["name"], p["version"]),
    )

    lines = [
        "# Third-party notices",
        "",
        "This release statically links the Rust crates listed below. License identifiers are taken from each crate manifest. License/notice files are copied from the exact registry source used by Cargo when present.",
        "",
        "This Cargo notice does not grant redistribution rights for separately packaged assets. Maintainers must verify and record asset rights before publishing a public release.",
        "",
        "Some registry archives omit their license text files. For those crates, the declared SPDX expression and upstream repository are recorded below; reviewers must obtain and verify the corresponding text before publishing.",
        "",
        "Original Sono-Renderer project-owned files without separate terms use AGPL-3.0-or-later in LICENSE (with organization-only additional permissions documented in LICENSE-EXCEPTIONS.md); third-party code and separately licensed assets retain their own terms.",
        "See `ASSET_LICENSES.md` and the embedded `assets/PROSEKA_FAITHFUL_ASSET_TERMS.md` for the separately licensed presentation resources. These notices do not grant recipients additional asset rights.",
        "",
    ]
    if args.target == "x86_64-pc-windows-msvc":
        lines.extend(
            [
                "FFmpeg is not bundled in the Windows release packages. The application may download the separate Gyan FFmpeg distribution on first MP4 export; see `docs/INSTALLATION.md` in the release archive or `docs/INSTALLATION.md` in the source repository for its upstream license and download behavior.",
                "",
            ]
        )
    else:
        lines.extend(
            [
                "FFmpeg is not bundled; Linux builds resolve a matching system `ffmpeg`/`ffprobe` pair from PATH.",
                "",
            ]
        )

    for package in packages:
        package_root = Path(package["manifest_path"]).parent
        license_files: list[Path] = []
        declared_path = package.get("license_file")
        if declared_path:
            candidate = Path(declared_path)
            if not candidate.is_absolute():
                candidate = package_root / candidate
            if candidate.is_file():
                license_files.append(candidate)
        if not license_files:
            prefix = re.compile(r"^(LICENSE|LICENCE|COPYING|NOTICE)(\.|$|[-_])", re.IGNORECASE)
            license_files = sorted(
                p
                for p in package_root.iterdir()
                if p.is_file() and prefix.search(p.name)
            )

        license_name = package.get("license") or "not declared in Cargo metadata"
        lines.extend(
            [
                f"## {package['name']} {package['version']}",
                "",
                f"Declared license: {license_name}",
                "",
            ]
        )
        if not license_files:
            if not package.get("license"):
                raise SystemExit(
                    f"Registry package {package['name']} {package['version']} has neither a license file nor an SPDX expression."
                )
            lines.append(
                "No license text file was included in this registry archive. Obtain and verify the text from the upstream repository before publishing."
            )
            if package.get("repository"):
                lines.append(f"Upstream: {package['repository']}")
            lines.append("")
            continue

        for license_file in license_files:
            text = html.escape(license_file.read_text(encoding="utf-8", errors="replace"))
            lines.extend(
                [
                    f"### {license_file.name}",
                    "",
                    "<details><summary>License text</summary><pre>",
                    text,
                    "</pre></details>",
                    "",
                ]
            )

    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text("\n".join(lines), encoding="utf-8", newline="\n")
    print(f"Wrote third-party notices for {len(packages)} Cargo registry packages to {args.output}")


if __name__ == "__main__":
    main()
