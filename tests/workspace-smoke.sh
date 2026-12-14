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
chmod 644 "$local_dir/Home.txt"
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
# Open a host in a new folder behind the one in front on this side.
open_behind() {
    key ctrl+t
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
click 270 116
key ctrl+shift+d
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
click 270 88
key Return
sleep 0.4
# The saved pair is first among the places a new folder across the seam offers.
key ctrl+k
key Down
key Return
sleep 0.8

# The remote-only file remains on studio. Paste its reference on another host,
# opened as one more folder behind this one.
click 800 200
key ctrl+c
open_behind archive
key ctrl+v
expect_file "$root/archive/server.txt" "$remote/server.txt"
# The studio folder is still open: bring it forward again.
key alt+2
sleep 0.4
click 800 172
key space
key Escape
key ctrl+e
expect_file "$root/editing"
working=$(cat "$root/editing")
echo saved > "$working"
sleep 2
if cmp -s "$remote/README.md" "$working"; then echo "Save uploaded without confirmation" >&2; exit 1; fi
click 1171 172
expect_file "$remote/README.md" "$working"

# A competing edit must survive saving the working copy. The file asks on its own
# row; keep both versions.
sleep 0.5
echo concurrent > "$remote/README.md"
echo mine > "$working"
sleep 2
click 1171 172
sleep .8
click 1190 172
expect_file "$remote/README copy.md" "$working"
grep -qx concurrent "$remote/README.md"
# Local file lists have no text representation on X11. Ctrl+V must still work.
sleep 0.4
echo clipboard > "$local_dir/clipboard.txt"
click 270 431
key ctrl+r
sleep 0.5
click 270 116
key ctrl+c
click 800 431
key ctrl+v
expect_file "$remote/clipboard.txt" "$local_dir/clipboard.txt"

# Two files that are already there ask together in the list of transfers. One answer
# keeps both beside the originals, in a window narrow enough to show one folder's width.
kill "$pid"
wait "$pid" || true
pid=
mkdir -p "$root/Batch" "$root/studio/Batch"
for name in one two; do
    echo "new $name" > "$root/Batch/$name.txt"
    echo original > "$root/studio/Batch/$name.txt"
done
start_workspace "$root/Batch" 'studio:~/Batch'
click 270 88
key ctrl+a
key ctrl+Return
sleep 0.6
xdotool windowsize "$win" 650 435
sleep 0.4
key ctrl+j
click 592 97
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
click 270 116
key ctrl+shift+f
xdotool type 'nested.txt'
key Return
sleep 0.5
key Return
sleep 0.5
key ctrl+Return
expect_file "$remote/nested.txt" "$local_dir/assets/nested.txt"
key alt+Left
sleep 0.5
# Permissions are tick boxes: give Home.txt 750 from the 644 it was made with.
click 270 144
key ctrl+i
sleep 0.3
click 742 456
click 742 482
click 653 508
click 738 549
for _ in {1..50}; do
    [[ $(stat -c %a "$local_dir/Home.txt") == 750 ]] && break
    sleep 0.1
done
test "$(stat -c %a "$local_dir/Home.txt")" = 750
# Renaming several replaces part of each name, and only where it is found.
key ctrl+a
key F2
xdotool type 'Home'
key Tab
xdotool type 'v2-Home'
key Return
expect_file "$local_dir/v2-Home.txt"
key ctrl+comma
click 520 556
click 807 410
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

# Confirm a folder completion, then navigate to another host from the same field.
echo portable > "$local_dir/assets/portable.txt"
click 270 116
key ctrl+l
xdotool type 'ass'
key Tab
key Return
sleep 0.4
click 270 116
key ctrl+Return
expect_file "$remote/portable.txt" "$local_dir/assets/portable.txt"
key ctrl+l
xdotool type 'archive:~/'
key Return
sleep 0.6
click 800 88
key ctrl+Return
expect_file "$root/archive/assets/nested.txt" "$local_dir/assets/nested.txt"
key ctrl+comma
click 540 438
key ctrl+a
xdotool type '3'
key Return
grep -q '"max_files":3' "$XDG_CONFIG_HOME/elsewhere/ui.json"
echo "Folder completion, host navigation and saved file limits verified"
