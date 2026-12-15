#!/usr/bin/env bash
# Drive the actual GPUI binary with no OpenSSH client, agent, or real account.
set -euo pipefail

if [[ ${1:-} != --in-xvfb ]]; then
    exec xvfb-run -a -s '-screen 0 1440x960x24' bash "$0" --in-xvfb
fi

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
cargo test --locked "${args[@]}" --no-run --message-format=json >"$root/build"
testbin=$(python3 - "$root/build" <<'PY'
import json, sys
with open(sys.argv[1]) as log:
    print(next(x["executable"] for x in map(json.loads, log)
               if x.get("executable") and x["target"]["name"] == "engine"))
PY
)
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
export LIBGL_ALWAYS_SOFTWARE=1
PATH="$root/empty" HOME="$root/home" XDG_CONFIG_HOME="$root/config" \
    "$app" "$root/local" "alice@$address" &
pid=$!
win=$(timeout 15s xdotool search --sync --onlyvisible --name '^Elsewhere$' | head -1)
xdotool windowfocus "$win"
xdotool windowsize "$win" 1240 768
sleep 1.5
config="$root/config/elsewhere"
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
for n in {1..100}; do
    if grep -q '"/studio"' "$config/places.json" 2>/dev/null; then break; fi
    sleep .1
done
grep -q '"/studio"' "$config/places.json"
grep -q "alice@$address" "$config/places.json"
if grep -rqF fixture "$config"; then
    echo "Unexpected sign-in input in saved data" >&2
    exit 1
fi
echo 'Server confirmation, password sign-in and folder listing passed without ssh on PATH'
