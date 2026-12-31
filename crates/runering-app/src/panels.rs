use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;

use rune::shape::{FillRule, LineCap, Path, Shape};
use rune::{canvas, col, el, row, text, text_input, Color, El, TextEdit, Tx};
use runering_core::{
    AccentColor, ClipboardHistory, LookConfig, RingCategory, RingMaterial, RingStyle, RingsConfig,
    ScreenPosition, ToolId,
};
use runering_workers::tools::images::ImageFormatTarget;
use runering_workers::tools::media::AudioFormat;
use runering_workers::updater::ReleaseInfo;
use runering_workers::{AiPackId, AiPackRegistry};

use crate::apple_theme::{
    active_segment_fill, badge, body, body_semibold, caption, on_accent_label, section_label,
    sheet_bg, subtitle, title, with_sheet_material, CARD_BG, CONTROL_BG, HAIRLINE, LABEL_PRIMARY,
    LABEL_SECONDARY, LABEL_TERTIARY, RADIUS_CARD, RADIUS_CONTROL, RADIUS_PILL,
    RADIUS_SEGMENT_THUMB, RADIUS_SHEET, RADIUS_TRACK, SEGMENT_TRACK_BG, SPECULAR_RIM, SYSTEM_GREEN,
    SYSTEM_ORANGE, SYSTEM_RED,
};
use crate::dispatch::ToolParams;
use crate::icons::slice_icon_el;
use crate::radial::look_renderer::accent_to_color;

/// Selectable icon presets in the visual Slice Editor icon picker.
pub const SLICE_ICON_PRESETS: [&str; 8] = [
    "terminal", "folder", "link", "star", "pin", "compress", "convert", "crop",
];

/// Active floating panel opened from a ring action.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActivePanel {
    #[default]
    None,
    Clipboard,
    Settings,
    SliceEditor,
    Shelf,
    ToolParams,
    AiPacks,
    Studio,
}

/// UI status for an individual local AI model pack.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum AiPackUiStatus {
    #[default]
    Idle,
    Downloading {
        downloaded: u64,
        total: Option<u64>,
    },
    Installed(u64),
    Error(String),
}

/// Interactive actions emitted by the Local AI Packs Manager panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiPacksPanelAction {
    Download(AiPackId),
    Remove(AiPackId),
    BackToSettings,
    Close,
}

/// Interactive actions emitted by the Clipboard History panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardPanelAction {
    Copy(u64),
    TogglePin(u64),
    ToggleWatch,
    Capture,
    Close,
}

/// UI state for the automatic update checker & verified self-updater.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdateUiState {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(ReleaseInfo),
    Installing {
        downloaded: u64,
        total: Option<u64>,
    },
    Installed {
        version: String,
    },
    PackageManaged {
        version: String,
        url: String,
    },
    Error(String),
}

fn format_download_progress(downloaded: u64, total: Option<u64>) -> (String, f32) {
    match total {
        Some(t) if t > 0 => {
            let frac = (downloaded as f64 / t as f64).clamp(0.0, 1.0) as f32;
            let pct = (frac * 100.0).round() as u32;
            (
                format!(
                    "{pct}% · {} / {}",
                    format_byte_size(downloaded),
                    format_byte_size(t)
                ),
                frac,
            )
        }
        _ if downloaded > 0 => (
            format!("{} downloaded…", format_byte_size(downloaded)),
            0.35,
        ),
        _ => ("Connecting…".to_owned(), 0.08),
    }
}

fn render_progress_bar(key: &str, fraction: f32, accent: Color) -> El {
    let pct = (fraction.clamp(0.02, 1.0) * 100.0).round() as u32;
    let fill_grow = (pct as f32).max(1.0);
    let rem_grow = (100.0 - fill_grow).max(0.0);
    let mut track = row()
        .key(key.to_owned())
        .w_full()
        .h(5.0)
        .radius(3.0)
        .fill(SEGMENT_TRACK_BG)
        .child(el().h_full().grow(fill_grow).radius(3.0).fill(accent));
    if rem_grow > 0.0 {
        track = track.child(el().h_full().grow(rem_grow));
    }
    track
}

/// Live state for the Hex-style keycap shortcut recorder in Ring Settings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ShortcutCaptureState {
    #[default]
    Idle,
    Listening {
        held_mods: Vec<String>,
        hint: Option<String>,
    },
    Applying,
    Saved {
        note: String,
    },
    Conflict(String),
}

/// Formats a normalized shortcut (e.g. `"super+r"`, `"ctrl+shift+space"`) into
/// display keycap labels (`["Super", "R"]`, `["Ctrl", "Shift", "Space"]`).
pub fn shortcut_keycaps(normalized: &str) -> Vec<String> {
    normalized
        .split('+')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "super" | "cmd" | "command" | "meta" | "win" => {
                if cfg!(target_os = "macos") {
                    "⌘".to_owned()
                } else {
                    "Super".to_owned()
                }
            }
            "ctrl" | "control" => {
                if cfg!(target_os = "macos") {
                    "⌃".to_owned()
                } else {
                    "Ctrl".to_owned()
                }
            }
            "alt" | "option" | "opt" => {
                if cfg!(target_os = "macos") {
                    "⌥".to_owned()
                } else {
                    "Alt".to_owned()
                }
            }
            "shift" => {
                if cfg!(target_os = "macos") {
                    "⇧".to_owned()
                } else {
                    "Shift".to_owned()
                }
            }
            "space" => "Space".to_owned(),
            "enter" | "return" => "Return".to_owned(),
            "tab" => "Tab".to_owned(),
            "backspace" => "Backspace".to_owned(),
            "delete" => "Delete".to_owned(),
            "print" | "printscreen" => "Print".to_owned(),
            other => other.to_ascii_uppercase(),
        })
        .collect()
}

/// Sidebar tabs inside the Cap-style Ring Settings window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsTab {
    #[default]
    General,
    Appearance,
    Slices,
    AiPacks,
    Updates,
}

impl SettingsTab {
    pub const ALL: [Self; 5] = [
        Self::General,
        Self::Appearance,
        Self::Slices,
        Self::AiPacks,
        Self::Updates,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Slices => "Slices",
            Self::AiPacks => "Local AI",
            Self::Updates => "Updates",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::General => "Ring anchor & global shortcut",
            Self::Appearance => "Style, material & accent color",
            Self::Slices => "Manage slices in rings.toml",
            Self::AiPacks => "Optional on-device ONNX models",
            Self::Updates => "Version & automatic updates",
        }
    }

    pub fn icon_name(self) -> &'static str {
        match self {
            Self::General => "settings",
            Self::Appearance => "star",
            Self::Slices => "organize",
            Self::AiPacks => "cutout",
            Self::Updates => "convert",
        }
    }
}

/// Interactive actions emitted by the Ring Settings panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsPanelAction {
    SelectTab(SettingsTab),
    SetStyle(RingStyle),
    SetMaterial(RingMaterial),
    SetAccent(AccentColor),
    SetPosition(ScreenPosition),
    HoverPosition(Option<ScreenPosition>),
    ToggleRecordShortcut,
    #[allow(dead_code)]
    OpenSliceEditor,
    #[allow(dead_code)]
    OpenAiPacks,
    ToggleAutoCheckUpdates,
    CheckForUpdates,
    InstallUpdate,
    OpenReleaseUrl,
    Close,
}

/// Interactive actions emitted by the visual `rings.toml` Slice Editor panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliceEditorAction {
    SelectCategory(RingCategory),
    MoveUp(usize),
    MoveDown(usize),
    Remove(usize),
    SelectIcon(usize),
    AddAndSave,
    BackToSettings,
    Close,
}

/// State backing `ActivePanel::SliceEditor`.
pub struct SliceEditorState {
    pub category: RingCategory,
    pub label_edit: TextEdit,
    pub cmd_edit: TextEdit,
    pub selected_icon: usize,
}

impl Default for SliceEditorState {
    fn default() -> Self {
        Self {
            category: RingCategory::Images,
            label_edit: TextEdit::new(""),
            cmd_edit: TextEdit::new(""),
            selected_icon: 0,
        }
    }
}

/// Interactive actions emitted by the Inline Tool Parameter panel.
#[derive(Clone, Debug, PartialEq)]
pub enum ToolParamsAction {
    SetQuality(u8),
    SetResize(u32, u32),
    SetImageFormat(ImageFormatTarget),
    SetVideoCrf(u8),
    SetTrimDuration(f32),
    SetSpeed(f32),
    SetAudioFormat(AudioFormat),
    Run,
    Cancel,
}

/// State backing the inline `ActivePanel::ToolParams` panel.
pub struct ToolParamsState {
    pub slice_idx: usize,
    pub tool: ToolId,
    pub label: String,
    pub params: ToolParams,
    pub rename_edit: TextEdit,
    pub original_bytes: Option<u64>,
    pub estimated_bytes: Option<u64>,
    pub estimating: bool,
    pub estimate_seq: u64,
}

impl ToolParamsState {
    pub fn new(slice_idx: usize, tool: ToolId, label: String, params: ToolParams) -> Self {
        let initial_rename = match &params {
            ToolParams::FileRename { new_name } => new_name.clone(),
            _ => String::new(),
        };
        Self {
            slice_idx,
            tool,
            label,
            params,
            rename_edit: TextEdit::new(initial_rename),
            original_bytes: None,
            estimated_bytes: None,
            estimating: false,
            estimate_seq: 0,
        }
    }
}

pub fn format_byte_size(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{} KB", (bytes + 512) / 1024)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_estimate_readout(
    original: Option<u64>,
    estimated: Option<u64>,
    estimating: bool,
) -> String {
    if estimating {
        return "Estimating compressed size…".to_owned();
    }
    match (original, estimated) {
        (Some(orig), Some(est)) if orig > 0 => {
            let pct = ((est as f64 - orig as f64) / orig as f64 * 100.0).round() as i64;
            let sign = if pct > 0 { "+" } else { "" };
            format!("Est. ~{} ({}{}%)", format_byte_size(est), sign, pct)
        }
        (_, Some(est)) => format!("Est. ~{}", format_byte_size(est)),
        _ => "Select an image to estimate".to_owned(),
    }
}

