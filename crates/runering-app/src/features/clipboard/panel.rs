use rune::{col, el, row, text, El, Tx};
use runering_core::{ClipboardHistory, LookConfig};

use crate::ring::accent_to_color;
use crate::ui::components::truncate_preview;
use crate::ui::theme::{
    badge, body, caption, on_accent_label, sheet_bg, subtitle, title,
    with_sheet_material, CARD_BG, CONTROL_BG, HAIRLINE, LABEL_PRIMARY, LABEL_SECONDARY,
    LABEL_TERTIARY, RADIUS_CARD, RADIUS_CONTROL, RADIUS_PILL, RADIUS_SHEET, SPECULAR_RIM,
    SYSTEM_GREEN,
};

/// Interactive actions emitted by the Clipboard History panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardPanelAction {
    Copy(u64),
    TogglePin(u64),
    ToggleWatch,
    Capture,
    Close,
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
