# Phase 1: Core Radial Engine, Images & Files Rings Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build RuneRing's production core: windowless tray daemon, `rune::machine` state machine, Context Router, full Look engine (`Ring`/`Glass`/`Liquid` + materials + accents), async worker pool with SQLite Undo + toasts, Images Ring, and Files Ring with `rings.toml` extensibility (`PER-118` to `PER-122`).

**Architecture:** `runering-core` holds pure domain logic (Context Router, `rings.toml` schema, `LookConfig`, radial math, state machine transitions). `runering-workers` runs all file/image/SQLite operations off the UI thread and returns `JobProgress`/`UndoEntry`. `runering-app` wires `App::windowless`, `Tray`, `rune::machine`, `OverlaySpec`, and toast notifications via `runering-bridge`.

**Tech Stack:** Rust (edition 2021+), Anomaly Rune (`dev` rev `0d37cf922cfc`), `serde` + `toml`, `rusqlite` (bundled), `image`, `fast_image_resize`, `oxipng`, `rqrr`, `zip`.

**Spec:** `docs/superpowers/specs/2026-12-28-runering-design.md`

## Global Constraints

- Every Rune git dependency MUST use `git = "https://github.com/anomalyco/rune"` and `rev = "0d37cf922cfc"`. Zero `[patch.crates-io]`.
- Zero file I/O, image decoding, SQLite queries, or subprocess execution on the UI thread (`rune::task::spawn` + `Waker` only).
- Modal states MUST use `rune::machine`: `Hidden -> Summoned -> HoveringSlice(usize) -> DropTargetActive -> Executing(JobId) -> ToastFeedback(UndoId)`.
- All OS-specific summon/cursor/overlay hooks live in `runering-bridge`.
- Non-destructive copy-save by default; every created or moved path is recorded in SQLite `UndoEntry`.
- Visual changes MUST be verified headlessly with `--snap` and `--tree`.

## Review Focus

- Mixed file selections (e.g., 1 PNG + 1 PDF) must route cleanly to `Files` ring instead of panicking or misrouting to `Images`.
- Missing, unreadable, or symlinked input paths passed via CLI summon or DnD must surface a toast error without crashing the daemon.
- Colliding output filenames (e.g., `photo_compressed.jpg` already exists) must auto-increment (`photo_compressed_2.jpg`) and never overwrite user files.
- Corrupt or partially invalid `~/.config/runering/rings.toml` must fall back to built-in defaults and emit a clear warning rather than failing startup.
- Clicking Undo after the user manually deleted or moved the generated output must handle `NotFound` gracefully and report partial/already-reverted status.

---

### Task 1 (`PER-118`): Windowless Tray Daemon, `rune::machine` State Machine & Context Router

**Files:**
- Create: `crates/runering-core/src/router.rs`
- Create: `crates/runering-core/src/state.rs`
- Modify: `crates/runering-app/src/main.rs`
- Test: `crates/runering-core/tests/router_and_state.rs`

**Interfaces:**
- Consumes: `runering_bridge::ShellBridge`, `runering_bridge::SummonEvent`
- Produces: `RingCategory`, `route_files(&[PathBuf]) -> RingCategory`, `OverlayPhase` (`Hidden`, `Summoned`, `HoveringSlice(usize)`, `DropTargetActive`, `Executing(JobId)`, `ToastFeedback(UndoId)`), `OverlayEvent`

- [ ] **Step 1: Write failing unit tests for `route_files` and state transitions**
  - Test empty slice -> `Starter`, homogeneous images -> `Images`, video -> `Video`, audio -> `Audio`, pdf -> `Pdf`, mixed PNG+PDF -> `Files`, uppercase extensions `.JPG`/`.PDF`, missing/broken path handling.
  - Test `OverlayPhase` transitions: `Hidden -> Summoned -> HoveringSlice(2) -> Executing(job) -> ToastFeedback(undo) -> Hidden`, plus `Escape` from any active phase -> `Hidden`.
- [ ] **Step 2: Run `cargo test -p runering-core` and verify failure**
- [ ] **Step 3: Implement `route_files` in `router.rs` and `rune::machine` state model in `state.rs`**
- [ ] **Step 4: Wire `App::windowless` + `Tray` + `SummonEvent` listener in `runering-app`**
- [ ] **Step 5: Run `cargo test --workspace` and commit (`feat(PER-118): tray daemon, state machine & context router`)**

---

### Task 2 (`PER-119`): Radial Look Engine (`Ring`, `Glass`, `Liquid` + Materials + Accents)

**Files:**
- Create: `crates/runering-core/src/look.rs`
- Create: `crates/runering-app/src/radial/look_renderer.rs`
- Test: `crates/runering-core/tests/look_config.rs`

**Interfaces:**
- Consumes: `RingStyle` (`Ring`, `Glass`, `Liquid`), `RingMaterial` (`Clear`, `Frosted`, `Solid`), `AccentColor` (`White`, `Champagne`, `Amber`, `Ice`, `Custom(u32)`), `LookConfig`
- Produces: `render_ring_style(look: &LookConfig, state: &RingRenderState) -> El`

