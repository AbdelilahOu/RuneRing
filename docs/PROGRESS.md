# RuneRing Engineering Progress

- **Linear Project:** `P-PER-14` (synced locally while Linear MCP is disabled)
- **Pinned Rune Rev:** `0d37cf922cfc` (`https://github.com/anomalyco/rune`)

## Phase 0: Technical Spike & Visual Proof-of-Feel ✅

| Issue | Title | Status | Branch / Commits | Notes |
| --- | --- | --- | --- | --- |
| `PER-115` | Scaffold Rust + Rune workspace (pinned dev rev) & `shell_bridge` abstraction | **Done** | `0af652c` (merged to `main`) | `Cargo.toml` workspace (`runering-core`, `runering-bridge`, `runering-app`), zero `[patch.crates-io]`, `RadialGeometry::hit_test`, `OverlayPhase`, `ShellBridge` |
| `PER-116` | Spike transparent radial overlay, spring bloom, Ring/Glass/Liquid shader & headless `--snap` | **Done** | `0eb135a` (merged to `main`) | Graduated into `crates/runering-app/src/radial/`; throwaway spike retired in Phase 1 |
| `PER-117` | Spike Wayland/Hyprland cursor summon, global hotkey/CLI trigger & `wl_data_device` file drop | **Done** | `0af652c` (merged to `main`) | `HyprlandCursorProvider`, `SummonIpc` Unix socket with stale socket recovery, `App::global_shortcut_named`, `El::on_drop_files` / `on_drop_hover` |

## Phase 1: Core Radial Engine, Images & Files Rings ✅

| Issue | Title | Status | Branch / Commits | Notes |
| --- | --- | --- | --- | --- |
| `PER-118` | Windowless tray daemon, `rune::machine` state machine & Context Router | **Done** | `aecf831`, `14f36fd` (merged to `main`) | `App::windowless` + `Tray`, `rune::machine::{Attempt, Effects, Seq}`, `route_files` (Starter/Images/Video/Audio/Pdf/Files) |
| `PER-119` | Radial Look engine (Ring, Glass, Liquid styles + Clear/Frosted/Solid + accents) | **Done** | `14f36fd` (merged to `main`) | `crates/runering-app/src/radial/` + `runering-core::look`, visually verified `--snap` across styles, materials & toast |
| `PER-120` | Async worker pool, non-destructive save pipeline, SQLite Undo log & toast notifications | **Done** | `471da5c` + Wave 2 integration | `crates/runering-workers` (`unique_sibling_path`, SQLite `UndoStore`, `WorkerPool`), wired into `runering-app` with in-overlay toast pill (Reveal / Undo) |
| `PER-121` | Images Ring (Convert, Compress w/ size estimate, Resize, Crop, QR decode) | **Done** | `adea756` + Wave 2 integration | Pure-Rust `image`, `fast_image_resize`, `oxipng`, `rqrr`; non-destructive copy-save + Undo |
| `PER-122` | Files Ring (Move/Copy w/ Undo, Zip, Copy Path, Rename) & `rings.toml` custom actions | **Done** | `aecf831`, `b8cdb73` + Wave 2 integration | `rings.toml` resilient loader + `{path}`/`{dir}`/`{stem}`/`{ext}` expansion, `move_with_undo`, `copy_with_undo`, `zip_files`, `rename_file`, `run_shell_slice` |

### Key Architectural Notes
1. **Wayland GlobalShortcuts:** `App::global_shortcut_named` binds chords via `xdg-desktop-portal`; `App::global_double_press` reports `ShortcutError::Unsupported` on Wayland (`WaylandBridge::capabilities().modifier_double_press = false`).
2. **`rune-fx` & `rune-light` on Transparent Overlays:** `FxRenderer` (`El::effect(MARK)`) preserves alpha transparency (`clear = [0.0; 4]`) and works cleanly in headless `--snap` and `--strip`. `GlowParams` uses `occlusion = 0.0` in an underlay slot behind vector wedges.
3. **UI Thread Purity:** All file I/O, image decoding, zipping, and SQLite Undo operations run off the UI thread on `WorkerPool` and notify the overlay via `OverlayHandle::update`.

## Phase 2 & 3 (Ready Next)

- `PER-123`: PDF Ring (Merge, Split, Compress, Pages-to-Images, Extract Text)
- `PER-124`: Video & Audio Ring via FFmpeg sidecar (Compress, Trim, Video-to-GIF, Extract Audio)
- `PER-125`: Starter Ring (Clipboard History, Screenshot/Color Picker triggers & Ring Settings UI)
- `PER-126`: V1 Polish (`Solar`/`Mono` styles, Floating File Shelf `drag_out`, OS shims & packaging)