fn truncate_preview(raw: &str, max_chars: usize) -> String {
    let single_line: String = raw
        .chars()
        .map(|c| match c {
            '\n' | '\r' | '\t' => ' ',
            other => other,
        })
        .collect();
    let trimmed = single_line.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_owned()
    } else {
        let mut out: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// Renders the Starter Ring Clipboard History macOS sheet.
pub fn render_clipboard_panel<S: 'static>(
    history: &ClipboardHistory,
    watching: bool,
    look: LookConfig,
    on_action: impl Fn(&mut S, ClipboardPanelAction, &mut Tx) + Copy + 'static,
) -> El {
    let accent = accent_to_color(look.accent);
    let ordered = history.search("");
    let total = ordered.len();
    let pinned_count = ordered.iter().filter(|e| e.pinned).count();
    let watch_color = if watching {
        SYSTEM_GREEN
    } else {
        LABEL_SECONDARY
    };

    let header = row()
        .key("clipboard-header")
        .w_full()
        .center_y()
        .gap(6.0)
        .child(
            col()
                .grow(1.0)
                .gap(2.0)
                .child(
                    text("Clipboard")
                        .key("clipboard-title")
                        .font(title())
                        .color(LABEL_PRIMARY),
                )
                .child(
                    text(format!("{total} items · {pinned_count} pinned"))
                        .key("clipboard-subtitle")
                        .font(subtitle())
                        .color(LABEL_SECONDARY),
                ),
        )
        .child(
            row()
                .key("clipboard-watch-btn")
                .role("button")
                .label(if watching { "Watching" } else { "Paused" })
                .h(26.0)
                .px(9.0)
                .gap(5.0)
                .center()
                .radius(RADIUS_PILL)
                .fill(if watching {
                    SYSTEM_GREEN.alpha(0.14)
                } else {
                    CONTROL_BG
                })
                .border(
                    1.0,
                    if watching {
                        SYSTEM_GREEN.alpha(0.45)
                    } else {
                        HAIRLINE
                    },
                )
                .on_press(move |s: &mut S, tx: &mut Tx| {
                    on_action(s, ClipboardPanelAction::ToggleWatch, tx)
                })
                .child(el().size(6.0, 6.0).radius(RADIUS_PILL).fill(watch_color))
                .child(
                    text(if watching { "Watching" } else { "Paused" })
                        .font(caption())
                        .color(if watching {
                            SYSTEM_GREEN
                        } else {
                            LABEL_SECONDARY
                        }),
                ),
        )
        .child(
            row()
                .key("clipboard-capture-btn")
                .role("button")
                .label("Capture")
                .h(26.0)
                .px(10.0)
                .center()
                .radius(RADIUS_PILL)
                .fill(accent)
                .on_press(move |s: &mut S, tx: &mut Tx| {
                    on_action(s, ClipboardPanelAction::Capture, tx)
                })
                .child(text("Capture").font(badge()).color(on_accent_label(accent))),
        )
        .child(
            row()
                .key("clipboard-close-btn")
                .role("button")
                .label("Close")
                .h(26.0)
                .px(10.0)
                .center()
                .radius(RADIUS_PILL)
                .fill(CONTROL_BG)
                .border(1.0, SPECULAR_RIM)
                .on_press(move |s: &mut S, tx: &mut Tx| {
                    on_action(s, ClipboardPanelAction::Close, tx)
                })
                .child(text("Close").font(caption()).color(LABEL_PRIMARY)),
        );

    let mut list = col().key("clipboard-list").w_full().gap(7.0);

    if ordered.is_empty() {
        list = list.child(
            el().key("clipboard-empty")
                .w_full()
                .grow(1.0)
                .center()
                .radius(RADIUS_CARD)
                .fill(CARD_BG)
                .border(1.0, HAIRLINE)
                .child(
                    text("No clipboard items yet")
                        .font(body())
                        .color(LABEL_SECONDARY),
                ),
        );
    } else {
        for entry in ordered.into_iter().take(6) {
            let entry_id = entry.id;
            let pinned = entry.pinned;
            let preview = truncate_preview(&entry.content, 30);

            let row_fill = if pinned { accent.alpha(0.10) } else { CARD_BG };
            let row_border = if pinned { accent.alpha(0.36) } else { HAIRLINE };

            let item_row = row()
                .key(format!("clip-row-{entry_id}"))
                .w_full()
                .h(44.0)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .radius(RADIUS_CARD)
                .fill(row_fill)
                .border(1.0, row_border)
                .child(
                    row()
                        .key(format!("clip-tag-{entry_id}"))
                        .w(38.0)
                        .h(20.0)
                        .center()
                        .radius(6.0)
                        .fill(if pinned {
                            accent.alpha(0.20)
                        } else {
                            CONTROL_BG
                        })
                        .child(text(entry.kind.tag()).font(badge()).color(if pinned {
                            accent
                        } else {
                            LABEL_SECONDARY
                        })),
                )
                .child(
                    col()
                        .grow(1.0)
                        .child(text(preview).font(body()).color(LABEL_PRIMARY)),
                )
                .child(
                    row()
                        .key(format!("clip-pin-{entry_id}"))
                        .role("button")
                        .label(if pinned { "Pinned" } else { "Pin" })
                        .h(24.0)
                        .px(8.0)
                        .center()
                        .radius(RADIUS_CONTROL)
                        .fill(if pinned {
                            accent.alpha(0.20)
                        } else {
                            CONTROL_BG
                        })
                        .border(1.0, if pinned { accent.alpha(0.55) } else { HAIRLINE })
                        .on_press(move |s: &mut S, tx: &mut Tx| {
                            on_action(s, ClipboardPanelAction::TogglePin(entry_id), tx)
                        })
                        .child(
                            text(if pinned { "Pinned" } else { "Pin" })
                                .font(badge())
                                .color(if pinned { accent } else { LABEL_SECONDARY }),
                        ),
                )
                .child(
                    row()
                        .key(format!("clip-copy-{entry_id}"))
                        .role("button")
                        .label("Copy")
                        .h(24.0)
                        .px(9.0)
                        .center()
                        .radius(RADIUS_CONTROL)
                        .fill(CONTROL_BG)
                        .border(1.0, SPECULAR_RIM)
                        .on_press(move |s: &mut S, tx: &mut Tx| {
                            on_action(s, ClipboardPanelAction::Copy(entry_id), tx)
                        })
                        .child(text("Copy").font(badge()).color(LABEL_PRIMARY)),
                );

            list = list.child(item_row);
        }
    }

    let footer = text("Pinned items stay preserved across history eviction · Esc to close")
        .key("clipboard-footer")
        .font(caption())
        .color(LABEL_TERTIARY);

    col()
        .key("clipboard-panel-frame")
        .w_full()
        .h_full()
        .px(8.0)
        .py(8.0)
        .child(with_sheet_material(
            col()
                .key("clipboard-panel")
                .w_full()
                .px(18.0)
                .py(16.0)
                .gap(12.0)
                .radius(RADIUS_SHEET)
                .fill(sheet_bg(look.material))
                .border(1.0, SPECULAR_RIM)
                .child(header)
                .child(list)
                .child(footer),
            look.material,
        ))
}

const POS_SELECTOR_W: f32 = 176.0;
const POS_SELECTOR_H: f32 = 104.0;

fn push_arc(pts: &mut Vec<[f32; 2]>, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, segs: usize) {
    for i in 0..=segs {
        let t = i as f32 / segs as f32;
        let a = a0 + (a1 - a0) * t;
        let (s, c) = a.sin_cos();
        pts.push([cx + r * c, cy + r * s]);
    }
}

/// Builds the closed polygon for one of the 4 rounded L-shaped corner tiles
/// with a concave circular cutout hugging the center circle (matching the visual
/// 5-zone screen position selector mockup).
#[allow(clippy::too_many_arguments)]
fn corner_tile_polygon(
    cx: f32,
    cy: f32,
    half_w: f32,
    half_h: f32,
    half_gap: f32,
    cutout_r: f32,
    outer_r: f32,
    inner_r: f32,
    sx: f32,
    sy: f32,
) -> Vec<[f32; 2]> {
    // Build canonical Top-Left tile in local coordinates relative to (cx, cy):
    // x in [-half_w, -half_gap], y in [-half_h, -half_gap]
    let x0 = -half_w;
    let y0 = -half_h;
    let x1 = -half_gap;
    let y1 = -half_gap;

    // Intersection of the inner edges x = x1 and y = y1 with the center cutout circle (r = cutout_r).
    let y_cut = -(cutout_r * cutout_r - x1 * x1).max(0.0).sqrt();
    let x_cut = -(cutout_r * cutout_r - y1 * y1).max(0.0).sqrt();
    let a_start = y_cut.atan2(x1);
    let a_end = y1.atan2(x_cut);

    let mut local = Vec::with_capacity(48);
    // Top-left outer rounded corner (PI -> 3*PI/2)
    push_arc(
        &mut local,
        x0 + outer_r,
        y0 + outer_r,
        outer_r,
        std::f32::consts::PI,
        std::f32::consts::PI + FRAC_PI_2,
        6,
    );
    // Top-right inner rounded corner (-PI/2 -> 0)
    push_arc(
        &mut local,
        x1 - inner_r,
        y0 + inner_r,
        inner_r,
        -FRAC_PI_2,
        0.0,
        4,
    );
    // Concave circular cutout hugging the center circle
    push_arc(&mut local, 0.0, 0.0, cutout_r, a_start, a_end, 14);
    // Bottom-left inner rounded corner (PI/2 -> PI)
    push_arc(
        &mut local,
        x0 + inner_r,
        y1 - inner_r,
        inner_r,
        FRAC_PI_2,
        std::f32::consts::PI,
        4,
    );

    local
        .into_iter()
        .map(|[lx, ly]| [cx + lx * sx, cy + ly * sy])
        .collect()
}

fn push_closed_poly(mut path: Path, pts: &[[f32; 2]]) -> Path {
    if let Some((&first, rest)) = pts.split_first() {
        path = path.move_to(first);
        for &p in rest {
            path = path.line_to(p);
        }
        path = path.close();
    }
    path
}

/// Renders the visual 5-zone screen position selector: 4 rounded L-shaped corner
/// tiles wrapping around a centered circular button.
pub fn position_selector_shape(
    selected: ScreenPosition,
    hovered: Option<ScreenPosition>,
    accent: Color,
) -> Shape {
    let cx = POS_SELECTOR_W * 0.5;
    let cy = POS_SELECTOR_H * 0.5;
    let half_w = POS_SELECTOR_W * 0.5 - 7.0;
    let half_h = POS_SELECTOR_H * 0.5 - 7.0;
    let half_gap = 3.0;
    let cutout_r = 22.0;
    let center_r = 16.5;

    let mut shape = Shape::new();

    let corners = [
        (ScreenPosition::TopLeft, 1.0_f32, 1.0_f32),
        (ScreenPosition::TopRight, -1.0_f32, 1.0_f32),
        (ScreenPosition::BottomLeft, 1.0_f32, -1.0_f32),
        (ScreenPosition::BottomRight, -1.0_f32, -1.0_f32),
    ];

    for (pos, sx, sy) in corners {
        let active = selected == pos;
        let is_hov = hovered == Some(pos);
        let pts = corner_tile_polygon(
            cx, cy, half_w, half_h, half_gap, cutout_r, 10.0, 5.0, sx, sy,
        );

        let fill = if active {
            active_segment_fill(accent)
        } else if is_hov {
            CONTROL_BG.alpha(0.95)
        } else {
            CARD_BG
        };
        let border = if active {
            accent.alpha(0.92)
        } else if is_hov {
            SPECULAR_RIM
        } else {
            HAIRLINE
        };

        let path = push_closed_poly(Path::new(), &pts);
        shape = shape
            .fill_path_with(&path, FillRule::NonZero, fill)
            .stroke_with(
                pts,
                true,
                if active { 1.35 } else { 1.0 },
                LineCap::Round,
                border,
            );

        // Subtle anchor indicator dot tucked in the outer corner of each tile
        let dot_x = cx - (half_w - 11.0) * sx;
        let dot_y = cy - (half_h - 11.0) * sy;
        let dot_color = if active {
            accent
        } else if is_hov {
            LABEL_SECONDARY.alpha(0.75)
        } else {
            LABEL_TERTIARY.alpha(0.45)
        };
        shape = shape.rounded_rect([dot_x - 2.5, dot_y - 2.5, 5.0, 5.0], 2.5, dot_color);
    }

    // Center circular button nested cleanly inside the cutout
    let center_active = selected == ScreenPosition::Center;
    let center_hov = hovered == Some(ScreenPosition::Center);
    let center_fill = if center_active {
        active_segment_fill(accent)
    } else if center_hov {
        CONTROL_BG.alpha(0.95)
    } else {
        CARD_BG
    };
    let center_border = if center_active {
        accent.alpha(0.95)
    } else if center_hov {
        SPECULAR_RIM
    } else {
        HAIRLINE
    };

    let mut circle_pts = Vec::with_capacity(33);
    push_arc(
        &mut circle_pts,
        cx,
        cy,
        center_r,
        0.0,
        std::f32::consts::TAU,
        32,
    );
    let circle_path = push_closed_poly(Path::new(), &circle_pts);
    shape = shape
        .fill_path_with(&circle_path, FillRule::NonZero, center_fill)
        .stroke_with(
            circle_pts,
            true,
            if center_active { 1.4 } else { 1.0 },
            LineCap::Round,
            center_border,
        )
        .rounded_rect(
            [cx - 3.0, cy - 3.0, 6.0, 6.0],
            3.0,
            if center_active {
                accent
            } else if center_hov {
                LABEL_SECONDARY.alpha(0.8)
            } else {
                LABEL_TERTIARY.alpha(0.5)
            },
        );

    shape
}

