# Phase 0: Technical Spike & Visual Proof-of-Feel Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Prove RuneRing's core technical and visual feasibility on Linux Wayland/Hyprland: pinned Rust + Rune workspace with `shell_bridge` (`PER-115`), Wayland/Hyprland cursor IPC + hotkey/CLI summon + `wl_data_device` file drop (`PER-117`), and a transparent GPU radial overlay with spring bloom, `atan2` hit-testing, `Ring`/`Glass`/`Liquid` visual proofs, and headless `--snap` + `--strip` verification (`PER-116`).

**Architecture:** Two conflict-free parallel worktrees off `main`:
- **Track A (`feat/PER-115-117-workspace-bridge`):** Root Rust workspace (`Cargo.toml`, `crates/runering-core`, `crates/runering-bridge`, `crates/runering-app` skeleton) + `shell_bridge` abstraction + Hyprland `hyprctl -j cursorpos` parser + single-instance Unix socket CLI summon + Rune overlay `on_drop_files` / `global_shortcut` spike.
- **Track B (`feat/PER-116-radial-overlay-spike`):** Standalone prototype crate (`spikes/radial-overlay`) pinned to the exact same Rune `rev = "0d37cf922cfc"`, proving transparent circular radial rendering, analytic spring bloom (`rune::Spring`), `atan2` radial hit-testing, `Ring` / `Glass` / `Liquid` visual styles (`rune-fx` / `rune-light`), and headless `--snap`, `--tree`, and `--strip` renders.
- **Integration:** Merge both tracks into `main`, fold the radial renderer into `crates/runering-app`, and verify workspace tests + headless renders.

**Tech Stack:** Rust (`1.101.0`, edition `2021`), Anomaly Rune (`git = "https://github.com/anomalyco/rune"`, `rev = "0d37cf922cfc"`), `rune-fx`, `rune-light`, `serde`, `serde_json`.

**Spec:** `docs/superpowers/specs/2026-12-28-runering-design.md`

## Global Constraints

- Every Rune git dependency MUST use `git = "https://github.com/anomalyco/rune"` and `rev = "0d37cf922cfc"`. Zero `[patch.crates-io]` entries.
- Zero file I/O or subprocess execution on the UI thread (use `rune::task::spawn` or background threads + `AppHandle::update` / `OverlayHandle::update`).
- Modal states MUST use an explicit enum (`Hidden`, `Summoned`, `HoveringSlice(usize)`, `DropTargetActive`, `Executing(u64)`, `ToastFeedback(u64)`) compatible with `rune::machine`.
- All OS-specific cursor/hotkey/overlay hooks live behind `runering-bridge::ShellBridge`.
- Local pinned Rune reference checkout is available at `/home/abdelilah/.gemini/antigravity-cli/brain/95889194-bd91-4254-a000-ee3f2bbfe3a4/scratch/rune-ref` — inspect `skills/rune/SKILL.md`, `docs/api-index.md`, and `examples/{overlay-lab,drop-files,lab,background,glass-card}` before writing Rune API calls.

## Review Focus

- `hyprctl -j cursorpos` missing, non-zero exit, or malformed JSON must return `Ok(None)` / typed fallback error and fall back cleanly to centered placement without panicking.
- Stale Unix domain socket at `$XDG_RUNTIME_DIR/runering.sock` (after an unclean crash) must be detected (`ConnectionRefused`), removed, and rebound cleanly on daemon start.
- `atan2` radial hit-testing at exact boundaries (`0°`, `360°`, negative angles, `r == R_inner`, `r == R_outer`, `N == 0` slices) must never panic or produce out-of-bounds slice indices.
- `OverlayInput::Regions` vs `OverlayInput::All` on transparent circular overlays must dismiss on outside click / `Escape` and never trap desktop input after hiding.
- Headless `--snap`, `--tree`, and `--strip` invocations must exit `0` without requiring a live Wayland compositor or spawning system tray / daemon sockets.

---

### Task 1 (`PER-115` + `PER-117`, Subagent A): Workspace Scaffold, `shell_bridge`, Hyprland Cursor IPC, CLI Summon & File Drop Spike

**Worktree:** `.worktrees/PER-115-117` on branch `feat/PER-115-117-workspace-bridge`

**Files:**
- Create: `Cargo.toml` (workspace root, pinned Rune `rev = "0d37cf922cfc"`, zero `[patch.crates-io]`)
- Create: `crates/runering-core/Cargo.toml`
- Create: `crates/runering-core/src/lib.rs` (core types: `RingCategory`, `RingStyle`, `RingMaterial`, `AccentColor`, `OverlayPhase`, `RadialGeometry`, `hit_test_slice`)
- Create: `crates/runering-bridge/Cargo.toml`
- Create: `crates/runering-bridge/src/lib.rs` (`ShellBridge` trait, `CursorPos`, `SummonRequest`, `PlatformCapabilities`)
- Create: `crates/runering-bridge/src/wayland.rs` (`HyprlandCursorProvider`, `parse_hyprctl_cursorpos`, Unix socket single-instance server/client `SummonIpc`)
- Create: `crates/runering-app/Cargo.toml`
- Create: `crates/runering-app/src/main.rs` (minimal Rune overlay harness with `on_drop_files`, `on_drop_hover`, `OverlaySpec`, CLI `--summon` / headless `--snap` & `--tree` smoke test)
- Test: `crates/runering-core/tests/radial_math.rs`
- Test: `crates/runering-bridge/tests/wayland_ipc.rs`

