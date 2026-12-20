#!/usr/bin/env bash
# Inspect AccessKit through the Linux accessibility bus used by assistive apps.
set -euo pipefail

if [[ ${1:-} != --private-session ]]; then
    unset AT_SPI_BUS_ADDRESS NO_AT_BRIDGE SESSION_MANAGER
    export GSETTINGS_BACKEND=memory LC_ALL=C.UTF-8
    exec xvfb-run -a -s '-screen 0 1440x960x24' dbus-run-session -- bash "$0" --private-session
fi

source "$(dirname "$0")/x11-fixture.sh"
source "$(dirname "$0")/workspace-fixture.sh"
source "$(dirname "$0")/drag-fixture.sh"
export XDG_RUNTIME_DIR="$root/run" XDG_DATA_HOME="$root/data"
mkdir -m 700 "$XDG_RUNTIME_DIR" "$XDG_DATA_HOME"
gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus \
    --method org.freedesktop.DBus.Properties.Set org.a11y.Status IsEnabled '<true>'
accessible() {
    timeout 10s /usr/bin/python3 - "$win" "$@" <<'PY'
import subprocess
import sys
import time

import gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib

Atspi.init()
window, role, name, *states = sys.argv[1:]
click = role == "click"
position = role in ("position", "menu-position")
if role == "menu-position":
    role = "menu item"
elif click or position:
    role = "button"


def descendants(parent):
    for i in range(parent.get_child_count()):
        child = parent.get_child_at_index(i)
        if child:
            yield child
            yield from descendants(child)


def check_tree():
    desktop = Atspi.get_desktop(0)
    app = next((a for a in (desktop.get_child_at_index(i) for i in range(desktop.get_child_count()))
                if a and a.get_name() == "elsewhere"), None)
    if app:
        for node in descendants(app):
            # AT-SPI names this role "push button" or "button" depending
            # on the desktop version. Its numeric role is stable.
            matches = node.get_role() == Atspi.Role.PUSH_BUTTON if role == "button" else node.get_role_name() == role
            if matches and " ".join((node.get_name() or "").split()) == name:
                actual = node.get_state_set()
                if all(actual.contains(getattr(Atspi.StateType, s)) for s in states):
                    if click or position:
                        bounds = node.get_component_iface().get_extents(Atspi.CoordType.WINDOW)
                        assert bounds.width >= 24 and bounds.height >= 24, (name, bounds)
                        x, y = bounds.x + bounds.width // 2, bounds.y + bounds.height // 2
                        if position:
                            print(x, y)
                            sys.exit(0)
                        subprocess.run(["xdotool", "mousemove", "--window", window,
                                        str(x), str(y), "click", "1"], check=True)
                    return True
    return False


for _ in range(20):
    try:
        if check_tree():
            print(role, name, *states)
            sys.exit(0)
    except GLib.Error as error:
        # A pane can replace a child between enumeration and get_role().
        # Read the new tree on the next poll. Other bus errors are fatal.
        if error.domain != "atspi_error" or not error.message.startswith("Unknown object "):
            raise
    time.sleep(.1)
raise AssertionError(f"Missing accessible {role} {name} with states {states}")
PY
}

focus() {
    accessible "$@" FOCUSED
}

press() {
    accessible click "$1"
    sleep .3
}

# Browse from a clean launch without relying on any keyboard shortcuts.
mkdir -p "$HOME/Documents" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME/applications"
printf 'XDG_DOCUMENTS_DIR="%s/Documents"\n' "$HOME" > "$XDG_CONFIG_HOME/user-dirs.dirs"
# Keep both the default and alternate handlers inside this disposable desktop.
for handler in Sheet Quill; do
    cat > "$XDG_DATA_HOME/applications/$handler.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=$handler Test
