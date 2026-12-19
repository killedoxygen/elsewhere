#!/usr/bin/env bash
# Drive a native two-host workspace over two local OpenSSH subsystem pipes.
set -euo pipefail

if [[ ${1:-} != --in-xvfb ]]; then
    exec xvfb-run -a -s '-screen 0 1440x960x24' bash "$0" --in-xvfb
fi

source "$(dirname "$0")/workspace-fixture.sh"
trap 'echo "Workspace check failed at line $LINENO: $BASH_COMMAND" >&2' ERR

# The model persists settings and sites on a worker. Wait for the write,
# without repeating the gesture or toggling the setting a second time.
expect_saved() {
    local file="$XDG_CONFIG_HOME/elsewhere/$1.json"
    for _ in {1..100}; do
        if [[ -s $file ]] && grep -Fq "$2" "$file"; then return; fi
        sleep .05
    done
    echo "Expected $2 in $file" >&2
    return 1
}

mkdir -p "$XDG_CONFIG_HOME/elsewhere"
printf '{"dark":true,"shelf":false}' > "$XDG_CONFIG_HOME/elsewhere/ui.json"
start_workspace "$local_dir" 'studio:~/sites/Atlas'

# Remember the pair, review one-way sync, and follow a matching subfolder.
click 270 116
key ctrl+shift+d
key Return
key ctrl+shift+s
sleep 0.6
# Select the upload side explicitly. Opening the remote tab may finish
# after the first mouse click on a slow runner.
key Left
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
key ctrl+shift+j
# Turning the preference on must not send an edit already held for review.
key End Return
expect_saved ui '"auto_upload_edits":true'
sleep .7
grep -qx local "$remote/README.md"
key Home Return
expect_file "$remote/README.md" "$working"
# An atomic save should be picked up without another review.
echo automatic > "$working.next"
mv "$working.next" "$working"
expect_file "$remote/README.md" "$working"

# A competing edit must survive saving the working copy. Resolve the conflict
# through Review without changing the selected file.
sleep 0.5
echo concurrent > "$remote/README.md"
echo mine > "$working"
sleep 2
grep -qx concurrent "$remote/README.md"
key ctrl+shift+j
key k
key Return
expect_file "$remote/README copy.md" "$working"
grep -qx concurrent "$remote/README.md"
key ctrl+comma
xdotool type 'upload'
key Return Escape
expect_saved ui '"auto_upload_edits":false'
echo held > "$working"
sleep 1.8
grep -qx mine "$remote/README copy.md"
key ctrl+shift+j
key u Return
expect_file "$remote/README copy.md" "$working"
# Local file lists have no text representation on X11. Ctrl+V must still work.
sleep 0.4
echo clipboard > "$local_dir/clipboard.txt"
click 270 431
key ctrl+r
sleep 0.5
click 270 116
# Canceling a cut must clear the move intent as well as the dimmed row.
key ctrl+x
key Escape
click 800 431
key ctrl+v
expect_file "$remote/clipboard.txt" "$local_dir/clipboard.txt"
sleep .5
grep -qx clipboard "$local_dir/clipboard.txt"
# Pasting in the same folder duplicates instead of asking to overwrite itself.
click 270 431
key ctrl+v
expect_file "$local_dir/clipboard copy.txt" "$local_dir/clipboard.txt"
# Restore the fixture's original row positions for the permissions test.
rm "$local_dir/clipboard copy.txt"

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
# Disable software Vulkan for this capture as in the layout suite.
# On Ubuntu 22.04 it returns a black X11 drawable.
VK_ICD_FILENAMES=/dev/null start_workspace "$root/Batch" 'studio:~/Batch'
/usr/bin/python3 "$(dirname "$0")/layout.py" "$win" 1 dark 1240 batch-ready
click 270 88
key ctrl+a
key ctrl+Return
sleep 0.6
xdotool windowsize "$win" 650 435
sleep 0.4
# In a tight split, activity is marked on More. The same queue opens here.
click 628 18
xdotool type --delay 25 trans
key Return
/usr/bin/python3 "$(dirname "$0")/layout.py" "$win" 1 dark 650 bulk-review
click 588 88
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
# The folder path may wrap. Navigate the actual grid independently of the sheet height.
key Home Right Right space Down space Down Left Left space Return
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
xdotool type 'sites'
key Return
click 807 410
xdotool type 'studio'
key Return
key ctrl+a
xdotool type 'Workspace'
key Return
expect_saved places '"name":"Workspace"'
click 690 385
expect_saved places '"production":true'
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
xdotool type 'files'
key Return
key ctrl+a
xdotool type '3'
key Return
expect_saved ui '"max_files":3'
echo "Folder completion, host navigation and saved file limits verified"
