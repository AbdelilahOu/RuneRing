use rune::{Color, El, TextEdit, TextStyle, Tx, col, el, row, text, text_input};
use runering_core::{
    AccentColor, ClipboardHistory, LookConfig, RingMaterial, RingStyle, ToolId,
};
use runering_workers::tools::images::ImageFormatTarget;
use runering_workers::tools::media::AudioFormat;

use crate::dispatch::ToolParams;
use crate::radial::look_renderer::accent_to_color;

/// Active floating panel opened from a ring action.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActivePanel {
    #[default]
    None,
    Clipboard,
    Settings,
    Shelf,
    ToolParams,
}

/// Interactive actions emitted by the Clipboard History panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardPanelAction {
    Copy(u64),
    TogglePin(u64),
    Capture,
    Close,
}

/// Interactive actions emitted by the Ring Settings panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsPanelAction {
    SetStyle(RingStyle),
    SetMaterial(RingMaterial),
    SetAccent(AccentColor),
    Close,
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

/// Renders the Starter Ring Clipboard History panel.
pub fn render_clipboard_panel<S: 'static>(
    history: &ClipboardHistory,
    look: LookConfig,
    on_action: impl Fn(&mut S, ClipboardPanelAction, &mut Tx) + Copy + 'static,
) -> El {
    let accent = accent_to_color(look.accent);
    let ordered = history.search("");
    let total = ordered.len();
    let pinned_count = ordered.iter().filter(|e| e.pinned).count();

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
                    text("Clipboard History")
                        .key("clipboard-title")
                        .font(TextStyle::new(14.0, 680.0))
                        .color(Color::WHITE),
                )
                .child(
                    text(format!("{total} items · {pinned_count} pinned"))
                        .key("clipboard-subtitle")
                        .font(TextStyle::new(10.0, 500.0))
                        .color(Color::WHITE.alpha(0.62)),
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
                .radius(13.0)
                .fill(accent.alpha(0.20))
                .border(1.0, accent.alpha(0.65))
                .on_press(move |s: &mut S, tx: &mut Tx| {
                    on_action(s, ClipboardPanelAction::Capture, tx)
                })
                .child(
                    text("Capture")
                        .font(TextStyle::new(10.0, 640.0))
                        .color(accent),
                ),
        )
        .child(
            row()
                .key("clipboard-close-btn")
                .role("button")
                .label("Close")
                .h(26.0)
                .px(10.0)
                .center()
                .radius(13.0)
                .fill(Color::WHITE.alpha(0.10))
                .border(1.0, Color::WHITE.alpha(0.18))
                .on_press(move |s: &mut S, tx: &mut Tx| {
                    on_action(s, ClipboardPanelAction::Close, tx)
                })
                .child(
                    text("Close")
                        .font(TextStyle::new(10.5, 600.0))
                        .color(Color::WHITE),
                ),
        );

    let mut list = col().key("clipboard-list").w_full().grow(1.0).gap(7.0);

    if ordered.is_empty() {
        list = list.child(
            el().key("clipboard-empty")
                .w_full()
                .grow(1.0)
                .center()
                .radius(12.0)
                .fill(Color::WHITE.alpha(0.04))
                .border(1.0, Color::WHITE.alpha(0.08))
                .child(
                    text("No clipboard items yet")
                        .font(TextStyle::new(11.5, 500.0))
                        .color(Color::WHITE.alpha(0.58)),
                ),
        );
    } else {
        for entry in ordered.into_iter().take(5) {
            let entry_id = entry.id;
            let pinned = entry.pinned;
            let preview = truncate_preview(&entry.content, 26);

            let row_fill = if pinned {
                accent.alpha(0.11)
            } else {
                Color::WHITE.alpha(0.05)
            };
            let row_border = if pinned {
                accent.alpha(0.45)
            } else {
                Color::WHITE.alpha(0.10)
            };

            let item_row = row()
                .key(format!("clip-row-{entry_id}"))
                .w_full()
                .h(44.0)
                .px(10.0)
                .gap(8.0)
                .center_y()
                .radius(11.0)
                .fill(row_fill)
                .border(1.0, row_border)
                .child(
                    row()
                        .key(format!("clip-tag-{entry_id}"))
                        .w(36.0)
                        .h(20.0)
                        .center()
                        .radius(6.0)
                        .fill(if pinned {
                            accent.alpha(0.24)
                        } else {
                            Color::WHITE.alpha(0.10)
                        })
                        .child(
                            text(entry.kind.tag())
                                .font(TextStyle::new(9.0, 680.0))
                                .color(if pinned { accent } else { Color::WHITE.alpha(0.84) }),
                        ),
                )
                .child(
                    col()
                        .grow(1.0)
                        .child(
                            text(preview)
                                .font(TextStyle::new(11.0, 540.0))
                                .color(Color::WHITE.alpha(0.94)),
                        ),
                )
                .child(
                    row()
                        .key(format!("clip-pin-{entry_id}"))
                        .role("button")
                        .label(if pinned { "Pinned" } else { "Pin" })
                        .h(24.0)
                        .px(8.0)
                        .center()
                        .radius(8.0)
                        .fill(if pinned {
                            accent.alpha(0.24)
                        } else {
                            Color::WHITE.alpha(0.08)
                        })
                        .border(
                            1.0,
                            if pinned {
                                accent.alpha(0.75)
                            } else {
                                Color::WHITE.alpha(0.16)
                            },
                        )
                        .on_press(move |s: &mut S, tx: &mut Tx| {
                            on_action(s, ClipboardPanelAction::TogglePin(entry_id), tx)
                        })
                        .child(
                            text(if pinned { "Pinned" } else { "Pin" })
                                .font(TextStyle::new(9.5, 620.0))
                                .color(if pinned { accent } else { Color::WHITE.alpha(0.82) }),
                        ),
                )
                .child(
                    row()
                        .key(format!("clip-copy-{entry_id}"))
                        .role("button")
                        .label("Copy")
                        .h(24.0)
                        .px(8.0)
                        .center()
                        .radius(8.0)
                        .fill(Color::WHITE.alpha(0.12))
                        .border(1.0, Color::WHITE.alpha(0.22))
                        .on_press(move |s: &mut S, tx: &mut Tx| {
                            on_action(s, ClipboardPanelAction::Copy(entry_id), tx)
                        })
                        .child(
                            text("Copy")
                                .font(TextStyle::new(9.5, 620.0))
                                .color(Color::WHITE),
                        ),
                );

            list = list.child(item_row);
        }
    }

    let footer = text("Pinned items stay preserved across history eviction · Esc to close")
        .key("clipboard-footer")
        .font(TextStyle::new(9.5, 480.0))
        .color(Color::WHITE.alpha(0.48));

    col()
        .key("clipboard-panel")
        .size(384.0, 384.0)
        .px(18.0)
        .py(18.0)
        .gap(12.0)
        .radius(20.0)
        .fill(Color::srgb(0x0D111A).alpha(0.95))
        .border(1.25, accent.alpha(0.42))
        .child(header)
        .child(list)
        .child(footer)
}

