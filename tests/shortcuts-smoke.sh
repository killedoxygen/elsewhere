#!/usr/bin/env bash
# Exercise real key events, persistence and isolation from the selected file.
set -euo pipefail
if [[ ${1:-} != --in-xvfb ]]; then
    exec xvfb-run -a -s '-screen 0 1440x960x24' bash "$0" --in-xvfb
fi

source "$(dirname "$0")/workspace-fixture.sh"
start_workspace "$local_dir" 'studio:~/sites/Atlas'
prefs="$XDG_CONFIG_HOME/elsewhere/ui.json"
expect_binding() {
    # A resize or the first frame after launch can delay keyboard dispatch.
    for _ in {1..50}; do
        if grep -Fq "$1" "$prefs"; then return; fi
        sleep .1
    done
    echo "Expected saved shortcut $1" >&2
    exit 1
}

click 270 116
key shift+slash p
key ctrl+q ctrl+w ctrl+Return Delete Return
kill -0 "$pid"
test -e "$local_dir/Home.txt"
test ! -e "$remote/Home.txt"
key Escape Return ctrl+d Return
if grep -q '"Send":' "$prefs"; then exit 1; fi
key ctrl+u Return
expect_binding '"Send":"Ctrl U"'
kill "$pid"
wait "$pid" || true

start_workspace "$local_dir" 'studio:~/sites/Atlas'
click 270 116
key ctrl+Return
sleep .3
test ! -e "$remote/Home.txt"
key ctrl+u
expect_file "$remote/Home.txt" "$local_dir/Home.txt"
key ctrl+comma shift+slash
xdotool windowsize "$win" 400 420
key Return BackSpace Return
expect_binding '"shortcuts":{}'
# Escape returns to Settings, then to the folder we left.
key Escape Escape
xdotool windowsize "$win" 1240 768
sleep .3
echo reset > "$local_dir/Again.txt"
key ctrl+r
sleep .5
click 270 116
key ctrl+Return
expect_file "$remote/Again.txt" "$local_dir/Again.txt"
