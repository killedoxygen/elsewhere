#!/usr/bin/env bash
# A native Wayland Chromium file input must accept one quick drop and read
# the exact file, even when the remote transfer finishes well after mouse-up.
# Nothing leaves the machine. Run with sway, Xvfb, Chromium and FUSE 3.
set -euo pipefail

if [[ ${1:-} != --in-xvfb ]]; then
    exec xvfb-run -a -s '-screen 0 1800x1050x24' bash "$0" --in-xvfb
fi
source "$(dirname "$0")/workspace-fixture.sh"
export XDG_RUNTIME_DIR="$root/run" TMPDIR="$root"
mkdir -m700 "$XDG_RUNTIME_DIR"
mkdir -p "$XDG_CONFIG_HOME/elsewhere"
printf '{"system_ssh":true,"bandwidth_kib":12}' > "$XDG_CONFIG_HOME/elsewhere/ui.json"
printf 'default_border none\nxwayland disable\noutput * mode 1600x900\nfocus_follows_mouse no\n' > "$root/sway.conf"
WLR_BACKENDS=x11 WLR_RENDERER=pixman sway -c "$root/sway.conf" > "$root/sway.log" 2>&1 &
compositor=$!
finish() {
    if [[ -n ${receiver:-} ]]; then
        kill "$receiver" 2>/dev/null || true
        wait "$receiver" || true
    fi
    if [[ -n ${pid:-} ]]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" || true
        pid=
    fi
    for mount in "$root"/elsewhere-files-*; do
        if mountpoint -q "$mount"; then fusermount3 -u "$mount"; fi
    done
    kill "$compositor" 2>/dev/null || true
    wait "$compositor" || true
    cleanup
}
trap finish EXIT
for _ in {1..100}; do
    WAYLAND_DISPLAY=$(find "$root/run" -type s -name 'wayland-*' -printf '%f' -quit)
    SWAYSOCK=$(find "$root/run" -type s -name 'sway-ipc*.sock' -print -quit)
    if [[ -n $WAYLAND_DISPLAY && -n $SWAYSOCK ]]; then break; fi
    sleep .1
done
export WAYLAND_DISPLAY SWAYSOCK
env -u DISPLAY "$app" "$local_dir" 'studio:~/sites/Atlas' &
pid=$!
expect_title() {
    for _ in {1..150}; do
        if swaymsg -t get_tree | grep -F "$1" >/dev/null; then return; fi
        sleep .1
    done
    swaymsg -t get_tree | grep '"name"'
    echo "Missing title $1" >&2
    exit 1
}
expect_title Elsewhere
cat > "$root/upload.html" <<'HTML'
<title>Upload field</title>
<input type=file multiple style="position:fixed;inset:0;width:100%;height:100%">
<script>
document.querySelector("input").onchange = async ev => {
    const file = ev.target.files[0]
    const digest = await crypto.subtle.digest("SHA-256", await file.arrayBuffer())
    document.title = file.name + "-" + [...new Uint8Array(digest)].map(n=>n.toString(16).padStart(2,'0')).join('')
}
</script>
HTML
env -u DISPLAY chromium --ozone-platform=wayland --disable-background-networking \
    --disable-component-update --disable-sync --no-first-run --no-default-browser-check \
    --disable-gpu --user-data-dir="$root/profile" --app="file://$root/upload.html" &
receiver=$!
expect_title 'Upload field'
sleep 1
win=$(xwininfo -root -tree | awk '/1600x900/ {print $1; exit}')
xdotool windowfocus "$win"
quick_drop() {
    xdotool mousemove --window "$win" 550 116
    sleep .2
    xdotool mousedown 1
    sleep .15
    for x in 566 640 785 810 855 920 1050; do
        xdotool mousemove --window "$win" "$x" 116
        sleep .07
    done
    xdotool mouseup 1
}
quick_drop
sleep .3
test ! -e "$root"/elsewhere-drag-*/elsewhere.png
expected=elsewhere.png-$(sha256sum "$remote/elsewhere.png" | cut -d' ' -f1)
expect_title "$expected"
cmp "$root"/elsewhere-drag-*/elsewhere.png "$remote/elsewhere.png"
xdotool mousemove --window "$win" 136 86 click 1
key ctrl+q
for _ in {1..80}; do
    if ! kill -0 "$pid" 2>/dev/null; then break; fi
    sleep .1
done
if kill -0 "$pid" 2>/dev/null; then echo "Elsewhere did not quit" >&2; exit 1; fi
wait "$pid"
pid=
if compgen -G "$root/elsewhere-files-*" >/dev/null || compgen -G "$root/elsewhere-drag-*" >/dev/null; then
    echo "Temporary files survived quit" >&2
    exit 1
fi
echo 'Verified one early Wayland drop, Chromium upload contents and cleanup'
