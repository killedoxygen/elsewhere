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
export HOME="$root/home" LIBGL_ALWAYS_SOFTWARE=1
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
exec "$ssh" -F "$HOME/.ssh/config" "\$@"
WRAPPER
chmod +x "$root/bin/ssh"
PATH="$root/bin:$PATH" "$app" &
pid=$!
win=$(timeout 15s xdotool search --sync --onlyvisible --name '^Elsewhere$' | head -1)
xdotool windowfocus "$win"
xdotool windowsize "$win" 1240 768
sleep 0.6
xdotool key --delay 50 ctrl+k
sleep 0.3
xdotool type fixture
xdotool key Return
sleep 1
select_and_send() {
    xdotool mousemove --window "$win" "$1" 86 click 1
    sleep 0.2
    # Exercise the far edge of the divider to catch focus switching.
    xdotool mousemove --window "$win" "$2" 22 click 1
    for attempt in {1..50}; do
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

# Each compact history row should open its own destination. Navigate away
# first, then create a folder to verify both the new path and the focused pane.
check_history_row() {
    local pane_x=$1 away=$2 row_y=$3 folder=$4 expected=$5
    xdotool mousemove --window "$win" "$pane_x" 464 click 1
    xdotool key --delay 50 ctrl+l
    sleep 0.25
    xdotool key ctrl+a
    xdotool type "$away"
    xdotool key Return
    sleep 0.4
    xdotool mousemove --window "$win" 98 "$row_y" click 1
    sleep 0.4
    xdotool key --delay 50 ctrl+shift+n
    sleep 0.25
    xdotool type "$folder"
    xdotool key Return
    for attempt in {1..50}; do
        if [[ -d "$expected/$folder" ]]; then return; fi
        sleep 0.1
    done
    echo "Transfer history did not open $expected" >&2
    exit 1
}
sleep 0.4
mkdir "$root/remote/away"
xdotool mousemove --window "$win" 139 22 click 1
sleep 0.25
check_history_row 840 "$root/remote/away" 114 "From upload" "$root/remote"
check_history_row 398 "$root/remote" 86 "From history" "$HOME"
echo "Upload, download and transfer history verified through the GUI"

if [[ ${ELSEWHERE_STRESS:-0} == 1 ]]; then
    # A large offset used to keep the scroll animation running after End.
    (cd "$HOME/From history" && touch photo-{00001..25000}.jpg)
    xdotool key --delay 50 ctrl+l
    sleep 0.25
    xdotool key ctrl+a
    xdotool type '~/From history'
    xdotool key Return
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
    sleep 0.25
    xdotool key ctrl+a
    xdotool type last.jpg
    xdotool key Return
    sleep 0.5
    [[ -f "$HOME/From history/last.jpg" && ! -f "$HOME/From history/photo-25000.jpg" ]]
    echo "Reached the last of 25,000 files, idle CPU used $ticks ticks in two seconds"
fi
