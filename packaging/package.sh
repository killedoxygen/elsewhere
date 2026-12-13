#!/usr/bin/env bash
# Run from the checkout root after cargo build --release.
set -euo pipefail

output=target/packages
mkdir -p "$output"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT

case "$(uname -s)" in
  Linux)
    mkdir -p "$stage"/{bin,share/applications,share/icons/hicolor/256x256/apps,share/licenses/elsewhere}
    cp target/release/elsewhere "$stage/bin/"
    cp packaging/elsewhere.desktop "$stage/share/applications/"
    cp assets/elsewhere.png "$stage/share/icons/hicolor/256x256/apps/"
    cp assets/*.txt "$stage/share/licenses/elsewhere/"
    tar -C "$stage" -czf "$output/elsewhere-linux-$(uname -m).tar.gz" bin share
    ;;
  Darwin)
    bundle="$stage/Elsewhere.app/Contents"
    mkdir -p "$bundle"/{MacOS,Resources} "$stage/elsewhere.iconset"
    cp target/release/elsewhere "$bundle/MacOS/"
    cp packaging/Info.plist "$bundle/"
    cp assets/*.txt "$bundle/Resources/"
    for n in 16 32 128 256 512; do
      sips -z "$n" "$n" assets/elsewhere@4x.png --out "$stage/elsewhere.iconset/icon_${n}x${n}.png" >/dev/null
      sips -z "$((2*n))" "$((2*n))" assets/elsewhere@4x.png --out "$stage/elsewhere.iconset/icon_${n}x${n}@2x.png" >/dev/null
    done
    iconutil -c icns "$stage/elsewhere.iconset" -o "$bundle/Resources/elsewhere.icns"
    codesign --force --sign - "$stage/Elsewhere.app"
    ditto -c -k --keepParent "$stage/Elsewhere.app" "$output/elsewhere-macos-$(uname -m).zip"
    ;;
  MINGW*|MSYS*)
    cp target/release/elsewhere.exe assets/*.txt "$output/"
    ;;
  *) echo "Unsupported packaging host" >&2; exit 1 ;;
esac
