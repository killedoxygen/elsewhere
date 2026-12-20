Name: elsewhere
Version: %{app_version}
Release: 1
Summary: Two-pane file manager with built-in SFTP
License: NOASSERTION
URL: https://github.com/killedoxygen/elsewhere
Suggests: openssh-clients
Recommends: fuse3
Requires: libxkbcommon-x11, libX11, libXcursor, libXi, libXrandr
Requires: glib2, fontconfig, vulkan-loader, libglvnd-glx, libglvnd-egl, wayland-libs, xdg-utils

%description
Browse local and remote folders using built-in SSH or your OpenSSH configuration.

%install
mkdir -p "%{buildroot}"
cp -a "%{source_root}/usr" "%{buildroot}/"

%files
%{_bindir}/elsewhere
%{_datadir}/applications/elsewhere.desktop
%{_datadir}/icons/hicolor/256x256/apps/elsewhere.png
%license %{_datadir}/licenses/elsewhere/Inter-OFL.txt
