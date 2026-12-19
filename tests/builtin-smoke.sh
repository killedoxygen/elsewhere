#!/usr/bin/env bash
# Drive the actual GPUI binary with no OpenSSH client, agent, or real account.
set -euo pipefail

source "$(dirname "$0")/x11-fixture.sh"
ensure_xvfb "${1:-}"

app=$(realpath "${ELSEWHERE_BIN:-target/debug/elsewhere}")
root=$(mktemp -d)
cleanup() {
    for proc in "${pid:-}" "${fixture:-}"; do
        if [[ -n "$proc" ]]; then
            kill "$proc" 2>/dev/null || true
            wait "$proc" 2>/dev/null || true
        fi
    done
    rm -rf "$root"
}
trap cleanup EXIT
# CI has already built the whole workspace. Selecting only engine there
# would change Cargo's enabled features and compile two crates again.
args=(-p engine)
if [[ -n ${TARGET:-} ]]; then args=(--target "$TARGET"); fi
testbin=$(cargo test --locked "${args[@]}" --no-run --message-format=json |
    python3 "$(dirname "$0")/cargo_artifact.py" engine)
ELSEWHERE_FIXTURE_READY="$root/address" "$testbin" serve_builtin_smoke --ignored &
fixture=$!
mkdir -p "$root"/{home,local,empty,config}
for n in {1..100}; do
    if [[ -s "$root/address" ]]; then break; fi
    sleep .1
done
address=$(cat "$root/address")
[[ $address == 127.0.0.1:* ]]
unset WAYLAND_DISPLAY SSH_AUTH_SOCK SSH_ASKPASS
export LIBGL_ALWAYS_SOFTWARE=1 XDG_CONFIG_HOME="$root/config"
PATH="$root/empty" HOME="$root/home" \
    "$app" "$root/local" "alice@$address" &
pid=$!
focus_elsewhere 1.5
config="$XDG_CONFIG_HOME/elsewhere"
xdotool key Return
sleep .3
# Enter must never implicitly accept a host key.
test ! -d "$config/host-keys"
# Neither Space without focus nor Return with focus grants trust.
xdotool key space Tab Return
sleep .3
test ! -d "$config/host-keys"
xdotool key space
for n in {1..70}; do
    # The directory exists before the fingerprint is synced and published.
    if grep -q '^SHA256:' "$config"/host-keys/* 2>/dev/null; then break; fi
    sleep .1
done
grep -q '^SHA256:' "$config"/host-keys/*
sleep .5
xdotool type --delay 35 fixture
xdotool key Return
expect_saved ui '"welcomed":true'
# Only an explicitly saved pair records the remote folder.
xdotool key --delay 100 ctrl+shift+d Return
expect_saved places '"/studio"'
grep -Fq "alice@$address" "$config/places.json"
if grep -rqF fixture "$config"; then
    echo "Unexpected sign-in input in saved data" >&2
    exit 1
fi
echo 'Server confirmation, password sign-in and folder listing passed without ssh on PATH'
