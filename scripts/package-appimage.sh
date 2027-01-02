#!/usr/bin/env bash
# Builds a self-contained, portable Linux AppImage:
#   dist/RuneRing-<version>-linux-x86_64.AppImage
#
# Non-technical Linux users can download the single file, mark it executable (or drop it into
# ~/Applications / Gear Lever), double-click to open the Ring immediately, and delete the file
# to uninstall cleanly.
#
# Usage:
#   scripts/package-appimage.sh <executable> <version> <dist>
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ $# -ne 3 ]]; then
  echo "Usage: $0 <executable> <version> <dist>" >&2
  exit 1
fi

executable="$(realpath "$1")"
version="${2#v}"
mkdir -p "$3"
dist="$(realpath "$3")"

if [[ "$(head -c 4 "$executable" | od -An -tx1 | tr -d ' \n')" != "7f454c46" ]]; then
  echo "Expected ELF binary at $executable" >&2
  exit 1
fi

appimagetool="${APPIMAGETOOL:-appimagetool}"
if ! command -v "$appimagetool" >/dev/null 2>&1; then
  echo "Packaging AppImage requires appimagetool on PATH (or set APPIMAGETOOL=/path/to/appimagetool)." >&2
  exit 1
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

appdir="$tmp/RuneRing.AppDir"
mkdir -p "$appdir/usr/bin" \
  "$appdir/usr/share/applications" \
  "$appdir/usr/share/icons/hicolor/512x512/apps" \
  "$appdir/usr/share/icons/hicolor/scalable/apps"

install -m 755 "$executable" "$appdir/usr/bin/runering-app"
cp "$root/assets/icons/runering.png" "$appdir/runering.png"
cp "$root/assets/icons/runering.png" "$appdir/.DirIcon"
cp "$root/assets/icons/runering.png" "$appdir/usr/share/icons/hicolor/512x512/apps/runering.png"
cp "$root/assets/icons/runering.svg" "$appdir/usr/share/icons/hicolor/scalable/apps/runering.svg"

cat > "$appdir/dev.runering.app.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Version=1.0
Name=RuneRing
GenericName=Radial File & Utility Launcher
Comment=GPU-accelerated radial menu and floating file shelf
Exec=runering-app
Icon=runering
Terminal=false
Categories=Utility;FileTools;
Keywords=radial;launcher;files;drop;convert;pdf;media;
StartupNotify=false
X-AppImage-Name=RuneRing
EOF
cp "$appdir/dev.runering.app.desktop" "$appdir/usr/share/applications/dev.runering.app.desktop"

cat > "$appdir/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
export PATH="${HERE}/usr/bin:${PATH}"
exec "${HERE}/usr/bin/runering-app" "$@"
EOF
chmod 755 "$appdir/AppRun"

output="$dist/RuneRing-${version}-linux-x86_64.AppImage"
rm -f "$output"

# APPIMAGE_EXTRACT_AND_RUN=1 allows appimagetool itself to run inside CI containers without FUSE.
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$appimagetool" "$appdir" "$output" >&2
chmod +x "$output"
echo "$output"