Exec=$root/bin/handle $handler %f
MimeType=text/csv;text/plain;
EOF
done
printf '%s\n' '#!/bin/sh' 'printf "%s\n" "$2" > "$root/$1.received"' > "$root/bin/handle"
chmod +x "$root/bin/handle"
cat > "$XDG_CONFIG_HOME/mimeapps.list" <<'EOF'
[Default Applications]
text/csv=Sheet.desktop;
text/plain=Quill.desktop;
[Added Associations]
text/csv=Sheet.desktop;Quill.desktop;
text/plain=Quill.desktop;
EOF
start_workspace
accessible button "Edit path $HOME"
accessible button "Search subfolders"
# New tab follows the last close button. Switching keeps them together.
add=$(accessible position "New tab")
nav=$(accessible position "Folder navigation")
split=$(accessible position "Split view")
view=$(accessible position "View, List")
test "$((${view% *} - ${split% *}))" -eq 28
home=$(accessible position "Close tab, Home")
drives=$(accessible position "Filesystem")
press "New tab"
accessible button "Choose a folder"
test "$(accessible position "Split view")" = "$split"
test "$(accessible position "Close tab, Home")" = "$home"
draft=$(accessible position "Close tab")
two=$(accessible position "New tab")
test "$((${two% *} - ${draft% *}))" -eq 28
key alt+1
accessible button "Edit path $HOME"
test "$(accessible position "Close tab")" = "$draft"
test "$(accessible position "New tab")" = "$two"
test "$(accessible position "Folder navigation")" = "$nav"
key alt+2
press "Documents"
accessible button "Edit path $HOME/Documents"
test "$(accessible position "Close tab, Documents")" = "$draft"
press "Close tab, Home"
test "$(accessible position "New tab")" = "$add"
key ctrl+shift+F10
accessible "menu item" "New folder…"
key n e w Return
xdotool type --delay 40 Example
key Return
accessible "list item" "Example"
test -d "$HOME/Documents/Example"
# Create, undo, redo, and recover the same folder from the system Trash.
key ctrl+z
# The folder disappears before Trash has returned the receipt needed to redo.
key ctrl+shift+F10
accessible "menu item" "Redo New Folder"
test ! -e "$HOME/Documents/Example"
key Escape ctrl+shift+z
accessible "list item" "Example"
test -d "$HOME/Documents/Example"
key Home Delete
accessible button "Undo Move to Trash"
test ! -e "$HOME/Documents/Example"
press "Trash"
accessible "menu item" "Put Back Example"
key Home Return
accessible "list item" "Example"
test -d "$HOME/Documents/Example"
# Changes from an unrelated application appear without pressing Refresh.
echo outside > "$HOME/Documents/Outside.txt"
accessible "list item" "Outside.txt"
mv "$HOME/Documents/Outside.txt" "$HOME/Documents/Renamed.txt"
accessible "list item" "Renamed.txt"
# Search is live. Refining in the sidebar keeps the surrounding places visible.
echo deep > "$HOME/Documents/Example/Notes.txt"
press "Search subfolders"
xdotool type --delay 25 '.TXT'
accessible button "Reveal Renamed.txt"
accessible button "Reveal Notes.txt"
accessible button "Documents" SELECTED
key ctrl+a
xdotool type --delay 25 'no*.txt'
accessible "status bar" "1 match"
accessible button "Reveal Notes.txt" SELECTED
key Return
accessible "list item" "Notes.txt" SELECTED
key alt+Left
accessible button "Edit path $HOME/Documents"
key ctrl+shift+f
xdotool type --delay 15 'missing'
accessible "status bar" "No matches"
press "Close search"
accessible "list item" "Renamed.txt"
# Open once in a different app. The filename survives desktop-entry expansion.
csv="$HOME/Documents/Budget #1 & April.csv"
touch "$csv"
accessible "list item" "${csv##*/}"
key Home Down shift+F10
accessible "menu item" "Open in Sheet Test"
key Home Down
focus "menu item" "Open with…"
key Right
focus "menu item" "Sheet Test"
key Left
focus "menu item" "Open with…"
key Return
accessible "menu item" "Quill Test"
key Home
focus "menu item" "Sheet Test"
key q u i
focus "menu item" "Quill Test"
key Return
printf '%s\n' "$csv" > "$root/expected"
expect_file "$root/Quill.received" "$root/expected"
# Cross the next parent command diagonally, then pause inside the submenu
# long enough to catch a delayed dismissal. Only the app needs a click.
rm "$root/Quill.received"
key shift+F10
read -r x y < <(accessible menu-position "Open with…")
xdotool mousemove --window "$win" "$x" "$y"
read -r app_x app_y < <(accessible menu-position "Quill Test")
xdotool mousemove --window "$win" "$((x + (app_x - x) / 3))" "$((y + 24))"
sleep .1
xdotool mousemove --window "$win" "$app_x" "$app_y"
sleep .4
accessible "menu item" "Open in Sheet Test"
accessible "menu item" "Quill Test"
[[ ! -e "$root/Quill.received" && ! -e "$root/Sheet.received" ]]
xdotool click 1
expect_file "$root/Quill.received" "$root/expected"
key Return
expect_file "$root/Sheet.received" "$root/expected"
rm "$csv"
press "Folder navigation"
accessible "menu item" "Up to Home"
key Home Return
accessible button "Edit path $HOME"
press "Back"
accessible button "Edit path $HOME/Documents"
press "Folder navigation"
accessible "menu item" "Forward to Home"
key u p Return
accessible button "Edit path $HOME"
press "Back"
accessible button "Edit path $HOME/Documents"
press "Folder navigation"
key f o r Return
accessible button "Edit path $HOME"
# In a narrow window the same menu also carries Back. It must retrace
# history to Documents, even though Home's parent is elsewhere.
xdotool windowsize "$win" 440 768
sleep .4
press "Folder navigation"
accessible "menu item" "Back to Documents"
key b a c k Return
accessible button "Edit path $HOME/Documents"
key alt+Right
accessible button "Edit path $HOME"
xdotool windowsize "$win" 1240 768
sleep .4
press "Split view"
press "Documents"
accessible button "Edit path $HOME"
press "Close tab, Documents"
press "Connect to server"
accessible button "Edit path $HOME"
press "Close tab"
press "Close tab, Home"
accessible button "Open Home"
# A deep path keeps the same controls and offers every enclosing folder.
deep="$HOME/Documents/Long-project-directory/Financial-statements/Quarterly-reviews/Source-materials/Original-drafts"
mkdir -p "$deep"
xdotool type --delay 8 "$deep"
key Return
accessible button "Edit path $deep"
test "$(accessible position "New tab")" = "$add"
test "$(accessible position "Close tab, Original-drafts")" = "$home"
test "$(accessible position "Filesystem")" = "$drives"
accessible button "Documents" SELECTED
test "$(accessible position "Folder navigation")" = "$nav"
press "Folder navigation"
accessible "menu item" "Documents"
accessible "menu item" "Up to Source-materials"
key Home Return
press "Edit path ${deep%/*}"
test "$(accessible position "New tab")" = "$add"
test "$(accessible position "Close field")" = "$home"
xdotool type --delay 35 "$HOME/Documents"
key Return
accessible "list item" "Example"
# Pin the first two folders, drag one past the other, then restore the order
# through the pin menu. Locate both rows through the accessibility tree.
key Home
for folder in Example Long-project-directory; do
    key shift+F10
    xdotool type --delay 30 pin
    key Return
    accessible button "$folder"
    key Down
