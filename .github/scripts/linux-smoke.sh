#!/usr/bin/env bash
# Each suite starts its own Xvfb server and creates its own home and fixtures.
set -euo pipefail

export LP_NUM_THREADS=2

run() {
    local start=$SECONDS
    echo "Starting $*"
    tests/"$1"-smoke.sh "${@:2}" || { echo "::error::$* smoke test failed"; return 1; }
    echo "Passed $* in $((SECONDS - start))s"
}

# Jammy's software Vulkan driver returns black frames on both architectures.
pids=()
for scale in 1 1.5; do
    VK_ICD_FILENAMES=/dev/null PATH="/usr/bin:$PATH" \
        ELSEWHERE_FAILED_FRAMES="$RUNNER_TEMP/layout-failures/$scale" run layout "$scale" &
    pids+=("$!")
done
run workspace &
pids+=("$!")
(run desktop && run tiling && run shortcuts) &
pids+=("$!")
(run accessibility && run builtin && run drag-out) &
pids+=("$!")

status=0
for pid in "${pids[@]}"; do
    wait "$pid" || status=1
done
exit "$status"
