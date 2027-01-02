<div align="center">
  <img src="assets/icons/runering.png" width="112" height="112" alt="RuneRing App Icon" />
  <h1>RuneRing</h1>
  <p><strong>A native, GPU-rendered radial file &amp; action menu for the desktop</strong></p>
  <p>
    Built in Rust with Anomaly's <a href="https://github.com/anomalyco/rune">Rune</a> framework, inspired by <a href="https://lumaring.app/">Luma Ring</a>.<br />
    Open a circular wheel on your desktop, drop files onto it, pick options inside nested sub-rings or built-in mini studios, and run local tools without overwriting originals. Every file change is logged to SQLite so you can undo it.
  </p>
  <p>
    <a href="https://ring.ar7al.dev"><img src="https://img.shields.io/badge/website-ring.ar7al.dev-0A84FF?style=flat-square" alt="Website" /></a>
    <a href="https://github.com/AbdelilahOu/RuneRing/releases/latest"><img src="https://img.shields.io/github/v/release/AbdelilahOu/RuneRing?style=flat-square&amp;color=0A84FF" alt="Latest Release" /></a>
    <a href="https://github.com/AbdelilahOu/RuneRing/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/AbdelilahOu/RuneRing/ci.yml?style=flat-square&amp;label=CI" alt="CI Status" /></a>
    <img src="https://img.shields.io/badge/platforms-Linux%20%7C%20macOS%20%7C%20Windows-2C2C2E?style=flat-square" alt="Platforms" />
    <img src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-30D158?style=flat-square" alt="License" />
  </p>
</div>

---

## Highlights

- **Customizable GPU-rendered wheel:** 3 visual styles (`Ring`, `Glass`, `Mono`), `Clear` / `Frosted` / `Solid` materials with native OS compositor blur, and 5 screen anchor positions (`Center`, `Top Left`, `Top Right`, `Bottom Left`, `Bottom Right`).
- **Nested sub-rings:** Parameterized actions (`Compress`, `Convert`, `Resize`, `Speed`, `Extract Audio`, `Transcribe`) open their options right inside the wheel, with live output size and savings estimates for image compression (for example `75% · ~142 KB (-68%)`) and `1`–`5` keyboard shortcuts.
- **Built-in mini studios:**
  - **Image Crop Studio:** Preview an image, drag the crop region, and export a new file.
  - **Video & Audio Trim Studios:** Preview frames, drag start and end markers on a timeline, and export the trimmed clip.
  - **PDF Redaction Studio:** Multi-page PDF preview with offline AI PII auto-detection, manual drag-to-redact boxes, click-to-unredact/re-redact, `Solid` or `Blur` styles, `Ctrl+Z` undo, and irreversible rasterized PDF export.
- **Offline speech transcription & live dictation:** Powered by local **TinyASR** (`en-ru-uk`) and **Silero VAD** with no cloud calls.
  - **Live Dictation** from the Starter Ring records from your microphone and transcribes speech straight to your clipboard.
  - **File Transcription** on Audio and Video files exports to clipboard (`Copy`), plain text (`.txt`), or subtitles (`.srt`).
- **Floating Pin Stack (Luma Ring-style Float):** Pin one or multiple images, PDFs, videos, audio clips, or files from **any** file ring (or drop files straight onto the stack). It floats above every window and workspace as a frameless fanned thumbnail stack with a circular item count badge; hovering expands it into a clean 2-column visual grid where you can select all or a subset to drag together in one OS drop, or drag any item out separately.
- **6 context-aware rings:** Dropped or summoned files open the matching wheel automatically:
  - **Images:** Supports PNG, JPEG, WebP, GIF, BMP, TIFF, plus **HEIC/HEIF**, **AVIF**, and **JXL**. Convert (`PNG`/`JPG`/`WebP`), Compress (`60%`/`75%`/`85%`/`95%`), Resize (`640px`–`2560px`), **Crop Studio**, Regional Redact/Blur, Add Background, Collage, QR Decode, Remove Background, Share Safely, and **Pin**.
  - **Video:** Compress (`Small`/`Balanced`/`High`/`Best`), **Trim Studio**, **Transcribe** (`Copy`/`.txt`/`.srt`), Video-to-GIF, Extract Audio (`MP3`/`M4A`/`WAV`/`FLAC`), Change Speed (`0.5×`–`2.0×`), Remove Audio, Save Frames, Join Clips via `ffmpeg`, and **Pin**.
  - **Audio:** Convert (`MP3`/`M4A`/`WAV`/`FLAC`), **Trim Studio**, **Transcribe** (`Copy`/`.txt`/`.srt`), Change Speed (`0.5×`–`2.0×`) via `ffmpeg`, and **Pin**.
  - **PDF:** **Redact Studio** (AI PII auto-detect + manual draw + un-redact), OCR, Merge, Split, Compress, Pages-to-Images (`pdftoppm`), Password Protect (`qpdf`), and **Pin**.
  - **Files:** Move/Copy with native folder picker and Undo, Zip, Copy Path, inline Rename, File Info, Organize Folder, **Pin to Shelf / Floating Pin Box** (`El::drag_out`), and custom shell/app/URL/folder actions.
  - **Starter:** **Dictate** (offline live speech-to-text), Screenshot, Color Picker, Clipboard History (auto-watcher, pin, capture), and Settings.
