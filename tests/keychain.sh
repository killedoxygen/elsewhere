#!/usr/bin/env bash
# Use a private D-Bus session and a disposable keyring for synthetic data.
set -euo pipefail
binary=$(cargo test --locked --no-run --message-format=json | python3 -c '
import sys, json
print(next(r["executable"] for r in map(json.loads, sys.stdin)
           if r.get("executable") and r["target"]["name"] == "elsewhere"))
')
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
mkdir -p "$root/run" "$root/data" "$root/config" "$root/cache"
chmod 700 "$root/run"
env -i HOME="$root" PATH="$PATH" XDG_RUNTIME_DIR="$root/run" XDG_DATA_HOME="$root/data" \
    XDG_CONFIG_HOME="$root/config" XDG_CACHE_HOME="$root/cache" ELSEWHERE_KEYCHAIN_TEST=isolated \
    dbus-run-session -- bash -ec '
        printf "%s" fixture | gnome-keyring-daemon --unlock --components=secrets > /dev/null
        timeout 20 "$1" --ignored isolated_keychain --nocapture
    ' bash "$binary"