fn build_position_selector<S: 'static>(
    selected: ScreenPosition,
    hovered: Option<ScreenPosition>,
    accent: Color,
    on_action: impl Fn(&mut S, SettingsPanelAction, &mut Tx) + Copy + 'static,
) -> El {
    let half_w = POS_SELECTOR_W * 0.5;
    let half_h = POS_SELECTOR_H * 0.5;
    let center_hit = 36.0;

    let make_zone =
        |key: &'static str, pos: ScreenPosition, x: f32, y: f32, w: f32, h: f32, r: f32| {
            el().key(key)
                .role("button")
                .label(pos.name())
                .absolute(x, y)
                .size(w, h)
                .radius(r)
                .on_hover_change(move |s: &mut S, over, tx| {
                    on_action(
                        s,
                        SettingsPanelAction::HoverPosition(over.then_some(pos)),
                        tx,
                    );
                })
                .on_press(move |s: &mut S, tx: &mut Tx| {
                    on_action(s, SettingsPanelAction::SetPosition(pos), tx)
                })
        };

    el().key("settings-position-visual")
        .size(POS_SELECTOR_W, POS_SELECTOR_H)
        .radius(14.0)
        .fill(SEGMENT_TRACK_BG)
        .border(1.0, HAIRLINE)
        .child(
            canvas(position_selector_shape(selected, hovered, accent))
                .key("settings-position-canvas")
                .absolute(0.0, 0.0)
                .size(POS_SELECTOR_W, POS_SELECTOR_H),
        )
        .child(make_zone(
            "pos-opt-top-left",
            ScreenPosition::TopLeft,
            0.0,
            0.0,
            half_w,
            half_h,
            10.0,
        ))
        .child(make_zone(
            "pos-opt-top-right",
            ScreenPosition::TopRight,
            half_w,
            0.0,
            half_w,
            half_h,
            10.0,
        ))
        .child(make_zone(
            "pos-opt-bottom-left",
            ScreenPosition::BottomLeft,
            0.0,
            half_h,
            half_w,
            half_h,
            10.0,
        ))
        .child(make_zone(
            "pos-opt-bottom-right",
            ScreenPosition::BottomRight,
            half_w,
            half_h,
            half_w,
            half_h,
            10.0,
        ))
        // Center circular hit zone layered on top of the 4 quadrants
        .child(make_zone(
            "pos-opt-center",
            ScreenPosition::Center,
            half_w - center_hit * 0.5,
            half_h - center_hit * 0.5,
            center_hit,
            center_hit,
            center_hit * 0.5,
        ))
}

/// Builds the crisp GPU vector RuneRing app icon (white-bordered squircle with
/// 4-quadrant ring, vibrant blue top-left Settings quadrant, and bordered hub).
pub fn runering_app_icon_shape(size: f32) -> Shape {
    let cx = size * 0.5;
    let cy = size * 0.5;
    let pad = size * 0.04;
    let box_w = size - pad * 2.0;
    let cr = size * 0.23;

    let mut shape = Shape::new();
    // White squircle tile with crisp 1px cool border
    shape = shape
        .rounded_rect([pad, pad, box_w, box_w], cr, Color::srgb(0xCBD5E1))
        .rounded_rect(
            [pad + 1.0, pad + 1.0, box_w - 2.0, box_w - 2.0],
            (cr - 1.0).max(1.0),
            Color::srgb(0xF8FAFC),
        );

    let r_out = size * 0.34;
    let r_in = size * 0.14;
    let gap = 0.075_f32;
    let quadrants = [
        // Top-left (highlighted Apple/Cap blue)
        (
            std::f32::consts::PI,
            std::f32::consts::PI + FRAC_PI_2,
            Color::srgb(0x0A84FF),
        ),
        // Top-right (cool light grey)
        (-FRAC_PI_2, 0.0, Color::srgb(0xD5DCE6)),
        // Bottom-right (cool light grey)
        (0.0, FRAC_PI_2, Color::srgb(0xD5DCE6)),
        // Bottom-left (cool light grey)
        (FRAC_PI_2, std::f32::consts::PI, Color::srgb(0xD5DCE6)),
    ];

    for (a0, a1, color) in quadrants {
        let mut pts = Vec::with_capacity(28);
        push_arc(&mut pts, cx, cy, r_out, a0 + gap, a1 - gap, 10);
        push_arc(&mut pts, cx, cy, r_in, a1 - gap, a0 + gap, 8);
        let path = push_closed_poly(Path::new(), &pts);
        shape = shape.fill_path_with(&path, FillRule::NonZero, color);
    }

    // Center white circle with subtle grey border
    let mut hub_pts = Vec::with_capacity(25);
    push_arc(
        &mut hub_pts,
        cx,
        cy,
        size * 0.115,
        0.0,
        std::f32::consts::TAU,
        24,
    );
    let hub_path = push_closed_poly(Path::new(), &hub_pts);
    shape = shape
        .fill_path_with(&hub_path, FillRule::NonZero, Color::WHITE)
        .stroke_with(hub_pts, true, 0.9, LineCap::Round, Color::srgb(0xCBD5E1));

    shape
}

