use rune::{col, el, row, text, text_input, Color, El, TextEdit, Tx};
use runering_core::{LookConfig, RingCategory, RingsConfig};

use crate::ring::accent_to_color;
use crate::ui::components::truncate_preview;
use crate::ui::icons::slice_icon_el;
use crate::ui::theme::{
    active_segment_fill, badge, body, caption, on_accent_label, section_label, sheet_bg, subtitle,
    title, with_sheet_material, CARD_BG, CONTROL_BG, HAIRLINE, LABEL_PRIMARY, LABEL_SECONDARY,
    LABEL_TERTIARY, RADIUS_CARD, RADIUS_CONTROL, RADIUS_PILL, RADIUS_SEGMENT_THUMB, RADIUS_SHEET,
    RADIUS_TRACK, SEGMENT_TRACK_BG, SPECULAR_RIM, SYSTEM_RED,
};

/// Selectable icon presets in the visual Slice Editor icon picker.
pub const SLICE_ICON_PRESETS: [&str; 8] = [
    "terminal", "folder", "link", "star", "pin", "compress", "convert", "crop",
];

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
pub fn render_slice_editor_body<S: 'static>(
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
