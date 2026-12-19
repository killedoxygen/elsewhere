# Shared by the X11 smoke tests. Sourcing this file leaves the display alone.
ensure_xvfb() {
    if [[ ${1:-} != --in-xvfb ]]; then
        exec xvfb-run -a -s "-screen 0 ${2:-1440x960x24}" bash "$0" --in-xvfb
    fi
}

focus_elsewhere() {
    win=$(timeout 15s xdotool search --sync --onlyvisible --limit 1 --name '^Elsewhere$')
    xdotool windowfocus "$win"
    xdotool windowsize "$win" 1240 768
    sleep "$1"
}

expect_file() {
    for _ in {1..100}; do
        if [[ -s $1 ]] && { [[ -z ${2:-} ]] || cmp -s "$1" "$2"; }; then return; fi
        sleep .1
    done
    echo "Missing or unexpected contents in $1" >&2
    return 1
}

# Wait for the background writer without repeating the gesture.
expect_saved() {
    local file="$XDG_CONFIG_HOME/elsewhere/$1.json"
    for _ in {1..100}; do
        if [[ -s $file ]] && grep -Fq "$2" "$file"; then return; fi
        sleep .1
    done
    echo "Expected $2 in $file" >&2
    return 1
}
