#!/usr/bin/env bash
set -euo pipefail

# Both runners link the app and exercise it under Xvfb.
packages=(
    openssh-server openssh-sftp-server xvfb xauth xdotool
    libgl1-mesa-dri libegl1 mesa-vulkan-drivers libvulkan1 libfontconfig1
    libxkbcommon-x11-dev libxkbcommon-dev libxcb1-dev libxcursor1 libxi6 libxrandr2
)
case "$1" in
    checks) packages+=(imagemagick python3-pil dbus at-spi2-core gir1.2-atspi-2.0 python3-gi libglib2.0-bin) ;;
    package) packages+=(desktop-file-utils rpm patchelf imagemagick) ;;
    *) exit 1 ;;
esac
sudo apt-get update -qq
sudo apt-get install -y --no-install-recommends "${packages[@]}"
sudo mkdir -p /run/sshd
