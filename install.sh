#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REBUILD=0

for arg in "$@"; do
  case "$arg" in
    --rebuild)
      REBUILD=1
      ;;
    -h|--help)
      echo "Usage: ./install.sh [--rebuild]"
      echo "Builds (if needed) and installs RuneRing to ~/.local/bin/runering-app."
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 1
      ;;
  esac
done

BINARY_SRC="${SCRIPT_DIR}/target/release/runering-app"
INSTALL_BIN_DIR="${HOME}/.local/bin"
INSTALL_BIN="${INSTALL_BIN_DIR}/runering-app"

if [[ ! -x "${BINARY_SRC}" || "${REBUILD}" -eq 1 ]]; then
  echo "Building runering-app (release)..."
  cargo build --release -p runering-app --manifest-path "${SCRIPT_DIR}/Cargo.toml"
fi

echo "Installing binary to ${INSTALL_BIN}..."
mkdir -p "${INSTALL_BIN_DIR}"
install -m 755 "${BINARY_SRC}" "${INSTALL_BIN}"

OS_NAME="$(uname -s)"
if [[ "${OS_NAME}" == "Linux" ]]; then
  DESKTOP_SRC="${SCRIPT_DIR}/packaging/linux/dev.runering.app.desktop"
  DESKTOP_DST="${HOME}/.local/share/applications/dev.runering.app.desktop"
  if [[ -f "${DESKTOP_SRC}" ]]; then
    mkdir -p "$(dirname "${DESKTOP_DST}")"
    sed "s|^Exec=.*|Exec=${INSTALL_BIN}|" "${DESKTOP_SRC}" > "${DESKTOP_DST}"
    echo "Installed desktop entry to ${DESKTOP_DST}"
  fi

  ICON_SVG="${SCRIPT_DIR}/assets/icons/runering.svg"
  ICON_PNG="${SCRIPT_DIR}/assets/icons/runering.png"
  if [[ -f "${ICON_SVG}" ]]; then
    mkdir -p "${HOME}/.local/share/icons/hicolor/scalable/apps"
    install -m 644 "${ICON_SVG}" "${HOME}/.local/share/icons/hicolor/scalable/apps/runering.svg"
  fi
  if [[ -f "${ICON_PNG}" ]]; then
    mkdir -p "${HOME}/.local/share/icons/hicolor/512x512/apps"
    install -m 644 "${ICON_PNG}" "${HOME}/.local/share/icons/hicolor/512x512/apps/runering.png"
  fi
  if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "${HOME}/.local/share/icons/hicolor" >/dev/null 2>&1 || true
  fi

  SERVICE_SRC="${SCRIPT_DIR}/packaging/linux/runering.service"
  SERVICE_DST="${HOME}/.config/systemd/user/runering.service"
  if [[ -f "${SERVICE_SRC}" ]]; then
    mkdir -p "$(dirname "${SERVICE_DST}")"
    sed "s|^ExecStart=.*|ExecStart=%h/.local/bin/runering-app --daemon|" "${SERVICE_SRC}" > "${SERVICE_DST}"
    echo "Installed systemd user service to ${SERVICE_DST}"

    if command -v systemctl >/dev/null 2>&1; then
      if systemctl --user daemon-reload && systemctl --user enable --now runering.service; then
        echo "Enabled and started runering.service via systemd --user"
      else
        echo "Note: systemd --user session not active; start later with: systemctl --user enable --now runering.service"
      fi
    fi
  fi
elif [[ "${OS_NAME}" == "Darwin" ]]; then
  echo "Installed on macOS to ${INSTALL_BIN}"
fi

echo ""
echo "RuneRing installed successfully!"
case ":${PATH}:" in
  *":${INSTALL_BIN_DIR}:"*) ;;
  *)
    echo "Add ${INSTALL_BIN_DIR} to your PATH if it is not already:"
    echo "  export PATH=\"\${HOME}/.local/bin:\${PATH}\""
    ;;
esac
echo ""
echo "Hyprland keybind (~/.config/hypr/hyprland.conf):"
echo "  bind = ALT, SPACE, exec, runering-app --summon"
echo ""
echo "Hyprland native Liquid Glass blur (~/.config/hypr/hyprland.conf):"
echo "  # Enable native Hyprland Dual Kawase GPU blur behind RuneRing's glass overlay"
echo "  layerrule = blur, runering"
echo "  layerrule = ignorealpha 0.12, runering"
