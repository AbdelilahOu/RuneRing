# RuneRing Linux & Arch/Omarchy Packaging

Install, autostart, and desktop integration files for `runering-app`.

## Build from Source

```bash
cargo build --release -p runering-app
```

Install the binary, desktop entry, and user service locally:

```bash
sudo install -Dm755 target/release/runering-app /usr/bin/runering-app
sudo install -Dm644 packaging/linux/dev.runering.app.desktop /usr/share/applications/dev.runering.app.desktop
sudo install -Dm644 packaging/linux/runering.service /usr/lib/systemd/user/runering.service
```

## Arch Linux / Omarchy Package

Build and install from the repository checkout using the provided `PKGBUILD`:

```bash
cd packaging/arch
makepkg -si
```

### Optional Runtime Dependencies

- `ffmpeg` — video & audio transcoding actions
- `poppler` (`pdftoppm`) — PDF page rasterization
- `hyprpicker` — Wayland screen color picker
- `grim` + `slurp` — Wayland region screenshot capture

## Autostart (`systemd --user`)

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

## Hyprland Keybind

Add a summon binding to `~/.config/hypr/bindings.conf` (Omarchy) or `~/.config/hypr/hyprland.conf`:

```ini
bind = ALT, SPACE, exec, runering-app --summon
```

## File Manager Custom Actions

Pass selected files directly to RuneRing so the matching file ring opens under your pointer:

- **Dolphin (KDE):** Create `~/.local/share/kio/servicemenus/runering.desktop` with `Exec=runering-app --summon %F`.
- **Thunar (XFCE):** *Edit → Configure custom actions → Add* with command `runering-app --summon %F` (enable for all file types and directories).
- **Nautilus (GNOME):** Create an executable script at `~/.local/share/nautilus/scripts/Open in RuneRing` that runs:
  ```bash
  #!/usr/bin/env bash
  exec runering-app --summon "$@"
  ```
  (or invoke `runering-app --summon %F` from a Nautilus custom action extension).
