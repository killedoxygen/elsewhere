#!/usr/bin/env bash
set -euo pipefail

# Restore Rust artifacts while apt runs. A failed or interrupted install
# must stop the job before the first compile.
case "$1" in
    start)
        dir=$(mktemp -d "$RUNNER_TEMP/deps.XXXXXXXX")
        echo "LINUX_DEPS=$dir" >> "$GITHUB_ENV"
        (
            status=0
            bash "$0" "$2" || status=$?
            echo "$status" > "$dir/status"
        ) </dev/null > "$dir/log" 2>&1 &
        exit 0
        ;;
    wait)
        for _ in {1..300}; do
            [[ -s $LINUX_DEPS/status ]] && break
            sleep 1
        done
        cat "$LINUX_DEPS/log"
        if [[ ! -s $LINUX_DEPS/status ]]; then
            echo "::error::Timed out installing Linux dependencies"
            exit 1
        fi
        exit "$(cat "$LINUX_DEPS/status")"
        ;;
esac

# Both runners link the app and exercise it under Xvfb.
packages=(
    openssh-server openssh-sftp-server xvfb xauth xdotool
    libglib2.0-dev libgl1-mesa-dri libegl1 mesa-vulkan-drivers libvulkan1 libfontconfig1
    libxkbcommon-x11-dev libxkbcommon-dev libxcb1-dev libxcursor1 libxi6 libxrandr2
)
case "$1" in
    checks) packages+=(imagemagick python3-pil dbus at-spi2-core gir1.2-atspi-2.0 gir1.2-gtk-3.0 python3-gi libglib2.0-bin) ;;
    package) packages+=(desktop-file-utils rpm patchelf imagemagick) ;;
    *) exit 1 ;;
esac
sudo apt-get update -qq
sudo apt-get install -y --no-install-recommends "${packages[@]}"
sudo mkdir -p /run/sshd
