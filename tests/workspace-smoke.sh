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

"$app" "$local_dir" 'studio:~/sites/Atlas' &
pid=$!
win=$(timeout 15s xdotool search --sync --onlyvisible --name '^Elsewhere$' | head -n1)
xdotool windowfocus "$win"
xdotool windowsize "$win" 1240 768
sleep 1

# Remember the pair, review one-way sync, and follow a matching subfolder.
click 270 114
key ctrl+d
key Return
key ctrl+shift+s
sleep 0.6
click 884 532
expect_file "$remote/assets/nested.txt" "$local_dir/assets/nested.txt"
expect_file "$remote/README.md" "$local_dir/README.md"
expect_file "$remote/Home.txt" "$local_dir/Home.txt"
grep -qx keep "$remote/server.txt"
click 270 86
key Return
sleep 0.4
key ctrl+k
key Down
key Return
sleep 0.6

# The remote-only file remains on studio. Paste its reference on another host.
click 800 200
key ctrl+c
switch_to archive
key ctrl+v
expect_file "$root/archive/server.txt" "$remote/server.txt"
switch_to studio
click 800 172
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
click 86 86
click 770 420
expect_file "$remote/README copy.md" "$working"
grep -qx concurrent "$remote/README.md"
# Local file lists have no text representation on X11. Ctrl+V must still work.
sleep 0.4
echo clipboard > "$local_dir/clipboard.txt"
click 270 490
key ctrl+r
sleep 0.5
click 270 116
key ctrl+c
click 800 490
key ctrl+v
expect_file "$remote/clipboard.txt" "$local_dir/clipboard.txt"
echo "Sync, multi-host copy, remote edit conflict and native file paste verified through the GUI"
