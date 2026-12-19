#!/usr/bin/env bash
# Linux UI round trip. OpenSSH's inetd mode connects over pipes only.
set -euo pipefail

if [[ ${1:-} != --in-xvfb ]]; then
    exec xvfb-run -a -s '-screen 0 1440x960x24' bash "$0" --in-xvfb
fi

app=${ELSEWHERE_BIN:-target/debug/elsewhere}
root=$(mktemp -d "$HOME/.elsewhere-smoke.XXXXXXXX")
cleanup() {
    if [[ -n ${daemon:-} ]]; then kill "$daemon" 2>/dev/null || true; fi
    if [[ -n ${pid:-} ]]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    fi
    rm -rf "$root"
}
trap cleanup EXIT
source "$(dirname "$0")/openssh-fixture.sh" "$root"
# The synthetic tailnet peer and its retry are served by the ssh wrapper.
mkdir -p "$XDG_CONFIG_HOME/elsewhere"
echo '{"system_ssh":true,"shelf":false}' > "$XDG_CONFIG_HOME/elsewhere/ui.json"
printf 'from local\n' > "$HOME/upload.txt"
printf 'from server\n' > "$root/remote/download.txt"
export ELSEWHERE_TAILSCALE_SOCKET="$root/local.sock"
python3 - "$root" <<'SERVER' &
import http.server, pathlib, socketserver, sys
root = pathlib.Path(sys.argv[1])
class Status(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        assert self.path == '/localapi/v0/status'
        assert self.headers['Host'] == 'local-tailscaled.sock'
        (root / 'queried').touch()
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b'{"BackendState":"Running","Peer":{"peer":{"HostName":"studio","Online":true,"TailscaleIPs":["100.64.99.1"]}}}')
    def log_message(self, *args):
        pass
socketserver.UnixStreamServer(str(root / 'local.sock'), Status).serve_forever()
SERVER
daemon=$!

# Exercise the separate GPUI window directly. A typed answer may use Return,
# but a confirmation always requires an explicit click.
show_prompt() {
    ELSEWHERE_ASKPASS=1 timeout 20s "$app" "$1" > "$root/answer" &
    pid=$!
    win=$(timeout 15s xdotool search --sync --onlyvisible --name '^OpenSSH for Elsewhere$' | head -1)
    xdotool windowfocus "$win"
    sleep 0.5
}
show_prompt "Test input"
xdotool type --delay 35 fixture
xdotool key Return
wait "$pid"
pid=
grep -qx fixture "$root/answer"
show_prompt "Confirm this test connection? (yes/no)"
xdotool key Return
sleep 0.3
kill -0 "$pid"
xdotool key Escape
if wait "$pid"; then exit 1; else result=$?; fi
pid=
[[ $result == 1 && ! -s "$root/answer" ]]
echo "Native input and confirmation cancellation verified through the GUI"

PATH="$root/bin:$PATH" "$app" &
pid=$!
win=$(timeout 15s xdotool search --sync --onlyvisible --name '^Elsewhere$' | head -1)
xdotool windowfocus "$win"
xdotool windowsize "$win" 1240 768
sleep 1
# A plain launch starts on the local folder. Open a destination beside it.
xdotool key ctrl+backslash
sleep .4
# Asking for tailnet devices opts in to reading the device list. The fake peer
# fails deliberately so we can exercise the inline Retry, then connect elsewhere.
xdotool type --delay 25 'demo@stu'
sleep 0.3
[[ ! -e "$root/queried" ]]
xdotool mousemove --window "$win" 719 164 click 1
for _ in {1..50}; do
    [[ -f "$root/queried" ]] && break
    sleep 0.1
done
[[ -f "$root/queried" ]]
sleep 0.4
xdotool key --delay 70 Return
for _ in {1..50}; do
    [[ -s "$root/peer-request" ]] && break
    sleep 0.1
done
[[ -s "$root/peer-request" ]]
sleep 0.5
xdotool mousemove --window "$win" 672 132 click 1
for _ in {1..50}; do
    [[ $(wc -l < "$root/peer-request") -eq 2 ]] && break
    sleep 0.1
