# RuneRing Packaging & Installation

Native installers, packaging scripts, autostart, and desktop integration files for `runering-app` across **Linux (Ubuntu/Debian `.deb`, Fedora/openSUSE `.rpm`, Universal `.AppImage`, Arch `PKGBUILD`)**, **macOS (`.dmg`)**, and **Windows 10/11 (`Setup .exe`)**.

---

## Linux (Ubuntu / Debian / Fedora / Arch / AppImage)

### End-User Installation & Uninstall

- **Ubuntu / Debian (`.deb`):** Double-click `runering-<version>-linux-x64.deb` in Ubuntu App Center, or install from terminal:
  ```bash
  sudo apt install ./runering-*-linux-x64.deb
  ```
  Uninstall: `sudo apt remove runering` (or remove from Ubuntu App Center).
- **Fedora / openSUSE (`.rpm`):**
  ```bash
  sudo dnf install ./runering-*-linux-x64.rpm
  ```
  Uninstall: `sudo dnf remove runering`.
- **Universal AppImage (`.AppImage`):**
  Download `RuneRing-<version>-linux-x86_64.AppImage`, make it executable (`chmod +x RuneRing-*.AppImage`), and double-click (or drop it into `~/Applications` / Gear Lever). Uninstall by deleting the `.AppImage` file.

### Building Linux Packages Locally

```bash
cargo build --release -p runering-app
./scripts/package-linux.sh target/release/runering-app 0.4.0 x64 dist
./scripts/package-appimage.sh target/release/runering-app 0.4.0 dist
./scripts/test-linux-packages.sh 0.4.0 dist
```

### Arch Linux / Omarchy Package

```bash
cd packaging/arch
makepkg -si
```

#### Runtime Dependencies

- **Screenshots & Color Picker:** Works out of the box via the native XDG Desktop Portal (`org.freedesktop.portal.Screenshot`) on Ubuntu GNOME, KDE Plasma, Fedora, and Wayland; also supports `hyprshot`, `hyprpicker`, `slurp`+`grim`, `gnome-screenshot`, `spectacle`, `flameshot`, `kcolorchooser`, `xcolor`, `gpick`, and `zenity`.
- **Optional media/PDF tools:** `ffmpeg`, `poppler-utils` (`pdftoppm`), `qpdf`, `tesseract`.

### Autostart (`systemd --user`)

```bash
systemctl --user daemon-reload
systemctl --user enable --now runering.service
```

### Hyprland Keybind & Native Liquid Glass Blur

```ini
bind = ALT, SPACE, exec, runering-app --summon

# Enable native Hyprland Dual Kawase GPU blur behind RuneRing's glass overlay
layerrule = blur, runering
layerrule = ignorealpha 0.12, runering
```

---

## macOS (Apple Silicon)

### End-User Installation & Uninstall

1. Download `RuneRing-<version>-macos-arm64.dmg` from GitHub Releases.
2. Open the DMG and drag **RuneRing** into the **Applications** folder.
3. Launch **RuneRing** from Applications or Spotlight (no CLI arguments required).
4. **Uninstall:** Drag `/Applications/RuneRing.app` to the Trash.

### Building & Verifying the macOS DMG Locally

```bash
cargo build --release -p runering-app
./scripts/package-macos.sh target/release/runering-app 0.4.0 arm64 dist
./scripts/test-macos-dmg.sh dist/RuneRing-0.4.0-macos-arm64.dmg 0.4.0
```

### Optional Runtime Dependencies (Homebrew)

```bash
brew install ffmpeg poppler
```

Built-in macOS utilities (`screencapture -i` for screenshots and `osascript -e 'choose color'` for the color picker) work automatically with no extra packages.

---

## Windows 10 / 11

### End-User Installation & Uninstall

1. Download and double-click `RuneRing-Setup-<version>-windows-x64.exe` from GitHub Releases (installs per-user to `%LOCALAPPDATA%\Programs\RuneRing` — no administrator prompt needed).
2. The installer creates a **Start Menu** shortcut, adds **Send To → RuneRing** in File Explorer, optionally enables silent system-tray startup (`--daemon`), and opens the Ring immediately.
3. Clicking **RuneRing** in the Start Menu or double-clicking `runering-app.exe` opens the Ring directly with zero CLI arguments and no console window.
4. **Uninstall:** Open **Windows Settings → Apps → Installed Apps → RuneRing → Uninstall**.

### Building & Testing the Windows Installer Locally (Inno Setup 6)

```powershell
cargo build --release -p runering-app
$installer = .\scripts\build-windows-installer.ps1 -Executable target\release\runering-app.exe -Version 0.4.0 -Arch x64 -OutputDir dist
.\scripts\test-windows-installer.ps1 -Installer $installer -Executable target\release\runering-app.exe -Version 0.4.0
```

### Built-In & Optional Runtime Tools

- **Screenshots & Color Picker:** Work out of the box with zero extra downloads (Windows Snipping Tool + built-in DPI-aware WinForms eyedropper & region capture fallback).
- **Media / PDF Actions:** Optionally install `ffmpeg` and `poppler` (e.g. via `winget install Gyan.FFmpeg` / `scoop install poppler`).

