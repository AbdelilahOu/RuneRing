use rune::{el, row, text, Color, El, Tx};

use crate::features::studios::StudioAction;
use crate::ui::icons::slice_icon_el;
use crate::ui::theme::{
    badge, body_semibold, on_accent_label, subtitle, title, CARD_BG, CONTROL_BG, HAIRLINE,
    LABEL_PRIMARY, LABEL_SECONDARY, LABEL_TERTIARY, RADIUS_CONTROL, RADIUS_PILL,
};

pub fn fit_rect_centered(src_w: f32, src_h: f32, box_w: f32, box_h: f32) -> (f32, f32, f32, f32) {
    if src_w <= 0.0 || src_h <= 0.0 || box_w <= 0.0 || box_h <= 0.0 {
        return (0.0, 0.0, box_w.max(1.0), box_h.max(1.0));
    }
    let scale = (box_w / src_w).min(box_h / src_h);
    let w = (src_w * scale).max(1.0);
    let h = (src_h * scale).max(1.0);
    let x = ((box_w - w) * 0.5).max(0.0);
    let y = ((box_h - h) * 0.5).max(0.0);
    (x, y, w, h)
}

pub fn studio_header<S: 'static>(
    icon: &str,
    heading: &str,
    filename: &str,
    right_badge: Option<String>,
    accent: Color,
    on_action: impl Fn(&mut S, StudioAction, &mut Tx) + Copy + 'static,
) -> El {
    let mut right_group = row().items_center().gap(8.0);
    if let Some(badge_text) = right_badge {
        right_group = right_group.child(
            el().px(9.0)
                .py(4.0)
                .radius(RADIUS_CONTROL)
                .fill(CARD_BG)
                .border(1.0, HAIRLINE)
                .child(text(badge_text).font(badge()).color(LABEL_PRIMARY)),
        );
    }
    right_group = right_group.child(
        el().key("studio-close-btn")
            .size(26.0, 26.0)
            .radius(RADIUS_PILL)
            .fill(CONTROL_BG)
            .border(1.0, HAIRLINE)
            .center()
            .hit()
            .on_press(move |s: &mut S, tx: &mut Tx| on_action(s, StudioAction::Cancel, tx))
            .child(text("×").font(body_semibold()).color(LABEL_SECONDARY)),
    );

    row()
        .w_full()
        .items_center()
        .gap(10.0)
        .child(
            row()
                .grow(1.0)
                .items_center()
                .gap(8.0)
                .clip_x()
                .child(
                    el().size(26.0, 26.0)
                        .radius(7.0)
                        .fill(accent.alpha(0.16))
                        .border(1.0, accent.alpha(0.32))
                        .center()
                        .child(slice_icon_el(icon, 14.0, accent)),
                )
                .child(text(heading).font(title()).color(LABEL_PRIMARY))
                .child(text("·").font(subtitle()).color(LABEL_TERTIARY))
                .child(text(filename).font(subtitle()).color(LABEL_SECONDARY)),
        )
        .child(right_group)
}

pub fn studio_footer<S: 'static>(
    left_info: El,
    save_label: &str,
    can_save: bool,
    accent: Color,
    on_action: impl Fn(&mut S, StudioAction, &mut Tx) + Copy + 'static,
) -> El {
    let mut save_btn = el()
        .key("studio-save-btn")
        .px(14.0)
        .py(7.0)
        .radius(RADIUS_CONTROL)
        .fill(if can_save { accent } else { CONTROL_BG })
        .border(
            1.0,
            if can_save {
                accent.alpha(0.9)
            } else {
                HAIRLINE
            },
        )
        .child(text(save_label).font(body_semibold()).color(if can_save {
            on_accent_label(accent)
        } else {
            LABEL_TERTIARY
        }));
    if can_save {
        save_btn = save_btn
            .hit()
            .on_press(move |s: &mut S, tx: &mut Tx| on_action(s, StudioAction::Save, tx));
    }

    row()
        .w_full()
        .items_center()
        .justify_between()
        .child(left_info)
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(
                    el().key("studio-cancel-btn")
                        .px(12.0)
                        .py(7.0)
                        .radius(RADIUS_CONTROL)
                        .fill(CONTROL_BG)
                        .border(1.0, HAIRLINE)
                        .hit()
                        .on_press(move |s: &mut S, tx: &mut Tx| {
                            on_action(s, StudioAction::Cancel, tx)
                        })
                        .child(text("Cancel").font(body_semibold()).color(LABEL_PRIMARY)),
                )
                .child(save_btn),
        )
}

pub fn filename_label(path: &std::path::Path) -> String {
    let raw = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    const MAX_CHARS: usize = 26;
    if raw.chars().count() <= MAX_CHARS {
        raw.to_owned()
    } else {
        let mut out: String = raw.chars().take(MAX_CHARS - 1).collect();
        out.push('…');
        out
    }
}
