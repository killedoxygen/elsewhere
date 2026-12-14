#!/usr/bin/env bash
# An isolated, deliberately tiny volume. Never fill the machine's own disk.
set -euo pipefail
if [[ ${1:-} != --inside ]]; then
    root=$(mktemp -d)
    trap 'rm -rf "$root"' EXIT
    unshare --user --map-root-user --mount bash "$0" --inside "$root"
    exit
fi
root=$2
export XDG_CONFIG_HOME="$root/config"
binary=${ELSEWHERE_BIN:-target/debug/elsewhere}
mkdir "$root/dest"
mount -t tmpfs -o size=4m tmpfs "$root/dest"
head -c 3145728 /dev/zero > "$root/dest/filler"
head -c 2097152 /dev/urandom > "$root/input"
target="$root/dest/output"
echo original > "$target"
copy=("$binary" copy "$root/input" "$target" --replace --resume --verify --json)
if "${copy[@]}" 2>"$root/error"; then exit 1; fi
grep -i 'out of space' "$root/error"
grep -qx original "$target"
rm "$root/dest/filler"
"${copy[@]}"
cmp "$root/input" "$target"
test -z "$(find "$root/dest" -name '*.part')"
