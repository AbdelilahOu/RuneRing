# RuneRing Engineering Progress

- **Linear Project:** `P-PER-14` (synced locally while Linear MCP is disabled)
- **Pinned Rune Rev:** `0d37cf922cfc` (`https://github.com/anomalyco/rune`)

## Phase 0: Technical Spike & Visual Proof-of-Feel ✅

| Issue | Title | Status | Branch / Commits | Notes |
| --- | --- | --- | --- | --- |
| `PER-115` | Scaffold Rust + Rune workspace (pinned dev rev) & `shell_bridge` abstraction | **Done** | `0af652c` (merged to `main`) | `Cargo.toml` workspace (`runering-core`, `runering-bridge`, `runering-app`), zero `[patch.crates-io]`, `RadialGeometry::hit_test`, `OverlayPhase` state transitions, `ShellBridge` trait |
| `PER-116` | Spike transparent radial overlay, spring bloom, Ring/Glass/Liquid shader & headless `--snap` | **Done** | `0eb135a` (merged to `main`) | `spikes/radial-overlay` with `Ring`/`Glass`/`Liquid` GPU visuals (`rune-fx` + `Shape::fill_path_gradient_with` + `Spring` bloom), 8/8 geometry tests, visually verified `--snap` + `--tree` + `--strip` |
| `PER-117` | Spike Wayland/Hyprland cursor summon, global hotkey/CLI trigger & `wl_data_device` file drop | **Done** | `0af652c` (merged to `main`) | `HyprlandCursorProvider` (`hyprctl -j cursorpos`), `SummonIpc` Unix socket with stale socket recovery, `App::global_shortcut_named`, `El::on_drop_files` / `on_drop_hover` |

### Key Phase 0 Architectural Findings
1. **Wayland GlobalShortcuts:** `App::global_shortcut_named` binds chords via `xdg-desktop-portal`, while `App::global_double_press` reports `ShortcutError::Unsupported` on Wayland (`WaylandBridge::capabilities().modifier_double_press = false`). Shortcut handlers are non-capturing `fn(&mut S, &mut Tx)`, so handles live inside `S`.
2. **`rune-fx` & `rune-light` on Transparent Overlays:** `FxRenderer` (`El::effect(MARK)`) preserves alpha transparency (`clear = [0.0; 4]`) and works cleanly in headless `--snap` and `--strip`. `GlowParams` needs `occlusion = 0.0` in an underlay slot behind vector wedges. `rune-light`'s `GlassRenderer` refracts an opaque in-window texture rather than the Wayland compositor desktop, so transparent overlays use `El::backdrop_blur` + `rune-fx` aura/rim glow + vector specular highlights, while `GlassRenderer` presets are reserved for in-window Look previews.
3. **Headless Mode Guard:** Check for Rune headless CLI flags (`--snap`, `--tree`, `--strip`, etc.) before binding the single-instance Unix socket or tray so headless renders run cleanly without a live compositor.

## Phase 1: Core Radial Engine, Images & Files Rings

| Issue | Title | Status | Branch / Commits | Notes |
| --- | --- | --- | --- | --- |
| `PER-118` | Windowless tray daemon, `rune::machine` state machine & Context Router | Ready | — | Plan in `docs/superpowers/plans/2026-12-28-phase-1-core-radial-engine.md` |
| `PER-119` | Radial Look engine (Ring, Glass, Liquid styles + Clear/Frosted/Solid + accents) | Ready | — | Fold `spikes/radial-overlay` into `crates/runering-app/src/radial/` |
| `PER-120` | Async worker pool, non-destructive save pipeline, SQLite Undo log & toast notifications | Ready | — | Planned |
| `PER-121` | Images Ring (Convert, Compress w/ size estimate, Resize, Crop, QR decode) | Ready | — | Planned |
| `PER-122` | Files Ring (Move/Copy w/ Undo, Zip, Copy Path, Rename) & `rings.toml` custom actions | Ready | — | Planned |

## Phase 2 & 3 (Backlog)

- `PER-123`: PDF Ring
- `PER-124`: Video & Audio Ring via FFmpeg sidecar
- `PER-125`: Starter Ring (Clipboard History, Screenshot/Color Picker, Settings UI)
- `PER-126`: V1 Polish (`Solar`/`Mono`, Floating File Shelf, OS shims, packaging)