#[allow(clippy::too_many_arguments)]
pub fn render_settings_panel<S: 'static>(
    active_tab: SettingsTab,
    look: LookConfig,
    position: ScreenPosition,
    hovered_position: Option<ScreenPosition>,
    current_version: &str,
    current_shortcut: &str,
    shortcut_capture: &ShortcutCaptureState,
    auto_check_updates: bool,
    update_state: &UpdateUiState,
    config: &RingsConfig,
    slice_editor: &SliceEditorState,
    ai_pack_statuses: &HashMap<AiPackId, AiPackUiStatus>,
    get_label_edit: fn(&mut S) -> &mut TextEdit,
    get_cmd_edit: fn(&mut S) -> &mut TextEdit,
    on_action: impl Fn(&mut S, SettingsPanelAction, &mut Tx) + Copy + 'static,
    on_slice_action: impl Fn(&mut S, SliceEditorAction) + Copy + 'static,
    on_ai_action: impl Fn(&mut S, AiPacksPanelAction) + Copy + 'static,
) -> El {
    let accent = accent_to_color(look.accent);

    // --- Left Sidebar (Cap-style app icon header + vertical nav + close footer) ---
    let brand_header = row()
        .key("settings-brand-header")
        .w_full()
        .center_y()
        .gap(9.0)
        .px(4.0)
        .child(
            canvas(runering_app_icon_shape(32.0))
                .key("settings-app-icon")
                .size(32.0, 32.0),
        )
        .child(
            col()
                .grow(1.0)
                .gap(1.0)
                .child(
                    text("RuneRing")
                        .key("settings-title")
                        .font(body_semibold())
                        .color(LABEL_PRIMARY),
                )
                .child(
                    text(format!("v{current_version}"))
                        .key("settings-version-sub")
                        .font(caption())
                        .color(LABEL_TERTIARY),
                ),
        );

    let mut nav_col = col().key("settings-sidebar-nav").w_full().gap(3.0);
    for tab in SettingsTab::ALL {
        let active = active_tab == tab;
        let icon_color = if active { accent } else { LABEL_SECONDARY };
        let mut nav_item = row()
            .key(format!(
                "settings-tab-{}",
                tab.label().to_ascii_lowercase().replace(' ', "-")
            ))
            .role("button")
            .label(tab.label())
            .w_full()
            .h(32.0)
            .px(9.0)
            .gap(8.0)
            .center_y()
            .radius(RADIUS_CONTROL)
            .on_press(move |s: &mut S, tx: &mut Tx| {
                on_action(s, SettingsPanelAction::SelectTab(tab), tx)
            })
            .child(slice_icon_el(tab.icon_name(), 15.0, icon_color))
            .child(
                text(tab.label())
                    .font(if active { body_semibold() } else { body() })
                    .color(if active {
                        LABEL_PRIMARY
                    } else {
                        LABEL_SECONDARY
                    }),
            );
        if active {
            nav_item = nav_item
                .fill(active_segment_fill(accent))
                .border(1.0, SPECULAR_RIM);
        }
        nav_col = nav_col.child(nav_item);
    }

    let sidebar = el()
        .key("settings-sidebar-wrap")
        .w(182.0)
        .h_full()
        .pl(6.0)
        .py(6.0)
        .child(
            col()
                .key("settings-sidebar")
                .w_full()
                .h_full()
                .px(11.0)
                .py(12.0)
                .gap(10.0)
                .radius(RADIUS_CARD)
                .fill(Color::srgb(0x101013).alpha(0.42))
                .border(1.0, HAIRLINE)
                .child(brand_header)
                .child(el().w_full().h(1.0).fill(HAIRLINE))
                .child(nav_col)
                .child(el().grow(1.0))
                .child(
                    row()
                        .key("settings-sidebar-footer")
                        .w_full()
                        .center_y()
                        .gap(6.0)
                        .child(
                            row()
                                .key("settings-close-btn")
                                .role("button")
                                .label("Close")
                                .grow(1.0)
                                .h(28.0)
                                .px(10.0)
                                .center()
                                .radius(RADIUS_CONTROL)
                                .fill(CONTROL_BG)
                                .border(1.0, SPECULAR_RIM)
                                .on_press(move |s: &mut S, tx: &mut Tx| {
                                    on_action(s, SettingsPanelAction::Close, tx)
                                })
                                .child(text("Close").font(caption()).color(LABEL_PRIMARY)),
                        )
                        .child(
                            row()
                                .h(28.0)
                                .px(7.0)
                                .center()
                                .radius(RADIUS_CONTROL)
                                .fill(SEGMENT_TRACK_BG)
                                .border(1.0, HAIRLINE)
                                .child(text("Esc").font(caption()).color(LABEL_TERTIARY)),
                        ),
                ),
        );

    // --- Right Content Pane Header ---
    let pane_header = col()
        .key("settings-pane-header")
        .w_full()
        .gap(2.0)
        .child(
            text(active_tab.label())
                .key("settings-pane-title")
                .font(title())
                .color(LABEL_PRIMARY),
        )
        .child(
            text(active_tab.subtitle())
                .key("settings-pane-subtitle")
                .font(subtitle())
                .color(LABEL_SECONDARY),
        );

    // --- Active Tab Body ---
    let tab_body = match active_tab {
        SettingsTab::General => {
            // Hex-style Keycap Shortcut Recorder card
            let listening = matches!(shortcut_capture, ShortcutCaptureState::Listening { .. });
            let (shortcut_sub, shortcut_sub_color) = match shortcut_capture {
                ShortcutCaptureState::Idle => ("Click to record".to_owned(), LABEL_SECONDARY),
                ShortcutCaptureState::Listening { .. } => {
                    ("Press keys · Esc cancel".to_owned(), accent)
                }
                ShortcutCaptureState::Applying => ("Applying…".to_owned(), accent),
                ShortcutCaptureState::Saved { note } => (truncate_preview(note, 24), SYSTEM_GREEN),
                ShortcutCaptureState::Conflict(_) => {
                    ("Previous shortcut kept".to_owned(), LABEL_SECONDARY)
                }
            };

            let mut recorder_btn = row()
                .key("settings-shortcut-recorder-btn")
                .role("button")
                .label(if listening {
                    "Recording shortcut"
                } else {
                    "Record shortcut"
                })
                .h(30.0)
                .px(8.0)
                .gap(4.0)
                .center()
                .radius(RADIUS_CONTROL)
                .fill(if listening {
                    accent.alpha(0.14)
                } else {
                    SEGMENT_TRACK_BG
                })
                .border(
                    1.0,
                    if listening {
                        accent.alpha(0.85)
                    } else {
                        SPECULAR_RIM
                    },
                )
                .on_press(move |s: &mut S, tx: &mut Tx| {
                    on_action(s, SettingsPanelAction::ToggleRecordShortcut, tx)
                });

            match shortcut_capture {
                ShortcutCaptureState::Listening { held_mods, .. } => {
                    if held_mods.is_empty() {
                        recorder_btn =
                            recorder_btn.child(text("Press keys…").font(badge()).color(accent));
                    } else {
                        for cap in held_mods {
                            recorder_btn = recorder_btn.child(
                                row()
                                    .h(20.0)
                                    .px(6.0)
                                    .center()
                                    .radius(4.0)
                                    .fill(accent.alpha(0.22))
                                    .border(1.0, accent.alpha(0.55))
                                    .child(text(cap.as_str()).font(badge()).color(LABEL_PRIMARY)),
                            );
                        }
                        recorder_btn = recorder_btn.child(text("…").font(badge()).color(accent));
                    }
                }
                ShortcutCaptureState::Applying => {
                    recorder_btn =
                        recorder_btn.child(text("Checking…").font(badge()).color(accent));
                }
                _ => {
                    for cap in shortcut_keycaps(current_shortcut) {
                        recorder_btn = recorder_btn.child(
                            row()
                                .h(20.0)
                                .px(6.0)
                                .center()
                                .radius(4.0)
                                .fill(CONTROL_BG)
                                .border(1.0, HAIRLINE)
                                .child(text(cap).font(badge()).color(LABEL_PRIMARY)),
                        );
                    }
                }
            }

            let mut shortcut_card = col()
                .key("settings-shortcut-card")
                .w_full()
                .px(12.0)
                .py(10.0)
                .gap(6.0)
                .radius(RADIUS_CARD)
                .fill(CARD_BG)
                .border(
                    1.0,
                    if matches!(shortcut_capture, ShortcutCaptureState::Conflict(_)) {
                        SYSTEM_RED.alpha(0.45)
                    } else if listening {
                        accent.alpha(0.45)
                    } else {
                        HAIRLINE
                    },
                )
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(8.0)
                        .child(
                            col()
                                .grow(1.0)
                                .gap(1.5)
                                .child(
                                    text("Summon Ring")
                                        .font(body_semibold())
                                        .color(LABEL_PRIMARY),
                                )
                                .child(
                                    text(shortcut_sub)
                                        .key("settings-shortcut-status")
                                        .font(caption())
                                        .color(shortcut_sub_color),
                                ),
                        )
                        .child(recorder_btn),
                );

            match shortcut_capture {
                ShortcutCaptureState::Conflict(err) => {
                    shortcut_card = shortcut_card.child(
                        row()
                            .key("settings-shortcut-conflict")
                            .w_full()
                            .px(8.0)
                            .py(5.0)
                            .radius(5.0)
                            .fill(SYSTEM_RED.alpha(0.14))
                            .border(1.0, SYSTEM_RED.alpha(0.36))
                            .child(text(err.as_str()).font(caption()).color(SYSTEM_RED)),
                    );
                }
                ShortcutCaptureState::Listening {
                    hint: Some(hint), ..
                } => {
                    shortcut_card = shortcut_card.child(
                        row()
                            .key("settings-shortcut-hint")
                            .w_full()
                            .px(8.0)
                            .py(5.0)
                            .radius(5.0)
                            .fill(SYSTEM_ORANGE.alpha(0.12))
                            .border(1.0, SYSTEM_ORANGE.alpha(0.32))
                            .child(text(hint.as_str()).font(caption()).color(SYSTEM_ORANGE)),
                    );
                }
                _ => {}
            }

            col()
                .w_full()
                .gap(14.0)
                .child(
                    col()
                        .key("settings-position-section")
                        .w_full()
                        .gap(6.0)
                        .child(
                            row()
                                .w_full()
                                .center_y()
                                .child(
                                    col().grow(1.0).child(
                                        text("RING POSITION")
                                            .font(section_label())
                                            .color(LABEL_SECONDARY),
                                    ),
                                )
                                .child(
                                    text(hovered_position.unwrap_or(position).name())
                                        .key("settings-position-active-label")
                                        .font(caption())
                                        .color(accent),
                                ),
                        )
                        .child(
                            row()
                                .w_full()
                                .px(14.0)
                                .py(12.0)
                                .gap(16.0)
                                .center_y()
                                .radius(RADIUS_CARD)
                                .fill(CARD_BG)
                                .border(1.0, HAIRLINE)
                                .child(build_position_selector(
                                    position,
                                    hovered_position,
                                    accent,
                                    on_action,
                                ))
                                .child(
                                    col()
                                        .grow(1.0)
                                        .gap(3.0)
                                        .child(
                                            text("Default Anchor")
                                                .font(body_semibold())
                                                .color(LABEL_PRIMARY),
                                        )
                                        .child(
                                            text("Where the ring opens.")
                                                .font(caption())
                                                .color(LABEL_SECONDARY),
                                        )
                                        .child(
                                            text("Settings stay centered.")
                                                .font(caption())
                                                .color(LABEL_TERTIARY),
                                        ),
                                ),
                        ),
                )
                .child(
                    col()
                        .w_full()
                        .gap(6.0)
                        .child(
                            text("GLOBAL SHORTCUT")
                                .font(section_label())
                                .color(LABEL_SECONDARY),
                        )
                        .child(shortcut_card),
                )
        }

        SettingsTab::Appearance => {
            let preview_banner = row()
                .key("settings-live-preview")
                .w_full()
                .h(34.0)
                .px(12.0)
                .gap(9.0)
                .center_y()
                .radius(RADIUS_CARD)
                .fill(CARD_BG)
                .border(1.0, HAIRLINE)
                .child(
                    el().key("settings-preview-dot")
                        .size(9.0, 9.0)
                        .radius(RADIUS_PILL)
                        .fill(accent),
                )
                .child(
                    text(format!(
                        "{} · {} · {}",
                        look.style.name(),
                        look.material.name(),
                        look.accent.name()
                    ))
                    .key("settings-preview-label")
                    .font(body_semibold())
                    .color(LABEL_PRIMARY),
                );

            let mut style_track = row()
                .key("settings-style-row")
                .w_full()
                .px(3.0)
                .py(3.0)
                .gap(2.0)
                .radius(RADIUS_TRACK)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE);
            for style in RingStyle::ALL {
                let active = look.style == style;
                let mut seg = row()
                    .key(format!("style-opt-{}", style.name().to_ascii_lowercase()))
                    .role("button")
                    .label(style.name())
                    .grow(1.0)
                    .h(30.0)
                    .px(4.0)
                    .center()
                    .radius(RADIUS_SEGMENT_THUMB)
                    .on_press(move |s: &mut S, tx: &mut Tx| {
                        on_action(s, SettingsPanelAction::SetStyle(style), tx)
                    })
                    .child(
                        text(style.name())
                            .font(if active { badge() } else { caption() })
                            .color(if active {
                                LABEL_PRIMARY
                            } else {
                                LABEL_SECONDARY
                            }),
                    );
                if active {
                    seg = seg
                        .fill(active_segment_fill(accent))
                        .border(1.0, SPECULAR_RIM);
                }
                style_track = style_track.child(seg);
            }

            let mut material_track = row()
                .key("settings-material-row")
                .w_full()
                .px(3.0)
                .py(3.0)
                .gap(2.0)
                .radius(RADIUS_TRACK)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE);
            for material in RingMaterial::ALL {
                let active = look.material == material;
                let mut seg = row()
                    .key(format!(
                        "material-opt-{}",
                        material.name().to_ascii_lowercase()
                    ))
                    .role("button")
                    .label(material.name())
                    .grow(1.0)
                    .h(30.0)
                    .center()
                    .radius(RADIUS_SEGMENT_THUMB)
                    .on_press(move |s: &mut S, tx: &mut Tx| {
                        on_action(s, SettingsPanelAction::SetMaterial(material), tx)
                    })
                    .child(
                        text(material.name())
                            .font(if active { badge() } else { caption() })
                            .color(if active {
                                LABEL_PRIMARY
                            } else {
                                LABEL_SECONDARY
                            }),
                    );
                if active {
                    seg = seg
                        .fill(active_segment_fill(accent))
                        .border(1.0, SPECULAR_RIM);
                }
                material_track = material_track.child(seg);
            }

            let mut accent_track = row()
                .key("settings-accent-row")
                .w_full()
                .px(3.0)
                .py(3.0)
                .gap(2.0)
                .radius(RADIUS_TRACK)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE);
            for preset in AccentColor::PRESETS {
                let active = look.accent == preset;
                let swatch = accent_to_color(preset);
                let mut seg = row()
                    .key(format!("accent-opt-{}", preset.name().to_ascii_lowercase()))
                    .role("button")
                    .label(preset.name())
                    .grow(1.0)
                    .h(30.0)
                    .px(6.0)
                    .gap(5.0)
                    .center()
                    .radius(RADIUS_SEGMENT_THUMB)
                    .on_press(move |s: &mut S, tx: &mut Tx| {
                        on_action(s, SettingsPanelAction::SetAccent(preset), tx)
                    })
                    .child(el().size(7.0, 7.0).radius(RADIUS_PILL).fill(swatch))
                    .child(
                        text(preset.name())
                            .font(if active { badge() } else { caption() })
                            .color(if active {
                                LABEL_PRIMARY
                            } else {
                                LABEL_SECONDARY
                            }),
                    );
                if active {
                    seg = seg
                        .fill(active_segment_fill(accent))
                        .border(1.0, SPECULAR_RIM);
                }
                accent_track = accent_track.child(seg);
            }

            col()
                .w_full()
                .gap(12.0)
                .child(preview_banner)
                .child(
                    col()
                        .w_full()
                        .gap(5.0)
                        .child(text("STYLE").font(section_label()).color(LABEL_SECONDARY))
                        .child(style_track),
                )
                .child(
                    col()
                        .w_full()
                        .gap(5.0)
                        .child(
                            text("MATERIAL")
                                .font(section_label())
                                .color(LABEL_SECONDARY),
                        )
                        .child(material_track),
                )
                .child(
                    col()
                        .w_full()
                        .gap(5.0)
                        .child(text("ACCENT").font(section_label()).color(LABEL_SECONDARY))
                        .child(accent_track),
                )
        }

        SettingsTab::Slices => render_slice_editor_body(
            config,
            slice_editor,
            accent,
            get_label_edit,
            get_cmd_edit,
            on_slice_action,
            5,
        ),

        SettingsTab::AiPacks => render_ai_packs_list(ai_pack_statuses, accent, on_ai_action),

        SettingsTab::Updates => {
            let (status_text, status_color, update_progress) = match update_state {
                UpdateUiState::Idle => ("Ready to check".to_owned(), LABEL_SECONDARY, None),
                UpdateUiState::Checking => ("Checking for updates…".to_owned(), accent, None),
                UpdateUiState::UpToDate => ("Up to date".to_owned(), SYSTEM_GREEN, None),
                UpdateUiState::Available(rel) => {
                    (format!("Update v{} available", rel.version), accent, None)
                }
                UpdateUiState::Installing { downloaded, total } => {
                    let (label, frac) = format_download_progress(*downloaded, *total);
                    (format!("Downloading · {label}"), accent, Some(frac))
                }
                UpdateUiState::Installed { version } => (
                    format!("Updated to v{version} · restart to apply"),
                    SYSTEM_GREEN,
                    None,
                ),
                UpdateUiState::PackageManaged { version, .. } => (
                    format!("v{version} available (package-managed)"),
                    SYSTEM_ORANGE,
                    None,
                ),
                UpdateUiState::Error(msg) => (truncate_preview(msg, 34), SYSTEM_RED, None),
            };

            let auto_color = if auto_check_updates {
                SYSTEM_GREEN
            } else {
                LABEL_SECONDARY
            };

            let mut update_actions = row()
                .key("settings-updates-actions")
                .w_full()
                .center_y()
                .gap(8.0)
                .child(
                    row()
                        .key("settings-auto-update-btn")
                        .role("button")
                        .label(if auto_check_updates {
                            "Auto: On"
                        } else {
                            "Auto: Off"
                        })
                        .h(30.0)
                        .px(11.0)
                        .gap(6.0)
                        .center()
                        .radius(RADIUS_CONTROL)
                        .fill(if auto_check_updates {
                            SYSTEM_GREEN.alpha(0.14)
                        } else {
                            CONTROL_BG
                        })
                        .border(
                            1.0,
                            if auto_check_updates {
                                SYSTEM_GREEN.alpha(0.45)
                            } else {
                                HAIRLINE
                            },
                        )
                        .on_press(move |s: &mut S, tx: &mut Tx| {
                            on_action(s, SettingsPanelAction::ToggleAutoCheckUpdates, tx)
                        })
                        .child(el().size(6.0, 6.0).radius(RADIUS_PILL).fill(auto_color))
                        .child(
                            text(if auto_check_updates {
                                "Auto: On"
                            } else {
                                "Auto: Off"
                            })
                            .font(badge())
                            .color(if auto_check_updates {
                                SYSTEM_GREEN
                            } else {
                                LABEL_SECONDARY
                            }),
                        ),
                )
                .child(
                    row()
                        .key("settings-check-updates-btn")
                        .role("button")
                        .label("Check for Updates")
                        .h(30.0)
                        .px(12.0)
                        .center()
                        .radius(RADIUS_CONTROL)
                        .fill(CONTROL_BG)
                        .border(1.0, SPECULAR_RIM)
                        .on_press(move |s: &mut S, tx: &mut Tx| {
                            on_action(s, SettingsPanelAction::CheckForUpdates, tx)
                        })
                        .child(text("Check for Updates").font(badge()).color(LABEL_PRIMARY)),
                );

            match update_state {
                UpdateUiState::Available(rel) => {
                    update_actions = update_actions.child(
                        row()
                            .key("settings-install-update-btn")
                            .role("button")
                            .label(format!("Install v{}", rel.version))
                            .grow(1.0)
                            .h(30.0)
                            .px(12.0)
                            .center()
                            .radius(RADIUS_CONTROL)
                            .fill(accent)
                            .on_press(move |s: &mut S, tx: &mut Tx| {
                                on_action(s, SettingsPanelAction::InstallUpdate, tx)
                            })
                            .child(
                                text(format!("Install v{}", rel.version))
                                    .font(badge())
                                    .color(on_accent_label(accent)),
                            ),
                    );
                }
                UpdateUiState::PackageManaged { .. } => {
                    update_actions = update_actions.child(
                        row()
                            .key("settings-open-release-btn")
                            .role("button")
                            .label("Open Release")
                            .grow(1.0)
                            .h(30.0)
                            .px(12.0)
                            .center()
                            .radius(RADIUS_CONTROL)
                            .fill(accent)
                            .on_press(move |s: &mut S, tx: &mut Tx| {
                                on_action(s, SettingsPanelAction::OpenReleaseUrl, tx)
                            })
                            .child(
                                text("Open Release")
                                    .font(badge())
                                    .color(on_accent_label(accent)),
                            ),
                    );
                }
                _ => {}
            }

            let mut updates_card = col()
                .key("settings-updates-card")
                .w_full()
                .px(14.0)
                .py(12.0)
                .gap(10.0)
                .radius(RADIUS_CARD)
                .fill(CARD_BG)
                .border(1.0, HAIRLINE)
                .child(
                    row()
                        .key("settings-updates-status-row")
                        .w_full()
                        .center_y()
                        .gap(8.0)
                        .child(
                            row()
                                .key("settings-version-pill")
                                .h(22.0)
                                .px(8.0)
                                .center()
                                .radius(5.0)
                                .fill(CONTROL_BG)
                                .child(
                                    text(format!("v{current_version}"))
                                        .font(badge())
                                        .color(LABEL_PRIMARY),
                                ),
                        )
                        .child(
                            text(status_text)
                                .key("settings-updates-status-text")
                                .font(body())
                                .color(status_color),
                        ),
                );
            if let Some(frac) = update_progress {
                updates_card = updates_card.child(render_progress_bar(
                    "settings-update-progress",
                    frac,
                    accent,
                ));
            }
            updates_card = updates_card.child(update_actions);

            col().w_full().gap(12.0).child(updates_card).child(
                text("Verified via SHA-256 before updating.")
                    .font(caption())
                    .color(LABEL_TERTIARY),
            )
        }
    };

    let content_pane = col()
        .key("settings-content-pane")
        .grow(1.0)
        .h_full()
        .px(18.0)
        .py(16.0)
        .gap(12.0)
        .clip_x()
        .child(pane_header)
        .child(tab_body)
        .child(el().grow(1.0))
        .child(
            text("Saved automatically to rings.toml")
                .key("settings-footer")
                .font(caption())
                .color(LABEL_TERTIARY),
        );

    col()
        .key("settings-panel-frame")
        .w_full()
        .h_full()
        .px(8.0)
        .py(8.0)
        .child(with_sheet_material(
            row()
                .key("settings-panel")
                .w_full()
                .h_full()
                .clip_x()
                .radius(RADIUS_SHEET)
                .fill(sheet_bg(look.material))
                .border(1.0, SPECULAR_RIM)
                .child(sidebar)
                .child(content_pane),
            look.material,
        ))
}

