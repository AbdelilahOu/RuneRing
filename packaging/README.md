# RuneRing Packaging & Installation

Build, install, autostart, and desktop integration files for `runering-app` across **Linux (Arch/Omarchy/Wayland)**, **macOS (Apple Silicon / Intel)**, and **Windows 10/11**.

---

## Linux (Arch / Omarchy / Wayland)

### Build from Source

```bash
cargo build --release -p runering-app
```

Install the binary, desktop entry, and user service locally:

```bash
sudo install -Dm755 target/release/runering-app /usr/bin/runering-app
sudo install -Dm644 packaging/linux/dev.runering.app.desktop /usr/share/applications/dev.runering.app.desktop
sudo install -Dm644 packaging/linux/runering.service /usr/lib/systemd/user/runering.service
```

### Arch Linux / Omarchy Package

Build and install from the repository checkout using the provided `PKGBUILD`:

```bash
cd packaging/arch
makepkg -si
```

#### Optional Runtime Dependencies

- `ffmpeg` — video & audio transcoding actions
- `poppler` (`pdftoppm`) — PDF page rasterization
- `hyprpicker` / `kcolorchooser` — Wayland / X11 screen color picker
- `hyprshot`, `grim` + `slurp`, `gnome-screenshot`, or `spectacle` — interactive region screenshot capture

### Autostart (`systemd --user`)

Enable and start the background RuneRing daemon with your graphical session:

```bash
systemctl --user daemon-reload
systemctl --user enable --now runering.service
```

Check status or logs:

```bash
systemctl --user status runering.service
journalctl --user -u runering.service -f
```

### Hyprland Keybind & Native Liquid Glass Blur

Add a summon binding to `~/.config/hypr/bindings.conf` (Omarchy) or `~/.config/hypr/hyprland.conf`:

```ini
bind = ALT, SPACE, exec, runering-app --summon
```

Enable native Hyprland Dual Kawase GPU blur behind RuneRing's `"runering"` layer-shell overlay (used by `Clear` and `Frosted` materials):

```ini
# Enable native Hyprland Dual Kawase GPU blur behind RuneRing's glass overlay
layerrule = blur, runering
layerrule = ignorealpha 0.12, runering
```

### File Manager Custom Actions

Pass selected files directly to RuneRing so the matching file ring opens under your pointer:

- **Dolphin (KDE):** Create `~/.local/share/kio/servicemenus/runering.desktop` with `Exec=runering-app --summon %F`.
- **Thunar (XFCE):** *Edit → Configure custom actions → Add* with command `runering-app --summon %F` (enable for all file types and directories).
- **Nautilus (GNOME):** Create an executable script at `~/.local/share/nautilus/scripts/Open in RuneRing` that runs:
  ```bash
  #!/usr/bin/env bash
  exec runering-app --summon "$@"
  ```
  (or invoke `runering-app --summon %F` from a Nautilus custom action extension).

---

## macOS (Apple Silicon / Intel)

### Build from Source

```bash
cargo build --release -p runering-app
```

For a universal binary on macOS, build both `aarch64-apple-darwin` and `x86_64-apple-darwin` targets and combine them with `lipo`.

### Assemble `RuneRing.app` Bundle

Create a macOS `.app` bundle using `packaging/macos/Info.plist` (`LSUIElement = true` so RuneRing runs as a menu-bar/overlay utility without a Dock icon):

```bash
mkdir -p RuneRing.app/Contents/MacOS
cp target/release/runering-app RuneRing.app/Contents/MacOS/runering-app
cp packaging/macos/Info.plist RuneRing.app/Contents/Info.plist
chmod +x RuneRing.app/Contents/MacOS/runering-app
codesign --force --deep --sign - RuneRing.app
mv RuneRing.app /Applications/RuneRing.app
```

### Autostart & Summoning

- **Login Items:** Add `/Applications/RuneRing.app` under *System Settings → General → Login Items*.
- **CLI Summon:** Invoke `/Applications/RuneRing.app/Contents/MacOS/runering-app --summon <files...>` from Raycast, Alfred, Shortcuts, or a Finder Quick Action (Automator *Run Shell Script* receiving files/folders as arguments).

### Optional Runtime Dependencies (Homebrew)

```bash
brew install ffmpeg poppler
```

Built-in macOS utilities (`screencapture -i` for region screenshots and `osascript -e 'choose color'` for the color picker) are discovered automatically with no extra packages required.

---

## Windows 10 / 11

### Build from Source

From a Developer PowerShell or standard PowerShell with the Rust MSVC toolchain:

```powershell
cargo build --release -p runering-app
```

Copy the compiled binary to a stable user install location (for example `%LOCALAPPDATA%\Programs\RuneRing\runering-app.exe`):

```powershell
$InstallDir = "$env:LOCALAPPDATA\Programs\RuneRing"
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Copy-Item target\release\runering-app.exe "$InstallDir\runering-app.exe" -Force
```

### Autostart & Start Menu Shortcut

Use `packaging/windows/runering-startup.ps1` to register `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` and create a Start Menu shortcut:

```powershell
.\packaging\windows\runering-startup.ps1 -Action Install -ExePath "$env:LOCALAPPDATA\Programs\RuneRing\runering-app.exe"
```

To remove the startup entry and Start Menu shortcut:

```powershell
.\packaging\windows\runering-startup.ps1 -Action Uninstall
```

### Explorer Integration & Optional Runtime Dependencies

- **Send To Menu:** Place a shortcut to `runering-app.exe --summon` in `shell:sendto` (`%APPDATA%\Microsoft\Windows\SendTo`) to summon RuneRing on selected Explorer files.
- **Screenshots:** Uses Windows Snipping Tool (`explorer ms-screenclip:`) out of the box.
- **Color Picker:** Optionally install [Microsoft PowerToys](https://learn.microsoft.com/windows/powertoys/) (`PowerToys.ColorPickerUI.exe`).
- **Media / PDF Actions:** Install `ffmpeg` and `poppler` (e.g. via `winget install Gyan.FFmpeg` / `scoop install poppler`) and ensure they are on `PATH`.
