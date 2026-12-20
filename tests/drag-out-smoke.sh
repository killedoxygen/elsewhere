#!/usr/bin/env bash
# A separate GTK process accepts real text/uri-list drops, as an upload
# target would. Exercise both directions across the actual window edge.
set -euo pipefail

source "$(dirname "$0")/x11-fixture.sh"
ensure_xvfb "${1:-}" 1700x960x24
source "$(dirname "$0")/workspace-fixture.sh"
source "$(dirname "$0")/drag-fixture.sh"
export TMPDIR="$root" XDG_DATA_HOME="$root/data"
mkdir -p "$XDG_DATA_HOME"

mkdir -p "$XDG_CONFIG_HOME/elsewhere"
printf '{"system_ssh":true,"shelf":false}' > "$XDG_CONFIG_HOME/elsewhere/ui.json"
echo nested > "$remote/assets/child.txt"
echo special > "$local_dir/Z café #1.txt"
start_workspace "$local_dir" 'studio:~/sites/Atlas'
xdotool windowmove "$win" 10 10

/usr/bin/python3 - "$root" <<'PY' &
from pathlib import Path
import sys
import gi
gi.require_version("Gdk", "3.0")
gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, Gio, Gtk

root = Path(sys.argv[1])
window = Gtk.Window(title="Drop target")
window.move(1320, 100)
window.set_default_size(300, 500)
window.drag_dest_set(Gtk.DestDefaults.ALL, [], Gdk.DragAction.COPY)
window.drag_dest_add_uri_targets()
window.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, [], Gdk.DragAction.COPY)
window.drag_source_add_uri_targets()

incoming = root / "Incoming #1"
incoming.mkdir()
(incoming / "file").write_text("original")
def provide(widget, context, data, info, time):
    data.set_uris([incoming.as_uri()])

def receive(widget, context, x, y, data, info, time):
    paths = [Gio.File.new_for_uri(uri).get_path() for uri in data.get_uris()]
    assert paths and all(Path(path).exists() for path in paths)
    with (root / "received").open("a") as received:
        received.writelines(path + "\n" for path in paths)

window.connect("drag-data-received", receive)
window.connect("drag-data-get", provide)
window.show_all()
Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).set_text("untouched", -1)
Gtk.main()
PY
receiver=$!
finish() {
    if [[ -n ${paused:-} ]]; then kill -CONT "$paused" 2>/dev/null || true; fi
    kill "$receiver" 2>/dev/null || true
    cleanup
}
trap finish EXIT
timeout 10s xdotool search --sync --onlyvisible --name '^Drop target$' >/dev/null
xdotool windowfocus "$win"

# Leaving and returning must still allow just one internal drop.
pick_up 150 116
drag_to 1400 200
drag_to 790 300
xdotool mouseup 1
expect_file "$remote/Home.txt" "$local_dir/Home.txt"
test ! -e "$root/received"

# Cancelling a native drag leaves the entire selection available.
click 150 116
key ctrl+a
cancel_drag 150 116 1400 200
sleep .3
test ! -e "$root/received"
drag_file 150 116 1400 200
expect_file "$root/received"
printf '%s\n' "$local_dir"/{assets,Home.txt,README.md,"Z café #1.txt"} > "$root/expected"
diff -u "$root/expected" "$root/received"

# Cancel before dropping, then release over the receiver while the
# 32 KiB remote file is still downloading. No manual copy or second drag.
rm "$root/received"
cancel_drag 810 116 1400 200
sleep .3
test ! -e "$root/received"
if compgen -G "$root/elsewhere-drag-*" >/dev/null; then exit 1; fi
paused=$(cat "$root/studio.pid")
kill -STOP "$paused"
drag_file 810 116 1400 200
for _ in {1..100}; do
    if compgen -G "$root/elsewhere-drag-*" >/dev/null; then break; fi
    sleep .05
done
compgen -G "$root/elsewhere-drag-*" >/dev/null
test ! -e "$root/received"
# A second drag must not take XdndSelection away from the pending drop.
cancel_drag 150 116 1400 200
test ! -e "$root/received"
kill -CONT "$paused"
paused=
expect_file "$root/received"
download=$(cat "$root/received")
cmp "$download" "$remote/elsewhere.png"
/usr/bin/python3 - <<'PYTHON'
import gi
gi.require_version("Gdk", "3.0")
gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, Gtk
assert Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).wait_for_text() == "untouched"
PYTHON

# A new drag fetches current contents, including a nested folder. The
# earlier drop must stay readable, even after the clipboard changes.
rm "$root/received"
cp "$remote/elsewhere.png" "$root/original"
echo updated > "$remote/elsewhere.png"
click 810 116
key ctrl+a
drag_file 810 116 1400 200
expect_file "$root/received"
mapfile -t files < "$root/received"
test "${#files[@]}" = 5
diff -r "$remote/assets" "${files[0]}"
for file in "${files[@]:1}"; do cmp "$file" "$remote/${file##*/}"; done
click 150 116
key ctrl+c
cmp "$download" "$root/original"

# A modifier change after pickup must take effect even if the pointer
# stays over the same subfolder. Releasing Shift keeps the original.
sleep .5
pick_up 150 116
xdotool keydown Shift_L
drag_to 150 86
xdotool keyup Shift_L mouseup 1
expect_file "$local_dir/assets/Home.txt" "$local_dir/Home.txt"
pick_up 150 144
drag_to 150 86
xdotool keydown Shift_L mouseup 1 keyup Shift_L
expect_file "$local_dir/assets/README.md"
test ! -e "$local_dir/README.md"
sleep .3
key ctrl+z
expect_file "$local_dir/README.md"
key ctrl+shift+z
expect_file "$local_dir/assets/README.md"
# Enter straight from GTK after a keyboard shortcut, without hovering
# another control first. The destination must still accept native drops.
drag_file 1400 200 150 86
expect_file "$local_dir/assets/Incoming #1/file" "$root/Incoming #1/file"
xdotool windowfocus "$win"
sleep .3
key ctrl+z
for _ in {1..50}; do [[ ! -e "$local_dir/assets/Incoming #1" ]] && break; sleep .1; done
test ! -e "$local_dir/assets/Incoming #1"
test -s "$root/Incoming #1/file"
# The path disappears before Undo finishes reading the new Trash receipt.
sleep 1
key ctrl+y
expect_file "$local_dir/assets/Incoming #1/file" "$root/Incoming #1/file"
# Shift across hosts moves the file after the upload is verified.
pick_up 150 144
drag_to 790 300
xdotool keydown Shift_L mouseup 1 keyup Shift_L
expect_file "$remote/Z café #1.txt"
for _ in {1..50}; do
    [[ ! -e "$local_dir/Z café #1.txt" ]] && break
    sleep .1
done
test ! -e "$local_dir/Z café #1.txt"
test "$(cat "$remote/Z café #1.txt")" = special
# Drop on Home, the first place below the search field, without navigating.
key ctrl+b
sleep .4
drag_file 375 116 68 120
expect_file "$HOME/Home.txt" "$local_dir/Home.txt"
key ctrl+q
for _ in {1..60}; do
    if [[ ! -e $download ]]; then break; fi
    sleep .1
done
test ! -e "$download"
test ! -e "${files[0]}"
echo 'Verified native drops, remote downloads, Escape, reentry and Shift to move'
