# RuneRing Engineering Progress

- **Linear Project:** `P-PER-14` (synced locally while Linear MCP is disabled)
- **Pinned Rune Rev:** `0d37cf922cfc` (`https://github.com/anomalyco/rune`)
- **Status:** **V1 Complete — All 12 Issues (`PER-115` to `PER-126`) Shipped & Verified (71/71 tests passing)**

## Phase 0: Technical Spike & Visual Proof-of-Feel ✅

| Issue | Title | Status | Commits | Notes |
| --- | --- | --- | --- | --- |
| `PER-115` | Scaffold Rust + Rune workspace (pinned dev rev) & `shell_bridge` abstraction | **Done** | `0af652c` | `Cargo.toml` workspace, zero `[patch.crates-io]`, `RadialGeometry::hit_test`, `OverlayPhase`, `ShellBridge` |
| `PER-116` | Spike transparent radial overlay, spring bloom, Ring/Glass/Liquid shader & headless `--snap` | **Done** | `0eb135a` | Graduated into `crates/runering-app/src/radial/`; throwaway spike retired |
| `PER-117` | Spike Wayland/Hyprland cursor summon, global hotkey/CLI trigger & `wl_data_device` file drop | **Done** | `0af652c` | `HyprlandCursorProvider`, `SummonIpc` Unix socket with stale socket recovery, `App::global_shortcut_named`, `El::on_drop_files` / `on_drop_hover` |

## Phase 1: Core Radial Engine, Images & Files Rings ✅

| Issue | Title | Status | Commits | Notes |
| --- | --- | --- | --- | --- |
| `PER-118` | Windowless tray daemon, `rune::machine` state machine & Context Router | **Done** | `aecf831`, `14f36fd` | `App::windowless` + `Tray`, `rune::machine::{Attempt, Effects, Seq}`, `route_files` |
| `PER-119` | Radial Look engine (Ring, Glass, Liquid styles + Clear/Frosted/Solid + accents) | **Done** | `14f36fd` | `crates/runering-app/src/radial/` + `runering-core::look`, visually verified `--snap` |
| `PER-120` | Async worker pool, non-destructive save pipeline, SQLite Undo log & toast notifications | **Done** | `471da5c`, `0a8c55e` | `unique_sibling_path`, SQLite `UndoStore`, `WorkerPool`, in-overlay toast pill (Reveal / Undo) |
| `PER-121` | Images Ring (Convert, Compress w/ size estimate, Resize, Crop, QR decode) | **Done** | `adea756`, `0a8c55e` | Pure-Rust `image`, `fast_image_resize`, `oxipng`, `rqrr` |
| `PER-122` | Files Ring (Move/Copy w/ Undo, Zip, Copy Path, Rename) & `rings.toml` custom actions | **Done** | `aecf831`, `b8cdb73`, `0a8c55e` | Resilient `rings.toml`, template expansion, `move_with_undo`, `copy_with_undo`, `zip_files`, `rename_file`, `run_shell_slice` |

## Phase 2: PDF, Video/Audio & Starter Rings ✅

| Issue | Title | Status | Commits | Notes |
| --- | --- | --- | --- | --- |
| `PER-123` | PDF Ring (Merge, Split, Compress, Pages-to-Images, Extract Text) | **Done** | `d2299d2`, `f07f430` | Pure-Rust `lopdf` (`merge_pdfs`, `split_pdf`, `compress_pdf`, `extract_pdf_text`) + `pdftoppm` (`pdf_pages_to_images`) with Undo |
| `PER-124` | Video & Audio Ring via FFmpeg sidecar (Compress, Trim, Video-to-GIF, Extract Audio) | **Done** | `d2299d2`, `f07f430` | External `ffmpeg` sidecar (`FfmpegRunner`, `compress_video`, `trim_media`, `video_to_gif`, `extract_audio`, `convert_audio`, `change_media_speed`) |
| `PER-125` | Starter Ring (Clipboard History, Screenshot/Color Picker triggers & Ring Settings UI) | **Done** | `d546065`, `36bbfe2` | All 6 rings in `builtin_defaults()`, `ClipboardHistory`, Wayland screenshot/color-picker triggers, interactive Clipboard & Ring Settings panels |

## Phase 3: V1 Polish, File Shelf & Packaging ✅

| Issue | Title | Status | Commits | Notes |
| --- | --- | --- | --- | --- |
| `PER-126` | V1 Polish: Solar & Mono styles, Floating File Shelf (`drag_out`), OS shims & packaging | **Done** | `fcf6d1b`, `8030b24`, `8aa61f3`, `38492c9` | All 5 Luma Ring styles (`Ring`, `Solar`, `Glass`, `Liquid`, `Mono`), Floating File Shelf (`El::drag_out`), `MacOsBridge`/`WindowsBridge`/`default_bridge()`, `.desktop`, `systemd --user` service, Arch/Omarchy `PKGBUILD` |
