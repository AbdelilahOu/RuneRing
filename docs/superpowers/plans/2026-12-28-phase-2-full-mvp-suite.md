# Phase 2: PDF, Video/Audio & Starter Rings Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Complete RuneRing's full 6-ring MVP tool suite: PDF Ring (`PER-123`), Video & Audio Ring via external `ffmpeg` sidecar (`PER-124`), and Starter Ring with Clipboard History, Screenshot/Color Picker triggers, and Ring Settings UI (`PER-125`).

**Architecture:**
- **Track A (`feat/PER-123-124-pdf-media`):** `crates/runering-workers/src/tools/{pdf.rs,media.rs}` implementing pure-Rust `lopdf` PDF operations (+ optional `pdftoppm` rasterization) and external `ffmpeg` sidecar media operations, all non-destructive with `UndoStore` integration and off-UI-thread execution.
- **Track B (`feat/PER-125-starter-ring`):** `crates/runering-core` (6-ring `ToolId` + `builtin_defaults()` + `ClipboardHistory` model) and `crates/runering-app` (Starter Ring triggers for Wayland/Hyprland screenshot/color-picker, Clipboard History panel, and Ring Look Settings window/overlay with live `RingStyle`/`RingMaterial`/`AccentColor` controls + headless `--snap` scenes).
- **Integration (Wave 2):** Merge both tracks to `main` and wire `pdf` + `media` tools into `crates/runering-app/src/dispatch.rs`.

**Tech Stack:** Rust (`edition = "2021"`), Anomaly Rune (`rev = "0d37cf922cfc"`), `lopdf` (pure Rust), system `/usr/bin/ffmpeg` sidecar (never statically linked), `serde`/`serde_json`.

**Spec:** `docs/superpowers/specs/2026-12-28-runering-design.md`

## Global Constraints

- Every Rune git dependency MUST stay pinned to `git = "https://github.com/anomalyco/rune"` and `rev = "0d37cf922cfc"`. Zero `[patch.crates-io]`.
- Zero file I/O, PDF parsing, or `ffmpeg` execution on the UI thread.
- External `ffmpeg` binary ONLY (detected via `PATH` or override; never statically linked).
- Non-destructive sibling outputs via `unique_sibling_path` + `UndoStore` recording for every file-creating tool.
- Headless `--snap` and `--tree` must verify new scenes without requiring a live Wayland compositor.

## Review Focus

- Missing `ffmpeg` or `pdftoppm` binary on the host must return a clean `WorkerError::CommandFailed` / `InvalidInput` message and never panic.
- Invalid PDF page ranges (e.g., `start == 0`, `start > end`, `end > page_count`) or single-file Merge calls must return typed `WorkerError::InvalidInput`.
- Zero-duration or negative-start `trim_media` parameters or out-of-range speed factors (`< 0.25` or `> 4.0`) must be rejected before spawning `ffmpeg`.
- Clipboard History deduplication, max-entry eviction (preserving pinned entries), and corrupt/missing history file fallback must never crash startup.
- Settings UI Look toggles (`Ring`/`Glass`/`Liquid`, `Clear`/`Frosted`/`Solid`, accents) must update `LookConfig` live and render cleanly in headless `--snap`.

---

### Task 1 (`PER-123` + `PER-124`, Subagent 1): PDF Ring & Video/Audio FFmpeg Sidecar in `runering-workers`

**Worktree:** `.worktrees/PER-123-124` on branch `feat/PER-123-124-pdf-media`

**Files:**
- Modify: `crates/runering-workers/Cargo.toml` (add `lopdf`)
- Modify: `crates/runering-workers/src/tools/mod.rs`
- Create: `crates/runering-workers/src/tools/pdf.rs`
- Create: `crates/runering-workers/src/tools/media.rs`
- Test: `crates/runering-workers/tests/pdf_tools.rs`
- Test: `crates/runering-workers/tests/media_tools.rs`

**Interfaces:**
- Produces (`tools::pdf`):
  - `merge_pdfs(inputs: &[PathBuf], undo: &UndoStore) -> Result<JobOutcome, WorkerError>`
  - `split_pdf(input: &Path, start_page: u32, end_page: u32, undo: &UndoStore) -> Result<JobOutcome, WorkerError>`
  - `compress_pdf(input: &Path, undo: &UndoStore) -> Result<JobOutcome, WorkerError>`
  - `extract_pdf_text(input: &Path) -> Result<String, WorkerError>`
  - `pdf_pages_to_images(input: &Path, undo: &UndoStore) -> Result<JobOutcome, WorkerError>` (via `pdftoppm` if available)
- Produces (`tools::media`):
  - `AudioFormat::{Mp3, M4a, Wav, Flac}`
  - `FfmpegRunner` (configurable binary path, default `"ffmpeg"`, `is_available() -> bool`)
  - `compress_video(input: &Path, crf: u8, undo: &UndoStore) -> Result<JobOutcome, WorkerError>`
  - `trim_media(input: &Path, start_secs: f32, duration_secs: f32, undo: &UndoStore) -> Result<JobOutcome, WorkerError>`
  - `video_to_gif(input: &Path, fps: u32, width: u32, undo: &UndoStore) -> Result<JobOutcome, WorkerError>`
  - `extract_audio(input: &Path, format: AudioFormat, undo: &UndoStore) -> Result<JobOutcome, WorkerError>`
  - `convert_audio(input: &Path, format: AudioFormat, undo: &UndoStore) -> Result<JobOutcome, WorkerError>`
  - `change_media_speed(input: &Path, factor: f32, undo: &UndoStore) -> Result<JobOutcome, WorkerError>`

---

### Task 2 (`PER-125`, Subagent 2): 6-Ring Defaults, Clipboard History, Starter Triggers & Settings UI

**Worktree:** `.worktrees/PER-125` on branch `feat/PER-125-starter-ring`

**Files:**
- Modify: `crates/runering-core/src/config.rs` (add `ToolId` variants for PDF, Video, Audio rings + populate all 6 rings in `RingsConfig::builtin_defaults()`)
- Create: `crates/runering-core/src/clipboard.rs` (`ClipboardKind`, `ClipboardEntry`, `ClipboardHistory` with dedup, pin, search, max-capacity eviction, JSON load/save with resilient fallback)
- Modify: `crates/runering-core/src/lib.rs` (re-export `clipboard`)
- Test: `crates/runering-core/tests/clipboard.rs`
- Create: `crates/runering-app/src/panels.rs` (Starter Clipboard History & Look Settings view components using Rune `col`/`row`/`el`/`text`)
- Modify: `crates/runering-app/src/main.rs` & `crates/runering-app/src/dispatch.rs` (Starter triggers for Screenshot/Color Picker/Clipboard/Settings, plus headless `--snap` scenes `"pdf"`, `"video"`, `"audio"`, `"starter"`, `"settings"`, `"clipboard"`)

---

### Task 3 (Wave 2 Integration): Merge & Wire PDF + Media Workers into `runering-app`

- Merge `feat/PER-123-124-pdf-media` and `feat/PER-125-starter-ring` into `main`.
- Wire all PDF & Video/Audio `ToolId` variants in `crates/runering-app/src/dispatch.rs`.
- Run `cargo test --offline --workspace` + headless `--snap` / `--tree` across all new scenes.
- Update `docs/PROGRESS.md`.
