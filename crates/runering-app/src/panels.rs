use rune::{Color, El, TextStyle, col, el, row, text};
use runering_core::{
    AccentColor, ClipboardHistory, LookConfig, RingMaterial, RingStyle,
};

use crate::radial::look_renderer::accent_to_color;

/// Active floating panel opened from a ring action.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActivePanel {
    #[default]
    None,
    Clipboard,
    Settings,
    Shelf,
}

/// Interactive actions emitted by the Clipboard History panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardPanelAction {
    Copy(u64),
    TogglePin(u64),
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
    on_action: impl Fn(&mut S, ClipboardPanelAction) + Copy + 'static,
) -> El {
    let accent = accent_to_color(look.accent);
    let ordered = history.search("");
    let total = ordered.len();
    let pinned_count = ordered.iter().filter(|e| e.pinned).count();

    let header = row()
        .key("clipboard-header")
        .w_full()
        .center_y()
        .gap(8.0)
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
                .key("clipboard-close-btn")
                .role("button")
                .label("Close")
                .h(26.0)
                .px(10.0)
                .center()
                .radius(13.0)
                .fill(Color::WHITE.alpha(0.10))
                .border(1.0, Color::WHITE.alpha(0.18))
                .on_press(move |s: &mut S| on_action(s, ClipboardPanelAction::Close))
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
                        .on_press(move |s: &mut S| {
                            on_action(s, ClipboardPanelAction::TogglePin(entry_id))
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
                        .on_press(move |s: &mut S| {
                            on_action(s, ClipboardPanelAction::Copy(entry_id))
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
