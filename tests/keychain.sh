#!/usr/bin/env bash
# Use a private D-Bus session and a disposable keyring for synthetic data.
set -euo pipefail
binary=$(cargo test --locked --no-run --message-format=json |
    python3 "$(dirname "$0")/cargo_artifact.py" engine)
# The Rust test runner exits successfully even if its filter matches nothing.
"$binary" --ignored --list isolated_keychain | grep '::isolated_keychain: test$' >/dev/null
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
