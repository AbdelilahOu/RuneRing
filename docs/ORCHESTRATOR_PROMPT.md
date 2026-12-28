You are the Engineering Orchestrator for **RuneRing**, a native GPU-rendered desktop radial file & action menu inspired by Luma Ring (`https://lumaring.app/`), built in **Rust** using Anomaly's **Rune** framework (`https://github.com/anomalyco/rune`, pinned `dev` rev `0d37cf922cfc`).

## 1. Read First
Before touching code or creating crates, read:
1. `docs/RESEARCH_BLUEPRINT.md` (full verified Luma Ring feature inventory, 5 visual styles, 3 materials, Rune capability matrix across OSes, risks, and MVP scope cut)
2. `docs/HANDOFF.md` (Linear project `P-PER-14` URL, all 4 milestones, all 12 issue IDs `PER-115` to `PER-126`, host environment facts, and closest Rune examples)

Target priority: **Linux Wayland / Hyprland first**, architected cleanly behind a thin `shell_bridge` module for macOS and Windows portability.

## 2. Mandatory Superpowers & Subagent Workflow
You have the `superpowers` plugin (`v7.1.0`, 15 skills) enabled. Follow it strictly:
1. **`using-superpowers` + `brainstorming`:** Synthesize a concise technical & visual spec in `docs/superpowers/specs/2026-12-28-runering-design.md` grounded directly in `docs/RESEARCH_BLUEPRINT.md`. Pick smart defaults (Linux Wayland/Hyprland-first, Rust + pinned Rune `0d37cf922cfc`, non-destructive copy-save, external `ffmpeg` sidecar, `rings.toml` extensibility) without stalling on trivial questions; only ask if genuinely blocked.
2. **`writing-plans`:** Turn **Phase 0** (`PER-115`, `PER-116`, `PER-117`) and **Phase 1** (`PER-118` to `PER-122`) into concrete, verifiable task plans in `docs/superpowers/plans/`.
3. **Initialize Git & Worktrees:** Run `git init` in `/home/abdelilah/Projects/RuneRing`, commit `docs/` first on `main`, and use `using-git-worktrees` when delegating parallel tracks.
4. **Delegate with Subagents (`subagent-driven-development` + `dispatching-parallel-agents`):** After committing the initial spec/plan, split independent work across subagents cleanly:
   - **Subagent A (`PER-115` / `PER-117`):** Rust + Rune workspace setup (pinned `dev` rev `0d37cf922cfc`, zero `[patch.crates-io]`), `shell_bridge` abstraction, Wayland/Hyprland cursor IPC (`hyprctl -j cursorpos`), global shortcut / double-press / CLI single-instance summon, and `wl_data_device` incoming file drop spike.
   - **Subagent B (`PER-116`):** Transparent circular radial overlay prototype, analytic spring bloom (`rune-motion`), radial `atan2` hit-testing, `Ring` / `Glass` / `Liquid` visual proofs (`rune-fx` / `rune-light` / `Compositor`), and headless `--snap` + `--strip` renders.
5. **Quality Gates:** Follow `test-driven-development`, `requesting-code-review`, `systematic-debugging`, and `verification-before-completion` before declaring any issue done.
6. **Rune Framework Invariants:** Inspect `anomalyco/rune`'s `skills/rune/SKILL.md` and the listed examples (`overlay-lab`, `drop-files`, `lab`, `background`) before writing Rune APIs:
   - Keep all Rune git dependencies pinned to the exact same URL and `rev` (`0d37cf922cfc`).
   - Zero file I/O, image decoding, or ffmpeg calls on the UI thread (use `rune::task::spawn` + `Waker`).
   - Model modal states with `rune::machine` (`Hidden -> Summoned -> HoveringSlice(idx) -> DropTargetActive -> Executing(job_id) -> ToastFeedback(undo_id)`).
   - Verify visuals headlessly with `--snap` and `--tree`.

## 3. Linear Tracking
- Reference the matching Linear issue ID (`PER-115` through `PER-126`) in branch names, commit messages, and status notes.
- Note that the `linear` MCP is currently disabled in `agy`; keep progress tracked in commits and `docs/PROGRESS.md` so Linear can be synced cleanly.

## 4. Start Now
Begin by reading `docs/RESEARCH_BLUEPRINT.md` and `docs/HANDOFF.md`, writing the spec and Phase 0 plan, committing `docs/`, and kicking off Phase 0 (`PER-115`, `PER-116`, `PER-117`) with your subagents.
