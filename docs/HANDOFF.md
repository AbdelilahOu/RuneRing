# RuneRing Handoff Brief

- **Project Name:** RuneRing
- **Target Directory:** `/home/abdelilah/Projects/RuneRing`
- **Reference Product:** [Luma Ring](https://lumaring.app/) (`https://github.com/Khizarshah01/lumaring-releases`)
- **UI & Graphics Framework:** [Anomaly Rune](https://github.com/anomalyco/rune) (`dev` rev `0d37cf922cfc`, MIT license)
- **Target Strategy:** Linux Wayland / Hyprland first, architected cleanly behind `shell_bridge` for macOS and Windows portability.

## Linear Project & Tracking

- **Team:** `4DEV` (`PER`)
- **Project:** [RuneRing (`P-PER-14`)](https://linear.app/ir7aln/project/runering-80b8f7555e53)
  - Project UUID: `b22aa13b-3e82-4cfe-8662-d5cd0b6ba87f`
- **Blueprint Document:** [Research Blueprint: Luma Ring Teardown & Rune Architecture](https://linear.app/ir7aln/document/research-blueprint-luma-ring-teardown-and-rune-architecture-c191e6c66d33)
  - Document UUID: `541ee54d-2eed-403d-a5d6-41867a6245a7`

### Milestones

| Milestone | Target Date | UUID |
| --- | --- | --- |
| Phase 0: Technical Spike & Visual Proof-of-Feel | 2026-12-31 | `4754ba46-b4a0-4b4d-bc12-da5fa83207b3` |
| Phase 1: Core Radial Engine, Images & Files Rings | 2027-01-11 | `7cdc1274-6183-4a02-a34a-d14fd1c30e95` |
| Phase 2: PDF, Video/Audio & Starter Rings | 2027-01-25 | `49528a01-9f34-48db-b4c3-e1be18c023b8` |
| Phase 3: V1 Polish, File Shelf & Packaging | 2027-02-08 | `d3a927ca-4eda-442c-98be-5bd760c7621d` |

### Issues (`PER-115` to `PER-126`)

| ID | Milestone | Priority | Title | UUID |
| --- | --- | --- | --- | --- |
| `PER-115` | Phase 0 | High | [P0] Scaffold Rust + Rune workspace (pinned dev rev) & shell_bridge abstraction | `38a9d423-c8e5-4977-83a7-539b45321a72` |
| `PER-116` | Phase 0 | High | [P0] Spike transparent radial overlay, spring bloom, Ring/Glass/Liquid shader & headless --snap | `f3a308e9-92c6-41a1-9781-7840ea171bb8` |
| `PER-117` | Phase 0 | High | [P0] Spike Wayland/Hyprland cursor summon, global hotkey/CLI trigger & wl_data_device file drop | `9d4b3ef8-f155-404c-a89c-263ab667bca5` |
| `PER-118` | Phase 1 | High | [P1] Windowless tray daemon, rune::machine state machine & Context Router | `45b09f4d-f974-4214-b0ab-359365e9235b` |
| `PER-119` | Phase 1 | High | [P1] Radial Look engine (Ring, Glass, Liquid styles + Clear/Frosted/Solid + accents) | `15168b5c-78fd-4051-b07b-ca8859c87193` |
| `PER-120` | Phase 1 | High | [P1] Async worker pool, non-destructive save pipeline, SQLite Undo log & toast notifications | `1b9a1590-f901-4b65-b868-aeb209d0c95d` |
| `PER-121` | Phase 1 | Medium | [P1] Images Ring (Convert, Compress w/ size estimate, Resize, Crop, QR decode) | `f8b4173d-4a81-4975-b2d1-7ddd8ebbe48f` |
| `PER-122` | Phase 1 | Medium | [P1] Files Ring (Move/Copy w/ Undo, Zip, Copy Path, Rename) & rings.toml custom actions | `d5756fec-fde7-4a6f-a073-3cf39d10cbb5` |
| `PER-123` | Phase 2 | Medium | [P2] PDF Ring (Merge, Split, Compress, Pages-to-Images, Extract Text) | `6fbf04c0-91c5-4b47-b8fe-78778e7d8db6` |
| `PER-124` | Phase 2 | Medium | [P2] Video & Audio Ring via FFmpeg sidecar (Compress, Trim, Video-to-GIF, Extract Audio) | `6e39c51d-d5ab-45c8-9473-9770ccbafddc` |
| `PER-125` | Phase 2 | Medium | [P2] Starter Ring (Clipboard History, Screenshot/Color Picker triggers & Ring Settings UI) | `e13e1f8e-76d2-4ae0-b5c5-10f97522dce7` |
| `PER-126` | Phase 3 | Low | [P3] V1 Polish: Solar & Mono styles, Floating File Shelf (drag_out), OS shims & packaging | `c1c3609e-4625-4ee4-bf21-c41f312ec12f` |

## Verified Host Environment

- **OS / Session:** Linux (Arch / Omarchy), `XDG_SESSION_TYPE=wayland`, `XDG_CURRENT_DESKTOP=Hyprland`, `/usr/bin/hyprctl` available.
- **Rust Toolchain:** `rustc 1.101.0`, `cargo 1.101.0` (`rune-cli` is not installed yet).
- **Media Tools:** `/usr/bin/ffmpeg` installed.
- **GitHub CLI:** Authenticated as `AbdelilahOu`.
- **Antigravity (`agy`):** `superpowers` plugin v7.1.0 enabled (15 skills). Note: the `linear` MCP server in `agy` is currently **disabled** (`agy mcp list`), so reference `PER-xxx` IDs in commits, branches, PRs, and local docs unless you enable Linear MCP in `agy`.

## Pinned Rune Reference Notes

- Repository: `https://github.com/anomalyco/rune`
- Pinned `dev` revision: `0d37cf922cfc` (2026-12-28)
- Read Rune's own invariants in `skills/rune/SKILL.md` before writing Rune views or overlay code.
- Closest compiled Rune examples to inspect:
  - `examples/overlay-lab` (multi-display transparent overlay, `OverlayInput`, `OverlayLevel`, `OverlayOptions`)
  - `examples/drop-files` (`El::on_drop_files`, drag hover feedback)
  - `examples/lab` (`rune-light` and `rune-fx` lighting, glass, metaball/liquid effects)
  - `examples/background` (`App::windowless`, `Tray`, corner/HUD overlays)
  - `examples/drag-out` (`El::drag_out` for the V1 Floating File Shelf)
