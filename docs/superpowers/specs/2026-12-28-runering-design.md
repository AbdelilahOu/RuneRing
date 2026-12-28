# RuneRing Technical & Visual Design Spec

- **Date:** 2026-12-28
- **Status:** Approved (Defaults set per Orchestrator handoff)
- **Linear Project:** `P-PER-14` (`PER-115` to `PER-126`)
- **Primary Platform:** Linux Wayland / Hyprland first, architected behind a thin `shell_bridge` module for macOS and Windows portability.
- **Grounded In:** `docs/RESEARCH_BLUEPRINT.md`, `docs/HANDOFF.md`

---

## 1. Intent & Why

RuneRing is a fast, native, GPU-rendered radial file & action menu inspired by [Luma Ring](https://lumaring.app/). Power users on Linux (and cross-platform desktops) repeatedly convert/compress/resize images, merge/split PDFs, trim/compress videos, zip/move files, and launch quick utilities—tasks that currently force context-switching into heavy apps or web converters.

RuneRing solves this with a cursor-anchored circular glass/liquid wheel that knows what files you are holding, executes high-frequency local tools non-destructively off the UI thread with size estimates and one-click Undo, and lets users extend any contextual ring declaratively via `~/.config/runering/rings.toml`.

## 2. Goals, Non-Goals & Anti-Goals

### Goals
- **Visual Craft:** Native GPU-rendered circular radial UI via Anomaly's Rune framework (`rune-motion`, `rune-fx`, `rune-light`) supporting `Ring`, `Glass`, and `Liquid` styles in MVP (`Solar` and `Mono` in V1), plus `Clear`, `Frosted`, and `Solid` materials and configurable accent colors (`White`, `Champagne`, `Amber`, `Ice`, custom RGBA).
- **Sub-50 ms Perceived Summon:** Windowless background daemon (`App::windowless` + `Tray`) with warmed GPU cache (`rune::warm_gpu_cache`) and analytic spring bloom.
- **Wayland-Honest Triggers:** First-class Linux Wayland/Hyprland summon paths: global shortcut / modifier double-press (`xdg-desktop-portal`), single-instance CLI summon (`runering <paths...>`), Hyprland cursor IPC (`hyprctl -j cursorpos`) for exact pointer placement, and incoming file drop onto open ring wedges (`wl_data_device` / `El::on_drop_files`).
- **Context-Aware Routing:** Automatic ring selection by file MIME/extension (`Images`, `Video`, `Audio`, `PDF`, `Files`, `Starter`).
- **Non-Destructive Safety:** Copy-save by default, live output size estimates before saving where applicable, SQLite-backed Undo log, and toast feedback with **Reveal** and **Undo**.
- **User Extensibility:** Declarative `~/.config/runering/rings.toml` supporting built-in tools, custom shell commands (`{path}`, `{dir}`, `{stem}`, `{ext}`), apps, URLs, and folder targets.

### Non-Goals (Out of MVP)
- `Solar` and `Mono` styles (Phase 3 / V1).
- Floating File Shelf / Pin on Screen (`drag_out`) (Phase 3 / V1).
- Optional downloadable ONNX AI packs (background removal, OCR, Share Safely) (Phase 3 / V1).
- macOS `CGEventTap`/`NSPasteboard` and Windows `WH_KEYBOARD_LL` drag+modifier peek shims (Phase 3 / V1).

### Anti-Goals (Explicitly Out of Scope)
- Clean Keyboard (hardware key locking), Lid-Closed Keep Awake, OS-wide Focus Mode blur, App Uninstaller, Edge Music Player / Lock-Screen Lyrics, AirDrop, and Word/Excel ↔ PDF office conversion.
- Statically linking FFmpeg, PDFium, LibreOffice, or ONNX models into the base binary (keep base binary < 25 MB and license-clean).

---

## 3. Approaches Considered

| Approach | Summary | Trade-offs | Decision |
| --- | --- | --- | --- |
| **A. Rust + Anomaly Rune (Pinned `dev` `0d37cf922cfc`)** | Native Rust binary using Rune for overlays, `wlr-layer-shell`, `rune-motion` springs, `rune-fx`/`rune-light` glass & metaball shaders, headless `--snap`/`--tree` verification, isolated behind `shell_bridge`. | `0.0.0-dev` churn risk (mitigated by pinning exact `rev` and isolating Rune types in `shell_bridge`). Best native GPU visuals and cross-platform trajectory. | **Selected** |
| **B. C++ / Qt Quick (Linux/Omarchy-only)** | Mature Wayland layer-shell and QML shaders. | Locks out Windows/macOS portability and drops Rust media crate ecosystem. | Rejected |
| **C. Tauri + WebGL/Canvas** | Stable crates.io dependencies. | WebView memory overhead, inconsistent Wayland layer-shell/transparency/DnD behavior. | Rejected |

---

## 4. Global Constraints & Invariants

1. **Rune Pinning:** Every Rune git dependency in the workspace MUST use `git = "https://github.com/anomalyco/rune"` and the exact same `rev = "0d37cf922cfc"`. Zero `[patch.crates-io]` entries.
2. **UI Thread Purity:** Zero file I/O, image decoding, SQLite queries, or `ffmpeg` execution on the UI thread. All blocking/heavy work runs via `rune::task::spawn` (or background worker pool) signaling the UI with `Waker`.
3. **Explicit State Machine:** Modal overlay phases are modeled with `rune::machine`:
   `Hidden -> Summoned -> HoveringSlice(usize) -> DropTargetActive -> Executing(JobId) -> ToastFeedback(UndoId)`.
4. **OS Isolation:** All platform-specific summon, cursor query, layer-shell/overlay options, and drag-and-drop hooks sit behind the `runering-bridge` (`shell_bridge`) crate/module so core routing, workers, and UI remain OS-agnostic.
5. **Non-Destructive Default:** File-modifying tools always write to a new sibling path (e.g., `photo_compressed.jpg`) unless the user explicitly invokes Move/Rename; every destructive or file-creating operation records an `UndoEntry` in SQLite.
6. **Headless Visual Verification:** Every visual milestone verifies output with Rune's `--snap`, `--tree`, and `--strip` flags.
7. **External FFmpeg:** Video/audio tools invoke the system `ffmpeg` binary (detected via `PATH` or config override), never statically linked.

---

## 5. System Architecture & Crate Layout

```
RuneRing/
├── Cargo.toml                  # Rust workspace (resolver = "2")
├── crates/
│   ├── runering-core/          # Pure domain types, Context Router, rings.toml parser, radial atan2 geometry, state machine types (zero Rune/OS deps for fast unit tests)
│   ├── runering-bridge/        # `shell_bridge` trait + Linux Wayland/Hyprland implementation (hyprctl cursorpos, single-instance Unix socket CLI summon, overlay/shortcut/DnD adapter)
│   ├── runering-workers/       # Async worker pool, SQLite Undo log, non-destructive save helper, Image/Files/PDF/FFmpeg tool runners
│   └── runering-app/           # Rune binary: windowless tray daemon, radial GPU overlay (Ring/Glass/Liquid), spring bloom, headless --snap/--strip demo harness
└── docs/
    ├── RESEARCH_BLUEPRINT.md
    ├── HANDOFF.md
    ├── PROGRESS.md
    └── superpowers/{specs,plans}/
```

### Radial Geometry & Hit-Testing Spec
- Square transparent overlay canvas (default `360×360` logical px; configurable radius).
- Outer ring radius `R_outer = 148.0`, inner hub radius `R_inner = 54.0` (deadzone / center label & dismiss button).
- Given pointer `(x, y)` relative to canvas center `(cx, cy)`:
  - `r = hypot(dx, dy)`
  - If `r < R_inner`: cursor is in center hub (`None` slice selected; clicking center dismisses or cancels).
  - If `r > R_outer + hover_margin`: outside ring (`None`; clicking outside dismisses).
  - Otherwise: `theta = (atan2(dy, dx) + FRAC_PI_2).rem_euclid(TAU)` (0 radians at 12 o'clock, clockwise), `slice_idx = floor(theta / (TAU / N)) as usize % N`.
- Pressing `Escape` or clicking outside dismisses immediately (`-> Hidden`). Digit keys `1..=9` trigger the corresponding slice.

### Visual Styles (MVP)
1. **`Ring`:** Segmented translucent circular wheel (`R_inner..R_outer`) with crisp radial dividers, dark inner hub showing active slice icon + title, accent-tinted hovered wedge.
2. **`Glass`:** Dark translucent wedge wheel framed by a bright frosted-white inner hub border (`rune-light` specular highlight + `WindowBackdrop::Blur`), solid/glossy accent highlight on active sector.
3. **`Liquid`:** Divider-free dark circular ring where the hovered sector organically bulges outward (`R_outer + 14px`) using `rune-fx` metaball/liquid shader and analytic spring interpolation (`rune-motion`).

### Materials & Accents
- **Materials:** `Clear` (low alpha + specular rim), `Frosted` (medium alpha + compositor blur), `Solid` (high opacity dark surface).
- **Accents:** `White` (`#F8FAFC`), `Champagne` (`#E7D3B0`), `Amber` (`#F59E0B`), `Ice` (`#38BDF8`), plus custom `#RRGGBBAA`.

### Context Router Rules
- Empty file list -> `Starter`
- All files match image extensions (`png`, `jpg`, `jpeg`, `webp`, `avif`, `gif`, `bmp`, `tiff`, `heic`) -> `Images`
- All files match video extensions (`mp4`, `mkv`, `mov`, `webm`, `avi`) -> `Video`
- All files match audio extensions (`mp3`, `wav`, `m4a`, `flac`, `ogg`, `aac`, `aiff`) -> `Audio`
- All files match `pdf` -> `PDF`
- Mixed types or any other document/archive/folder -> `Files`

### Single-Instance CLI Summon (Linux Wayland)
- Running daemon binds `$XDG_RUNTIME_DIR/runering.sock` (Unix domain socket).
- Invoking `runering <path1> [path2...]` connects to the socket, sends a JSON `SummonRequest { paths, cursor_override }`, and exits `0` in < 10 ms.
- If no daemon is listening, `runering` starts the daemon and immediately summons with those paths.

---

## 6. Phased Delivery Map

- **Phase 0 (`PER-115`, `PER-116`, `PER-117`):** Workspace scaffold + `shell_bridge` + Wayland/Hyprland cursor IPC + CLI/hotkey/drop spike + transparent radial overlay proof-of-feel (`Ring`/`Glass`/`Liquid`, spring bloom, `atan2` hit-test, `--snap` & `--strip`).
- **Phase 1 (`PER-118`–`PER-122`):** Windowless tray daemon, `rune::machine` state machine, Context Router, full Look engine, async worker pool + SQLite Undo + toasts, Images Ring, Files Ring + `rings.toml`.
- **Phase 2 (`PER-123`–`PER-125`):** PDF Ring, Video/Audio Ring (`ffmpeg`), Starter Ring (Clipboard, Screenshot/Color Picker, Settings UI).
- **Phase 3 (`PER-126`):** `Solar` & `Mono` styles, Floating File Shelf (`drag_out`), macOS/Windows shims, packaging.
