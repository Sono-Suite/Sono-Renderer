#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

output_dir="$repo_root/target/distribution"
extra_features=""
smoke_test=false

while [[ $# -gt 0 ]]; do
  case "$1" in
    --features)
      shift
      [[ $# -gt 0 ]] || { echo "--features requires a value." >&2; exit 2; }
      extra_features="$1"
      ;;
    --output-dir)
      shift
      [[ $# -gt 0 ]] || { echo "--output-dir requires a value." >&2; exit 2; }
      output_dir="$1"
      ;;
    --smoke-test)
      smoke_test=true
      ;;
    -h|--help)
      cat <<'EOF'
Usage: scripts/build-macos.sh [--features <features>] [--output-dir <dir>] [--smoke-test]

Builds target/release/renderer on macOS and packages a non-publishing
Sono-Renderer.app bundle and tarball with Info.plist, bundled fonts,
third_party_licenses, LICENSE, and LICENSE-EXCEPTIONS.md.
EOF
      exit 0
      ;;
    *)
      output_dir="$1"
      ;;
  esac
  shift
done

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "build-macos.sh requires a native macOS environment." >&2
  exit 2
fi

version="$(sed -n 's/^version = "\([^"]*\)"$/\1/p' Cargo.toml | head -n 1)"
if [[ -z "$version" ]]; then
  echo "Could not read the renderer version from Cargo.toml." >&2
  exit 2
fi

arch="$(uname -m)"
target_dir="${CARGO_TARGET_DIR:-$repo_root/target}"
package="sono-renderer-${version}-macos-${arch}"
app_name="Sono-Renderer.app"
archive="$output_dir/${package}.tar.gz"
checksum="$archive.sha256"

if [[ -e "$archive" || -e "$checksum" ]]; then
  echo "Refusing to overwrite existing macOS package output: $archive" >&2
  exit 2
fi

export CARGO_TARGET_DIR="$target_dir"
build_args=(build --locked --release --bin renderer)
if [[ -n "$extra_features" ]]; then
  build_args+=(--features "$extra_features")
fi
cargo "${build_args[@]}"

binary="$CARGO_TARGET_DIR/release/renderer"
if [[ ! -x "$binary" ]]; then
  echo "Expected release executable was not produced: $binary" >&2
  exit 1
fi

mkdir -p "$output_dir"
stage="$(mktemp -d "${TMPDIR:-/tmp}/sono-renderer-macos-package.XXXXXX")"
trap 'rm -rf -- "$stage"' EXIT

app_dir="$stage/$package/$app_name"
contents_dir="$app_dir/Contents"
macos_dir="$contents_dir/MacOS"
resources_dir="$contents_dir/Resources"
mkdir -p "$macos_dir" "$resources_dir/assets/fonts"

install -m 0755 "$binary" "$macos_dir/renderer"
if [[ -f "web/build/index.html" ]]; then
  cp -a "web/build" "$macos_dir/web-build"
  rm -rf "$macos_dir/web-build/renderer-wasm" "$macos_dir/web-build/ffmpeg"
fi

cat > "$contents_dir/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleExecutable</key>
  <string>renderer</string>
  <key>CFBundleIdentifier</key>
  <string>io.github.sono-suite.sono-renderer</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>Sono-Renderer</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${version}</string>
  <key>CFBundleVersion</key>
  <string>${version}</string>
  <key>LSMinimumSystemVersion</key>
  <string>12.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF

# Bundle required fonts, licenses, and runtime support data.
if [[ -f "assets/fonts/NotoSansJP-VF.ttf" ]]; then
  cp "assets/fonts/NotoSansJP-VF.ttf" "$resources_dir/assets/fonts/NotoSansJP-VF.ttf"
fi
if [[ -d "third_party_licenses" ]]; then
  cp -a "third_party_licenses" "$resources_dir/"
fi
cp LICENSE "$resources_dir/LICENSE"
cp LICENSE-EXCEPTIONS.md "$resources_dir/LICENSE-EXCEPTIONS.md"
if [[ -f "ASSET_LICENSES.md" ]]; then
  cp "ASSET_LICENSES.md" "$resources_dir/ASSET_LICENSES.md"
fi

commit="${SONO_RENDERER_GIT_COMMIT:-$(git rev-parse HEAD)}"
rustc_version="$(rustc --version)"
python3 - "$resources_dir/build-info.json" "$version" "$commit" "$arch" "$rustc_version" "$extra_features" <<'PY'
import json, pathlib, sys
path, version, commit, arch, rustc, features = sys.argv[1:]
payload = {
    "schema_version": 1,
    "product": "Sono-Renderer",
    "version": version,
    "platform": "macos",
    "arch": arch,
    "commit": commit,
    "features": features,
    "rustc": rustc,
}
pathlib.Path(path).write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
PY

if [[ "$smoke_test" == true ]]; then
  test -f "$contents_dir/Info.plist"
  test -f "$resources_dir/LICENSE"
  test -f "$resources_dir/LICENSE-EXCEPTIONS.md"
  test -f "$resources_dir/assets/fonts/NotoSansJP-VF.ttf"
  test -d "$resources_dir/third_party_licenses"
  "$macos_dir/renderer" --help >/dev/null
  echo "macOS bundle smoke test passed."
fi

tar -C "$stage" -czf "$archive" "$package"
shasum -a 256 "$archive" > "$checksum"
printf 'Created %s\n' "$archive"