fn tool_params_heading(tool: ToolId, fallback: &str) -> String {
    match tool {
        ToolId::ImageCompress => "Compress Image".to_owned(),
        ToolId::ImageResize => "Resize Image".to_owned(),
        ToolId::ImageConvert => "Convert Image".to_owned(),
        ToolId::VideoCompress => "Compress Video".to_owned(),
        ToolId::VideoTrim => "Trim Video".to_owned(),
        ToolId::AudioTrim => "Trim Audio".to_owned(),
        ToolId::VideoChangeSpeed => "Video Speed".to_owned(),
        ToolId::AudioChangeSpeed => "Audio Speed".to_owned(),
        ToolId::VideoExtractAudio => "Extract Audio".to_owned(),
        ToolId::AudioConvert => "Convert Audio".to_owned(),
        ToolId::FileRename => "Rename File".to_owned(),
        _ => fallback.to_owned(),
    }
}

fn param_segment<S: 'static>(
    key: String,
    label: &'static str,
    active: bool,
    accent: Color,
    action: ToolParamsAction,
    on_action: impl Fn(&mut S, ToolParamsAction, &mut Tx) + Copy + 'static,
) -> El {
    let mut seg = row()
        .key(key)
        .role("button")
        .label(label)
        .grow(1.0)
        .h(30.0)
        .px(6.0)
        .center()
        .radius(RADIUS_SEGMENT_THUMB)
        .on_press(move |s: &mut S, tx: &mut Tx| on_action(s, action.clone(), tx))
        .child(
            text(label)
                .font(if active { body_semibold() } else { body() })
                .color(if active {
                    LABEL_PRIMARY
                } else {
                    LABEL_SECONDARY
                }),
        );
    if active {
        seg = seg
            .fill(active_segment_fill(accent))
            .border(1.0, SPECULAR_RIM);
    }
    seg
}

