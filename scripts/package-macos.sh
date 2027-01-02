#!/usr/bin/env bash
# Assembles RuneRing.app (with generated .icns icon + stamped Info.plist), creates a
# drag-to-Applications DMG for non-technical macOS users, and produces the .zip payload
# for the in-app auto-updater (modeled after anomalyco/hex's macOS release pipeline).
#
# Usage:
#   scripts/package-macos.sh <executable> <version> <arch: arm64|x64> <dist>
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ $# -ne 4 ]]; then
  echo "Usage: $0 <executable> <version> <arm64|x64> <dist>" >&2
  exit 1
fi

executable="$(realpath "$1")"
version="${2#v}"
arch="$3"
mkdir -p "$4"
dist="$(realpath "$4")"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

bundle="$tmp/RuneRing.app"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
cp "$executable" "$bundle/Contents/MacOS/runering-app"
chmod +x "$bundle/Contents/MacOS/runering-app"
cp "$root/packaging/macos/Info.plist" "$bundle/Contents/Info.plist"
cp "$root/assets/icons/runering.png" "$bundle/Contents/Resources/runering.png"

# Stamp version into Info.plist.
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString ${version}" "$bundle/Contents/Info.plist"

# Generate a proper multi-resolution RuneRing.icns from runering.png using macOS sips + iconutil.
iconset="$tmp/RuneRing.iconset"
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" "$root/assets/icons/runering.png" --out "$iconset/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z "$double" "$double" "$root/assets/icons/runering.png" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$bundle/Contents/Resources/RuneRing.icns"

# Ad-hoc sign (or Developer ID if MACOS_SIGN_IDENTITY is provided) and verify.
identity="${MACOS_SIGN_IDENTITY:--}"
codesign --force --deep --sign "$identity" "$bundle"
codesign --verify --deep --strict --verbose=2 "$bundle" >&2

# 1. Auto-updater ZIP archive (root RuneRing.app).
zip_path="$dist/runering-macos-${arch}.zip"
rm -f "$zip_path"
ditto -c -k --sequesterRsrc --keepParent "$bundle" "$zip_path"

# 2. User-facing drag-to-Applications DMG installer.
dmg_staging="$tmp/dmg-staging"
mkdir -p "$dmg_staging"
ditto "$bundle" "$dmg_staging/RuneRing.app"
ln -s /Applications "$dmg_staging/Applications"

dmg_path="$dist/RuneRing-${version}-macos-${arch}.dmg"
rm -f "$dmg_path"
hdiutil create -quiet -fs HFS+ -format UDZO -volname "RuneRing" -srcfolder "$dmg_staging" "$dmg_path"

echo "$dmg_path"
echo "$zip_path"
