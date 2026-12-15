#!/usr/bin/env bash
# Simulate dragging the bundle out. Test it after the volume is gone.
set -euo pipefail

image=$1
root=$(mktemp -d)
volume="$root/mounted"
app="$root/Applications/Elsewhere.app"
cleanup() {
  if [[ -n ${mounted:-} ]]; then hdiutil detach "$volume"; fi
  rm -rf "$root"
}
trap cleanup EXIT

hdiutil verify "$image"
mkdir "$volume" "$root/Applications"
hdiutil attach -nobrowse -readonly -noautoopen -mountpoint "$volume" "$image"
mounted=yes
test "$(readlink "$volume/Applications")" = /Applications
test -s "$volume/.DS_Store"
test -s "$volume/.background.tiff"
ditto "$volume/Elsewhere.app" "$app"
hdiutil detach "$volume"
unset mounted

ditto -x -k "${image%.dmg}.zip" "$root/update"
for copy in "$app" "$root/update/Elsewhere.app"; do
  codesign --verify --deep --strict --verbose=2 "$copy"
  plutil -lint "$copy/Contents/Info.plist"
done
cmp "$app/Contents/MacOS/elsewhere" "$root/update/Elsewhere.app/Contents/MacOS/elsewhere"
ELSEWHERE_BIN="$app/Contents/MacOS/elsewhere" python3 tests/automation.py
