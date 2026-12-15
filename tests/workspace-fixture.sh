# A private workspace with two local SFTP servers and a disposable editor.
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
# Let a test hold one server at startup while the user works in another pane.
while [[ -e "$root/$host.hold" ]]; do sleep .05; done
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
    sleep .12
}
key() {
    # xdotool can inject Alt when resolving function key names on Xvfb.
    # Send the physical F10 and F2 keycodes, preserving explicit modifiers.
    local keys=("${@/%F10/76}")
    xdotool key --delay 50 "${keys[@]/%F2/68}"
    sleep .12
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
    key ctrl+t Tab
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
