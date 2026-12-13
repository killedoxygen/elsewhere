#!/usr/bin/env bash
# Linux UI round trip. OpenSSH's inetd mode connects over pipes only.
set -euo pipefail

if [[ ${1:-} != --in-xvfb ]]; then
    exec xvfb-run -a -s '-screen 0 1440x960x24' bash "$0" --in-xvfb
fi

app=${ELSEWHERE_BIN:-target/debug/elsewhere}
sshd=$(command -v sshd)
ssh=$(command -v ssh)
root=$(mktemp -d "$HOME/.elsewhere-smoke.XXXXXXXX")
cleanup() {
    if [[ -n ${pid:-} ]]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    fi
    rm -rf "$root"
}
trap cleanup EXIT
export HOME="$root/home" XDG_CONFIG_HOME="$root/config" LIBGL_ALWAYS_SOFTWARE=1
unset WAYLAND_DISPLAY SSH_AUTH_SOCK SSH_ASKPASS
mkdir -p "$HOME/.ssh" "$root/remote" "$root/bin"
printf 'from local\n' > "$HOME/upload.txt"
printf 'from server\n' > "$root/remote/download.txt"
ssh-keygen -q -t ed25519 -N '' -f "$root/host"
ssh-keygen -q -t ed25519 -N '' -f "$root/client"
echo "fixture.invalid $(cat "$root/host.pub")" > "$root/known_hosts"
cat > "$root/sshd_config" <<CONFIG
HostKey "$root/host"
AuthorizedKeysFile "$root/client.pub"
PasswordAuthentication no
KbdInteractiveAuthentication no
UsePAM no
AllowUsers $(id -un)
Subsystem sftp internal-sftp -d "$root/remote"
CONFIG
cat > "$HOME/.ssh/config" <<CONFIG
Host fixture
  HostName fixture.invalid
  ProxyCommand "$sshd" -i -f "$root/sshd_config" -E "$root/server.log"
  IdentityFile "$root/client"
  IdentitiesOnly yes
  BatchMode yes
  StrictHostKeyChecking yes
  UserKnownHostsFile "$root/known_hosts"
CONFIG
# OpenSSH gets the home directory from the OS user database, not HOME.
cat > "$root/bin/ssh" <<WRAPPER
#!/bin/sh
case "\$*" in
    *"demo@100.64.99.1 sftp")
        echo attempt >> "$root/peer-request"
        echo "Fixture offline" >&2
        exit 1 ;;
    *"fixture sftp") exec "$ssh" -F "$HOME/.ssh/config" "\$@" ;;
    *) exit 1 ;;
esac
WRAPPER
cat > "$root/bin/tailscale" <<'WRAPPER'
#!/bin/sh
[ "$*" = "status --json" ] || exit 1
touch "$HOME/../queried"
echo '{"BackendState":"Running","Peer":{"peer":{"HostName":"studio","Online":true,"TailscaleIPs":["100.64.99.1"]}}}'
WRAPPER
chmod +x "$root/bin/ssh" "$root/bin/tailscale"
PATH="$root/bin:$PATH" "$app" &
pid=$!
win=$(timeout 15s xdotool search --sync --onlyvisible --name '^Elsewhere$' | head -1)
xdotool windowfocus "$win"
xdotool windowsize "$win" 1240 768
sleep 1
# Selecting Tailscale opts in to reading the device list. The fake peer
# fails deliberately so we can exercise the inline Retry and switch back.
[[ ! -e "$root/queried" ]]
xdotool mousemove --window "$win" 834 22 click 1
for _ in {1..50}; do
    [[ -f "$root/queried" ]] && break
    sleep 0.1
done
[[ -f "$root/queried" ]]
sleep 0.3
xdotool type --delay 25 'demo@stu'
xdotool key --delay 70 Down Return
for _ in {1..50}; do
    [[ -s "$root/peer-request" ]] && break
    sleep 0.1
done
[[ -s "$root/peer-request" ]]
sleep 0.5
xdotool mousemove --window "$win" 1174 86 click 1
for _ in {1..50}; do
    [[ $(wc -l < "$root/peer-request") -eq 2 ]] && break
    sleep 0.1
done
[[ $(wc -l < "$root/peer-request") -eq 2 ]]
sleep 0.3
xdotool mousemove --window "$win" 770 22 click 1
sleep 0.2
echo "Opt-in Tailscale selection and retry verified through the GUI"
xdotool key --delay 70 ctrl+k
sleep 0.3
xdotool type --delay 25 fixture
xdotool key --delay 70 Return
sleep 1
select_and_send() {
    xdotool mousemove --window "$win" "$1" 86 click 1
    sleep 0.2
    # Exercise the far edge of the divider to catch focus switching.
    xdotool mousemove --window "$win" "$2" 22 click 1
    for _ in {1..50}; do
        if [[ -f $3 ]]; then return; fi
        sleep 0.1
    done
    cat "$root/server.log" >&2 || true
    echo "Missing transfer destination $3" >&2
    exit 1
}
select_and_send 275 730 "$root/remote/upload.txt"
sleep 0.4
select_and_send 809 706 "$HOME/download.txt"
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
    local pane_x=$1 away=$2 row_y=$3 folder=$4 expected=$5
    xdotool mousemove --window "$win" "$pane_x" 464 click 1
    sleep 0.3
    open_location_field
    xdotool type --delay 25 "$away"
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
mkdir "$root/remote/away"
xdotool mousemove --window "$win" 139 22 click 1
sleep 0.35
check_history_row 840 "$root/remote/away" 114 "From upload" "$root/remote"
check_history_row 398 "$root/remote" 86 "From history" "$HOME"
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
    xdotool key F2
    sleep 0.35
    xdotool key --delay 70 ctrl+a
    xdotool type --delay 25 last.jpg
    xdotool key --delay 70 Return
    sleep 0.5
    [[ -f "$HOME/From history/last.jpg" && ! -f "$HOME/From history/photo-25000.jpg" ]]
    echo "Reached the last of 25,000 files, idle CPU used $ticks ticks in two seconds"
fi
