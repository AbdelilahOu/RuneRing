pub mod ai_packs;
pub mod position_picker;
pub mod shortcuts;
pub mod slices;

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;

use rune::shape::{FillRule, LineCap, Path, Shape};
use rune::{canvas, col, el, row, text, Color, El, TextEdit, Tx};
use runering_core::{
    AccentColor, LookConfig, RingMaterial, RingStyle, RingsConfig, ScreenPosition,
};
use runering_workers::updater::ReleaseInfo;
use runering_workers::AiPackId;

use crate::features::settings::ai_packs::{
    render_ai_packs_list, AiPackUiStatus, AiPacksPanelAction,
};
use crate::features::settings::position_picker::build_position_selector;
use crate::features::settings::shortcuts::shortcut_keycaps;
use crate::features::settings::slices::{
    render_slice_editor_body, SliceEditorAction, SliceEditorState,
};
use crate::ring::accent_to_color;
use crate::ui::components::{
    format_download_progress, push_arc, push_closed_poly, render_progress_bar, truncate_preview,
};
use crate::ui::icons::slice_icon_el;
use crate::ui::theme::{
    active_segment_fill, badge, body, body_semibold, caption, on_accent_label, section_label,
    sheet_bg, subtitle, title, with_sheet_material, CARD_BG, CONTROL_BG, HAIRLINE, LABEL_PRIMARY,
    LABEL_SECONDARY, LABEL_TERTIARY, RADIUS_CARD, RADIUS_CONTROL, RADIUS_PILL,
    RADIUS_SEGMENT_THUMB, RADIUS_SHEET, RADIUS_TRACK, SEGMENT_TRACK_BG, SPECULAR_RIM, SYSTEM_GREEN,
    SYSTEM_ORANGE, SYSTEM_RED,
};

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
