# Luma Ring Clone in Rust + Rune

- **Date:** 2026-12-28
- **Mode:** Reference Teardown
- **Platform:** Desktop (Cross-platform: Linux, macOS, Windows; primary OS priority TBD)
- **Verdict:** Narrow & Build
- **Sources:**
  - [Luma Ring Homepage](https://lumaring.app/) — features, 6 contextual rings, 5 visual styles, 3 materials, accents, pricing, FAQ, sales counter (`85 sold. In 30 countries.`), live UI screenshots (`Verified`)
  - [Luma Ring About](https://lumaring.app/about/), [Privacy](https://lumaring.app/privacy/), [Terms](https://lumaring.app/terms/), [Refunds](https://lumaring.app/refund/) — independent developer `@0xrinx` (India), Polar billing, offline guarantees, permissions breakdown, zero in-app analytics (`Verified`)
  - [Luma Ring Mac Guides](https://lumaring.app/mac/) & [Radial Menu Guide](https://lumaring.app/mac/radial-menu-for-files/) — full catalog of local file workflows (`Verified`)
  - [Luma Ring Sparkle Appcast](https://lumaring.app/updates/appcast.xml), [v1.0-330 Release Notes](https://lumaring.app/updates/Luma-Ring-1.0-330.md), & [GitHub Releases](https://github.com/Khizarshah01/lumaring-releases) — Sparkle updater, EdDSA signature, `19.24 MB` zip / `21.15 MB` DMG, custom icons, modifier-only shortcuts, "Follow the cursor" toggle (`Verified`)
  - [Anomaly Rune Repository](https://github.com/anomalyco/rune) — MIT license, 15,159 stars, 711 forks, `dev` branch (`0d37cf922cfc`, 2026-12-28), `README.md`, `ARCHITECTURE.md`, `examples/README.md`, `skills/rune/SKILL.md` (`Verified`)
  - [Rune Overlay Options](https://github.com/anomalyco/rune/blob/dev/crates/rune-host/src/overlay/options.rs), [Overlay Native Input](https://github.com/anomalyco/rune/blob/dev/crates/rune-host/src/overlay/input/native.rs), [Overlay Drop Target](https://github.com/anomalyco/rune/blob/dev/crates/rune-host/src/overlay/input/drop_target.rs), [Wayland Layer-Shell DnD](https://github.com/anomalyco/rune/blob/dev/crates/rune-host/src/platform/layer_shell/dnd.rs) — overlay placement, input regions, Wayland layer-shell & DnD behavior (`Verified`)
  - [Rune Global Shortcuts README](https://github.com/anomalyco/rune/blob/dev/crates/rune-shell/src/shortcuts/README.md), [Desktop Pointer](https://github.com/anomalyco/rune/blob/dev/crates/rune-shell/src/desktop_pointer/mod.rs), [rune-light](https://github.com/anomalyco/rune/blob/dev/crates/rune-light/src/lib.rs), [rune-fx](https://github.com/anomalyco/rune/blob/dev/crates/rune-fx/src/lib.rs) — global shortcuts, modifier double-press, desktop pointer limits, SDF glass/lighting, liquid/metaball shaders (`Verified`)
  - [Kando](https://kando.menu/) (`kando-menu/kando`), [Radial by AppVerge](https://appverge.net/), [Helix](https://tryhelix.app/), [Dropover / Alternatives on Product Hunt](https://www.producthunt.com/), [Pieoneer on Mac App Store](https://apps.apple.com/) — radial menu & file shelf prior art (`Verified`)

---

## 1. Executive Summary

Luma Ring (`lumaring.app`) is a polished, native macOS 14+ (Apple Silicon) radial menu utility priced at `$14` one-time. Dragging any file and holding Option (`⌥`), or pressing `⌥⌘` with nothing selected, pops a circular glass wheel directly under your cursor offering 6 context-aware rings and 100+ offline local tools.

Anomaly's **Rune** (`anomalyco/rune`, MIT, `dev` branch) is a strong GPU-rendered Rust framework for the *visuals and overlay layer*: it ships transparent always-on-top non-activating overlays, `wlr-layer-shell` on Wayland, `AtPointer` / `FollowPointer` placement, incoming and outgoing drag-and-drop, analytic springs, `backdrop_blur` / `SystemMaterial`, `rune-fx` liquid/metaball shaders, `rune-light` real-time SDF glass, and headless PNG/element-tree verification.

**Verdict: Narrow & Build.** Do not attempt to clone all 100+ tools or macOS-only system hacks at launch. Luma Ring stays around ~20 MB only because Apple ships Vision, PDFKit, AVFoundation, and CoreImage inside macOS. Build the signature GPU radial ring, contextual file detection, and a pluggable local action engine first (12–15 high-frequency tools plus user-defined scripts/apps), and design around Wayland's global pointer and drag-peek limits from Day 1.

---

## 2. Reference Teardown / Competitive Landscape

### Reference Project: Luma Ring (`lumaring.app`)

- **What it does (`Verified`):**
  A menu-bar / background radial menu utility organized into **6 context-aware rings** ("It knows what you're holding") plus non-destructive copy-saving, live size estimates before saving, and a toast card with **Show in Finder** / **Undo**:
  1. **Images Ring** (while dragging a photo): Convert (JPG, PNG, HEIC, PDF), Compress (target size shown first), Resize (new size shown first), Crop (square or free, saves copy), Annotate (arrows, circles, notes), Remove background (on-device subject cutout), Add a background (color, gradient, shadow), **Share Safely** (auto-blur faces, names, phone numbers, addresses, card numbers on a copy), Collage, Redact, Read QR code.
  2. **Video Ring** (while dragging a video): Compress to a target size (resolution or HEVC, estimate first), Trim and split, Video to GIF, Convert (MP4, MOV, GIF), Crop, Change speed (0.5× to 2×), Join clips, Save frames (stills), Remove sound, Extract audio (M4A, WAV), Batch convert.
  3. **Audio Ring** (while dragging audio): Convert (M4A, WAV, AIFF, FLAC, keeps original), Trim, Change speed (0.5× to 2×), Compress to a size (estimated first), Split, Join, Batch convert.
  4. **PDF Ring** (while dragging a PDF): Merge PDFs (ordered), Sign and fill (drawn signature, text, dates, ticks), Add/remove password, Convert (Word, Excel, JPG, etc.), Split, Organize pages (reorder, rotate, delete), Compress (size shown first), Make searchable (OCR on scanned pages), Page numbers, Pages to images, Copy all text.
  5. **Files & Apps Ring** (while dragging documents/spreadsheets/files/apps): Convert to PDF (Word, text, web pages), Float on screen (pin above all windows / File Shelf), Move with Undo, Copy To with Undo, AirDrop, Copy path or name, Rename, Duplicate, Zip, File info, Organize folder (preview + Undo), App Uninstaller (finds data, settings, caches, logs, shows sizes, moves to Trash).
  6. **Starter Ring** (`⌥⌘` anywhere, no file needed): Clipboard history (text, links, images, files, search, star, pause, paste queue), Screenshot (area, window, screen), **Focus** (blurs every other window, tucks menu bar & Dock), **Clean Keyboard** (locks all keys + optional trackpad for 30 s to 2 min, unlock by holding both `⌘`, auto-ends at 15 min), Keep Awake (1/3/8 hrs or lid closed, auto-stops on low battery/heat), Color picker (hex copied), Dark Mode toggle, Mission Control, Edge Music Player (Apple Music & Spotify, slide-out pill, draggable orb, lock-screen lyrics), Lock Screen, Mute, Emoji & Symbols picker.
  - *Custom slices & updates (`Verified` in v1.0-330):* Users can add apps, folders, and websites (fetches site favicon once) with custom icons, configure a single modifier-only shortcut (e.g., `⇧⌘`), and toggle "Follow the cursor".

- **Visual Design & Customization (`Verified` via live screenshots of `lumaring.app`):**
  - **5 Ring Styles:**
    - `Ring`: Classic segmented translucent circular wheel with crisp radial dividers, dark inner hub displaying the active action label, warm accent slice highlight on hover.
    - `Solar`: Detached dark center hub surrounded by 8 orbiting circular orbs; hovered orb highlights with glow/accent.
    - `Glass`: Dark translucent wedge wheel framed by a bright frosted-white inner center ring, with a bold solid/glossy wedge highlight on the active sector.
    - `Liquid`: Divider-free dark circular ring where the hovered wedge organically bulges outward like a glowing metaball/liquid lobe.
    - `Mono`: Minimal flat dark ring without wedge dividers, thin radial tick indicator on the rim, action title + action count ("8 actions") in the center.
  - **3 Materials:** `Clear` (clear glass), `Frosted` (soft frost), `Solid`.
  - **Accents:** `White`, `Champagne`, `Amber`, `Ice`, or any custom color.

- **Confirmed / Inferred Stack:**
  - `Verified`: Native macOS 14 Sonoma+ Apple Silicon app (distributed outside the Mac App Store due to sandbox limits on key/drag/Finder hooks); Sparkle auto-updater (`appcast.xml`, EdDSA signature); GitHub Releases hosting (`Luma-Ring-1.0-330.zip` at `19.24 MB`, `Luma-Ring.dmg` at `21.15 MB`); Polar as merchant of record; Cloudflare Worker fetching license key post-checkout; Astro static marketing site on GitHub Pages with Umami/Cloudflare Web Analytics/Datasite; LRCLIB for lyrics and iTunes Search API for YouTube Music cover art. Zero analytics, crash reporting, or tracking inside the desktop app.
  - `Inferred`: Swift / SwiftUI / AppKit (`NSPanel`, `CGEventTap`, `NSPasteboard.Name.drag`, `NSVisualEffectView` / `NSGlassEffectView` on macOS 26+); Apple system frameworks (`Vision` / `VisionKit` for OCR, background removal, face/PII detection, QR; `CoreImage` / `ImageIO` for image transforms; `PDFKit` for PDFs; `AVFoundation` / `VideoToolbox` for video/audio). This is the primary reason the bundle stays ~20 MB despite 100+ advertised tools.
  - `Unknown`: Exact PDF-to-Word/Excel conversion implementation (likely local LibreOffice/headless parser, HTML/RTF conversion, or custom Swift extractor) and exact mechanism for "no permissions required on macOS 27.3" (not publicly documented in detail on the landing page beyond mentioning "System & App Protection Override" for key-locking tools).

- **Pricing / Distribution (`Verified`):**
  - `$14` one-time (1 Mac), `$28` one-time (3 Macs, `$9.33/Mac`), `₹799` (India).
  - Includes 1 year of updates; app keeps working after 1 year, major versions may be paid upgrades.
  - No free trial; 14-day no-questions-asked refund policy via Polar.
  - Public homepage counter displayed `85 sold. In 30 countries.` on 2026-12-28.

- **What works well:**
  - Instant "drag + `⌥`" mental model eliminates context-switching into Preview/QuickTime/web converters.
  - Strong privacy positioning (0 uploads, offline-first, no account, no in-app analytics).
  - Non-destructive outputs with before-save size estimates and one-click Undo reduce user anxiety.
  - High-craft visual presentation (especially `Glass` and `Liquid` styles) drives strong organic shares on X.
  - One-time purchase beats subscription fatigue.

- **Gaps & user complaints (`Verified` + `Inferred`):**
  - **macOS Apple Silicon only (`Verified`):** Zero Linux or Windows support; Intel Macs explicitly marked unconfirmed.
  - **No free trial (`Verified`):** FAQ confirms users must buy upfront and email for a 14-day refund if it does not fit.
  - **Limited user extensibility (`Inferred`):** X replies (e.g., asking whether actions pull from installed apps) suggest users want dynamic/scriptable actions beyond a closed, developer-curated tool list.
  - **Broad scope surface (`Inferred`):** Bundling 100+ utilities ranging from PDF OCR to hardware keyboard locking and lock-screen lyrics raises maintenance cost and risks uneven polish on edge workflows (e.g., Excel-to-PDF sheet fixes noted in v1.0-330).
  - **Permission friction (`Verified`):** Pre-macOS 27.3 requires Accessibility and Automation (Finder, Music, Spotify, System Events) permissions, plus a one-time password prompt for lid-closed Keep Awake.
  - **Name disambiguation (`Verified`):** Unrelated to `potatoQi/LumaRing` on GitHub (an open-source Swift window/tab switcher) and unrelated to smart-ring wearables ("Luna Ring").

### Existing Alternatives

| Product / Repo | Platform | Positioning | Strengths | Weaknesses / Gaps | Link |
| --- | --- | --- | --- | --- | --- |
| Luma Ring | macOS 14+ (Apple Silicon) | Drag + `⌥` radial file & utility menu | 100+ offline tools, cohesive 5-style glass/liquid UI, `$14` one-time, ~20 MB bundle | macOS Apple Silicon only, no trial, closed-source, non-extensible tool internals | [lumaring.app](https://lumaring.app/) |
| Kando | Linux, macOS, Windows | Open-source cross-platform pie menu | Mature OSS ecosystem, customizable JSON menus, cross-platform | Built on Electron (heavier RAM/bundle), launcher/macro focus rather than local file-processing tools | [kando.menu](https://kando.menu/) |
| Pieoneer | macOS | Polished Mac App Store pie menu launcher | Clean native UX, app switching/launching, music controls | App/shortcut launcher only; no file conversion, PDF, or media pipeline | [Mac App Store](https://apps.apple.com/) |
| Radial (AppVerge) | macOS | Context-aware pie menu & macro editor | App-specific rings, Apple Shortcuts integration, community presets | macOS only, macro/shortcut focus rather than drop-to-process file toolkit | [appverge.net](https://appverge.net/) |
| Helix | macOS | Cursor-ring micro-tools | Clipboard history, pinned apps, music, notes, timers, AI triggers | macOS only, general utility ring rather than drag-a-file converter | [tryhelix.app](https://tryhelix.app/) |
| Dropover / Dropzone / Yoink | macOS | Floating drag-and-drop shelves (+ actions in Dropzone) | Best-in-class file staging/shelving during Finder drags | Rectangular shelf UI (not radial), macOS only | [Product Hunt](https://www.producthunt.com/) |

*(Note: Reddit/HN threads specifically reviewing `lumaring.app` were sparse beyond the developer's launch posts and X testimonials linked on the homepage; most generic search hits for "Luna Ring" refer to smart-ring hardware and are excluded here.)*

---

## 3. Honest Assessment & Differentiation

- **Target user & frequency of pain:** Developers, designers, creators, and Linux/Windows/multi-OS power users who resize/convert images, compress videos/PDFs, grab screenshots, paste clipboard history, or run quick file scripts multiple times per day.
- **Why this could succeed:**
  - There is a clear **cross-platform gap**: no polished, native GPU-accelerated radial *file-action* menu exists across Linux (Wayland/X11), Windows, and macOS.
  - Kando proves demand for cross-platform pie menus, while Luma Ring's X reception proves the aesthetic ("glass/liquid wheel under cursor") and local-file workflow resonate strongly.
  - Rune's native GPU pipeline (`rune-fx`, `rune-light`, analytic springs) is tailor-made for reproducing and exceeding Luma Ring's visual feel without Chromium/Electron bloat.
- **Why this could fail:**
  - **Scope explosion:** Trying to match 100+ features on Day 1 stalls the project indefinitely.
  - **Binary bloat:** Bundling FFmpeg, PDFium, LibreOffice, and ONNX models statically turns a snappy ~15 MB utility into a 300+ MB download.
  - **Wayland trigger mismatch:** Assuming "drag any file from any app + hold `⌥`" works identically on Linux Wayland will break; Wayland intentionally blocks global key/pointer/drag snooping for security.
  - **Pre-release framework churn:** Rune is `0.0.0-dev` on GitHub and moves rapidly with no stable crates.io semver release and no external PR acceptance policy.
- **Recommended differentiation angle:** Ship a **fast, native Rust + GPU radial file & action ring** featuring 2–3 jaw-dropping visual styles (`Ring`, `Glass`, `Liquid`), **12–15 rock-solid local tools** (non-destructive, live estimates, Undo), and a **first-class declarative Plugin / Shell / App Action Registry** (`rings.toml`) so users can drop any custom CLI command, script, folder, URL, or app into any contextual ring.

---

## 4. Feature Breakdown & Scope Cut

### Core Loop (MVP — Build First)
- [ ] **Windowless background daemon & system tray** (`App::windowless`, `Tray`) with instant toggleable radial overlay (`OverlaySpec`).
- [ ] **Reliable summon triggers:**
  - Global hotkey and/or modifier double-press hold (`App::global_shortcut`, `App::global_double_press`) for Starter Ring.
  - CLI summon (`myring <file_paths...>`) so file managers/scripts can pop the contextual ring directly at the cursor with selected files.
  - Direct drag-and-drop onto open ring wedges (`El::on_drop_files` across AppKit, Windows OLE, Wayland `wl_data_device`).
  - Cursor-anchored opening (`AtPointer` on macOS/Windows/X11; compositor IPC fallback e.g. Hyprland cursor query or centered fallback on Wayland).
- [ ] **Context-aware ring router:** Auto-selects ring by file MIME/extension (`Images`, `Video`, `Audio`, `PDF`, `Files`, `Starter`).
- [ ] **Signature GPU visual engine (2–3 styles):** `Ring`, `Glass`, and `Liquid` (hover bulge lobe), plus `Clear` / `Frosted` / `Solid` materials and accent color picker, animated with analytic springs.
- [ ] **12–15 high-frequency local tools (non-destructive copy-save, worker pool, toast with Reveal + Undo):**
  - *Images:* Convert (`PNG`/`JPG`/`WebP`/`AVIF`), Compress (quality + estimated size preview), Resize, Crop, QR code decode.
  - *PDF:* Merge, Split/Extract pages, Compress, Pages-to-Images, Extract text.
  - *Video/Audio (via system/detected `ffmpeg`):* Compress to target size, Trim, Video-to-GIF, Extract audio (`MP3`/`M4A`/`WAV`).
  - *Files:* Move/Copy to favorite folders (with Undo), Zip/Archive, Copy path/filename, Rename, File info.
  - *Starter:* Clipboard history (text/links/images), Screenshot/Color picker launcher, Custom App/URL/Shell-command slices.

### Supporting Features (V1 — After Core Works)
- [ ] Remaining visual styles (`Solar`, `Mono`), visual slice editor, and custom icon/favicon picker.
- [ ] **Floating File Shelf / Pin on Screen** (`OverlaySpec` + `El::drag_out`).
- [ ] PDF Sign & Fill + password protect; image annotate + manual redact; folder auto-organize (preview + Undo).
- [ ] **Optional downloadable local AI packs** (ONNX background removal, OCR, Share Safely face/PII blur) kept outside the base binary so core stays lightweight.
- [ ] OS-native **drag + modifier peek** shims where supported (macOS `CGEventTap` + `NSPasteboard.Name.drag`; Windows `WH_KEYBOARD_LL` + OLE `DragEnter` probe).
- [ ] Packaging & auto-update (`rune bundle`, AUR/AppImage/DMG/MSI, signed releases).

### Explicitly Out of Scope (Not in MVP)
- **Clean Keyboard** (hardware keyboard/trackpad locking; requires privileged OS input interception).
- **Lid-Closed Keep Awake** (requires `pmset`/sudo or systemd-logind overrides with thermal/battery liability).
- **Focus Mode** (blurring all other OS windows and hiding Dock/menu bar).
- **App Uninstaller & leftover scanner** (deeply OS-specific and high risk of deleting user data).
- **Edge Music Player & Lock-Screen Lyrics** (separate product category + external LRCLIB/Spotify/Apple Music API maintenance).
- **AirDrop** (Apple-proprietary) and **Word/Excel ↔ PDF** (requires bundling LibreOffice or heavy headless office engines).

---

## 5. Architecture & Stack Recommendation

### Rune (`anomalyco/rune`) Technical Verification Matrix

Verified directly against `anomalyco/rune` `dev` (`0d37cf922cfc`, 2026-12-28):

| Capability | macOS | Windows | Linux (Wayland / Hyprland / wlroots) | Linux (GNOME Wayland) | Linux (X11) |
| --- | --- | --- | --- | --- | --- |
| Transparent always-on-top overlay | ✓ (`NSPanel`) | ✓ (`WS_EX_NOACTIVATE`) | ✓ (`wlr-layer-shell`) | — (toplevel/XWayland fallback) | ✓ (override-redirect) |
| Cursor-anchored placement (`AtPointer`) | ✓ | ✓ | — (last Rune surface or center; use IPC) | — | ✓ |
| Continuous follow (`FollowPointer`) | ✓ | ✓ | — (degrades to `AtPointer`) | — | ✓ |
| Overlay incoming file drop (`on_drop_files`) | ✓ (AppKit) | ✓ (OLE) | ✓ (`wl_data_device` shared) | — (limited fallback) | ✓ (XDND) |
| Overlay outgoing drag (`drag_out`) | ✓ | ✓ | ✓ (`wl_data_source`) | — | ✓ |
| Global shortcuts / modifier double-press | ✓ (Carbon) | ✓ (`RegisterHotKey`) | ✓ (`xdg-desktop-portal`) | ✓ (`xdg-desktop-portal`) | ✓ (passive grab) |
| Global desktop pointer (`observe_desktop_pointer`) | ✓ (`NSEvent`) | ✓ (`WH_MOUSE_LL`) | — (`Unsupported`) | — (`Unsupported`) | ✓ (`XI2` raw) |
| Native backdrop blur / glass | ✓ (`NSVisualEffectView`/`NSGlassEffectView`) | ✓ (DWM opt-in) | ✓ (`ext_background_effect_v1`/KDE blur) | — (depends on compositor) | — |
| Drag + modifier peek *before* drop | — (needs thin native shim) | — (needs thin native shim) | — (blocked by Wayland security model) | — | — (needs custom shim) |

**Key Rune Graphics Findings (`Verified`):**
- **License & Activity:** MIT license, 15,159 stars, 711 forks, actively updated daily on `dev` (`0d37cf922cfc` on 2026-12-28). Zero vendored crates, no `[patch.crates-io]` required.
- **Shaders & Effects:** `rune-fx` provides composable GPU effects (glow, pulses, aurora, grain, distortion, fluted glass, **metaballs**, **liquid metal**), and `rune-light` provides real-time 2D SDF lighting, soft shadows, bevel normals, GGX specular highlights, and glass rendering.
- **Headless Agent Verification:** Every debug build includes `--snap`, `--tree`, `--script`, `--strip`, and `--video`, making visual iteration on ring geometry and shaders fast and deterministic.
- **Important Caveat:** Pin a specific `dev` git commit SHA across all workspace crates. Note that Rune's maintainers state they do not accept external PRs (file issues instead).

### Recommended Stack (Option A — Rust + Anomaly Rune)
- **Client / UI / Graphics / Overlay:** `rune` (pinned `dev` rev) + `rune-motion`, `rune-fx`, `rune-light`, `rune-kit` (for Settings/Undo/Clipboard panels), `rune-notify`.
- **Media & File Processing (background worker pool via `rune::task::spawn`):**
  - *Images:* Pure-Rust crates (`image`, `fast_image_resize`, `oxipng`, `webp` / `jpegli`, `rqrr` for QR).
  - *PDF:* `lopdf` (structural merge/split/metadata) and optionally `pdfium-render` or system `qpdf`/`pdftoppm` for rasterization and compression (decide after license/size spike).
  - *Video & Audio:* External/detected `ffmpeg` CLI sidecar (avoids LGPL/GPL static linking, keeps base binary tiny, unlocks hardware encoding: VA-API, VideoToolbox, NVENC).
- **Storage / Config / Sync:** Local-only. SQLite (`rusqlite`) for clipboard history and Undo log; TOML (`~/.config/<app>/rings.toml`) for ring layouts, custom user commands, and Look presets. Zero backend required for MVP.
- **Thin OS Trigger Shims (isolated behind a `shell_bridge` module):**
  - *Linux Wayland (Hyprland/Sway):* Optional compositor IPC cursor lookup (e.g., `hyprctl -j cursorpos`) for exact `AtPointer` placement; `xdg-desktop-portal` GlobalShortcuts.
  - *macOS (V1):* Optional `NSPasteboard(name: .drag)` + modifier tap for Luma Ring's exact "drag + `⌥`" experience.
  - *Windows (V1):* Optional `WH_KEYBOARD_LL` + pointer-spawned OLE drop target.
- **Distribution:** `rune bundle` for app packages; GitHub Releases (AppImage/AUR on Linux, notarized DMG on macOS, MSI/NSIS on Windows).
- **Why this fits:** Directly matches the user's goal of native Rust performance and GPU-quality `Glass` / `Liquid` ring visuals while preserving clean separation between overlay UI and off-thread file workers.

### Viable Alternatives
- **Option B — Native Swift + AppKit / Metal (macOS-only):** Pick this if you only care about macOS and want ~20 MB parity with Luma Ring's Vision/PDFKit/AVFoundation/AirDrop features without cross-platform media/AI engineering.
- **Option C — C++/Qt Quick (Linux/Omarchy-only) or Tauri + Rust + WebGL/Canvas (Cross-Platform Stable):** Pick Qt Quick if targeting exclusively Omarchy/Linux with mature Wayland tooling and native QML shaders; pick Tauri if Rune's `0.0.0-dev` churn feels too risky and you prefer stable crates.io dependencies (at the cost of WebView inconsistencies and heavier RAM/overlay behavior).

### High-Level Data Model & Boundaries

- **Core Entities:**
  - `RingDefinition`: `id`, `name`, `match_rule` (extensions / MIME prefixes / `Starter`), `style_override`, `slices: Vec<SliceAction>`.
  - `SliceAction`: `id`, `label`, `icon`, `kind` (`BuiltIn(ToolId)` | `ShellCommand { cmd, args_template }` | `AppLaunch` | `Url` | `FolderTarget { path, mode }`), `hotkey_digit`.
  - `FileContext`: `paths: Vec<PathBuf>`, `detected_category`, `total_bytes`, `source_trigger`.
  - `JobSpec` / `JobProgress`: `job_id`, `tool`, `inputs`, `params`, `estimated_output_bytes`, `progress`, `status`.
  - `UndoEntry`: `id`, `timestamp`, `action`, `created_outputs`, `moved_pairs`.
  - `ClipboardEntry`: `id`, `kind` (text/link/image/file), `payload_ref`, `pinned`, `copied_at`.
  - `LookConfig`: `style` (`Ring` | `Solar` | `Glass` | `Liquid` | `Mono`), `material` (`Clear` | `Frosted` | `Solid`), `accent_rgba`, `radius`, `follow_cursor`.
- **System Boundaries & State Machine:**
  - Strict invariant (matching Rune's `SKILL.md`): **Zero file I/O, image decoding, or ffmpeg calls on the UI thread.**
  - Model modal phases with `rune::machine`: `Hidden -> Summoned -> HoveringSlice(idx) -> DropTargetActive -> Executing(job_id) -> ToastFeedback(undo_id)`.

```mermaid
flowchart LR
  T["Trigger (Hotkey / Drag / CLI)"] --> R["Context Router (MIME / Extension)"]
  R --> O["Rune GPU Radial Overlay (AtPointer + Springs + Liquid/Glass Shader)"]
  O --> W["Background Worker Pool (Image / PDF / FFmpeg / User Shell)"]
  W --> S["Non-Destructive Save + SQLite Undo Log"]
  S --> N["Toast Feedback (Reveal / Undo)"]
```

---

## 6. Risks, Constraints & Phase 0 Spikes

| Risk / Unknown | Impact | How to De-Risk (Phase 0 Spike) |
| --- | --- | --- |
| Wayland global cursor & drag+modifier trigger gap | High | Test `OverlaySpec` + `wlr-layer-shell` + `wl_data_device` drop + Hyprland cursor IPC + `xdg-desktop-portal` shortcut on target Linux compositor. |
| Rune `0.0.0-dev` churn & no external PR policy | High/Med | Pin exact `rev` (`0d37cf922cfc`), run `rune doctor` and existing `overlay-lab`, `drop-files`, `lab` examples; isolate Rune types behind a thin `shell_bridge` module. |
| Circular hit-testing vs rectangular `OverlayInput::Regions` | Med | Use a square overlay region while active with `atan2` + radial distance (`r_inner <= r <= r_outer`) inside `El` handlers; dismiss on outside click/Escape. |
| Wayland layer-shell recreate latency on show | Med | Measure cold vs warm summon latency on Wayland with `rune::warm_gpu_cache` and `Liquid` shader active (target < 50 ms perceived bloom). |
| `Liquid` / `Glass` visual parity & cross-platform blur | Med | Prototype `Ring`, `Glass`, and `Liquid` (SDF metaball bulge via `Compositor`/`El::effect` + `rune-light`/`rune-fx` + `WindowBackdrop::Blur`) and inspect via `--snap` / `--strip`. |
| Tool backend binary size & licensing (`ffmpeg`, PDF, AI) | Med | Validate pure-Rust image crates + `lopdf` + external `ffmpeg` detection so core binary stays < 25 MB and license-clean. |

---

## 7. Phased Bootstrap Plan

- **Phase 0 — Spike & Visual Proof-of-Feel (2–3 days):**
  Pin Rune `dev`, build a minimal throwaway probe verifying (a) transparent circular ring rendering, analytic spring bloom, and `atan2` sector hover, (b) `Liquid` metaball bulge + glass blur, (c) overlay incoming file drop + hotkey/double-press summon + cursor placement on the primary OS, and (d) headless `--snap` parity checks.
- **Phase 1 — Core Radial Engine & First 2 Rings (1–2 weeks):**
  Build windowless tray app, `rune::machine` state machine, 2 styles (`Ring` + `Liquid` or `Glass`) with material/accent config, Context Router, async job runner with toast + Undo, **Images Ring** (Convert, Compress with estimate, Resize, Crop), and **Files Ring** (Move/Copy with Undo, Zip, Copy Path, Custom Shell/App slice).
- **Phase 2 — Full MVP Tool Suite (1–2 weeks):**
  Add **PDF Ring** (Merge, Split, Compress, Pages-to-Images), **Video/Audio Ring** (`ffmpeg`: Compress, Trim, Video-to-GIF, Extract Audio), and **Starter Ring** (Clipboard History, Screenshot/Color Picker triggers, declarative `rings.toml` editor).
- **Phase 3 — V1 Polish, Shelf & Distribution (1–2 weeks):**
  Add `Solar` & `Mono` styles, Floating File Shelf (`OverlaySpec` + `drag_out`), optional downloadable ONNX AI packs (background removal, OCR, Share Safely), macOS/Windows drag+modifier native shims if targeting those OSes, packaging (`rune bundle`, AUR/AppImage/DMG/MSI), and release automation.

---

## 8. Open Questions for You

1. **Primary OS target:** Do you want to build for **Linux (Wayland/Hyprland)** first, **macOS** first, or **cross-platform (Linux + macOS + Windows)** from Day 1? (This decides the trigger strategy and Phase 0 spike immediately.)
2. **Tool scope vs. extensibility:** Should **built-in file tools** (images, PDF, video/audio via FFmpeg) come first, or should **custom user actions/scripts/apps + clipboard** take priority alongside a leaner built-in set?
3. **Goal & distribution:** Is this a **personal daily-driver tool**, an **open-source GitHub project**, or a **commercial paid app** like Luma Ring?
