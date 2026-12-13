Name: elsewhere
Version: %{app_version}
Release: 1
Summary: Two-pane SFTP file manager for OpenSSH
License: NOASSERTION
URL: https://github.com/killedoxygen/elsewhere
Requires: openssh-clients, libxkbcommon-x11, libX11, libXcursor, libXi, libXrandr
Requires: libglvnd-glx, libglvnd-egl, wayland-libs, xdg-utils

%description
Browse local and remote folders using your existing OpenSSH configuration.

%install
mkdir -p "%{buildroot}"
cp -a "%{source_root}/usr" "%{buildroot}/"

%files
%{_bindir}/elsewhere
%{_datadir}/applications/elsewhere.desktop
%{_datadir}/icons/hicolor/256x256/apps/elsewhere.png
%license %{_datadir}/licenses/elsewhere/Inter-OFL.txt
