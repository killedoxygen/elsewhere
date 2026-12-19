#!/usr/bin/env bash
# The two SFTP servers below run on pipes. Only explicit opens should reach them.
set -euo pipefail

if [[ ${1:-} != --in-xvfb ]]; then
    exec xvfb-run -a -s '-screen 0 1440x960x24' bash "$0" --in-xvfb
fi
source "$(dirname "$0")/workspace-fixture.sh"
mkdir -p "$XDG_CONFIG_HOME/elsewhere"
printf '{"system_ssh":true,"shelf":false}' > "$XDG_CONFIG_HOME/elsewhere/ui.json"
cat > "$HOME/.ssh/config" <<'CONFIG'
Host studio archive
    HostName files.tailabc.ts.net
    User alex
    ProxyCommand false
CONFIG
start_workspace "$local_dir" 'studio:~/sites/Atlas'
expect_file "$root/studio.pid"

# Neither undoing a step nor abandoning the whole placement opens a host.
key ctrl+t Right Up BackSpace Escape
[[ ! -e "$root/archive.pid" ]]
# The shorter alias is shown by default. Disclosure and search preserve routes.
key ctrl+t Down Return
key ctrl+shift+h
key ctrl+i
key ctrl+shift+h
[[ ! -e "$root/archive.pid" ]]
touch "$root/archive.hold"
xdotool type --delay 50 archive
key Return
expect_file "$root/archive.pid"
# Cycle into the local pane. A slow connection completing in the background
# must not take focus, even if the new pane has no selection.
key Tab
rm "$root/archive.hold"
sleep .8
key ctrl+n
xdotool type --delay 40 zzz-local
key Return
for _ in {1..50}; do
    if [[ -f "$local_dir/zzz-local" || -f "$root/archive/zzz-local" ]]; then break; fi
    sleep .1
done
[[ -f "$local_dir/zzz-local" && ! -e "$root/archive/zzz-local" ]]
key ctrl+shift+m
key ctrl+shift+m

# Sending from the left with two possible targets requires a choice.
click 150 108
key ctrl+Return
[[ ! -e "$remote/Home.txt" && ! -e "$root/archive/Home.txt" ]]
key Home Return
expect_file "$remote/Home.txt" "$local_dir/Home.txt"
[[ ! -e "$root/archive/Home.txt" ]]

# Three closes should leave an empty window that can still open a folder.
key ctrl+w
key ctrl+w
key ctrl+w
xdotool type --delay 50 archive
key Return
sleep .8
# One folder plus a direction change still makes only two panes. Tab
# from the new lower pane should return to archive above.
key ctrl+t Left Down
xdotool type --delay 35 studio:~/sites/Atlas
key Return
sleep .8
key ctrl+n
xdotool type --delay 35 tiled
key Return
[[ -f "$remote/tiled" && ! -e "$root/archive/tiled" ]]
key Tab ctrl+n
xdotool type --delay 35 original
key Return
[[ -f "$root/archive/original" ]]
# One close returns the original to the whole window.
key Tab ctrl+w
# Split to the right, rotate into rows, then merge the draft with the
# existing folder. The first tab must still be the original archive.
key ctrl+backslash
for command in rotate balance merge; do
    key F10
    xdotool type --delay 40 "$command"
    key Return
done
key alt+1
key ctrl+n
xdotool type --delay 50 reopened
key Return
for _ in {1..60}; do
    if [[ -f "$root/archive/reopened" ]]; then
        echo 'Verified split, rotate, merge, explicit destinations, grouped aliases and reopening from empty'
        exit 0
    fi
    sleep .1
done
echo 'The empty workspace did not reopen the selected alias' >&2
exit 1
