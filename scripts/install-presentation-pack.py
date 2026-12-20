#!/usr/bin/env python3
"""Verify and install the pinned presentation pack into a desktop package."""
import hashlib
import json
import pathlib
import stat
import sys
import zipfile


def main() -> None:
    if len(sys.argv) != 3:
        raise SystemExit("usage: install-presentation-pack.py PRESENTATION_DIRECTORY DESTINATION")
    presentation_directory = pathlib.Path(sys.argv[1]).resolve()
    manifest_path = presentation_directory / "manifest.json"
    destination = pathlib.Path(sys.argv[2]).resolve()
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    archive_path = presentation_directory / manifest["archive"]
    archive_bytes = archive_path.read_bytes()
    digest = hashlib.sha256(archive_bytes).hexdigest()
    if len(archive_bytes) != manifest["archive_bytes"] or digest != manifest["archive_sha256"]:
        raise SystemExit(f"presentation archive pin mismatch: {digest}")

    assets_root = destination / "assets"
    assets_root.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(archive_path) as archive:
        entries = archive.infolist()
        if len(entries) != manifest["contents"]["archive_entries"]:
            raise SystemExit("presentation archive entry count mismatch")
        total_uncompressed = 0
        package_manifest = None
        default_profile = None
        asset_terms = None
        for info in entries:
            name = pathlib.PurePosixPath(info.filename)
            if name.is_absolute() or any(part in ("", ".", "..") for part in name.parts):
                raise SystemExit(f"unsafe presentation archive path: {info.filename!r}")
            if not name.parts or name.parts[0] != "assets":
                raise SystemExit(f"unexpected presentation archive root: {info.filename!r}")
            mode = info.external_attr >> 16
            if stat.S_ISLNK(mode):
                raise SystemExit(f"presentation archive contains a symlink: {info.filename!r}")
            if info.is_dir():
                continue
            total_uncompressed += info.file_size
            if total_uncompressed > 128 * 1024 * 1024:
                raise SystemExit("presentation archive expands beyond 128 MiB")
            payload = archive.read(info)
            if info.filename == "assets/presentation-pack.json":
                package_manifest = json.loads(payload)
            elif info.filename == "assets/default.json":
                default_profile = json.loads(payload)
            elif info.filename == manifest["asset_terms_entry"]:
                asset_terms = payload
            relative = pathlib.Path(*name.parts[1:])
            if info.filename == "assets/default.json":
                # Preserve the renderer's existing default profile. The pack
                # carries a sibling profile of the same name for import/use
                # as a pack, so retain it under an unambiguous runtime name.
                relative = pathlib.Path("presentation-default.json")
            target = (assets_root / relative).resolve()
            if target != assets_root and assets_root not in target.parents:
                raise SystemExit(f"presentation path escaped the assets directory: {info.filename!r}")
            target.parent.mkdir(parents=True, exist_ok=True)
            if target.exists():
                existing_bytes = target.read_bytes() if target.is_file() else None
                same_bytes = existing_bytes == payload
                same_text_eol = (
                    existing_bytes is not None
                    and target.suffix.lower() in {".json", ".md"}
                    and existing_bytes.replace(b"\r\n", b"\n") == payload.replace(b"\r\n", b"\n")
                )
                if not target.is_file() or (not same_bytes and not same_text_eol):
                    raise SystemExit(f"presentation pack conflicts with an existing runtime asset: {target}")
            else:
                target.write_bytes(payload)

    if not package_manifest or not default_profile or not asset_terms:
        raise SystemExit("presentation archive lacks its manifest, default profile, or separate asset terms")
    terms_digest = hashlib.sha256(asset_terms).hexdigest()
    if terms_digest != manifest["asset_terms_sha256"]:
        raise SystemExit(f"presentation asset terms SHA-256 mismatch: {terms_digest}")
    expected = manifest["contents"]
    if (
        package_manifest.get("format") != expected["format"]
        or package_manifest.get("schema_version") != expected["schema_version"]
        or package_manifest.get("id") != manifest["id"]
        or len(package_manifest.get("assets", [])) != expected["assets"]
    ):
        raise SystemExit("presentation pack manifest does not match the pinned identity")
    for kind, count in expected["kinds"].items():
        if sum(asset.get("kind") == kind for asset in package_manifest["assets"]) != count:
            raise SystemExit(f"presentation pack {kind} count does not match the pinned inventory")
    source_manifest = assets_root / "presentation-source-manifest.json"
    source_bytes = manifest_path.read_bytes()
    if source_manifest.exists() and source_manifest.read_bytes() != source_bytes:
        try:
            previous = json.loads(source_manifest.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            raise SystemExit(f"presentation provenance manifest conflicts with existing file: {source_manifest}")
        if (
            previous.get("id") != manifest.get("id")
            or previous.get("source_archive_sha256", previous.get("archive_sha256"))
            != manifest.get("source_archive_sha256")
            or previous.get("contents", {}).get("assets") != manifest.get("contents", {}).get("assets")
            or previous.get("contents", {}).get("kinds") != manifest.get("contents", {}).get("kinds")
        ):
            raise SystemExit(f"presentation provenance manifest identifies a different pack: {source_manifest}")
    source_manifest.write_bytes(source_bytes)
    print(f"Installed verified presentation pack {manifest['id']} into {assets_root}")


if __name__ == "__main__":
    main()