/// Renders the inline Tool Parameters macOS sheet (`ActivePanel::ToolParams`).
pub fn render_tool_params_panel<S: 'static>(
    tp: &ToolParamsState,
    input_hint: &str,
    look: LookConfig,
    get_rename_edit: fn(&mut S) -> &mut TextEdit,
    on_action: impl Fn(&mut S, ToolParamsAction, &mut Tx) + Copy + 'static,
) -> El {
    let accent = accent_to_color(look.accent);
    let heading = tool_params_heading(tp.tool, &tp.label);
    let subtitle_text = truncate_preview(input_hint, 36);

    let header = row()
        .key("tool-params-header")
        .w_full()
        .center_y()
        .gap(8.0)
        .child(
            col()
                .grow(1.0)
                .gap(2.0)
                .child(
                    text(heading)
                        .key("tool-params-title")
                        .font(title())
                        .color(LABEL_PRIMARY),
                )
                .child(
                    text(subtitle_text)
                        .key("tool-params-subtitle")
                        .font(subtitle())
                        .color(LABEL_SECONDARY),
                ),
        )
        .child(
            row()
                .key("tool-params-close-btn")
                .role("button")
                .label("Close")
                .h(26.0)
                .px(10.0)
                .center()
                .radius(RADIUS_PILL)
                .fill(CONTROL_BG)
                .border(1.0, SPECULAR_RIM)
                .on_press(move |s: &mut S, tx: &mut Tx| on_action(s, ToolParamsAction::Cancel, tx))
                .child(text("Close").font(caption()).color(LABEL_PRIMARY)),
        );

    let body_el = match &tp.params {
        ToolParams::ImageCompress { quality } => {
            let mut q_track = row()
                .key("tp-quality-row")
                .w_full()
                .px(3.0)
                .py(3.0)
                .gap(2.0)
                .radius(RADIUS_TRACK)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE);
            for (q, lbl) in [(60u8, "60"), (75, "75"), (85, "85"), (92, "92")] {
                q_track = q_track.child(param_segment(
                    format!("tp-quality-{q}"),
                    lbl,
                    *quality == q,
                    accent,
                    ToolParamsAction::SetQuality(q),
                    on_action,
                ));
            }

            let estimate_text =
                format_estimate_readout(tp.original_bytes, tp.estimated_bytes, tp.estimating);
            let orig_sub = match tp.original_bytes {
                Some(orig) => format!(
                    "Original {} · Non-destructive sibling output",
                    format_byte_size(orig)
                ),
                None => "Non-destructive sibling output · Undo supported".to_owned(),
            };

            let estimate_card = col()
                .key("tool-params-estimate")
                .w_full()
                .px(14.0)
                .py(12.0)
                .gap(5.0)
                .radius(RADIUS_CARD)
                .fill(CARD_BG)
                .border(1.0, HAIRLINE)
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(8.0)
                        .child(el().size(8.0, 8.0).radius(RADIUS_PILL).fill(accent))
                        .child(
                            text(estimate_text)
                                .key("tool-params-estimate-value")
                                .font(body_semibold())
                                .color(LABEL_PRIMARY),
                        ),
                )
                .child(
                    text(orig_sub)
                        .key("tool-params-estimate-sub")
                        .font(caption())
                        .color(LABEL_SECONDARY),
                );

            col()
                .w_full()
                .gap(12.0)
                .child(
                    col()
                        .w_full()
                        .gap(6.0)
                        .child(
                            text("QUALITY PRESET")
                                .font(section_label())
                                .color(LABEL_SECONDARY),
                        )
                        .child(q_track),
                )
                .child(estimate_card)
        }

        ToolParams::ImageResize { width, height } => {
            let row_top = row()
                .key("tp-resize-row-0")
                .w_full()
                .px(3.0)
                .py(3.0)
                .gap(2.0)
                .radius(RADIUS_TRACK)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE)
                .child(param_segment(
                    "tp-resize-1920x1080".to_owned(),
                    "1920×1080",
                    *width == 1920 && *height == 1080,
                    accent,
                    ToolParamsAction::SetResize(1920, 1080),
                    on_action,
                ))
                .child(param_segment(
                    "tp-resize-1280x720".to_owned(),
                    "1280×720",
                    *width == 1280 && *height == 720,
                    accent,
                    ToolParamsAction::SetResize(1280, 720),
                    on_action,
                ));
            let row_bot = row()
                .key("tp-resize-row-1")
                .w_full()
                .px(3.0)
                .py(3.0)
                .gap(2.0)
                .radius(RADIUS_TRACK)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE)
                .child(param_segment(
                    "tp-resize-1024x1024".to_owned(),
                    "1024×1024",
                    *width == 1024 && *height == 1024,
                    accent,
                    ToolParamsAction::SetResize(1024, 1024),
                    on_action,
                ))
                .child(param_segment(
                    "tp-resize-800x600".to_owned(),
                    "800×600",
                    *width == 800 && *height == 600,
                    accent,
                    ToolParamsAction::SetResize(800, 600),
                    on_action,
                ));

            col()
                .w_full()
                .gap(8.0)
                .child(
                    text("TARGET DIMENSIONS")
                        .font(section_label())
                        .color(LABEL_SECONDARY),
                )
                .child(row_top)
                .child(row_bot)
        }

        ToolParams::ImageConvert { target } => {
            let mut fmt_row = row()
                .key("tp-img-format-row")
                .w_full()
                .px(3.0)
                .py(3.0)
                .gap(2.0)
                .radius(RADIUS_TRACK)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE);
            for (fmt, lbl) in [
                (ImageFormatTarget::Png, "PNG"),
                (ImageFormatTarget::Jpg, "JPG"),
                (ImageFormatTarget::Webp, "WebP"),
            ] {
                fmt_row = fmt_row.child(param_segment(
                    format!("tp-img-fmt-{}", lbl.to_ascii_lowercase()),
                    lbl,
                    *target == fmt,
                    accent,
                    ToolParamsAction::SetImageFormat(fmt),
                    on_action,
                ));
            }
            col()
                .w_full()
                .gap(6.0)
                .child(
                    text("OUTPUT FORMAT")
                        .font(section_label())
                        .color(LABEL_SECONDARY),
                )
                .child(fmt_row)
        }

        ToolParams::VideoCompress { crf } => {
            let mut crf_row = row()
                .key("tp-crf-row")
                .w_full()
                .px(3.0)
                .py(3.0)
                .gap(2.0)
                .radius(RADIUS_TRACK)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE);
            for (val, lbl) in [(22u8, "22 High"), (28, "28 Balanced"), (34, "34 Compact")] {
                crf_row = crf_row.child(param_segment(
                    format!("tp-crf-{val}"),
                    lbl,
                    *crf == val,
                    accent,
                    ToolParamsAction::SetVideoCrf(val),
                    on_action,
                ));
            }
            col()
                .w_full()
                .gap(6.0)
                .child(
                    text("QUALITY PROFILE (H.264 CRF)")
                        .font(section_label())
                        .color(LABEL_SECONDARY),
                )
                .child(crf_row)
        }

        ToolParams::MediaTrim { duration_secs, .. } => {
            let mut dur_row = row()
                .key("tp-trim-row")
                .w_full()
                .px(3.0)
                .py(3.0)
                .gap(2.0)
                .radius(RADIUS_TRACK)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE);
            for (secs, lbl) in [(5.0f32, "5s"), (10.0, "10s"), (30.0, "30s"), (60.0, "60s")] {
                dur_row = dur_row.child(param_segment(
                    format!("tp-trim-{}s", secs as u32),
                    lbl,
                    (*duration_secs - secs).abs() < 0.01,
                    accent,
                    ToolParamsAction::SetTrimDuration(secs),
                    on_action,
                ));
            }
            col()
                .w_full()
                .gap(6.0)
                .child(
                    text("CLIP DURATION")
                        .font(section_label())
                        .color(LABEL_SECONDARY),
                )
                .child(dur_row)
        }

        ToolParams::MediaSpeed { factor } => {
            let mut spd_row = row()
                .key("tp-speed-row")
                .w_full()
                .px(3.0)
                .py(3.0)
                .gap(2.0)
                .radius(RADIUS_TRACK)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE);
            for (val, lbl) in [
                (0.5f32, "0.5×"),
                (0.75, "0.75×"),
                (1.25, "1.25×"),
                (1.5, "1.5×"),
                (2.0, "2.0×"),
            ] {
                spd_row = spd_row.child(param_segment(
                    format!("tp-speed-{}", (val * 100.0).round() as u32),
                    lbl,
                    (*factor - val).abs() < 0.01,
                    accent,
                    ToolParamsAction::SetSpeed(val),
                    on_action,
                ));
            }
            col()
                .w_full()
                .gap(6.0)
                .child(
                    text("PLAYBACK SPEED")
                        .font(section_label())
                        .color(LABEL_SECONDARY),
                )
                .child(spd_row)
        }

        ToolParams::AudioFormat { format } => {
            let mut aud_row = row()
                .key("tp-audio-row")
                .w_full()
                .px(3.0)
                .py(3.0)
                .gap(2.0)
                .radius(RADIUS_TRACK)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE);
            for (fmt, lbl) in [
                (AudioFormat::Mp3, "MP3"),
                (AudioFormat::M4a, "M4A"),
                (AudioFormat::Wav, "WAV"),
                (AudioFormat::Flac, "FLAC"),
            ] {
                aud_row = aud_row.child(param_segment(
                    format!("tp-audio-{}", lbl.to_ascii_lowercase()),
                    lbl,
                    *format == fmt,
                    accent,
                    ToolParamsAction::SetAudioFormat(fmt),
                    on_action,
                ));
            }
            col()
                .w_full()
                .gap(6.0)
                .child(
                    text("AUDIO FORMAT")
                        .font(section_label())
                        .color(LABEL_SECONDARY),
                )
                .child(aud_row)
        }

        ToolParams::FileRename { .. } => {
            let input_box = el()
                .key("tp-rename-box")
                .w_full()
                .h(38.0)
                .px(12.0)
                .center_y()
                .radius(RADIUS_CONTROL)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, accent.alpha(0.55))
                .child(
                    text_input(&tp.rename_edit, body())
                        .key("tp-rename-input")
                        .label("New file name")
                        .w_full()
                        .color(LABEL_PRIMARY)
                        .on_edit(get_rename_edit)
                        .on_submit(move |s: &mut S, tx: &mut Tx| {
                            on_action(s, ToolParamsAction::Run, tx)
                        }),
                );

            col()
                .w_full()
                .gap(8.0)
                .child(
                    text("NEW FILE NAME")
                        .font(section_label())
                        .color(LABEL_SECONDARY),
                )
                .child(input_box)
        }

        ToolParams::Default
        | ToolParams::ImageCrop { .. }
        | ToolParams::FileDest { .. }
        | ToolParams::Transcribe { .. } => col()
            .w_full()
            .child(text("Ready to execute").font(body()).color(LABEL_SECONDARY)),
    };

    let actions = row()
        .key("tool-params-actions")
        .w_full()
        .gap(10.0)
        .child(
            row()
                .key("tool-params-cancel-btn")
                .role("button")
                .label("Cancel")
                .grow(1.0)
                .h(36.0)
                .center()
                .radius(RADIUS_CONTROL)
                .fill(CONTROL_BG)
                .border(1.0, SPECULAR_RIM)
                .on_press(move |s: &mut S, tx: &mut Tx| on_action(s, ToolParamsAction::Cancel, tx))
                .child(text("Cancel").font(body_semibold()).color(LABEL_PRIMARY)),
        )
        .child(
            row()
                .key("tool-params-run-btn")
                .role("button")
                .label("Run")
                .grow(1.0)
                .h(36.0)
                .center()
                .radius(RADIUS_CONTROL)
                .fill(accent)
                .on_press(move |s: &mut S, tx: &mut Tx| on_action(s, ToolParamsAction::Run, tx))
                .child(
                    text("Run")
                        .font(body_semibold())
                        .color(on_accent_label(accent)),
                ),
        );

    let footer = text("Enter to run · Esc to cancel")
        .key("tool-params-footer")
        .font(caption())
        .color(LABEL_TERTIARY);

    col()
        .key("tool-params-panel-frame")
        .w_full()
        .h_full()
        .px(8.0)
        .py(8.0)
        .child(with_sheet_material(
            col()
                .key("tool-params-panel")
                .w_full()
                .px(18.0)
                .py(16.0)
                .gap(12.0)
                .radius(RADIUS_SHEET)
                .fill(sheet_bg(look.material))
                .border(1.0, SPECULAR_RIM)
                .child(header)
                .child(body_el)
                .child(actions)
                .child(footer),
            look.material,
        ))
}

const EDITOR_CATEGORIES: [RingCategory; 6] = [
    RingCategory::Images,
    RingCategory::Video,
    RingCategory::Audio,
    RingCategory::Pdf,
    RingCategory::Files,
    RingCategory::Starter,
];

