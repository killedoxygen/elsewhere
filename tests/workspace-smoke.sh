#!/usr/bin/env bash
# Drive a native two-host workspace over two local OpenSSH subsystem pipes.
set -euo pipefail

if [[ ${1:-} != --in-xvfb ]]; then
    exec xvfb-run -a -s '-screen 0 1440x960x24' bash "$0" --in-xvfb
fi

app=${ELSEWHERE_BIN:-target/debug/elsewhere}
root=$(mktemp -d)
export root HOME="$root/home" XDG_CONFIG_HOME="$root/config" XDG_CACHE_HOME="$root/cache"
export LIBGL_ALWAYS_SOFTWARE=1
unset WAYLAND_DISPLAY SSH_AUTH_SOCK SSH_ASKPASS

cleanup() {
    if [[ -n ${pid:-} ]]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" || true
    fi
    rm -rf "$root"
}
trap cleanup EXIT

local_dir="$root/Atlas"
remote="$root/studio/sites/Atlas"
mkdir -p "$HOME/.ssh" "$local_dir/assets" "$remote/assets" "$root/archive" "$root/bin"
printf 'Host studio\nHost archive\n' > "$HOME/.ssh/config"
echo local > "$local_dir/README.md"
echo revised > "$remote/README.md"
touch -d '2 days ago' "$remote/README.md"
echo new > "$local_dir/Home.txt"
echo nested > "$local_dir/assets/nested.txt"
echo keep > "$remote/server.txt"
cp assets/elsewhere.png "$remote/elsewhere.png"

cat > "$root/bin/ssh" <<'SCRIPT'
#!/bin/bash
case "$*" in
    *"studio sftp") host=studio ;;
    *"archive sftp") host=archive ;;
    *) exit 1 ;;
esac
echo "$$" > "$root/$host.pid"
exec /usr/lib/openssh/sftp-server -d "$root/$host"
SCRIPT
cat > "$root/bin/editor" <<'SCRIPT'
#!/bin/sh
echo "$1" > "$root/editing"
SCRIPT
chmod +x "$root/bin/ssh" "$root/bin/editor"
export PATH="$root/bin:$PATH" VISUAL="$root/bin/editor"

click() {
    xdotool mousemove --window "$win" "$1" "$2" click 1
    sleep 0.3
}
key() {
    xdotool key --delay 100 "$@"
    sleep 0.3
}
expect_file() {
    for _ in {1..100}; do
        if [[ -s $1 ]] && { [[ -z ${2:-} ]] || cmp -s "$1" "$2"; }; then return; fi
        sleep 0.1
    done
    echo "Missing or unexpected contents in $1" >&2
    exit 1
}
switch_to() {
    key ctrl+k
    xdotool type --delay 45 "$1"
    key Return
    sleep 0.6
}

start_workspace() {
    "$app" "$1" "$2" &
    pid=$!
    win=$(timeout 15s xdotool search --sync --onlyvisible --name '^Elsewhere$' | head -n1)
    xdotool windowfocus "$win"
    xdotool windowsize "$win" 1240 768
    sleep 1
}
start_workspace "$local_dir" 'studio:~/sites/Atlas'

# Remember the pair, review one-way sync, and follow a matching subfolder.
click 270 175
key ctrl+d
key Return
key ctrl+shift+s
sleep 0.6
key Return
# Opening the summary must not enqueue anything until confirmed.
test ! -e "$remote/Home.txt"
grep -qx revised "$remote/README.md"
key Return
# The comparison stays open for the other direction until it is left.
key Escape
expect_file "$remote/assets/nested.txt" "$local_dir/assets/nested.txt"
expect_file "$remote/README.md" "$local_dir/README.md"
expect_file "$remote/Home.txt" "$local_dir/Home.txt"
grep -qx keep "$remote/server.txt"
click 270 147
key Return
sleep 0.4
key ctrl+k
key Down
key Return
sleep 0.6

# The remote-only file remains on studio. Paste its reference on another host.
click 800 259
key ctrl+c
switch_to archive
key ctrl+v
expect_file "$root/archive/server.txt" "$remote/server.txt"
switch_to studio
click 800 231
key space
key Escape
key ctrl+e
expect_file "$root/editing"
working=$(cat "$root/editing")
echo saved > "$working"
expect_file "$remote/README.md" "$working"

# A competing edit must survive saving the working copy. Keep both versions.
sleep 0.5
echo concurrent > "$remote/README.md"
echo mine > "$working"
sleep 2
click 800 147
key Return
expect_file "$remote/README copy.md" "$working"
grep -qx concurrent "$remote/README.md"
# Local file lists have no text representation on X11. Ctrl+V must still work.
sleep 0.4
echo clipboard > "$local_dir/clipboard.txt"
click 270 490
key ctrl+r
sleep 0.5
click 270 175
key ctrl+c
click 800 490
key ctrl+v
expect_file "$remote/clipboard.txt" "$local_dir/clipboard.txt"

# Keep two conflicting files beside the originals in a narrow split view.
kill "$pid"
wait "$pid" || true
pid=
mkdir -p "$root/Batch" "$root/studio/Batch"
for name in one two; do
    echo "new $name" > "$root/Batch/$name.txt"
    echo original > "$root/studio/Batch/$name.txt"
done
start_workspace "$root/Batch" 'studio:~/Batch'
click 270 147
key ctrl+a
key ctrl+Return
sleep 0.6
xdotool windowsize "$win" 650 435
sleep 0.4
click 365 142
click 593 170
for name in one two; do
    expect_file "$root/studio/Batch/$name copy.txt" "$root/Batch/$name.txt"
    grep -qx original "$root/studio/Batch/$name.txt"
done
echo "Sync, multi-host copy, edit conflict, native paste and bulk Keep both verified through the GUI"

# Saved sites, recursive search and batch operations share desktop state
# with the headless commands. Use the same isolated subsystem fixture.
kill "$pid"
wait "$pid" || true
pid=
start_workspace "$local_dir" 'studio:~/sites/Atlas'
click 270 175
key ctrl+shift+f
xdotool type 'nested.txt'
key Return
sleep 0.5
click 803 411
sleep 0.5
key ctrl+Return
expect_file "$remote/nested.txt" "$local_dir/assets/nested.txt"
key alt+Left
sleep 0.5
key ctrl+a
xdotool mousemove --window "$win" 270 175 click 3
sleep 0.3
click 339 288
xdotool type '750'
key Return
test "$(stat -c %a "$local_dir/Home.txt")" = 750
key ctrl+a
xdotool mousemove --window "$win" 270 175 click 3
sleep 0.3
click 340 261
xdotool type 'v2-'
key Return
expect_file "$local_dir/v2-Home.txt"
key ctrl+comma
click 534 239
click 802 435
xdotool type 'studio'
key Return
key ctrl+a
xdotool type 'Workspace'
key Return
click 690 385
"$app" sites --json | grep -q '"production":true'
kill "$pid"
wait "$pid" || true
pid=
start_workspace "$local_dir" 'studio:~/sites/Atlas'
"$app" sites --json | grep -q '"production":true'
echo "Recursive search, batch edits, saved sites and production labels verified"
