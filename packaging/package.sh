#!/usr/bin/env bash
# With an explicit Rust target, package the result of cargo build --target ... --release.
set -euo pipefail

target=${1:-$(rustc -vV | sed -n 's/^host: //p')}
bin=target/${1:+$1/}release
id=$(cargo pkgid --locked)
version=${id##*[@#]}
output="$PWD/target/packages"
mkdir -p "$output"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT

case "$target" in
  x86_64-*) arch=x86_64 ;;
  aarch64-*) arch=arm64 ;;
  *) echo "Unsupported target $target" >&2; exit 1 ;;
esac
case "$target" in
  *-unknown-linux-gnu)
    base="$output/elsewhere-$version-linux-$arch"
    # Both rpm and dpkg sort 0.0.1~dev before 0.0.1.
    package_version=${version/-/\~}
    root="$stage/root"
    install -Dm755 "$bin/elsewhere" "$root/usr/bin/elsewhere"
    install -Dm644 packaging/elsewhere.desktop "$root/usr/share/applications/elsewhere.desktop"
    install -Dm644 assets/elsewhere.png "$root/usr/share/icons/hicolor/256x256/apps/elsewhere.png"
    install -Dm644 crates/kit/assets/Inter-OFL.txt "$root/usr/share/licenses/elsewhere/Inter-OFL.txt"
    desktop-file-validate "$root/usr/share/applications/elsewhere.desktop"
    mkdir "$root/DEBIAN"
    glibc=$(readelf --version-info "$root/usr/bin/elsewhere" | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -1)
    cat > "$root/DEBIAN/control" <<CONTROL
Package: elsewhere
Version: $package_version
Architecture: $(dpkg --print-architecture)
Maintainer: killedoxygen <96652538+killedoxygen@users.noreply.github.com>
Section: net
Priority: optional
Suggests: openssh-client
Recommends: fuse3
Depends: libc6 (>= ${glibc#GLIBC_}), libgcc-s1, libglib2.0-0t64 | libglib2.0-0, libfontconfig1, libvulkan1, libegl1, libgl1, libxkbcommon-x11-0, libx11-6, libxcursor1, libxi6, libxrandr2, libwayland-client0, xdg-utils
Description: Two-pane file manager with built-in SFTP
CONTROL
    # AppImage patches its executable and bundles libraries. Keep the other
    # three formats on the same immutable tree while the compressors run.
    mkdir "$stage/appdir"
    cp -a --reflink=auto "$root/usr" "$stage/appdir/"
    bash packaging/appimage.sh "$stage/appdir" "$base.AppImage" &
    image=$!
    tar -C "$root/usr" --owner=0 --group=0 -czf "$base.tar.gz" bin share &
    archive=$!
    rpmbuild -bb --quiet --define "_topdir $stage/rpm" --define "source_root $root" \
      --define "_binary_payload w7.zstdio" --define "app_version $package_version" \
      packaging/elsewhere.spec &
    rpm=$!
    dpkg-deb --root-owner-group -Zxz -z3 --build "$root" "$base.deb" &
    deb=$!
    status=0
    for pid in "$image" "$archive" "$rpm" "$deb"; do
      wait "$pid" || status=1
    done
    if (( status )); then exit 1; fi
    cp "$stage"/rpm/RPMS/*/elsewhere-*.rpm "$base.rpm"
    ;;
  aarch64-apple-darwin)
    bundle="$stage/Elsewhere.app/Contents"
    mkdir -p "$bundle"/{MacOS,Resources} "$stage/elsewhere.iconset"
    lipo "$bin/elsewhere" -verify_arch arm64
    cp "$bin/elsewhere" "$bundle/MacOS/"
    cp packaging/Info.plist "$bundle/"
    # Bundle version fields are numeric, even for prerelease archives.
    marketing_version=${version%%-*}
    plutil -insert CFBundleShortVersionString -string "$marketing_version" "$bundle/Info.plist"
    plutil -insert CFBundleVersion -string "${GITHUB_RUN_NUMBER:-$marketing_version}" "$bundle/Info.plist"
    cp crates/kit/assets/Inter-OFL.txt "$bundle/Resources/"
    for n in 16 32 128 256 512; do
      sips -z "$n" "$n" assets/elsewhere@4x.png --out "$stage/elsewhere.iconset/icon_${n}x${n}.png" >/dev/null
      sips -z "$((2*n))" "$((2*n))" assets/elsewhere@4x.png --out "$stage/elsewhere.iconset/icon_${n}x${n}@2x.png" >/dev/null
    done
    iconutil -c icns "$stage/elsewhere.iconset" -o "$bundle/Resources/elsewhere.icns"
    codesign --force --sign - "$stage/Elsewhere.app"
    codesign --verify --strict "$stage/Elsewhere.app"
    # Finder installs from the disk image. The in-app updater, including
    # previous releases, needs the exact same bundle in a ZIP.
    base="$output/elsewhere-$version-macos-$arch"
    ditto -c -k --keepParent "$stage/Elsewhere.app" "$base.zip"
    python3 -m venv "$stage/tools"
    "$stage/tools/bin/python" -m pip install --disable-pip-version-check --only-binary=:all: \
      --require-hashes -r packaging/macos/requirements.txt
    cp packaging/macos/install@2x.png "$stage/"
    # Keep the extra 4 pt of artwork that covers Finder's horizontal inset.
    sips --resampleWidth 564 "$stage/install@2x.png" --out "$stage/install.png" >/dev/null
    "$stage/tools/bin/python" -m dmgbuild -s packaging/macos/dmg.py -D "stage=$stage" \
      "Install Elsewhere" "$base.dmg"
    ;;
  *-pc-windows-*)
    cp "$bin/elsewhere.exe" crates/kit/assets/Inter-OFL.txt "$stage/"
    (cd "$stage" && 7z a -tzip -mx=5 elsewhere.zip elsewhere.exe Inter-OFL.txt && 7z t elsewhere.zip)
    mv "$stage/elsewhere.zip" "$output/elsewhere-$version-windows-$arch.zip"
    ;;
  *) echo "Unsupported target $target" >&2; exit 1 ;;
esac
