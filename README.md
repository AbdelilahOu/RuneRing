# RuneRing

A fast, native, GPU-rendered desktop radial file & action menu inspired by [Luma Ring](https://lumaring.app/), built in **Rust** with Anomaly's [**Rune**](https://github.com/anomalyco/rune) UI & graphics framework.

Summon a circular glass or liquid wheel under your cursor, drop files onto it (or pass them via CLI/hotkey), and run offline local tools non-destructively with live size estimates, one-click **Reveal**, and SQLite-backed **Undo** — across **Linux (Wayland/Hyprland)**, **macOS**, and **Windows**.

---

## Highlights

- **5 GPU-Rendered Visual Styles:** `Ring`, `Solar`, `Glass`, `Liquid`, and `Mono`, with `Clear` / `Frosted` / `Solid` materials, accent presets (`White`, `Champagne`, `Amber`, `Ice`, or custom `#RRGGBBAA`), and analytic spring animations (`rune-motion` + `rune-fx` + `rune-light`).
- **6 Context-Aware Rings:** Automatically routes dropped or summoned files to the right wheel:
  - **Images:** Convert (`PNG`/`JPG`/`WebP`), Compress (with live off-thread size estimate), Lanczos3 Resize, Crop, Regional Redact/Blur, Add Background, QR Decode.
  - **Video:** Compress, Trim, Video-to-GIF (palettegen/paletteuse), Extract Audio, Change Speed (`0.25×`–`4.0×`) via external `ffmpeg`.
  - **Audio:** Convert (`MP3`/`M4A`/`WAV`/`FLAC`), Trim, Change Speed via external `ffmpeg`.
  - **PDF:** Merge, Split, Compress, Extract Text (pure-Rust `lopdf`), Pages-to-Images (`pdftoppm`), Password Protect (`qpdf`).
  - **Files:** Move/Copy with native folder picker & Undo, Zip, Copy Path, inline Rename, **Pin to Floating File Shelf** (`El::drag_out`), and custom shell/app/URL/folder actions.
  - **Starter:** Clipboard History (auto-watcher + pin/search/capture), Screenshot & Color Picker triggers, live Ring Settings, and visual Slice Editor.
- **Non-Destructive & Off-UI-Thread:** Zero file I/O, image decoding, or subprocess calls on the UI thread. Every file-creating or file-moving tool writes collision-safe sibling outputs and records an `UndoEntry` in SQLite.
- **Declarative + Visual Customization:** Edit rings visually via the built-in **Slice Editor** or directly in `rings.toml` with `{path}`, `{dir}`, `{stem}`, and `{ext}` placeholders.
- **Lightweight Core:** External `ffmpeg` / `pdftoppm` / `qpdf` sidecars and a modular local AI pack registry (`BackgroundRemoval`, `PdfOcr`, `ShareSafelyPii`) keep the base binary small and license-clean.

---

## Quick Start

### Prerequisites
- Rust toolchain (`cargo` / `rustc`)
- Optional runtime sidecars (detected automatically on `PATH`):
  - `ffmpeg` (Video & Audio rings)
  - `pdftoppm` (`poppler` — PDF Pages-to-Images)
  - `qpdf` (PDF Password Protect)
  - Linux Wayland/Hyprland extras: `hyprctl`, `hyprshot` or `grim`+`slurp`, `hyprpicker`

### Build & Run
```bash
# Run the windowless background tray daemon + radial overlay
cargo run --release -p runering-app

# Summon the ring with files from another terminal, script, or keybind
cargo run --release -p runering-app -- --summon /path/to/photo.png
```

### Hyprland Keybind Example
```ini
# ~/.config/hypr/hyprland.conf
bind = ALT, SPACE, exec, runering-app --summon
```

See [packaging/README.md](packaging/README.md) for Arch/Omarchy `PKGBUILD`, `systemd --user` service, macOS `.app` bundle (`Info.plist`), and Windows startup setup.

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
type = "ShellCommand"
cmd = "code"
args = ["{path}"]
```

---

## Architecture

```text
RuneRing/
├── crates/
│   ├── runering-core/      # Pure domain types, Context Router, LookConfig, rings.toml, ClipboardHistory, radial atan2 math
│   ├── runering-bridge/    # Cross-platform shell_bridge (Linux Wayland/Hyprland, macOS, Windows), SummonIpc, drag-peek shims
│   ├── runering-workers/   # Off-UI-thread WorkerPool, SQLite UndoStore, Image/PDF/FFmpeg/Files tools, AI pack registry
│   └── runering-app/       # Rune GPU overlay binary, 5-style Look engine, File Shelf, Settings/Clipboard/Slice Editor panels
├── packaging/              # Arch PKGBUILD, FreeDesktop .desktop, systemd service, macOS Info.plist, Windows startup script
├── .github/workflows/      # Multi-OS CI (Linux/macOS/Windows) & tagged release matrix
└── docs/                   # Research blueprint, design spec, phase plans & engineering progress
```

---

## Development & Headless Verification

```bash
# Run the full test suite (93 tests)
cargo test --workspace

# Strict Clippy check (matches CI)
cargo clippy --workspace --all-targets -- -D warnings

# Headless visual verification (no display server required)
cargo run -p runering-app -- --snap target/ring.png --scene ring --settle --size 360x360 --scale 2
cargo run -p runering-app -- --snap target/solar.png --scene solar --settle --size 360x360 --scale 2
cargo run -p runering-app -- --snap target/glass.png --scene glass --settle --size 360x360 --scale 2
cargo run -p runering-app -- --snap target/liquid.png --scene liquid --settle --size 360x360 --scale 2
cargo run -p runering-app -- --snap target/mono.png --scene mono --settle --size 360x360 --scale 2
cargo run -p runering-app -- --snap target/slice-editor.png --scene slice-editor --settle --size 460x520 --scale 2
```

---

## License

Dual-licensed under `MIT OR Apache-2.0`.
