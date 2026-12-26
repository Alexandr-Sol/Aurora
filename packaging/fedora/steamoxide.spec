# Package the Ubuntu 22.04 build without stripping or modifying its binaries.
%global __os_install_post %{nil}
%global _build_id_links none
%global debug_package %{nil}

Name:           steamoxide
Version:        %{steamoxide_version}
Release:        1
Summary:        Unofficial Steam client written in Rust
License:        MIT
URL:            https://github.com/oxidized-labs/SteamOxide
Source0:        SteamOxide-Linux-x86_64.tar.gz
ExclusiveArch:  x86_64
Requires:       libglvnd-glx, libxkbcommon, libxkbcommon-x11
Requires:       libX11, libXcursor, libXi, libXrandr, libwayland-client
Recommends:     (ffmpeg-free or ffmpeg)
Recommends:     pulseaudio-libs

%description
SteamOxide is a native Steam client with store, library, downloads, friends
and chat, and game launching with Steam features.

%prep
%setup -q -n SteamOxide-Linux-x86_64

%install
install -d "%{buildroot}/opt/steamoxide" "%{buildroot}%{_bindir}"
install -pm755 steamoxide steamhost libVkLayer_steamoxide_overlay.so libsteamoxide_gl_overlay.so libsteamoxide_htmlsurface.so steamoxide-html-helper "%{buildroot}/opt/steamoxide/"
if [ -f libSDL3.so.0 ]; then
    install -pm755 libSDL3.so.0 "%{buildroot}/opt/steamoxide/"
fi
for dll in steamclient64.dll steamclient32.dll; do
    if [ -f "$dll" ]; then
        install -pm644 "$dll" "%{buildroot}/opt/steamoxide/"
    fi
done
ln -s ../../opt/steamoxide/steamoxide "%{buildroot}%{_bindir}/steamoxide"
install -Dm644 icon-256.png "%{buildroot}%{_datadir}/icons/hicolor/256x256/apps/steamoxide.png"
install -Dm644 /dev/stdin "%{buildroot}%{_datadir}/applications/steamoxide.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=SteamOxide
GenericName=Steam client
Comment=Unofficial Steam client written in Rust
Exec=steamoxide
Icon=steamoxide
Terminal=false
Categories=Game;
StartupWMClass=SteamOxide
DESKTOP

%files
%license LICENSE
%doc README.md
/opt/steamoxide/
%{_bindir}/steamoxide
%{_datadir}/applications/steamoxide.desktop
%{_datadir}/icons/hicolor/256x256/apps/steamoxide.png