done
[[ $(wc -l < "$root/peer-request") -eq 2 ]]
sleep 0.3
echo "Opt-in Tailscale selection and retry verified through the GUI"
# Fill in the SFTP form field by field, entirely by keyboard. Shift+Tab offers the
# protocols; Tab alone crosses the seam.
xdotool key --delay 100 shift+Tab Return
sleep 0.3
xdotool type --delay 25 fixture
xdotool key --delay 80 Tab Tab Tab
xdotool type --delay 25 '~'
xdotool key --delay 70 Return
sleep 1
source "$(dirname "$0")/drag-fixture.sh"
drag_across() {
    drag_file "$1" 86 "$2" 348
    for _ in {1..50}; do
        if [[ -f $3 ]]; then return; fi
        sleep 0.1
    done
    cat "$root/server.log" >&2 || true
    echo "Missing transfer destination $3" >&2
    exit 1
}
drag_across 275 809 "$root/remote/upload.txt"
sleep 0.4
drag_across 809 275 "$HOME/download.txt"
cmp "$HOME/upload.txt" "$root/remote/upload.txt"
cmp "$root/remote/download.txt" "$HOME/download.txt"

# Give software-rendered frames time to register modifiers before the key.
open_location_field() {
    xdotool keydown ctrl
    sleep 0.1
    xdotool key l
    sleep 0.1
    xdotool keyup ctrl
    sleep 0.35
    xdotool key --delay 70 ctrl+a
}

# Each compact history row should open its own destination. Navigate away
# first, then create a folder to verify both the new path and the focused pane.
check_history_row() {
    local pane_x=$1 row_y=$2 folder=$3 expected=$4
    xdotool mousemove --window "$win" "$pane_x" 464 click 1
    sleep 0.3
    open_location_field
    # Keep path completion from falling behind the click on software renderers.
    xdotool type --delay 70 away
    xdotool key --delay 70 Return
    sleep 0.4
    xdotool mousemove --window "$win" 98 "$row_y" click 1 mousemove --window "$win" 173 465
    sleep 0.35
    xdotool keydown ctrl keydown shift
    sleep 0.1
    xdotool key n
    sleep 0.1
    xdotool keyup shift keyup ctrl
    sleep 0.55
    xdotool type --delay 25 "$folder"
    xdotool key --delay 70 Return
    for _ in {1..50}; do
        if [[ -d "$expected/$folder" ]]; then return; fi
        sleep 0.1
    done
    echo "Transfer history did not open $expected" >&2
    exit 1
}
sleep 0.4
mkdir "$root/remote/away" "$HOME/away"
# Transfers live at the foot of the shelf; bring the shelf out first.
xdotool mousemove --window "$win" 24 23 click 1
sleep 0.35
xdotool mousemove --window "$win" 82 717 click 1
sleep 0.35
check_history_row 840 114 "From upload" "$root/remote"
check_history_row 398 86 "From history" "$HOME"
echo "Upload, download and transfer history verified through the GUI"

if [[ ${ELSEWHERE_STRESS:-0} == 1 ]]; then
    # A large offset used to keep the scroll animation running after End.
    (cd "$HOME/From history" && touch photo-{00001..25000}.jpg)
    open_location_field
    # Pass a literal tilde to exercise home expansion inside Elsewhere.
    # shellcheck disable=SC2088
    xdotool type --delay 25 '~/From history'
    xdotool key --delay 70 Return
    sleep 1
    xdotool key End
    sleep 1
    cpu_ticks() { awk '{print $14 + $15}' "/proc/$pid/stat"; }
    start=$(cpu_ticks)
    sleep 2
    ticks=$(($(cpu_ticks) - start))
    if ((ticks > $(getconf CLK_TCK) / 2)); then
        echo "Unexpected idle CPU use after End ($ticks ticks in two seconds)" >&2
        exit 1
    fi
    xdotool key 68 # Physical F2, since xdotool can inject Alt for the keysym.
    sleep 0.35
    xdotool key --delay 70 ctrl+a
    xdotool type --delay 25 last.jpg
    xdotool key --delay 70 Return
    sleep 0.5
    [[ -f "$HOME/From history/last.jpg" && ! -f "$HOME/From history/photo-25000.jpg" ]]
    echo "Reached the last of 25,000 files, idle CPU used $ticks ticks in two seconds"
fi
