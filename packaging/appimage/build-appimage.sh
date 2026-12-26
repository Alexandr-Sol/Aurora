#!/usr/bin/env bash
# Package the prebuilt x86_64 Linux release archive into an AppImage with
# Gear Lever / AppImageUpdate zsync update metadata.
#
# Usage:
#   build-appimage.sh LINUX_RELEASE_ARCHIVE OUTPUT.AppImage [VERSION]
#
# Environment:
#   APPIMAGETOOL        Path to appimagetool executable (default: appimagetool on PATH)
#   APPIMAGE_UPDATE_INFO Override the embedded update information string
set -euo pipefail

if [[ $# -lt 2 || $# -gt 3 ]]; then
    echo "Usage: $0 LINUX_RELEASE_ARCHIVE OUTPUT.AppImage [VERSION]" >&2
    exit 2
fi

archive=$1
output=$2
version=${3:-}

appimagetool=${APPIMAGETOOL:-appimagetool}
if [[ "$appimagetool" == */* ]]; then
    appimagetool=$(cd -- "$(dirname -- "$appimagetool")" && printf '%s/%s' "$PWD" "$(basename -- "$appimagetool")")
fi
update_info=${APPIMAGE_UPDATE_INFO:-"gh-releases-zsync|oxidized-labs|SteamOxide|latest|SteamOxide-*-x86_64.AppImage.zsync"}
id=io.github.oxidized_labs.SteamOxide

root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

tar -xzf "$archive" -C "$work"
src="$work/SteamOxide-Linux-x86_64"
appdir="$work/SteamOxide.AppDir"

# Keep steamhost, libVkLayer_steamoxide_overlay.so, and steamclient*.dll alongside
# the steamoxide binary so std::env::current_exe().parent() finds them natively.
install -d \
    "$appdir/opt/steamoxide" \
    "$appdir/usr/bin" \
    "$appdir/usr/share/applications" \
    "$appdir/usr/share/icons/hicolor/256x256/apps" \
    "$appdir/usr/share/metainfo" \
    "$appdir/usr/share/licenses/steamoxide" \
    "$appdir/usr/share/doc/steamoxide"

install -m755 "$src/steamoxide" "$src/steamhost" "$src/libVkLayer_steamoxide_overlay.so" "$src/libsteamoxide_gl_overlay.so" "$src/libsteamoxide_htmlsurface.so" "$src/steamoxide-html-helper" "$appdir/opt/steamoxide/"
if [[ -f "$src/libSDL3.so.0" ]]; then
    install -m755 "$src/libSDL3.so.0" "$appdir/opt/steamoxide/libSDL3.so.0"
fi
if [[ -f "$src/SDL3-LICENSE.txt" ]]; then
    install -m644 "$src/SDL3-LICENSE.txt" "$appdir/usr/share/licenses/steamoxide/SDL3-LICENSE.txt"
fi
for dll in steamclient64.dll steamclient32.dll; do
    if [[ -f "$src/$dll" ]]; then
        install -m644 "$src/$dll" "$appdir/opt/steamoxide/$dll"
    fi
done

ln -s ../../opt/steamoxide/steamoxide "$appdir/usr/bin/steamoxide"

install -m644 "$src/LICENSE" "$appdir/usr/share/licenses/steamoxide/LICENSE"
install -m644 "$src/README.md" "$appdir/usr/share/doc/steamoxide/README.md"
install -m644 "$src/icon-256.png" "$appdir/usr/share/icons/hicolor/256x256/apps/$id.png"
cp "$src/icon-256.png" "$appdir/$id.png"
ln -s "$id.png" "$appdir/.DirIcon"

desktop_src="$root/packaging/appimage/$id.desktop"
install -m644 "$desktop_src" "$appdir/usr/share/applications/$id.desktop"
if [[ -n "$version" ]]; then
    printf 'X-AppImage-Version=%s\n' "$version" >> "$appdir/usr/share/applications/$id.desktop"
fi
cp "$appdir/usr/share/applications/$id.desktop" "$appdir/$id.desktop"

install -m644 "$root/packaging/appimage/$id.appdata.xml" \
    "$appdir/usr/share/metainfo/$id.appdata.xml"

# Execute steamoxide directly without altering LD_LIBRARY_PATH so host Steam,
# Proton, Steamworks, and Vulkan overlay integration stay native.
cat > "$appdir/AppRun" <<'EOF'
#!/bin/sh
set -eu
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
exec "$HERE/opt/steamoxide/steamoxide" "$@"
EOF
chmod 755 "$appdir/AppRun"

mkdir -p -- "$(dirname -- "$output")"
out_dir=$(cd -- "$(dirname -- "$output")" && pwd)
out_name=$(basename -- "$output")
out_abs="$out_dir/$out_name"

# Run from out_dir so appimagetool writes the companion .zsync beside the AppImage.
(
    cd "$out_dir"
    ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$appimagetool" \
        -u "$update_info" \
        "$appdir" \
        "$out_abs"
)

if [[ ! -s "$out_abs" ]]; then
    echo "AppImage was not created: $out_abs" >&2
    exit 1
fi
# Under APPIMAGE_EXTRACT_AND_RUN=1, appimagetool 1.9.1 invokes zsyncmake from its
# ephemeral extract directory, so the .zsync file is discarded on exit. Generate
# it beside the AppImage whenever appimagetool did not leave one there.
if [[ ! -s "$out_abs.zsync" ]]; then
    zsyncmake -u "$out_name" -o "$out_abs.zsync" "$out_abs"
fi
if [[ ! -s "$out_abs.zsync" ]]; then
    echo "AppImage zsync metadata was not created: $out_abs.zsync" >&2
    exit 1
fi