- **Keycap shortcut recorder:** Record your global summon shortcut in Settings by pressing the keys. On Hyprland and Omarchy, RuneRing checks for live binding conflicts (`hyprctl binds -j`), updates `~/.config/hypr/bindings.lua`, and reloads Hyprland automatically.
- **Local AI pack manager & verified self-updater:** Download optional offline packs (`Background Removal`, `PDF & Image OCR`, `Share Safely`, `TinyASR Speech + Silero VAD`) with progress bars, and update RuneRing from GitHub Releases with `SHA256SUMS.txt` verification.
- **Non-destructive with SQLite Undo:** Every file-creating or file-moving tool writes collision-safe sibling outputs and logs history to SQLite so actions can be undone.

---

## Quick Start

### Install from GitHub Releases (Recommended)
Download the native installer for your operating system from [GitHub Releases](https://github.com/AbdelilahOu/RuneRing/releases/latest) (all artifacts are verified in `SHA256SUMS.txt`):

- **Windows 10 / 11:** Download and double-click `RuneRing-Setup-<version>-windows-x64.exe` (no admin prompt required). Opening **RuneRing** from the Start Menu launches the ring immediately with no terminal window or arguments needed. Uninstall anytime from **Settings → Apps → Installed Apps → RuneRing**.
- **macOS (Apple Silicon):** Download `RuneRing-<version>-macos-arm64.dmg`, open it, and drag **RuneRing** into your **Applications** folder. Uninstall by dragging `RuneRing.app` to the Trash.
- **Linux (Ubuntu / Debian):** Download `runering-<version>-linux-x64.deb` and double-click it (or run `sudo apt install ./runering-*-linux-x64.deb`). Uninstall with `sudo apt remove runering` or Ubuntu App Center.
- **Linux (Fedora / openSUSE):** Download `runering-<version>-linux-x64.rpm` and install with `sudo dnf install ./runering-*-linux-x64.rpm` (uninstall with `sudo dnf remove runering`).
- **Linux (Universal AppImage):** Download `RuneRing-<version>-linux-x86_64.AppImage`, make it executable (`chmod +x RuneRing-*.AppImage`), and double-click or move it into `~/Applications`. Uninstall by deleting the file.

### Build & Install from Source
```bash
# Build and install to ~/.local/bin/runering-app (with desktop entry & systemd user service on Linux)
./install.sh --rebuild
```

Or run directly with Cargo:
```bash
# Interactive launch: opens the ring immediately (or summons an already-running daemon)
cargo run --release -p runering-app

# Background tray daemon mode (used by systemd / login autostart)
cargo run --release -p runering-app -- --daemon

# Summon the ring with files (auto-starts the daemon if not already running)
cargo run --release -p runering-app -- --summon /path/to/photo.png
```

### Built-In & Optional Runtime Tools
- **Screenshots & Color Picker work out of the box** on **Windows 10/11** (native Snipping Tool + built-in DPI-aware screen eyedropper), **Ubuntu / GNOME / KDE / Wayland** (native XDG Desktop Portal `org.freedesktop.portal.Screenshot`, plus `hyprshot`/`hyprpicker`/`slurp`+`grim`/`gnome-screenshot`/`spectacle`/`flameshot`/`zenity` fallbacks), and **macOS** (`screencapture` + `osascript`).
- Optional media/PDF sidecars detected automatically on `PATH`:
  - `ffmpeg` (Video & Audio rings, Trim Studio previews, HEIF/AVIF fallback)
  - `pdftoppm` (`poppler` — PDF Redaction Studio previews & Pages-to-Images)
  - `qpdf` (PDF Password Protect)
  - `tesseract` (offline OCR fallback)
  - `magick` / `heif-convert` / `sips` (HEIC/HEIF/AVIF/JXL decoding)

### Hyprland / Omarchy Setup
On **Omarchy**, recording a shortcut in **Settings -> General -> Global Shortcut** automatically updates `~/.config/hypr/bindings.lua` and reloads Hyprland:
```lua
-- ~/.config/hypr/bindings.lua
o.bind("SUPER + R", "RuneRing", "/home/<user>/.local/bin/runering-app --summon")
```

On plain **Hyprland**:
```ini
# ~/.config/hypr/hyprland.conf
bindd = SUPER, R, RuneRing, exec, runering-app --summon

# Optional: native Dual Kawase blur behind RuneRing's glass overlay
layerrule = blur, runering
layerrule = ignorealpha 0.12, runering
```

See [packaging/README.md](packaging/README.md) for Arch/Omarchy `PKGBUILD`, `systemd --user` service (`runering-app --daemon`), macOS `.app` bundle (`Info.plist`), and Windows startup setup.

---

## Configuration (`rings.toml`)

RuneRing loads user configuration from:
- **Linux:** `$XDG_CONFIG_HOME/runering/rings.toml` (default `~/.config/runering/rings.toml`)
- **macOS:** `~/Library/Application Support/RuneRing/rings.toml`
- **Windows:** `%APPDATA%\RuneRing\rings.toml`

Changes made in **Settings** and the **Slices** tab persist automatically. Custom shell slices support `{path}`, `{dir}`, `{stem}`, and `{ext}`:

```toml
[[rings]]
category = "Files"
name = "Files"

[[rings.slices]]
id = "open-code"
label = "Open in Code"
icon = "terminal"
[rings.slices.kind]
ShellCommand = { cmd = "code", args = ["{path}"] }
```

---

## Architecture

```text
RuneRing/
├── crates/
│   ├── runering-core/      # Pure domain types, Context Router, LookConfig, rings.toml, ClipboardHistory, radial atan2 math
│   ├── runering-bridge/    # Cross-platform shell_bridge (Linux Wayland/Hyprland, macOS, Windows), SummonIpc, shortcut conflict/re-bind
│   ├── runering-workers/   # Off-UI-thread WorkerPool, SQLite UndoStore, Image/HEIC/PDF/FFmpeg/Files/AI/TinyASR tools, AI pack manager, verified auto-updater
│   └── runering-app/       # Feature-sliced Rune GPU overlay:
│       └── src/
│           ├── app/        # Overlay lifecycle, input & worker dispatch
│           ├── ui/         # Shared UI primitives, icons, toasts
│           ├── ring/       # Wheel geometry, 3-style renderer, nested sub-rings
│           └── features/   # Vertical slices: studios, pdf, dictation, images, video, audio, clipboard, files, settings
├── vendor/tinyasr/         # Vendored pure-Rust Telegram TinyASR inference engine (Apache-2.0)
├── site/                   # SolidJS marketing site deployed to https://ring.ar7al.dev
├── packaging/              # Arch PKGBUILD, FreeDesktop .desktop, systemd service, macOS Info.plist, Windows startup script
├── .github/workflows/      # Multi-OS CI (Linux/macOS/Windows), tagged release matrix & site deploy
└── docs/                   # Research blueprint, design spec, phase plans & engineering progress
```

---

## Development & Headless Verification

```bash
# Run the full test suite
cargo test --workspace

# Strict Clippy check (matches CI)
cargo clippy --workspace --all-targets -- -D warnings

# Headless visual verification (no display server required)
cargo run -p runering-app -- --snap target/ring.png --scene ring --settle --size 384x384 --scale 2
cargo run -p runering-app -- --snap target/glass.png --scene glass --settle --size 384x384 --scale 2
cargo run -p runering-app -- --snap target/mono.png --scene mono --settle --size 384x384 --scale 2
cargo run -p runering-app -- --snap target/settings.png --scene settings --settle --size 640x448 --scale 2
```

---

## License

Dual-licensed under `MIT OR Apache-2.0`.