/// Renders the Starter Ring Settings panel with live Style, Material, and Accent controls.
pub fn render_settings_panel<S: 'static>(
    look: LookConfig,
    on_action: impl Fn(&mut S, SettingsPanelAction) + Copy + 'static,
) -> El {
    let accent = accent_to_color(look.accent);

    let header = row()
        .key("settings-header")
        .w_full()
        .center_y()
        .gap(8.0)
        .child(
            col()
                .grow(1.0)
                .gap(2.0)
                .child(
                    text("Ring Settings")
                        .key("settings-title")
                        .font(TextStyle::new(14.5, 700.0))
                        .color(Color::WHITE),
                )
                .child(
                    text("Live Look & Material Controls")
                        .key("settings-subtitle")
                        .font(TextStyle::new(10.0, 500.0))
                        .color(Color::WHITE.alpha(0.62)),
                ),
        )
        .child(
            row()
                .key("settings-close-btn")
                .role("button")
                .label("Close")
                .h(26.0)
                .px(10.0)
                .center()
                .radius(13.0)
                .fill(Color::WHITE.alpha(0.10))
                .border(1.0, Color::WHITE.alpha(0.18))
                .on_press(move |s: &mut S| on_action(s, SettingsPanelAction::Close))
                .child(
                    text("Close")
                        .font(TextStyle::new(10.5, 600.0))
                        .color(Color::WHITE),
                ),
        );

    let preview_banner = row()
        .key("settings-live-preview")
        .w_full()
        .h(40.0)
        .px(12.0)
        .gap(10.0)
        .center_y()
        .radius(12.0)
        .fill(accent.alpha(0.12))
        .border(1.0, accent.alpha(0.50))
        .child(
            el().key("settings-preview-dot")
                .size(12.0, 12.0)
                .radius(6.0)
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
            .font(TextStyle::new(11.5, 620.0))
            .color(Color::WHITE),
        );

    // Style selector row (compact pills for all 5 Luma Ring styles)
    let mut style_row = row().key("settings-style-row").w_full().gap(6.0);
    for style in RingStyle::ALL {
        let active = look.style == style;
        style_row = style_row.child(
            row()
                .key(format!("style-opt-{}", style.name().to_ascii_lowercase()))
                .role("button")
                .label(style.name())
                .grow(1.0)
                .h(34.0)
                .px(4.0)
                .center()
                .radius(10.0)
                .fill(if active {
                    accent.alpha(0.24)
                } else {
                    Color::WHITE.alpha(0.06)
                })
                .border(
                    if active { 1.4 } else { 1.0 },
                    if active {
                        accent.alpha(0.88)
                    } else {
                        Color::WHITE.alpha(0.14)
                    },
                )
                .on_press(move |s: &mut S| on_action(s, SettingsPanelAction::SetStyle(style)))
                .child(
                    text(style.name())
                        .font(TextStyle::new(10.5, if active { 680.0 } else { 540.0 }))
                        .color(if active { Color::WHITE } else { Color::WHITE.alpha(0.76) }),
                ),
        );
    }

    // Material selector row
    let mut material_row = row().key("settings-material-row").w_full().gap(8.0);
    for material in RingMaterial::ALL {
        let active = look.material == material;
        material_row = material_row.child(
            row()
                .key(format!(
                    "material-opt-{}",
                    material.name().to_ascii_lowercase()
                ))
                .role("button")
                .label(material.name())
                .grow(1.0)
                .h(34.0)
                .center()
                .radius(10.0)
                .fill(if active {
                    accent.alpha(0.24)
                } else {
                    Color::WHITE.alpha(0.06)
                })
                .border(
                    if active { 1.4 } else { 1.0 },
                    if active {
                        accent.alpha(0.88)
                    } else {
                        Color::WHITE.alpha(0.14)
                    },
                )
                .on_press(move |s: &mut S| {
                    on_action(s, SettingsPanelAction::SetMaterial(material))
                })
                .child(
                    text(material.name())
                        .font(TextStyle::new(11.0, if active { 680.0 } else { 540.0 }))
                        .color(if active { Color::WHITE } else { Color::WHITE.alpha(0.76) }),
                ),
        );
    }

    // Accent swatches row
    let presets = [
        AccentColor::White,
        AccentColor::Champagne,
        AccentColor::Amber,
        AccentColor::Ice,
    ];
    let mut accent_row = row().key("settings-accent-row").w_full().gap(8.0);
    for preset in presets {
        let active = look.accent == preset;
        let swatch_color = accent_to_color(preset);
        accent_row = accent_row.child(
            col()
                .key(format!(
                    "accent-opt-{}",
                    preset.name().to_ascii_lowercase()
                ))
                .role("button")
                .label(preset.name())
                .grow(1.0)
                .h(54.0)
                .center()
                .gap(5.0)
                .radius(11.0)
                .fill(if active {
                    swatch_color.alpha(0.20)
                } else {
                    Color::WHITE.alpha(0.05)
                })
                .border(
                    if active { 1.5 } else { 1.0 },
                    if active {
                        swatch_color.alpha(0.92)
                    } else {
                        Color::WHITE.alpha(0.14)
                    },
                )
                .on_press(move |s: &mut S| on_action(s, SettingsPanelAction::SetAccent(preset)))
                .child(
                    el().size(16.0, 16.0)
                        .radius(8.0)
                        .fill(swatch_color)
                        .border(1.0, Color::WHITE.alpha(0.35)),
                )
                .child(
                    text(preset.name())
                        .font(TextStyle::new(9.5, if active { 660.0 } else { 520.0 }))
                        .color(if active { Color::WHITE } else { Color::WHITE.alpha(0.74) }),
                ),
        );
    }

    let footer = text("Shortcuts: S style · M material · A accent · Esc close")
        .key("settings-footer")
        .font(TextStyle::new(9.5, 480.0))
        .color(Color::WHITE.alpha(0.48));

    col()
        .key("settings-panel")
        .size(384.0, 384.0)
        .px(18.0)
        .py(18.0)
        .gap(13.0)
        .radius(20.0)
        .fill(Color::srgb(0x0D111A).alpha(0.95))
        .border(1.25, accent.alpha(0.42))
        .child(header)
        .child(preview_banner)
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(
                    text("STYLE")
                        .font(TextStyle::new(9.5, 680.0))
                        .color(Color::WHITE.alpha(0.55)),
                )
                .child(style_row),
        )
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(
                    text("MATERIAL")
                        .font(TextStyle::new(9.5, 680.0))
                        .color(Color::WHITE.alpha(0.55)),
                )
                .child(material_row),
        )
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(
                    text("ACCENT")
                        .font(TextStyle::new(9.5, 680.0))
                        .color(Color::WHITE.alpha(0.55)),
                )
                .child(accent_row),
        )
        .child(footer)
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