done
read -r x1 y1 < <(accessible position Example)
read -r x2 y2 < <(accessible position Long-project-directory)
drag_file "$x1" "$y1" "$x2" "$y2"
sleep .3
read -r x y < <(accessible position Example)
test "$y" -eq "$y2"
xdotool mousemove --window "$win" "$x" "$y" click 3
accessible "menu item" "Move pin up"
key Home Return
read -r x y < <(accessible position Example)
test "$y" -eq "$y1"
press "Hide sidebar"
expect_saved ui '"shelf":false'
stop_workspace

mkdir -p "$root/studio/Documents"
echo deep > "$remote/assets/Remote-search.csv"
start_workspace "$local_dir" 'studio:~/sites/Atlas'
press "Show sidebar"
accessible button "sites on studio" SELECTED
press "Show folders on archive"
accessible button "Home on archive"
test ! -e "$root/archive.pid"
press "Hide folders on archive"
# Moving a connected tab into the background must leave its shortcuts in place.
key ctrl+shift+t
accessible button "Choose a folder"
accessible button "Documents on studio"
key ctrl+w
press "Hide folders on studio"
accessible button "studio" SELECTED
press "Show folders on studio"
press "Documents on studio"
accessible button "Edit path studio $root/studio/Documents"
accessible button "Edit path $local_dir"
press "Back"
accessible button "sites on studio" SELECTED
key ctrl+shift+f
xdotool type --delay 25 'remote-search'
accessible button "Reveal Remote-search.csv" SELECTED
key Escape
press "Hide sidebar"
accessible "button" "Folder navigation"
accessible "button" "View, List"
accessible "button" "More actions"
accessible "button" "New tab"
# A visible window can still be loading. Wait for both listings so the
# click hits a row and the remote connection's Close tab can't match below.
accessible "list item" "server.txt"
accessible "list item" "Home.txt"
click 270 116
focus "list item" "Home.txt" SELECTED
# Only the untouched placement shortcut accepts its default. Steering
# keeps the preview open past the same deadline, even after undo.
key ctrl+t
accessible "button" "Open new pane"
accessible "button" "Close tab"
key ctrl+w
focus "list item" "Home.txt" SELECTED
key ctrl+t Right BackSpace
sleep 1.6
accessible "button" "Open new pane"
key Escape
key ctrl+t Right Up
accessible "button" "Open new pane"
key F10
accessible "menu item" "Split left"
accessible "menu item" "Undo direction"
key Escape Escape
focus "list item" "Home.txt" SELECTED
read -r add_x add_y < <(accessible position "New tab")
# The add key previews the same destination when dragged. Dropping back
# in the middle keeps the selection. A corner still opens just one pane.
pick_up "$add_x" "$add_y"
drag_to 310 680
accessible "button" "Open new pane"
drag_to 310 370
xdotool mouseup 1
focus "list item" "Home.txt" SELECTED
pick_up "$add_x" "$add_y"
drag_to 570 64
xdotool mouseup 1
accessible "button" "Close tab"
key ctrl+w
focus "list item" "Home.txt" SELECTED
# Settings keeps its position with the shelf open or closed. A file shortcut
# must not reach the selection behind the page.
for sidebar in collapsed expanded; do
    accessible "button" "Settings"
    click 24 745
    accessible "button" "Back to files"
    key Delete
    if [[ $sidebar == collapsed ]]; then
        accessible "button" "Show sidebar"
        click 24 745
    else
        key Escape
    fi
    focus "list item" "Home.txt" SELECTED
    key ctrl+b
    sleep .3
