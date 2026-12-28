# RuneRing Engineering Progress

- **Linear Project:** `P-PER-14` (synced locally while Linear MCP is disabled)
- **Pinned Rune Rev:** `0d37cf922cfc` (`https://github.com/anomalyco/rune`)

## Phase 0: Technical Spike & Visual Proof-of-Feel

| Issue | Title | Status | Branch / Commits | Notes |
| --- | --- | --- | --- | --- |
| `PER-115` | Scaffold Rust + Rune workspace (pinned dev rev) & `shell_bridge` abstraction | Pending | — | Planned |
| `PER-116` | Spike transparent radial overlay, spring bloom, Ring/Glass/Liquid shader & headless `--snap` | Pending | — | Planned |
| `PER-117` | Spike Wayland/Hyprland cursor summon, global hotkey/CLI trigger & `wl_data_device` file drop | Pending | — | Planned |

## Phase 1: Core Radial Engine, Images & Files Rings

| Issue | Title | Status | Branch / Commits | Notes |
| --- | --- | --- | --- | --- |
| `PER-118` | Windowless tray daemon, `rune::machine` state machine & Context Router | Planned | — | Spec + plan written |
| `PER-119` | Radial Look engine (Ring, Glass, Liquid styles + Clear/Frosted/Solid + accents) | Planned | — | Spec + plan written |
| `PER-120` | Async worker pool, non-destructive save pipeline, SQLite Undo log & toast notifications | Planned | — | Spec + plan written |
| `PER-121` | Images Ring (Convert, Compress w/ size estimate, Resize, Crop, QR decode) | Planned | — | Spec + plan written |
| `PER-122` | Files Ring (Move/Copy w/ Undo, Zip, Copy Path, Rename) & `rings.toml` custom actions | Planned | — | Spec + plan written |

## Phase 2 & 3 (Backlog)

- `PER-123`: PDF Ring
- `PER-124`: Video & Audio Ring via FFmpeg sidecar
- `PER-125`: Starter Ring (Clipboard History, Screenshot/Color Picker, Settings UI)
- `PER-126`: V1 Polish (`Solar`/`Mono`, Floating File Shelf, OS shims, packaging)
