#!/usr/bin/env bash
# End-to-end verification of the macOS DMG installer:
# mounts the DMG, validates RuneRing.app, /Applications symlink, Info.plist version,
# codesign signature, and runs a headless snapshot from inside the mounted bundle.
#
# Usage:
#   scripts/test-macos-dmg.sh <dmg_path> <version>
set -euo pipefail

if [[ $# -ne 2 ]]; then
  echo "Usage: $0 <dmg_path> <version>" >&2
  exit 1
fi

dmg="$(realpath "$1")"
version="${2#v}"
tmp="$(mktemp -d)"
mount_point="$tmp/mnt"
mkdir -p "$mount_point"

cleanup() {
  hdiutil detach -quiet "$mount_point" 2>/dev/null || true
  rm -rf "$tmp"
}
trap cleanup EXIT

pass() { echo "ok - $*"; }

hdiutil attach -nobrowse -readonly -mountpoint "$mount_point" "$dmg" >/dev/null
pass "mounted DMG at $mount_point"

app="$mount_point/RuneRing.app"
test -d "$app"
test -L "$mount_point/Applications"
[[ "$(readlink "$mount_point/Applications")" == "/Applications" ]]
pass "DMG contains RuneRing.app and /Applications drag-and-drop symlink"

test -f "$app/Contents/Resources/RuneRing.icns"
plist_ver="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$app/Contents/Info.plist")"
[[ "$plist_ver" == "$version" ]] || { echo "FAIL: Info.plist version '$plist_ver' != '$version'" >&2; exit 1; }
pass "Info.plist version is $plist_ver and RuneRing.icns is bundled"

codesign --verify --deep --strict "$app"
pass "RuneRing.app passes codesign --verify --deep --strict"

reported="$("$app/Contents/MacOS/runering-app" --version)"
[[ "$reported" == *"${version}"* ]] || { echo "FAIL: binary version '$reported'" >&2; exit 1; }
pass "mounted bundle binary --version reports $reported"

"$app/Contents/MacOS/runering-app" --snap "$tmp/mac-snap.png" --scene starter --settle --size 360x360
test -s "$tmp/mac-snap.png"
pass "mounted RuneRing.app renders starter ring snapshot"