/// Shared body of the visual Slice Editor (used inside `SettingsTab::Slices` and
/// the standalone `ActivePanel::SliceEditor` sheet).
#[allow(clippy::too_many_arguments)]
fn render_slice_editor_body<S: 'static>(
    config: &RingsConfig,
    editor: &SliceEditorState,
    accent: Color,
    get_label_edit: fn(&mut S) -> &mut TextEdit,
    get_cmd_edit: fn(&mut S) -> &mut TextEdit,
    on_action: impl Fn(&mut S, SliceEditorAction) + Copy + 'static,
    max_visible: usize,
) -> El {
    let slices = config.slices_for(editor.category);

    // macOS Recessed Segmented Control for ring categories
    let mut tabs_row = row()
        .key("slice-editor-tabs")
        .w_full()
        .px(3.0)
        .py(3.0)
        .gap(2.0)
        .radius(RADIUS_TRACK)
        .fill(SEGMENT_TRACK_BG)
        .border(1.0, HAIRLINE);
    for cat in EDITOR_CATEGORIES {
        let active = editor.category == cat;
        let mut seg = row()
            .key(format!("se-tab-{}", cat.name().to_ascii_lowercase()))
            .role("button")
            .label(cat.name())
            .grow(1.0)
            .h(24.0)
            .px(4.0)
            .center()
            .radius(RADIUS_SEGMENT_THUMB)
            .on_press(move |s: &mut S| on_action(s, SliceEditorAction::SelectCategory(cat)))
            .child(
                text(cat.name())
                    .font(if active { badge() } else { caption() })
                    .color(if active {
                        LABEL_PRIMARY
                    } else {
                        LABEL_SECONDARY
                    }),
            );
        if active {
            seg = seg
                .fill(active_segment_fill(accent))
                .border(1.0, SPECULAR_RIM);
        }
        tabs_row = tabs_row.child(seg);
    }

    let mut list_col = col().key("slice-editor-list").w_full().gap(4.0);
    if slices.is_empty() {
        list_col = list_col.child(
            el().key("slice-editor-empty")
                .w_full()
                .h(48.0)
                .center()
                .radius(RADIUS_CARD)
                .fill(CARD_BG)
                .border(1.0, HAIRLINE)
                .child(
                    text("No slices in this ring yet")
                        .font(body())
                        .color(LABEL_SECONDARY),
                ),
        );
    } else {
        let count = slices.len();
        for (idx, slice) in slices.iter().take(max_visible).enumerate() {
            let label_preview = truncate_preview(&slice.label, 24);
            let can_up = idx > 0;
            let can_down = idx + 1 < count;

            let item_row = row()
                .key(format!("se-slice-row-{idx}"))
                .w_full()
                .h(25.0)
                .px(9.0)
                .gap(7.0)
                .center_y()
                .radius(RADIUS_CONTROL)
                .fill(CARD_BG)
                .border(1.0, HAIRLINE)
                .child(
                    slice_icon_el(&slice.icon, 14.0, accent.alpha(0.92))
                        .key(format!("se-slice-icon-{idx}")),
                )
                .child(
                    col()
                        .grow(1.0)
                        .child(text(label_preview).font(caption()).color(LABEL_PRIMARY)),
                )
                .child(
                    row()
                        .key(format!("se-up-{idx}"))
                        .role("button")
                        .label("Move up")
                        .size(20.0, 18.0)
                        .center()
                        .radius(5.0)
                        .fill(if can_up {
                            CONTROL_BG
                        } else {
                            Color::WHITE.alpha(0.03)
                        })
                        .border(
                            1.0,
                            if can_up {
                                HAIRLINE
                            } else {
                                Color::WHITE.alpha(0.04)
                            },
                        )
                        .on_press(move |s: &mut S| on_action(s, SliceEditorAction::MoveUp(idx)))
                        .child(text("↑").font(badge()).color(if can_up {
                            LABEL_PRIMARY
                        } else {
                            LABEL_TERTIARY
                        })),
                )
                .child(
                    row()
                        .key(format!("se-down-{idx}"))
                        .role("button")
                        .label("Move down")
                        .size(20.0, 18.0)
                        .center()
                        .radius(5.0)
                        .fill(if can_down {
                            CONTROL_BG
                        } else {
                            Color::WHITE.alpha(0.03)
                        })
                        .border(
                            1.0,
                            if can_down {
                                HAIRLINE
                            } else {
                                Color::WHITE.alpha(0.04)
                            },
                        )
                        .on_press(move |s: &mut S| on_action(s, SliceEditorAction::MoveDown(idx)))
                        .child(text("↓").font(badge()).color(if can_down {
                            LABEL_PRIMARY
                        } else {
                            LABEL_TERTIARY
                        })),
                )
                .child(
                    row()
                        .key(format!("se-rm-{idx}"))
                        .role("button")
                        .label("Remove")
                        .size(20.0, 18.0)
                        .center()
                        .radius(5.0)
                        .fill(SYSTEM_RED.alpha(0.14))
                        .border(1.0, SYSTEM_RED.alpha(0.36))
                        .on_press(move |s: &mut S| on_action(s, SliceEditorAction::Remove(idx)))
                        .child(text("×").font(badge()).color(SYSTEM_RED)),
                );

            list_col = list_col.child(item_row);
        }
    }

    let label_box = col()
        .grow(0.42)
        .gap(3.0)
        .child(text("LABEL").font(section_label()).color(LABEL_SECONDARY))
        .child(
            el().key("se-label-box")
                .w_full()
                .h(28.0)
                .px(8.0)
                .center_y()
                .radius(RADIUS_CONTROL)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE)
                .child(
                    text_input(&editor.label_edit, body())
                        .key("se-label-input")
                        .label("Slice label")
                        .w_full()
                        .color(LABEL_PRIMARY)
                        .on_edit(get_label_edit)
                        .on_submit(move |s: &mut S, _tx: &mut Tx| {
                            on_action(s, SliceEditorAction::AddAndSave)
                        }),
                ),
        );

    let cmd_box = col()
        .grow(0.58)
        .gap(3.0)
        .child(
            text("COMMAND (E.G. code {path})")
                .font(section_label())
                .color(LABEL_SECONDARY),
        )
        .child(
            el().key("se-cmd-box")
                .w_full()
                .h(28.0)
                .px(8.0)
                .center_y()
                .radius(RADIUS_CONTROL)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE)
                .child(
                    text_input(&editor.cmd_edit, body())
                        .key("se-cmd-input")
                        .label("Shell command")
                        .w_full()
                        .color(LABEL_PRIMARY)
                        .on_edit(get_cmd_edit)
                        .on_submit(move |s: &mut S, _tx: &mut Tx| {
                            on_action(s, SliceEditorAction::AddAndSave)
                        }),
                ),
        );

    let mut icon_row = row()
        .key("se-icon-picker-row")
        .w_full()
        .px(3.0)
        .py(3.0)
        .gap(3.0)
        .radius(RADIUS_TRACK)
        .fill(SEGMENT_TRACK_BG)
        .border(1.0, HAIRLINE);
    for (idx, preset) in SLICE_ICON_PRESETS.iter().enumerate() {
        let active = editor.selected_icon == idx;
        let icon_color = if active {
            LABEL_PRIMARY
        } else {
            LABEL_SECONDARY
        };
        let mut cell = row()
            .key(format!("se-icon-preset-{preset}"))
            .role("button")
            .label(*preset)
            .grow(1.0)
            .h(24.0)
            .center()
            .radius(RADIUS_SEGMENT_THUMB)
            .on_press(move |s: &mut S| on_action(s, SliceEditorAction::SelectIcon(idx)))
            .child(slice_icon_el(preset, 15.0, icon_color));
        if active {
            cell = cell
                .fill(active_segment_fill(accent))
                .border(1.0, SPECULAR_RIM);
        }
        icon_row = icon_row.child(cell);
    }

    let add_form = col()
        .key("slice-editor-add-form")
        .w_full()
        .px(10.0)
        .py(8.0)
        .gap(6.0)
        .radius(RADIUS_CARD)
        .fill(CARD_BG)
        .border(1.0, HAIRLINE)
        .child(row().w_full().gap(8.0).child(label_box).child(cmd_box))
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(el().grow(1.0).child(icon_row))
                .child(
                    row()
                        .key("se-add-save-btn")
                        .role("button")
                        .label("Add & Save")
                        .h(28.0)
                        .px(12.0)
                        .center()
                        .radius(RADIUS_CONTROL)
                        .fill(accent)
                        .on_press(move |s: &mut S| on_action(s, SliceEditorAction::AddAndSave))
                        .child(
                            text("Add & Save")
                                .font(badge())
                                .color(on_accent_label(accent)),
                        ),
                ),
        );

    col()
        .w_full()
        .gap(8.0)
        .child(tabs_row)
        .child(list_col)
        .child(add_form)
}

/// Renders the visual `rings.toml` Slice Editor macOS sheet (`ActivePanel::SliceEditor`).
pub fn render_slice_editor_panel<S: 'static>(
    config: &RingsConfig,
    editor: &SliceEditorState,
    look: LookConfig,
    get_label_edit: fn(&mut S) -> &mut TextEdit,
    get_cmd_edit: fn(&mut S) -> &mut TextEdit,
    on_action: impl Fn(&mut S, SliceEditorAction) + Copy + 'static,
) -> El {
    let accent = accent_to_color(look.accent);
    let slices = config.slices_for(editor.category);

    let header = row()
        .key("slice-editor-header")
        .w_full()
        .center_y()
        .gap(6.0)
        .child(
            col()
                .grow(1.0)
                .gap(1.5)
                .child(
                    text("Slice Editor")
                        .key("slice-editor-title")
                        .font(title())
                        .color(LABEL_PRIMARY),
                )
                .child(
                    text(format!(
                        "{} ring · {} slices",
                        editor.category.name(),
                        slices.len()
                    ))
                    .key("slice-editor-subtitle")
                    .font(subtitle())
                    .color(LABEL_SECONDARY),
                ),
        )
        .child(
            row()
                .key("slice-editor-back-btn")
                .role("button")
                .label("Settings")
                .h(26.0)
                .px(10.0)
                .center()
                .radius(RADIUS_PILL)
                .fill(CONTROL_BG)
                .border(1.0, HAIRLINE)
                .on_press(move |s: &mut S| on_action(s, SliceEditorAction::BackToSettings))
                .child(text("Settings").font(caption()).color(LABEL_SECONDARY)),
        )
        .child(
            row()
                .key("slice-editor-close-btn")
                .role("button")
                .label("Close")
                .h(26.0)
                .px(10.0)
                .center()
                .radius(RADIUS_PILL)
                .fill(CONTROL_BG)
                .border(1.0, SPECULAR_RIM)
                .on_press(move |s: &mut S| on_action(s, SliceEditorAction::Close))
                .child(text("Close").font(caption()).color(LABEL_PRIMARY)),
        );

    let body = render_slice_editor_body(
        config,
        editor,
        accent,
        get_label_edit,
        get_cmd_edit,
        on_action,
        8,
    );

    let footer = text("Changes persist to rings.toml off the UI thread · Esc to close")
        .key("slice-editor-footer")
        .font(caption())
        .color(LABEL_TERTIARY);

    col()
        .key("slice-editor-panel-frame")
        .w_full()
        .h_full()
        .px(8.0)
        .py(8.0)
        .child(with_sheet_material(
            col()
                .key("slice-editor-panel")
                .w_full()
                .px(18.0)
                .py(14.0)
                .gap(8.0)
                .radius(RADIUS_SHEET)
                .fill(sheet_bg(look.material))
                .border(1.0, SPECULAR_RIM)
                .child(header)
                .child(body)
                .child(footer),
            look.material,
        ))
}

fn ai_pack_icon(id: AiPackId) -> &'static str {
    match id {
        AiPackId::BackgroundRemoval => "cutout",
        AiPackId::PdfOcr => "ocr",
        AiPackId::ShareSafelyPii => "shield",
        AiPackId::TinyAsrSpeech => "mic",
    }
}

fn ai_pack_slug(id: AiPackId) -> &'static str {
    match id {
        AiPackId::BackgroundRemoval => "rmbg",
        AiPackId::PdfOcr => "ocr",
        AiPackId::ShareSafelyPii => "pii",
        AiPackId::TinyAsrSpeech => "tinyasr",
    }
}

fn ai_pack_description(id: AiPackId) -> &'static str {
    match id {
        AiPackId::BackgroundRemoval => "Cutout subjects to transparent PNG",
        AiPackId::PdfOcr => "Extract text from PDFs & images",
        AiPackId::ShareSafelyPii => "Auto-blur faces, emails & secrets",
        AiPackId::TinyAsrSpeech => "Offline transcription & live dictation",
    }
}

/// Shared list of Local AI Pack cards (used inside `SettingsTab::AiPacks` and
/// the standalone `ActivePanel::AiPacks` sheet).
fn render_ai_packs_list<S: 'static>(
    statuses: &HashMap<AiPackId, AiPackUiStatus>,
    accent: Color,
    on_action: impl Fn(&mut S, AiPacksPanelAction) + Copy + 'static,
) -> El {
    let mut list = col().key("ai-packs-list").w_full().gap(6.0);

    for spec in AiPackRegistry::catalog() {
        let id = spec.id;
        let slug = ai_pack_slug(id);
        let status = statuses.get(&id).cloned().unwrap_or_default();
        let is_installed = matches!(status, AiPackUiStatus::Installed(_));
        let is_downloading = matches!(status, AiPackUiStatus::Downloading { .. });

        let (status_label, status_color, status_fill, status_border, progress_frac) = match &status
        {
            AiPackUiStatus::Idle => (
                if id == AiPackId::TinyAsrSpeech {
                    "Required for Transcribe & Dictate".to_owned()
                } else {
                    "Built-in Offline + Pack".to_owned()
                },
                LABEL_SECONDARY,
                CONTROL_BG,
                HAIRLINE,
                None,
            ),
            AiPackUiStatus::Downloading { downloaded, total } => {
                let (label, frac) = format_download_progress(*downloaded, *total);
                (
                    label,
                    accent,
                    accent.alpha(0.14),
                    accent.alpha(0.45),
                    Some(frac),
                )
            }
            AiPackUiStatus::Installed(bytes) => (
                format!("Installed · {}", format_byte_size(*bytes)),
                SYSTEM_GREEN,
                SYSTEM_GREEN.alpha(0.14),
                SYSTEM_GREEN.alpha(0.40),
                None,
            ),
            AiPackUiStatus::Error(msg) => (
                truncate_preview(msg, 28),
                SYSTEM_RED,
                SYSTEM_RED.alpha(0.14),
                SYSTEM_RED.alpha(0.40),
                None,
            ),
        };

        let action_btn = if is_installed {
            row()
                .key(format!("ai-pack-remove-{slug}"))
                .role("button")
                .label("Remove")
                .h(26.0)
                .px(10.0)
                .center()
                .radius(RADIUS_CONTROL)
                .fill(SYSTEM_RED.alpha(0.14))
                .border(1.0, SYSTEM_RED.alpha(0.38))
                .on_press(move |s: &mut S| on_action(s, AiPacksPanelAction::Remove(id)))
                .child(text("Remove").font(badge()).color(SYSTEM_RED))
        } else if is_downloading {
            row()
                .key(format!("ai-pack-downloading-{slug}"))
                .h(26.0)
                .px(10.0)
                .center()
                .radius(RADIUS_CONTROL)
                .fill(accent.alpha(0.14))
                .border(1.0, accent.alpha(0.36))
                .child(text("Downloading…").font(badge()).color(accent))
        } else {
            row()
                .key(format!("ai-pack-download-{slug}"))
                .role("button")
                .label("Download")
                .h(26.0)
                .px(11.0)
                .center()
                .radius(RADIUS_CONTROL)
                .fill(accent)
                .on_press(move |s: &mut S| on_action(s, AiPacksPanelAction::Download(id)))
                .child(
                    text("Download")
                        .font(badge())
                        .color(on_accent_label(accent)),
                )
        };

        let icon_color = if is_installed { SYSTEM_GREEN } else { accent };

        let mut card = col()
            .key(format!("ai-pack-card-{slug}"))
            .w_full()
            .px(11.0)
            .py(7.0)
            .gap(4.0)
            .radius(RADIUS_CARD)
            .fill(if is_installed {
                SYSTEM_GREEN.alpha(0.055)
            } else {
                CARD_BG
            })
            .border(
                1.0,
                if is_installed {
                    SYSTEM_GREEN.alpha(0.26)
                } else {
                    HAIRLINE
                },
            )
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(10.0)
                    .child(
                        el().size(30.0, 30.0)
                            .center()
                            .radius(RADIUS_CONTROL)
                            .fill(icon_color.alpha(0.14))
                            .border(1.0, icon_color.alpha(0.30))
                            .child(slice_icon_el(ai_pack_icon(id), 15.0, icon_color)),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .gap(1.5)
                            .child(
                                row()
                                    .w_full()
                                    .center_y()
                                    .gap(6.0)
                                    .child(
                                        text(spec.name).font(body_semibold()).color(LABEL_PRIMARY),
                                    )
                                    .child(
                                        row()
                                            .h(18.0)
                                            .px(6.0)
                                            .center()
                                            .radius(6.0)
                                            .fill(CONTROL_BG)
                                            .child(
                                                text(format!("~{} MB", spec.approx_mb))
                                                    .font(badge())
                                                    .color(LABEL_SECONDARY),
                                            ),
                                    ),
                            )
                            .child(
                                text(ai_pack_description(id))
                                    .font(caption())
                                    .color(LABEL_SECONDARY),
                            ),
                    )
                    .child(action_btn),
            )
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(8.0)
                    .child(
                        row()
                            .key(format!("ai-pack-status-{slug}"))
                            .h(19.0)
                            .px(7.0)
                            .center()
                            .radius(RADIUS_PILL)
                            .fill(status_fill)
                            .border(1.0, status_border)
                            .child(text(status_label).font(badge()).color(status_color)),
                    )
                    .child(
                        text(spec.model_filename)
                            .font(caption())
                            .color(LABEL_TERTIARY),
                    ),
            );

        if let Some(frac) = progress_frac {
            card = card.child(render_progress_bar(
                &format!("ai-pack-progress-{slug}"),
                frac,
                accent,
            ));
        }

        list = list.child(card);
    }

    list
}

