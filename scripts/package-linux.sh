#!/usr/bin/env bash
# Wraps a Linux release executable in .deb and .rpm packages using nfpm
# (modeled after anomalyco/hex's scripts/package-linux.sh):
#
#   scripts/package-linux.sh <executable> <version> <x64|arm64> <dist>
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
if [[ $# -ne 4 ]]; then
  echo "Usage: $0 <executable> <version> <x64|arm64> <dist>" >&2
  exit 1
fi

executable="$(realpath "$1")"
version="$2"
label="$3"
mkdir -p "$4"
dist="$(realpath "$4")"
nfpm="${NFPM:-nfpm}"

if ! command -v "$nfpm" >/dev/null 2>&1; then
  echo "Packaging .deb/.rpm requires nfpm on PATH (or set NFPM=/path/to/nfpm)." >&2
  exit 1
fi

case "$label" in
  x64) arch="amd64" ;;
  arm64) arch="arm64" ;;
  *)
    echo "Architecture must be x64 or arm64, got: $label" >&2
    exit 1
    ;;
esac

# Verify ELF magic bytes.
if [[ "$(head -c 4 "$executable" | od -An -tx1 | tr -d ' \n')" != "7f454c46" ]]; then
  echo "Expected ELF binary at $executable" >&2
  exit 1
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

install -m 755 "$executable" "$tmp/runering-app"
sed 's|^Exec=.*|Exec=/usr/bin/runering-app|' \
  "$root/packaging/linux/dev.runering.app.desktop" > "$tmp/dev.runering.app.desktop"
cp "$root/packaging/linux/runering.service" "$tmp/runering.service"
cp "$root/packaging/linux/refresh-desktop.sh" "$tmp/refresh-desktop.sh"
chmod +x "$tmp/refresh-desktop.sh"
cp "$root/assets/icons/runering.png" "$tmp/runering.png"
cp "$root/assets/icons/runering.svg" "$tmp/runering.svg"

# Debian and RPM disallow hyphens in upstream versions; map prereleases to tilde.
pkg_version="$(printf '%s' "$version" | sed -e 's/^v//' -e 's/-/~/' -e 's/-/./g')"

for fmt in deb rpm; do
  target="$dist/runering-${version}-linux-${label}.${fmt}"
  (
    cd "$tmp"
    RUNERING_PACKAGE_ARCH="$arch" RUNERING_PACKAGE_VERSION="$pkg_version" \
      "$nfpm" package --config "$root/packaging/linux/nfpm.yaml" \
      --packager "$fmt" --target "$target" >&2
  )
  echo "$target"
done
