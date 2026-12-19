#!/usr/bin/env bash
# Called by tests/protocols.py --desktop under a private D-Bus and X session.
set -euo pipefail
source "$(dirname "$0")/x11-fixture.sh"
binary=$1
address=$2
root=$3
[[ $address == ftps://alice@127.0.0.1:* && $HOME == "$root/home" && $XDG_RUNTIME_DIR == "$root/run" ]]
printf "%s" fixture | gnome-keyring-daemon --unlock --components=secrets > /dev/null
folder=$root/local
mkdir -p "$folder" "$XDG_CONFIG_HOME/elsewhere"
printf '{"shelf":false}' > "$XDG_CONFIG_HOME/elsewhere/ui.json"
echo demo >"$folder/app.txt"
PATH="" "$binary" "$folder" "$address" &
pid=$!
trap 'kill "$pid" 2>/dev/null || true; wait "$pid" || true' EXIT
focus_elsewhere 1.5
xdotool type fixture
xdotool mousemove --window "$win" 693 299 click 1
sleep .3
xdotool key Return
expect_saved ui '"welcomed":true'
sleep .5
xdotool mousemove --window "$win" 265 86 click 1
xdotool key ctrl+Return
expect_file "$root/ftps/app.txt" "$folder/app.txt"
if grep -rF fixture "$XDG_CONFIG_HOME/elsewhere"; then exit 2; fi
PATH="" "$binary" find "$address" app.txt --keychain --json | grep -q 'app.txt'
echo "FTPS desktop upload and headless keychain reuse passed with an empty PATH"