/// Renders the Local AI Packs Manager macOS sheet (`ActivePanel::AiPacks`).
pub fn render_ai_packs_panel<S: 'static>(
    statuses: &HashMap<AiPackId, AiPackUiStatus>,
    look: LookConfig,
    on_action: impl Fn(&mut S, AiPacksPanelAction) + Copy + 'static,
) -> El {
    let accent = accent_to_color(look.accent);
    let installed_count = AiPackRegistry::catalog()
        .iter()
        .filter(|s| matches!(statuses.get(&s.id), Some(AiPackUiStatus::Installed(_))))
        .count();

    let header = row()
        .key("ai-packs-header")
        .w_full()
        .center_y()
        .gap(6.0)
        .child(
            col()
                .grow(1.0)
                .gap(1.5)
                .child(
                    text("Local AI Packs")
                        .key("ai-packs-title")
                        .font(title())
                        .color(LABEL_PRIMARY),
                )
                .child(
                    text(format!(
                        "{installed_count}/{} packs installed · 100% offline",
                        AiPackRegistry::catalog().len()
                    ))
                    .key("ai-packs-subtitle")
                    .font(subtitle())
                    .color(LABEL_SECONDARY),
                ),
        )
        .child(
            row()
                .key("ai-packs-back-btn")
                .role("button")
                .label("Settings")
                .h(26.0)
                .px(10.0)
                .center()
                .radius(RADIUS_PILL)
                .fill(CONTROL_BG)
                .border(1.0, HAIRLINE)
                .on_press(move |s: &mut S| on_action(s, AiPacksPanelAction::BackToSettings))
                .child(text("Settings").font(caption()).color(LABEL_SECONDARY)),
        )
        .child(
            row()
                .key("ai-packs-close-btn")
                .role("button")
                .label("Close")
                .h(26.0)
                .px(10.0)
                .center()
                .radius(RADIUS_PILL)
                .fill(CONTROL_BG)
                .border(1.0, SPECULAR_RIM)
                .on_press(move |s: &mut S| on_action(s, AiPacksPanelAction::Close))
                .child(text("Close").font(caption()).color(LABEL_PRIMARY)),
        );

    let list = render_ai_packs_list(statuses, accent, on_action);

    let footer =
        text("Built-in offline pipelines run immediately · Optional packs enhance accuracy")
            .key("ai-packs-footer")
            .font(caption())
            .color(LABEL_TERTIARY);

    col()
        .key("ai-packs-panel-frame")
        .w_full()
        .h_full()
        .px(8.0)
        .py(8.0)
        .child(with_sheet_material(
            col()
                .key("ai-packs-panel")
                .w_full()
                .px(18.0)
                .py(16.0)
                .gap(11.0)
                .radius(RADIUS_SHEET)
                .fill(sheet_bg(look.material))
                .border(1.0, SPECULAR_RIM)
                .child(header)
                .child(list)
                .child(footer),
            look.material,
        ))
}

/// Interactive actions emitted by the compact Live Dictation pill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DictationPillAction {
    Finish,
    Cancel,
}

const WAVEFORM_W: f32 = 160.0;
const WAVEFORM_H: f32 = 28.0;

fn build_dictation_waveform_shape(
    levels: &[f32],
    scroll_phase: f32,
    now: f64,
    transcribing: bool,
    accent: Color,
) -> Shape {
    // Hex & iOS WhatsApp proportions: 5 px pitch (2.6 px rounded sticks, 2.4 px gap),
    // calm 8 bars/sec leftward glide with smooth edge fade-out on the left and bloom-in on the right.
    let bar_count = 32usize;
    let bar_w = 2.6_f32;
    let pitch = 5.0_f32;
    let cy = WAVEFORM_H * 0.5;
    let min_h = 3.0_f32;
    let max_h = WAVEFORM_H - 4.0;
    let t = now as f32;
    let shift_x = if transcribing {
        0.0
    } else {
        scroll_phase.clamp(0.0, 1.0) * pitch
    };

    let mut shape = Shape::new();
    for i in 0..bar_count {
        // Right-aligned bars gliding smoothly leftward by `shift_x`.
        let x = WAVEFORM_W - (bar_count - i) as f32 * pitch + (pitch - bar_w) * 0.5 - shift_x;
        if x + bar_w < 0.0 || x > WAVEFORM_W {
            continue;
        }

        // Smooth edge opacity fade (inspired by Hex's `fade.left` & WhatsApp iOS).
        let left_fade = (x / 24.0).clamp(0.0, 1.0);
        let right_fade = ((WAVEFORM_W - (x + bar_w)) / 10.0).clamp(0.0, 1.0);
        let edge_fade = left_fade * right_fade;
        if edge_fade <= 0.01 {
            continue;
        }

        let (norm, color) = if transcribing {
            // Calm, unhurried traveling shimmer while TinyASR decodes speech.
            let phase = t * 3.0 - i as f32 * 0.28;
            let wave = (phase.sin() * 0.5 + 0.5).powf(1.6);
            let h_norm = 0.12 + wave * 0.62;
            let alpha = (0.30 + wave * 0.64) * edge_fade;
            (h_norm, accent.alpha(alpha))
        } else {
            let raw = levels.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            // Smoothly bloom the newest bar on the right edge as it enters.
            let entry_ease = if i + 1 == bar_count {
                scroll_phase.clamp(0.15, 1.0).powf(0.55)
            } else {
                1.0
            };
            let h_norm = (raw * entry_ease).clamp(0.0, 1.0);
            let alpha = (0.34 + h_norm * 0.64) * edge_fade;
            (h_norm, LABEL_PRIMARY.alpha(alpha))
        };

        let bar_h = min_h + norm * (max_h - min_h);
        let y = cy - bar_h * 0.5;
        shape = shape.rounded_rect([x, y, bar_w, bar_h], bar_w * 0.5, color);
    }
    shape
}

fn build_recording_dot_shape(now: f64, transcribing: bool, accent: Color) -> Shape {
    let size = 16.0_f32;
    let cx = size * 0.5;
    let cy = size * 0.5;
    // Calm ~2.6s breathing pulse matching iOS WhatsApp / Voice Memos.
    let pulse = ((now as f32 * 2.4).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
    let base = if transcribing { accent } else { SYSTEM_RED };
    let halo_r = 4.4 + pulse * 2.6;
    let halo_alpha = if transcribing {
        0.14 + pulse * 0.16
    } else {
        0.12 + pulse * 0.24
    };
    let core_r = 3.3 + pulse * 0.35;

    Shape::new()
        .rounded_rect(
            [cx - halo_r, cy - halo_r, halo_r * 2.0, halo_r * 2.0],
            halo_r,
            base.alpha(halo_alpha),
        )
        .rounded_rect(
            [cx - core_r, cy - core_r, core_r * 2.0, core_r * 2.0],
            core_r,
            base,
        )
}

/// Renders the compact iOS WhatsApp / Hex-inspired animated Live Dictation waveform pill:
/// calm pulsing red dot + elapsed timer + smoothly gliding waveform sticks + minimal icon buttons.
pub fn render_dictation_pill<S: 'static>(
    elapsed_secs: u64,
    now: f64,
    levels: &[f32],
    scroll_phase: f32,
    transcribing: bool,
    look: LookConfig,
    on_action: impl Fn(&mut S, DictationPillAction, &mut Tx) + Copy + 'static,
) -> El {
    let accent = accent_to_color(look.accent);
    let mins = elapsed_secs / 60;
    let secs = elapsed_secs % 60;
    let timer_text = format!("{mins}:{secs:02}");

    let mut pill = row()
        .key("dictation-pill")
        .w_full()
        .h(46.0)
        .px(12.0)
        .gap(9.0)
        .center_y()
        .radius(RADIUS_PILL)
        .fill(sheet_bg(look.material))
        .border(1.0, SPECULAR_RIM)
        .child(
            canvas(build_recording_dot_shape(now, transcribing, accent))
                .key("dictation-dot")
                .size(16.0, 16.0),
        )
        .child(
            text(timer_text)
                .key("dictation-status")
                .font(body_semibold())
                .color(LABEL_PRIMARY),
        )
        .child(
            el().key("dictation-wave-wrap")
                .grow(1.0)
                .h(WAVEFORM_H)
                .center()
                .clip_x()
                .child(
                    canvas(build_dictation_waveform_shape(
                        levels,
                        scroll_phase,
                        now,
                        transcribing,
                        accent,
                    ))
                    .key("dictation-waveform")
                    .size(WAVEFORM_W, WAVEFORM_H),
                ),
        );

    if !transcribing {
        pill = pill
            .child(
                row()
                    .key("dictation-cancel-btn")
                    .role("button")
                    .label("Cancel dictation")
                    .size(24.0, 24.0)
                    .center()
                    .radius(RADIUS_PILL)
                    .fill(CONTROL_BG)
                    .border(1.0, HAIRLINE)
                    .on_press(move |s: &mut S, tx: &mut Tx| {
                        on_action(s, DictationPillAction::Cancel, tx)
                    })
                    .child(text("×").font(body_semibold()).color(LABEL_SECONDARY)),
            )
            .child(
                row()
                    .key("dictation-done-btn")
                    .role("button")
                    .label("Finish dictation")
                    .size(24.0, 24.0)
                    .center()
                    .radius(RADIUS_PILL)
                    .fill(accent)
                    .on_press(move |s: &mut S, tx: &mut Tx| {
                        on_action(s, DictationPillAction::Finish, tx)
                    })
                    .child(text("✓").font(badge()).color(on_accent_label(accent))),
            );
    }

    el().key("dictation-pill-frame")
        .w_full()
        .h_full()
        .px(6.0)
        .py(4.0)
        .center()
        .child(with_sheet_material(pill, look.material))
}
