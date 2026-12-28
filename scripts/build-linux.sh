#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

if [[ "$(uname -s)" != "Linux" || "$(uname -m)" != "x86_64" ]]; then
  echo "build-linux.sh requires a native Linux x86-64 environment." >&2
  exit 2
fi

version="$(sed -n 's/^version = "\([^"]*\)"$/\1/p' Cargo.toml | head -n 1)"
if [[ -z "$version" ]]; then
  echo "Could not read the renderer version from Cargo.toml." >&2
  exit 2
fi

target="x86_64-unknown-linux-gnu"
target_dir="${CARGO_TARGET_DIR:-$repo_root/target}"
output_dir="${1:-$repo_root/target/distribution}"
package="sono-renderer-${version}-linux-x86_64"
archive="$output_dir/${package}.tar.gz"
checksum="$archive.sha256"
manifest="$output_dir/sono-renderer-${version}-linux-x86_64-release-manifest.json"

if [[ -e "$archive" || -e "$checksum" || -e "$manifest" ]]; then
  echo "Refusing to overwrite existing Linux release output: $archive" >&2
  exit 2
fi

export CARGO_TARGET_DIR="$target_dir"
cargo build --locked --release --target "$target" --bin renderer

binary="$CARGO_TARGET_DIR/$target/release/renderer"
if [[ ! -x "$binary" ]]; then
  echo "Expected release executable was not produced: $binary" >&2
  exit 1
fi

mkdir -p "$output_dir"
stage="$(mktemp -d "${TMPDIR:-/tmp}/sono-renderer-linux-release.XXXXXX")"
trap 'rm -rf -- "$stage"' EXIT
mkdir -p "$stage/$package"
install -m 0755 "$binary" "$stage/$package/renderer"
commit="${SONO_RENDERER_GIT_COMMIT:-$(git rev-parse HEAD)}"
channel="${SONO_RENDERER_BUILD_CHANNEL:-development}"
dirty="${SONO_RENDERER_BUILD_DIRTY:-$(if [[ -n "$(git status --porcelain=v1 --untracked-files=no)" ]]; then echo true; else echo false; fi)}"
rustc_version="$(rustc --version)"
python3 - "$stage/$package/build-info.json" "$version" "$channel" "$commit" "$dirty" "$target" "$rustc_version" <<'PY'
import json, pathlib, sys
path, version, channel, commit, dirty, target, rustc = sys.argv[1:]
payload = {
    "schema_version": 1,
    "product": "Sono-Renderer",
    "version": version,
    "channel": channel,
    "commit": commit,
    "dirty": dirty.lower() == "true",
    "target": target,
    "rustc": rustc,
}
pathlib.Path(path).write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
PY
cp LICENSE "$stage/$package/LICENSE"
cp LICENSE-EXCEPTIONS.md "$stage/$package/LICENSE-EXCEPTIONS.md"
cp ASSET_LICENSES.md "$stage/$package/ASSET_LICENSES.md"
if [[ -d "third_party_licenses" ]]; then
  cp -a "third_party_licenses" "$stage/$package/"
fi
for support_dir in assets ui-profiles watermark-profiles locales; do
  if [[ -d "$support_dir" ]]; then
    cp -a "$support_dir" "$stage/$package/"
    # Keep source authoring guides in the repository, where their relative
    # links remain valid; these directories only need runtime data in releases.
    find "$stage/$package/$support_dir" -type f -iname '*.md' -delete
  fi
done
python3 scripts/install-presentation-pack.py \
  web/static/presentation \
  "$stage/$package"
if [[ -f "web/build/index.html" ]]; then
  cp -a "web/build" "$stage/$package/web-build"
  rm -rf "$stage/$package/web-build/renderer-wasm" "$stage/$package/web-build/ffmpeg"
fi
cp docs/LINUX_DEPENDENCIES.txt "$stage/$package/LINUX_DEPENDENCIES.txt"
python3 scripts/generate-third-party-notices.py \
  --target "$target" \
  --output "$stage/$package/THIRD_PARTY_NOTICES.md"
cat > "$stage/$package/README-LINUX.txt" <<EOF
Sono-Renderer ${version}, native Linux x86-64

Run ./renderer --help for CLI commands or ./renderer gui to open the desktop UI.
Ubuntu 24.04 LTS is the initial Linux validation baseline. The GUI uses the
host's graphics driver and audio system; install matching ffmpeg and ffprobe
executables on PATH for media decoding and video export. See
LINUX_DEPENDENCIES.txt for build and runtime dependencies. Detailed user and
developer guides remain in the source repository under docs/.
Available runtime assets, profiles, and locales are included in the archive.
Third-party Cargo dependency license notes are in THIRD_PARTY_NOTICES.md.
Separately licensed presentation resource terms are in ASSET_LICENSES.md and
assets/PROSEKA_FAITHFUL_ASSET_TERMS.md.
EOF

source_date_epoch="${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct)}"
tar --sort=name --mtime="@${source_date_epoch}" --owner=0 --group=0 --numeric-owner \
  -C "$stage" -cf - "$package" | gzip -n > "$archive"
(cd "$output_dir" && sha256sum "${package}.tar.gz") > "$checksum"
python3 - "$manifest" "$archive" "$version" "$channel" "$commit" "$dirty" "$target" "$rustc_version" <<'PY'
import hashlib, json, pathlib, sys
manifest, archive, version, channel, commit, dirty, target, rustc = sys.argv[1:]
path = pathlib.Path(archive)
payload = {
    "schema_version": 1,
    "product": "Sono-Renderer",
    "version": version,
    "channel": channel,
    "commit": commit,
    "dirty": dirty.lower() == "true",
    "target": target,
    "rustc": rustc,
    "platform_status": "Ubuntu 24.04 x86-64 package; WSL2 execution evidence is recorded separately in conformance documentation",
    "archive": path.name,
    "archive_bytes": path.stat().st_size,
    "archive_sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
    "checksum_file": path.name + ".sha256",
}
pathlib.Path(manifest).write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
PY
printf 'Created %s\n' "$archive"
