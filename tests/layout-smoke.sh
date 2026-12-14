#!/usr/bin/env bash
# Real GPUI frames on X11. Optionally keep captures in ELSEWHERE_SCREENSHOTS.
set -euo pipefail

if [[ ${1:-} != --in-xvfb ]]; then
    for scale in 1 1.5; do
        GPUI_X11_SCALE_FACTOR=$scale xvfb-run -a -s '-screen 0 2048x1280x24' bash "$0" --in-xvfb
    done
    exit
fi
source "$(dirname "$0")/workspace-fixture.sh"
scale=$GPUI_X11_SCALE_FACTOR
pixels() { awk -v x="$1" -v s="$scale" 'BEGIN{print int(x*s+0.5)}'; }
size() {
    xdotool windowsize "$win" "$(pixels "$1")" "$(pixels 500)"
    xdotool mousemove --window "$win" 4 4
    sleep .35
}
capture() {
    python3 "$(dirname "$0")/layout.py" "$win" "$scale" "$1" "$2" "$3"
}
mkdir -p "$XDG_CONFIG_HOME/elsewhere"
printf '{"reduce_motion":true,"dark":true,"bandwidth_kib":256}' > "$XDG_CONFIG_HOME/elsewhere/ui.json"
touch "$remote"/test-{01..35}
head -c 2097152 /dev/zero > "$local_dir/Zoom.bin"
start_workspace "$local_dir" 'studio:~/sites/Atlas'
size 1240
# Choose Copy by name, skipping the menu heading and group spacing.
click "$(pixels 245)" "$(pixels 116)"
key shift+F10
xdotool type --delay 25 copy
key Return
click "$(pixels 815)" "$(pixels 88)"
key ctrl+3
key Right
key ctrl+v
expect_file "$remote/assets/Home.txt" "$local_dir/Home.txt"
test ! -e "$remote/Home.txt"
key ctrl+v
sleep .5
capture dark 1240 expanded
xdotool mousemove --window "$win" "$(pixels 820)" "$(pixels 300)" click --repeat 12 --delay 25 5
sleep .35
capture dark 1240 scrolled
key ctrl+f
xdotool type --delay 25 nonexistent
sleep .4
capture dark 1240 filtered
key Escape
for theme in dark light; do
    if [[ $theme == light ]]; then
        key ctrl+comma
        key End
        key Home
        key Right
        key Return
        key Escape
        grep -q '"dark":false' "$XDG_CONFIG_HOME/elsewhere/ui.json"
    fi
    for width in 1240 680 390; do
        size "$width"
        for mode in 1 2 3 4; do
            key "ctrl+$mode"
            capture "$theme" "$width" "$mode"
        done
    done
done
# A keyboard-only resolution must still act on the original nested job.
key ctrl+shift+j
key k
key Return
expect_file "$remote/assets/Home copy.txt" "$local_dir/Home.txt"
size 1240
key ctrl+1
click "$(pixels 240)" "$(pixels 172)"
key ctrl+Return
sleep 1
capture light 1240 running
expect_file "$remote/Zoom.bin" "$local_dir/Zoom.bin"
echo "Verified keyboard menus, nested paste, filtered conflict and layouts at scale $scale"