fn param_pill<S: 'static>(
    key: String,
    label: &'static str,
    active: bool,
    accent: Color,
    action: ToolParamsAction,
    on_action: impl Fn(&mut S, ToolParamsAction, &mut Tx) + Copy + 'static,
) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .grow(1.0)
        .h(36.0)
        .px(6.0)
        .center()
        .radius(10.0)
        .fill(if active {
            accent.alpha(0.24)
        } else {
            Color::WHITE.alpha(0.06)
        })
        .border(
            if active { 1.4 } else { 1.0 },
            if active {
                accent.alpha(0.88)
            } else {
                Color::WHITE.alpha(0.14)
            },
        )
        .on_press(move |s: &mut S, tx: &mut Tx| on_action(s, action.clone(), tx))
        .child(
            text(label)
                .font(TextStyle::new(11.0, if active { 680.0 } else { 540.0 }))
                .color(if active {
                    Color::WHITE
                } else {
                    Color::WHITE.alpha(0.78)
                }),
        )
}

/// Renders the inline Tool Parameters panel (`ActivePanel::ToolParams`).
pub fn render_tool_params_panel<S: 'static>(
    tp: &ToolParamsState,
    input_hint: &str,
    look: LookConfig,
    get_rename_edit: fn(&mut S) -> &mut TextEdit,
    on_action: impl Fn(&mut S, ToolParamsAction, &mut Tx) + Copy + 'static,
) -> El {
    let accent = accent_to_color(look.accent);
    let heading = tool_params_heading(tp.tool, &tp.label);
    let subtitle = truncate_preview(input_hint, 36);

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
                        .font(TextStyle::new(14.5, 700.0))
                        .color(Color::WHITE),
                )
                .child(
                    text(subtitle)
                        .key("tool-params-subtitle")
                        .font(TextStyle::new(10.0, 500.0))
                        .color(Color::WHITE.alpha(0.62)),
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
                .radius(13.0)
                .fill(Color::WHITE.alpha(0.10))
                .border(1.0, Color::WHITE.alpha(0.18))
                .on_press(move |s: &mut S, tx: &mut Tx| {
                    on_action(s, ToolParamsAction::Cancel, tx)
                })
                .child(
                    text("Close")
                        .font(TextStyle::new(10.5, 600.0))
                        .color(Color::WHITE),
                ),
        );

    let body = match &tp.params {
        ToolParams::ImageCompress { quality } => {
            let mut q_row = row().key("tp-quality-row").w_full().gap(8.0);
            for (q, lbl) in [(60u8, "60"), (75, "75"), (85, "85"), (92, "92")] {
                q_row = q_row.child(param_pill(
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
                .radius(13.0)
                .fill(accent.alpha(0.11))
                .border(1.0, accent.alpha(0.48))
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(8.0)
                        .child(
                            el().size(9.0, 9.0)
                                .radius(4.5)
                                .fill(accent),
                        )
                        .child(
                            text(estimate_text)
                                .key("tool-params-estimate-value")
                                .font(TextStyle::new(13.0, 680.0))
                                .color(Color::WHITE),
                        ),
                )
                .child(
                    text(orig_sub)
                        .key("tool-params-estimate-sub")
                        .font(TextStyle::new(10.0, 500.0))
                        .color(Color::WHITE.alpha(0.62)),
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
                                .font(TextStyle::new(9.5, 680.0))
                                .color(Color::WHITE.alpha(0.55)),
                        )
                        .child(q_row),
                )
                .child(estimate_card)
        }

        ToolParams::ImageResize { width, height } => {
            let row_top = row()
                .key("tp-resize-row-0")
                .w_full()
                .gap(8.0)
                .child(param_pill(
                    "tp-resize-1920x1080".to_owned(),
                    "1920×1080",
                    *width == 1920 && *height == 1080,
                    accent,
                    ToolParamsAction::SetResize(1920, 1080),
                    on_action,
                ))
                .child(param_pill(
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
                .gap(8.0)
                .child(param_pill(
                    "tp-resize-1024x1024".to_owned(),
                    "1024×1024",
                    *width == 1024 && *height == 1024,
                    accent,
                    ToolParamsAction::SetResize(1024, 1024),
                    on_action,
                ))
                .child(param_pill(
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
                        .font(TextStyle::new(9.5, 680.0))
                        .color(Color::WHITE.alpha(0.55)),
                )
                .child(row_top)
                .child(row_bot)
        }

        ToolParams::ImageConvert { target } => {
            let mut fmt_row = row().key("tp-img-format-row").w_full().gap(8.0);
            for (fmt, lbl) in [
                (ImageFormatTarget::Png, "PNG"),
                (ImageFormatTarget::Jpg, "JPG"),
                (ImageFormatTarget::Webp, "WebP"),
            ] {
                fmt_row = fmt_row.child(param_pill(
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
                        .font(TextStyle::new(9.5, 680.0))
                        .color(Color::WHITE.alpha(0.55)),
                )
                .child(fmt_row)
        }

        ToolParams::VideoCompress { crf } => {
            let mut crf_row = row().key("tp-crf-row").w_full().gap(8.0);
            for (val, lbl) in [(22u8, "22 High"), (28, "28 Balanced"), (34, "34 Compact")] {
                crf_row = crf_row.child(param_pill(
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
                        .font(TextStyle::new(9.5, 680.0))
                        .color(Color::WHITE.alpha(0.55)),
                )
                .child(crf_row)
        }

        ToolParams::MediaTrim { duration_secs, .. } => {
            let mut dur_row = row().key("tp-trim-row").w_full().gap(8.0);
            for (secs, lbl) in [(5.0f32, "5s"), (10.0, "10s"), (30.0, "30s"), (60.0, "60s")] {
                dur_row = dur_row.child(param_pill(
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
                        .font(TextStyle::new(9.5, 680.0))
                        .color(Color::WHITE.alpha(0.55)),
                )
                .child(dur_row)
        }

        ToolParams::MediaSpeed { factor } => {
            let mut spd_row = row().key("tp-speed-row").w_full().gap(6.0);
            for (val, lbl) in [
                (0.5f32, "0.5×"),
                (0.75, "0.75×"),
                (1.25, "1.25×"),
                (1.5, "1.5×"),
                (2.0, "2.0×"),
            ] {
                spd_row = spd_row.child(param_pill(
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
                        .font(TextStyle::new(9.5, 680.0))
                        .color(Color::WHITE.alpha(0.55)),
                )
                .child(spd_row)
        }

        ToolParams::AudioFormat { format } => {
            let mut aud_row = row().key("tp-audio-row").w_full().gap(8.0);
            for (fmt, lbl) in [
                (AudioFormat::Mp3, "MP3"),
                (AudioFormat::M4a, "M4A"),
                (AudioFormat::Wav, "WAV"),
                (AudioFormat::Flac, "FLAC"),
            ] {
                aud_row = aud_row.child(param_pill(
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
                        .font(TextStyle::new(9.5, 680.0))
                        .color(Color::WHITE.alpha(0.55)),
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
                .radius(10.0)
                .fill(Color::WHITE.alpha(0.07))
                .border(1.2, accent.alpha(0.65))
                .child(
                    text_input(&tp.rename_edit, TextStyle::new(12.0, 540.0))
                        .key("tp-rename-input")
                        .label("New file name")
                        .w_full()
                        .color(Color::WHITE)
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
                        .font(TextStyle::new(9.5, 680.0))
                        .color(Color::WHITE.alpha(0.55)),
                )
                .child(input_box)
        }

        ToolParams::Default | ToolParams::FileDest { .. } => col().w_full().child(
            text("Ready to execute")
                .font(TextStyle::new(11.0, 520.0))
                .color(Color::WHITE.alpha(0.72)),
        ),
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
                .radius(11.0)
                .fill(Color::WHITE.alpha(0.08))
                .border(1.0, Color::WHITE.alpha(0.16))
                .on_press(move |s: &mut S, tx: &mut Tx| {
                    on_action(s, ToolParamsAction::Cancel, tx)
                })
                .child(
                    text("Cancel")
                        .font(TextStyle::new(11.5, 600.0))
                        .color(Color::WHITE.alpha(0.86)),
                ),
        )
        .child(
            row()
                .key("tool-params-run-btn")
                .role("button")
                .label("Run")
                .grow(1.0)
                .h(36.0)
                .center()
                .radius(11.0)
                .fill(accent.alpha(0.28))
                .border(1.4, accent.alpha(0.90))
                .on_press(move |s: &mut S, tx: &mut Tx| {
                    on_action(s, ToolParamsAction::Run, tx)
                })
                .child(
                    text("Run")
                        .font(TextStyle::new(11.5, 700.0))
                        .color(Color::WHITE),
                ),
        );

    let footer = text("Enter to run · Esc to cancel")
        .key("tool-params-footer")
        .font(TextStyle::new(9.5, 480.0))
        .color(Color::WHITE.alpha(0.48));

    col()
        .key("tool-params-panel")
        .size(384.0, 384.0)
        .px(18.0)
        .py(18.0)
        .gap(14.0)
        .radius(20.0)
        .fill(Color::srgb(0x0D111A).alpha(0.95))
        .border(1.25, accent.alpha(0.42))
        .child(header)
        .child(body)
        .child(el().grow(1.0))
        .child(actions)
        .child(footer)
}
