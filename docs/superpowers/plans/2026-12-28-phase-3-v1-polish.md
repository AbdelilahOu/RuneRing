# Phase 3: V1 Polish, File Shelf, OS Shims & Packaging Implementation Plan (`PER-126`)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Complete RuneRing V1 (`PER-126`): add the remaining `Solar` and `Mono` visual styles (all 5 Luma Ring styles), build the Floating File Shelf with outgoing `El::drag_out`, complete cross-platform `shell_bridge` adapters (Linux/macOS/Windows), and ship Arch/Omarchy & Linux desktop packaging.

**Architecture:**
- **Track A (`feat/PER-126-styles-shelf`):** `crates/runering-core` (`RingStyle::{Solar, Mono}`, `ToolId::FilePinToShelf`) + `crates/runering-app` (`Solar`/`Mono` GPU renderers, 5-style Settings UI, Floating File Shelf with `El::drag_out`, headless `--snap` scenes `"solar"`, `"mono"`, `"shelf"`).
- **Track B (`feat/PER-126-bridge-packaging`):** `crates/runering-bridge` (`macos.rs`, `windows.rs`, `default_bridge()`) + `packaging/` (`.desktop`, `systemd --user` service, Arch/Omarchy `PKGBUILD`, Hyprland setup guide).

**Tech Stack:** Rust (`edition = "2021"`), Anomaly Rune (`rev = "0d37cf922cfc"`), `rune-fx`, `rune-light`, `rune-motion`.

**Spec:** `docs/superpowers/specs/2026-12-28-runering-design.md`

## Global Constraints

- Every Rune git dependency MUST stay pinned to `git = "https://github.com/anomalyco/rune"` and `rev = "0d37cf922cfc"`. Zero `[patch.crates-io]`.
- Zero file I/O on the UI thread.
- Visual additions (`Solar`, `Mono`, `File Shelf`) MUST be verified headlessly with `--snap` and inspected with `read_file`.
- Cross-platform `shell_bridge` modules must compile cleanly on Linux without `#[cfg]` dead-code warnings.

## Review Focus

- `Solar` orbiting orbs must remain cleanly separated (zero overlap) for 4–8 slices and center-hub text must stay legible.
- `Mono` rim tick indicator must track the hovered sector angle accurately without radial wedge dividers.
- `El::drag_out` on empty or deleted shelf files must handle cancellation (`DragOutcome::Cancelled`) cleanly without panicking.
- `PKGBUILD`, `.desktop`, and `runering.service` must reference the exact binary name `runering-app` and valid paths/exec lines.
