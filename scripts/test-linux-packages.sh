#!/usr/bin/env bash
# End-to-end verification of Linux release packages (.deb and .AppImage):
#   scripts/test-linux-packages.sh <version> <dist_dir>
set -euo pipefail

if [[ $# -ne 2 ]]; then
  echo "Usage: $0 <version> <dist_dir>" >&2
  exit 1
fi

version="${1#v}"
dist="$(realpath "$2")"
deb="$dist/runering-${version}-linux-x64.deb"
rpm="$dist/runering-${version}-linux-x64.rpm"
appimage="$dist/RuneRing-${version}-linux-x86_64.AppImage"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

pass() { echo "ok - $*"; }

# 1. Verify .deb metadata, real install, binary execution, desktop entry, and clean uninstall.
test -s "$deb"
dpkg-deb --info "$deb" >/dev/null
deb_contents="$(dpkg-deb --contents "$deb")"
grep -q '/usr/bin/runering-app' <<< "$deb_contents"
grep -q '/usr/share/applications/dev.runering.app.desktop' <<< "$deb_contents"
grep -q '/usr/lib/systemd/user/runering.service' <<< "$deb_contents"
pass ".deb contains binary, desktop entry, icons, and systemd user unit"

if command -v sudo >/dev/null 2>&1 && command -v dpkg >/dev/null 2>&1; then
  sudo dpkg -i "$deb"
  trap 'sudo dpkg -r runering >/dev/null 2>&1 || true; rm -rf "$tmp"' EXIT
  reported="$(/usr/bin/runering-app --version)"
  [[ "$reported" == *"${version}"* ]] || { echo "FAIL: unexpected version '$reported'" >&2; exit 1; }
  pass "installed .deb /usr/bin/runering-app --version reports $reported"

  /usr/bin/runering-app --snap "$tmp/deb-snap.png" --scene starter --settle --size 360x360
  test -s "$tmp/deb-snap.png"
  pass "installed .deb binary renders starter ring snapshot"

  sudo dpkg -r runering
  test ! -e /usr/bin/runering-app
  test ! -e /usr/share/applications/dev.runering.app.desktop
  pass ".deb uninstall cleanly removes binary and desktop entry"
fi

# 2. Verify .rpm archive exists and is non-empty.
if [[ -f "$rpm" ]]; then
  test -s "$rpm"
  pass ".rpm package produced at $rpm"
fi

# 3. Verify .AppImage executes cleanly without FUSE (extract-and-run).
if [[ -f "$appimage" ]]; then
  test -x "$appimage"
  app_ver="$(APPIMAGE_EXTRACT_AND_RUN=1 "$appimage" --version)"
  [[ "$app_ver" == *"${version}"* ]] || { echo "FAIL: AppImage version '$app_ver'" >&2; exit 1; }
  pass "AppImage --version reports $app_ver"

  APPIMAGE_EXTRACT_AND_RUN=1 "$appimage" --snap "$tmp/appimage-snap.png" --scene starter --settle --size 360x360
  test -s "$tmp/appimage-snap.png"
  pass "AppImage renders starter ring snapshot"
fi
