#!/usr/bin/env bash
# Real GPUI frames on X11. Pass individual scales or run both by default.
# Optionally keep captures in ELSEWHERE_SCREENSHOTS.
set -euo pipefail

if [[ ${1:-} != --in-xvfb ]]; then
    if (( $# == 0 )); then set -- 1 1.5; fi
    for scale in "$@"; do
        GPUI_X11_SCALE_FACTOR=$scale xvfb-run -a -s '-screen 0 2048x1280x24' bash "$0" --in-xvfb
    done
    exit
fi
source "$(dirname "$0")/x11-fixture.sh"
source "$(dirname "$0")/workspace-fixture.sh"
source "$(dirname "$0")/drag-fixture.sh"
scale=$GPUI_X11_SCALE_FACTOR
pixels() { awk -v x="$1" -v s="$scale" 'BEGIN{print int(x*s+0.5)}'; }
size() {
    xdotool windowmove "$win" 0 0
    xdotool windowsize "$win" "$(pixels "$1")" "$(pixels 500)"
    xdotool mousemove --window "$win" 4 4
    sleep .35
}
capture() {
    python3 "$(dirname "$0")/layout.py" "$win" "$scale" "$1" "$2" "$3"
}
mkdir -p "$XDG_CONFIG_HOME/elsewhere"
printf '{"reduce_motion":true,"dark":true,"shelf":false,"bandwidth_kib":256}' > "$XDG_CONFIG_HOME/elsewhere/ui.json"
touch "$remote"/test-{01..35}
# The short first screen and wide lines below it distinguish real scrolling
# from a clipped list that never responds to a wheel event.
{ printf 'x\n%.0s' {1..22}; printf 'XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX\n%.0s' {1..100}; } > "$remote/server.txt"
# Sort the transfer inside the visible part of the destination folder.
head -c 2097152 /dev/zero > "$local_dir/Studio.bin"
start_workspace "$local_dir" 'studio:~/sites/Atlas'
size 1240
capture dark 1240 idle
# Search results keep the file list's inset and baseline.
click "$(pixels 270)" "$(pixels 116)"
key ctrl+b
sleep .4
click "$(pixels 84)" "$(pixels 56)"
xdotool type --delay 25 home
capture dark 1240 sidebar-search
key Escape ctrl+b
sleep .4
# Enter More from opposite edges. The hint belongs under the same button.
for x in 588 608; do
    xdotool mousemove --window "$win" "$(pixels "$x")" "$(pixels 18)"
    capture dark 1240 toolbar-hint
    xdotool mousemove --window "$win" 4 4
    sleep .12
done
# A connection tab keeps the same rail and a separate address field, both
# beside an open folder and in a shallow tile below it.
xdotool windowsize "$win" "$(pixels 1240)" "$(pixels 700)"
click "$(pixels 816)" "$(pixels 172)"
key ctrl+shift+t
capture dark 1240 picker
# Split the draft itself. The first picker now has a neighbour behind it,
# and both connection tabs must retain their title above their own field.
key ctrl+t Right Return
capture dark 1240 columns
touch "$root/archive.hold"
xdotool type --delay 35 arc
key Return
expect_file "$root/archive.pid"
capture dark 1240 delayed
key Escape
capture dark 1240 canceled
rm -f "$root/archive.hold" "$root/archive.pid"
key ctrl+w
key ctrl+w
size 1240
click "$(pixels 1218)" "$(pixels 18)"
xdotool type --delay 25 pane
key Return
xdotool type --delay 25 split
key Down Return
capture dark 1240 split
xdotool type --delay 35 archive
key Return
expect_file "$root/archive.pid"
capture dark 1240 embedded
key ctrl+w
# Double-click, Enter and Space must all stay read-only. Check both the
# initial position and scrolling, with the pane underneath still visible.
xdotool mousemove --window "$win" "$(pixels 816)" "$(pixels 172)" click --repeat 2 --delay 85 1
capture dark 1240 preview
# Let the preview receive hover before scrolling on software-rendered displays.
xdotool mousemove --window "$win" "$(pixels 620)" "$(pixels 246)"
sleep .2
xdotool click --repeat 10 --delay 90 5
capture dark 1240 preview-wheel
key Escape
key Return
capture dark 1240 preview
key End
capture dark 1240 preview-end
key Escape
test ! -e "$local_dir/server.txt"
# Up is the first command in the right pane's navigation menu.
click "$(pixels 668)" "$(pixels 18)"
key Home Return
sleep .35
key Return
sleep .35
click "$(pixels 816)" "$(pixels 172)"
key space
capture dark 1240 preview
key Escape
key Escape
# Choose Copy by name, skipping the menu heading and group spacing.
click "$(pixels 245)" "$(pixels 116)"
capture dark 1240 selection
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
        if [[ $width == 390 ]]; then
            # The button stays full size over a long listing, even before hover.
            key ctrl+1 End
            capture "$theme" "$width" last-row
            xdotool mousemove --window "$win" "$(pixels 24)" "$(pixels 477)"
            # Wait through the normal tooltip delay.
            sleep .65
            capture "$theme" "$width" corner-hover
        fi
        click "$(pixels 24)" "$(pixels 477)"
        capture "$theme" "$width" settings-no-sidebar
        if [[ $width != 390 ]]; then
            # Only an explicit toggle should show the shelf.
            key ctrl+b
            capture "$theme" "$width" settings
            if [[ $width == 1240 && $scale == 1 ]]; then
                size 1920
                capture "$theme" 1920 settings
                key ctrl+b
                capture "$theme" 1920 settings-no-sidebar
                size "$width"
            else
                key ctrl+b
            fi
        else
            # Reopen an inline control near the viewport edge. Expanding it
            # must reveal the input, Save action and validation text.
            key End
            xdotool type --delay 25 files
            key Return
            xdotool type --delay 25 99999
            key Return
            capture "$theme" "$width" settings-error
            key Escape
        fi
        click "$(pixels 24)" "$(pixels 477)"
        for mode in 1 2 3 4; do
            key "ctrl+$mode"
            capture "$theme" "$width" "$mode"
        done
    done
done
# Review opens the real sheet at the minimum width. Closing the sheet
# keeps the decision pending. Hiding the notice must leave it on Ctrl+Shift+J.
click "$(pixels 258)" "$(pixels 461)"
capture light 390 review
key Escape
capture light 390 returned
click "$(pixels 311)" "$(pixels 461)"
capture light 390 dismissed
key ctrl+shift+j
key k
key Return
expect_file "$remote/assets/Home copy.txt" "$local_dir/Home.txt"
size 1240
key ctrl+1
key Home
click "$(pixels 240)" "$(pixels 172)"
key ctrl+Return
sleep 1
capture light 1240 running
# Pull a file into a subfolder while the upload is still in progress.
# The opposite pane still has its own selection and keyboard focus.
pick_up "$(pixels 812)" "$(pixels 172)"
drag_to "$(pixels 130)" "$(pixels 86)"
capture light 1240 dragging
xdotool mouseup 1
expect_file "$local_dir/assets/server.txt" "$remote/server.txt"
test ! -e "$local_dir/server.txt"
test ! -e "$remote/Studio.bin"
# Keep a second drag in hand while an arrival refreshes its source listing.
pick_up "$(pixels 812)" "$(pixels 116)"
drag_to "$(pixels 190)" "$(pixels 286)"
expect_file "$remote/Studio.bin" "$local_dir/Studio.bin"
sleep .5
xdotool mouseup 1
expect_file "$local_dir/elsewhere.png" "$remote/elsewhere.png"
stop_workspace
# A folder with a single very long name must leave room for the toolbar.
long="$local_dir/assets/long-folder-name-with-extra-details-for-a-particular-deployment"
mkdir -p "$long"
echo red > "$long/red.txt"
echo blue > "$long/blue.txt"
printf '{"reduce_motion":true,"dark":true,"shelf":false}' > "$XDG_CONFIG_HOME/elsewhere/ui.json"
start_workspace "$long" "studio:~/sites/Atlas"
size 1240
capture dark 1240 long
# An unusually long title must leave the other pane available for a drop.
# Escape cancels the gesture and the next drag can reuse the same selection.
click "$(pixels 80)" "$(pixels 86)"
key ctrl+a
size 390
pick_up "$(pixels 92)" "$(pixels 86)"
drag_to "$(pixels 264)" "$(pixels 18)"
key Escape
xdotool mouseup 1
sleep .35
test ! -e "$remote/red.txt" && test ! -e "$remote/blue.txt" || exit 1
drag_file "$(pixels 92)" "$(pixels 86)" "$(pixels 264)" "$(pixels 18)"
expect_file "$remote/red.txt" "$long/red.txt"
expect_file "$remote/blue.txt" "$long/blue.txt"
echo "Verified rails, overlapping transfers, compact drag, review notices and layouts at scale $scale"
