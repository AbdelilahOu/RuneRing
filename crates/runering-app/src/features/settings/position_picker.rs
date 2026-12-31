use std::f32::consts::FRAC_PI_2;

use rune::shape::{FillRule, LineCap, Path, Shape};
use rune::{canvas, el, Color, El, Tx};
use runering_core::ScreenPosition;

use crate::features::settings::SettingsPanelAction;
use crate::ui::components::{push_arc, push_closed_poly};
use crate::ui::theme::{
    active_segment_fill, CARD_BG, CONTROL_BG, HAIRLINE, LABEL_SECONDARY,
    LABEL_TERTIARY, SEGMENT_TRACK_BG, SPECULAR_RIM,
};

const POS_SELECTOR_W: f32 = 176.0;
const POS_SELECTOR_H: f32 = 104.0;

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

pub fn build_position_selector<S: 'static>(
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
