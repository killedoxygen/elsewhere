#!/usr/bin/env bash
set -euo pipefail
appdir=$1
output=$2
tools=$(mktemp -d)
trap 'rm -rf "$tools"' EXIT

arch=$(uname -m)
case "$arch" in
  x86_64)
    builder=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
    runtime=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
    ;;
  aarch64)
    builder=f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158
    runtime=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444
    ;;
  *) exit 1 ;;
esac
fetch() {
  curl -fsSL --retry 3 "https://github.com/AppImage/$1" -o "$tools/$2"
  echo "$3  $tools/$2" | sha256sum --check
}
fetch "appimagetool/releases/download/1.9.1/appimagetool-$arch.AppImage" appimagetool "$builder"
fetch "type2-runtime/releases/download/20251108/runtime-$arch" runtime "$runtime"
chmod +x "$tools/appimagetool"

# The X11 bridge and core share internal state. Mixing a bundled bridge
# with a newer system core can crash during keyboard initialization.
cd "$appdir"
mkdir -p usr/lib
for package in libxkbcommon0 libxkbcommon-x11-0 libxcb-xkb1; do
  library=$(dpkg-query -L "$package" | grep -E '/[^/]+\.so\.[0-9]+$')
  cp -L "$library" usr/lib/
  cp "/usr/share/doc/$package/copyright" "usr/share/licenses/elsewhere/$package.txt"
done
# shellcheck disable=SC2016
patchelf --set-rpath '$ORIGIN/../lib' usr/bin/elsewhere
# shellcheck disable=SC2016
patchelf --set-rpath '$ORIGIN' usr/lib/libxkbcommon-x11.so.0
ln -s usr/bin/elsewhere AppRun
ln -s usr/share/applications/elsewhere.desktop elsewhere.desktop
ln -s usr/share/icons/hicolor/256x256/apps/elsewhere.png elsewhere.png
ln -s elsewhere.png .DirIcon
TMPDIR="$tools" ARCH="$arch" "$tools/appimagetool" --appimage-extract-and-run --runtime-file "$tools/runtime" -n . "$output"
"$output" --appimage-version