done
# Settings replaces the panes. The page and its inline controls remain
# keyboard accessible at the minimum width without contacting the feed.
xdotool windowsize "$win" 390 435
key ctrl+comma
accessible "button" "Back to files"
key End
focus "button" "Check for updates"
# The changelog has its own search and returns to the previous settings
# selection. This exercises the bundled history with automatic checks off.
key Up
focus "button" "View changelog"
key Return
accessible "button" "Back to settings"
accessible "button" "Search changes"
key ctrl+f
xdotool type --delay 25 "dev.2 aliases"
key Down
focus "button" "View 0.0.1-dev.2 on GitHub"
key Escape End
focus "button" "View 0.0.1-dev on GitHub"
key Escape
focus "button" "View changelog"
key ctrl+f
xdotool type --delay 25 "release notes"
key Down Return
accessible "button" "Back to settings"
click 24 411
focus "button" "View changelog"
key Escape
key Home
focus "radio button" "System" CHECKED
key Right Right Down
focus "check box" "Reduce motion"
key space
focus "check box" "Reduce motion" CHECKED
key ctrl+f
xdotool type --delay 25 bandwidth
key Down
focus "button" "Bandwidth limit"
key Return
xdotool type --delay 25 128
key Return
grep -q '"bandwidth_kib":128' "$XDG_CONFIG_HOME/elsewhere/ui.json"
key Escape
key Escape
xdotool windowsize "$win" 1240 768
sleep .4
for mode in 1 2 3 4; do
    key "ctrl+$mode"
    focus "list item" "Home.txt" SELECTED
done
key ctrl+1
key shift+F10
key Home
focus "menu item" "Open in Quill Test"
key Down
focus "menu item" "Open with…"
key Down
focus "menu item" "Upload to studio Atlas"
key End
focus "menu item" "Move to Trash"
key Escape
focus "list item" "Home.txt" SELECTED
key ctrl+i
key Home
focus "check box" "Owner Read" CHECKED
key Right Right
focus "check box" "Owner Run"
key space
focus "check box" "Owner Run" CHECKED
key Escape
test "$(stat -c %a "$local_dir/Home.txt")" = 644

# A conflict reports its name without moving keyboard focus out of the list.
click 270 144
key ctrl+Return
accessible "status bar" "Conflict in README.md"
accessible "button" "Transfers, 1 transfer pending"
focus "list item" "README.md" SELECTED
key ctrl+shift+j
key k
focus "menu item" "Keep both"
key Escape
grep -qx revised "$remote/README.md"
