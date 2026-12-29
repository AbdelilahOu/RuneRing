<div align="center">
  <img src="assets/icons/runering.png" width="112" height="112" alt="RuneRing App Icon" />
  <h1>RuneRing</h1>
  <p><strong>A native, GPU-rendered radial file &amp; action menu for the desktop</strong></p>
  <p>
    Built in Rust with Anomaly's <a href="https://github.com/anomalyco/rune">Rune</a> framework, inspired by <a href="https://lumaring.app/">Luma Ring</a>.<br />
    Open a circular wheel under your cursor, drop files onto it, pick options inside nested sub-rings, and run local tools without overwriting originals. Every file change is logged to SQLite so you can undo it.
  </p>
  <p>
    <a href="https://github.com/AbdelilahOu/RuneRing/releases/latest"><img src="https://img.shields.io/github/v/release/AbdelilahOu/RuneRing?style=flat-square&amp;color=0A84FF" alt="Latest Release" /></a>
    <a href="https://github.com/AbdelilahOu/RuneRing/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/AbdelilahOu/RuneRing/ci.yml?style=flat-square&amp;label=CI" alt="CI Status" /></a>
    <img src="https://img.shields.io/badge/platforms-Linux%20%7C%20macOS%20%7C%20Windows-2C2C2E?style=flat-square" alt="Platforms" />
    <img src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-30D158?style=flat-square" alt="License" />
  </p>
</div>

---

## Highlights

- **3 GPU-rendered styles:** `Ring`, `Glass`, and `Mono`, paired with `Clear`, `Frosted`, and `Solid` materials, native OS compositor blur (`WindowBackdrop::Blur` on Linux/Wayland, `SystemMaterial::Glass` on macOS, `WindowBackdrop::Acrylic` on Windows), `White` / `Ice` (or custom `#RRGGBBAA`) accents, and spring animations (`rune-motion`).
- **Nested sub-rings:** Clicking a parameterized action (`Compress`, `Convert`, `Resize`, `Trim`, `Speed`, `Extract Audio`) turns the wheel itself into that tool's options instead of opening a dialog.
  - Hover an option to preview it underneath the ring, including off-thread size and savings estimates for image compression (for example `75% · ~142 KB (-68%)`).
  - Click an option or press `1`–`5` to run it right away.
- **Stepped back navigation:** Pressing `Esc` or `Backspace`, or clicking the center hub, steps back one level at a time: `Settings/Panel → Tool Sub-Ring → File Context Ring → Starter Ring → Hide`.
- **6 context-aware rings:** Dropped or summoned files open the matching wheel automatically:
  - **Images:** Convert (`PNG`/`JPG`/`WebP`), Compress (`60%`/`75%`/`85%`/`95%` with live size estimate), Lanczos3 Resize (`640px`–`2560px`), Crop, Regional Redact/Blur, Add Background, Collage, QR Decode, Remove BG, Share Safely.
  - **Video:** Compress (`Small`/`Balanced`/`High`/`Best`), Trim (`5s`–`60s`), Video-to-GIF, Extract Audio (`MP3`/`M4A`/`WAV`/`FLAC`), Change Speed (`0.5×`–`2.0×`), Remove Audio, Save Frames, Join Clips via external `ffmpeg`.
  - **Audio:** Convert (`MP3`/`M4A`/`WAV`/`FLAC`), Trim (`5s`–`60s`), Change Speed (`0.5×`–`2.0×`) via external `ffmpeg`.
  - **PDF:** Merge, Split, Compress, Extract Text (pure-Rust `lopdf`), Pages-to-Images (`pdftoppm`), Password Protect (`qpdf`), OCR.
  - **Files:** Move/Copy with native folder picker and Undo, Zip, Copy Path, inline Rename, File Info, Organize Folder, Pin to Floating File Shelf (`El::drag_out`), and custom shell/app/URL/folder actions.
  - **Starter:** Clipboard History (auto-watcher, pin, capture), Screenshot and Color Picker (auto-cancelled when switching tools), Ring Settings, visual Slice Editor, and Local AI Packs Manager.
- **Keycap shortcut recorder:** Record your summon shortcut in Ring Settings by pressing the keys. On Hyprland and Omarchy, RuneRing checks live bindings (`hyprctl binds -j`) first, keeps your previous shortcut if the key is already taken, and updates `~/.config/hypr/bindings.lua` plus reloads Hyprland when it is free.
- **Verified self-updater and AI pack downloads:** Checks GitHub Releases, verifies archives against `SHA256SUMS.txt`, swaps the binary atomically (or defers to your package manager), and downloads optional ONNX packs (`Background Removal`, `PDF & Image OCR`, `Share Safely`) with live progress bars.
- **Off the UI thread:** File I/O, HTTP requests, image decoding, and subprocesses all run on background workers. Active jobs show a loading arc inside the ring while hover and navigation stay responsive, and file-creating or file-moving tools write collision-safe sibling outputs backed by SQLite Undo.

---

## Quick Start

### Install from GitHub Releases
Download the latest release archive for your platform from [GitHub Releases](https://github.com/AbdelilahOu/RuneRing/releases/latest) (`runering-linux-x86_64.tar.gz`, `runering-macos-arm64.zip`, or `runering-windows-x86_64.zip`) and verify with `SHA256SUMS.txt`.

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

### Optional Runtime Sidecars
Detected automatically on `PATH`:
- `ffmpeg` (Video & Audio rings)
- `pdftoppm` (`poppler` — PDF Pages-to-Images)
- `qpdf` (PDF Password Protect)
- `tesseract` (offline OCR fallback)
- Linux Wayland/Hyprland extras: `hyprctl`, `hyprshot` or `grim`+`slurp`, `hyprpicker`

### Hyprland / Omarchy Setup
On **Omarchy**, recording a shortcut in **Ring Settings → SHORTCUT** automatically updates `~/.config/hypr/bindings.lua` and reloads Hyprland:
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

Changes made in **Ring Settings** and the **Slice Editor** persist automatically off the UI thread. Custom shell slices support `{path}`, `{dir}`, `{stem}`, and `{ext}`:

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
│   ├── runering-bridge/    # Cross-platform shell_bridge (Linux Wayland/Hyprland, macOS, Windows), SummonIpc, live shortcut conflict/re-bind
│   ├── runering-workers/   # Off-UI-thread WorkerPool, SQLite UndoStore, Image/PDF/FFmpeg/Files/AI tools, AI pack manager, verified auto-updater
│   └── runering-app/       # Rune GPU overlay binary, 3-style Apple look engine, nested sub-rings, File Shelf, Settings/Clipboard/Slice Editor/AI Packs sheets
├── packaging/              # Arch PKGBUILD, FreeDesktop .desktop, systemd service, macOS Info.plist, Windows startup script
├── .github/workflows/      # Multi-OS CI (Linux/macOS/Windows) & tagged release matrix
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
cargo run -p runering-app -- --snap target/settings.png --scene settings --settle --size 456x560 --scale 2
cargo run -p runering-app -- --snap target/slice-editor.png --scene slice-editor --settle --size 492x560 --scale 2
```

---

## License

Dual-licensed under `MIT OR Apache-2.0`.
