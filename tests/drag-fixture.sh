# A real drag starts inside the row, before crossing the divider. No click
# or keyboard focus change is needed to choose the source pane.
pick_up() {
    xdotool mousemove --window "$win" "$1" "$2" mousedown 1
    sleep .15
    xdotool mousemove_relative -- 12 0
    sleep .15
}

drag_to() {
    xdotool mousemove --window "$win" "$1" "$2"
    sleep .2
}

drag_file() {
    pick_up "$1" "$2"
    drag_to "$3" "$4"
    xdotool mouseup 1
}

cancel_drag() {
    pick_up "$1" "$2"
    drag_to "$3" "$4"
    key Escape
    xdotool mouseup 1
}