- [ ] **Step 1: Write failing tests for `LookConfig` TOML serde, accent hex parsing, and material alpha/blur tokens**
- [ ] **Step 2: Run `cargo test -p runering-core` and verify failure**
- [ ] **Step 3: Implement `LookConfig` and GPU renderer variants (`Ring`, `Glass`, `Liquid`) using `rune-fx` / `rune-light` / `rune-motion`**
- [ ] **Step 4: Run headless `--snap` across all 3 styles × 3 materials and inspect PNGs + `--tree`**
- [ ] **Step 5: Commit (`feat(PER-119): radial Look engine with Ring, Glass, Liquid styles`)**

---

### Task 3 (`PER-120`): Async Worker Pool, Non-Destructive Save, SQLite Undo Log & Toasts

**Files:**
- Create: `crates/runering-workers/Cargo.toml`
- Create: `crates/runering-workers/src/lib.rs`
- Create: `crates/runering-workers/src/save.rs`
- Create: `crates/runering-workers/src/undo.rs`
- Create: `crates/runering-workers/src/runner.rs`
- Test: `crates/runering-workers/tests/save_and_undo.rs`

**Interfaces:**
- Consumes: `JobSpec`, `JobId`, `UndoId`
- Produces: `unique_sibling_path(input: &Path, suffix: &str, ext: &str) -> PathBuf`, `UndoStore::record(&self, entry: &UndoEntry) -> Result<UndoId>`, `UndoStore::revert(&self, id: UndoId) -> Result<RevertReport>`, `WorkerPool::submit(spec: JobSpec, waker: Waker) -> JobHandle`

- [ ] **Step 1: Write failing tests for `unique_sibling_path` (collision auto-increment `_2`, `_3`), SQLite `UndoStore` record + revert (created files deleted, moved files restored, missing file handled gracefully)**
- [ ] **Step 2: Run `cargo test -p runering-workers` and verify failure**
- [ ] **Step 3: Implement `save.rs`, `undo.rs` (SQLite), and `runner.rs` (off-UI-thread execution)**
- [ ] **Step 4: Wire toast notifications (`rune-notify` / overlay toast with Reveal + Undo actions) in `runering-app`**
- [ ] **Step 5: Run `cargo test --workspace` and commit (`feat(PER-120): async worker pool, non-destructive save & SQLite undo`)**

---

### Task 4 (`PER-121`): Images Ring (Convert, Compress w/ Size Estimate, Resize, Crop, QR Decode)

**Files:**
- Create: `crates/runering-workers/src/tools/images.rs`
- Test: `crates/runering-workers/tests/images_tools.rs`

**Interfaces:**
- Consumes: `unique_sibling_path`, `UndoStore`
- Produces: `convert_image`, `estimate_compressed_size`, `compress_image`, `resize_image`, `crop_image`, `decode_qr`

- [ ] **Step 1: Write failing tests generating synthetic test PNGs and QR images in `tempdir`, verifying Convert (PNG->JPG/WebP), Compress + size estimate within tolerance, Resize dimensions, Crop bounds, and QR decode payload**
- [ ] **Step 2: Run `cargo test -p runering-workers --test images_tools` and verify failure**
- [ ] **Step 3: Implement pure-Rust image actions in `tools/images.rs` (`image`, `fast_image_resize`, `oxipng`, `rqrr`)**
- [ ] **Step 4: Register Images Ring built-in slices in `runering-core` & `runering-app`**
- [ ] **Step 5: Run `cargo test --workspace` and commit (`feat(PER-121): Images Ring built-in tools`)**

---

### Task 5 (`PER-122`): Files Ring (Move/Copy w/ Undo, Zip, Copy Path, Rename) & `rings.toml` Custom Actions

**Files:**
- Create: `crates/runering-core/src/config.rs`
- Create: `crates/runering-workers/src/tools/files.rs`
- Test: `crates/runering-core/tests/rings_toml.rs`
- Test: `crates/runering-workers/tests/files_tools.rs`

**Interfaces:**
- Consumes: `unique_sibling_path`, `UndoStore`
- Produces: `load_rings_config(path: &Path) -> RingsConfig` (falls back to defaults on parse error with warning), `move_with_undo`, `copy_with_undo`, `zip_files`, `rename_file`, `run_shell_slice` (expands `{path}`, `{dir}`, `{stem}`, `{ext}`)

- [ ] **Step 1: Write failing tests for `rings.toml` parsing, fallback on corrupt TOML, shell template substitution, `zip_files`, `move_with_undo`, `copy_with_undo`, and `rename_file`**
- [ ] **Step 2: Run `cargo test --workspace` and verify failure**
- [ ] **Step 3: Implement `config.rs` and `tools/files.rs`**
- [ ] **Step 4: Wire Files Ring & custom slices into `runering-app`**
- [ ] **Step 5: Run full test suite + headless `--snap` and commit (`feat(PER-122): Files Ring & rings.toml custom actions`)**