**Interfaces:**
- Produces:
  - `runering_core::RadialGeometry::hit_test(&self, dx: f32, dy: f32, slice_count: usize) -> HitResult` (`CenterHub`, `Slice(usize)`, `Outside`)
  - `runering_bridge::CursorPos { x: f32, y: f32 }`
  - `runering_bridge::parse_hyprctl_cursorpos(json: &str) -> Result<CursorPos, BridgeError>`
  - `runering_bridge::SummonRequest { paths: Vec<PathBuf>, cursor: Option<CursorPos> }`
  - `runering_bridge::SummonIpc::bind(socket_path: &Path) -> Result<Self, BridgeError>` (handles stale socket cleanup)
  - `runering_bridge::SummonIpc::send(socket_path: &Path, req: &SummonRequest) -> Result<(), BridgeError>`

- [ ] **Step 1: Write failing unit tests in `runering-core` (`hit_test` boundary cases including `0°`, `360°`, `r == R_inner`, `r == R_outer`, `slice_count == 0`) and `runering-bridge` (`parse_hyprctl_cursorpos` valid/malformed JSON, `SummonIpc` round-trip + stale socket recovery)**
- [ ] **Step 2: Scaffold workspace `Cargo.toml` + `runering-core` + `runering-bridge` + `runering-app` with Rune pinned to `rev = "0d37cf922cfc"`**
- [ ] **Step 3: Implement `RadialGeometry`, `ShellBridge`, `HyprlandCursorProvider`, `SummonIpc`, and `runering-app` drop-target + global-shortcut/overlay spike**
- [ ] **Step 4: Run `cargo test --workspace` and headless `cargo run -p runering-app -- --snap ... --tree ...` to verify compilation, unit tests, and headless rendering**
- [ ] **Step 5: Commit with `PER-115` and `PER-117` references**

---

### Task 2 (`PER-116`, Subagent B): Transparent Radial Overlay Prototype, Spring Bloom, `Ring`/`Glass`/`Liquid` Shaders & Headless `--snap` + `--strip`

**Worktree:** `.worktrees/PER-116` on branch `feat/PER-116-radial-overlay-spike`

**Files:**
- Create: `spikes/radial-overlay/Cargo.toml` (standalone crate pinned to `git = "https://github.com/anomalyco/rune", rev = "0d37cf922cfc"`, `rune`, `rune-fx`, `rune-light`)
- Create: `spikes/radial-overlay/src/geometry.rs` (`atan2` radial hit-test, sector arc math, label anchor positions)
- Create: `spikes/radial-overlay/src/styles.rs` (`RingStyle::{Ring, Glass, Liquid}`, `RingMaterial::{Clear, Frosted, Solid}`, `AccentColor`, scene presets)
- Create: `spikes/radial-overlay/src/main.rs` (transparent circular radial overlay with `rune::Spring` bloom, pointer move `atan2` hover, Escape dismiss, scenes `ring`, `glass`, `liquid`, `bloom`, and headless `--snap` / `--strip` / `--tree` support)
- Test: `spikes/radial-overlay/tests/geometry.rs`

**Interfaces:**
- Produces:
  - Self-contained radial rendering modules (`geometry.rs`, `styles.rs`) cleanly structured for direct integration into `crates/runering-app/src/radial/`
  - Verified headless renders in `spikes/radial-overlay/artifacts/` (or scratch): `ring.png`, `glass.png`, `liquid.png`, `bloom_strip.png`, `tree.json`

- [ ] **Step 1: Inspect `rune-ref/skills/rune/SKILL.md` and `examples/{overlay-lab,lab,glass-card}` for verified `El`, `Spring`, `rune-fx`, `rune-light`, and `OverlaySpec` APIs**
- [ ] **Step 2: Write failing unit tests for radial `atan2` hit-testing and sector anchor calculation**
- [ ] **Step 3: Implement `geometry.rs`, `styles.rs`, and `main.rs` with scenes for `ring`, `glass`, `liquid`, and spring bloom**
- [ ] **Step 4: Run `cargo test --manifest-path spikes/radial-overlay/Cargo.toml` and headless `--snap` (all 3 styles), `--tree`, and `--strip` (bloom animation)**
- [ ] **Step 5: Commit with `PER-116` reference**

---

### Task 3 (Integration & Verification): Merge Phase 0 Tracks, Integrate Radial Engine into `runering-app`, Update `docs/PROGRESS.md`

- [ ] **Step 1: Review both worktrees against spec & global constraints**
- [ ] **Step 2: Merge `feat/PER-115-117-workspace-bridge` and `feat/PER-116-radial-overlay-spike` into `main` (and integrate `radial` module into `crates/runering-app`)**
- [ ] **Step 3: Run full `cargo test --workspace` + headless `--snap` / `--tree` / `--strip` verification on `runering-app`**
- [ ] **Step 4: Clean up `.worktrees/` and update `docs/PROGRESS.md`**
