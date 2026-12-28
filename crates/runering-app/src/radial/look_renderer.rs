use std::f32::consts::{FRAC_PI_2, TAU};

use rune::shape::{FillRule, Gradient as ShapeGradient, LineCap, Path, Shape};
use rune::{canvas, col, effect, el, row, text, Color, El, TextStyle, Tx};
use rune_fx::{FxFrame, FxLayer, FxOptions, FxRenderer};
use rune_light::{Glass, GlassSettings};
use runering_core::{
    AccentColor, LookConfig, OverlayPhase, RadialGeometry, RingCategory, RingMaterial, RingStyle,
    SliceAction, LIQUID_BULGE_PX,
};

use crate::apple_theme::{
    badge, on_accent_label, sheet_bg, CONTROL_BG, HAIRLINE, LABEL_PRIMARY, LABEL_SECONDARY,
    OBSIDIAN_DEEP, OBSIDIAN_ELEVATED, OBSIDIAN_MID, RADIUS_PILL, SPECULAR_RIM,
};

/// Default logical square canvas size for the radial overlay.
pub const CANVAS_SIZE: f32 = 384.0;
/// Extra vertical space appended below the wheel when the toast pill is active.
pub const TOAST_EXTRA_HEIGHT: f32 = 36.0;
/// Effect slot mark used by `RadialCompositor` to render `rune-fx` glow/aura passes behind the wheel.
pub const FX_MARK_UNDERLAY: u32 = 101;
/// Effect slot mark for `rune-fx` specular/liquid highlight accents above the ring body.
pub const FX_MARK_HIGHLIGHT: u32 = 102;

/// User actions emitted by the in-overlay toast pill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastAction {
    Reveal(u64),
    Undo(u64),
}

/// Optional toast banner data displayed when [`OverlayPhase::ToastFeedback`] is active.
#[derive(Clone, Debug)]
pub struct ToastViewData<'a> {
    pub undo_id: u64,
    pub message: &'a str,
    pub has_output: bool,
}

fn truncate_toast_message(raw: &str, max_chars: usize) -> String {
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

/// Frame-level parameters for rendering the radial wheel in a given look and state.
pub struct RadialRenderParams<'a> {
    pub look: LookConfig,
    pub geometry: RadialGeometry,
    pub center: [f32; 2],
    pub category: RingCategory,
    pub phase: OverlayPhase,
    pub slices: &'a [SliceAction],
    pub hovered: Option<usize>,
    pub bloom: f32,
    pub bulge: f32,
    pub bulge_angle: Option<f32>,
    pub toast: Option<ToastViewData<'a>>,
    pub busy_label: Option<&'a str>,
    pub loading_angle: Option<f32>,
}

pub fn accent_to_color(accent: AccentColor) -> Color {
    let [r, g, b, a] = accent.to_rgba_u8();
    let hex = (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
    Color::srgb(hex).alpha(f32::from(a) / 255.0)
}

/// Returns a matching `rune-light` thick-glass slab & settings preset for in-window
/// Look previews (e.g., Settings). Live transparent overlays use native compositor blur
/// (`WindowBackdrop::Blur` on Wayland, `WindowBackdrop::Acrylic` on Windows, and
/// `SystemMaterial::Glass` on macOS).
#[allow(dead_code)]
pub fn glass_slab_preset(
    material: RingMaterial,
    geo: RadialGeometry,
    center: [f32; 2],
    scale: f32,
) -> (Glass, GlassSettings) {
    let d = geo.outer_radius * 2.0 * scale;
    let x = (center[0] - geo.outer_radius) * scale;
    let y = (center[1] - geo.outer_radius) * scale;
    let mut slab = Glass::rounded(x, y, d, d, geo.outer_radius * scale)
        .thickness(28.0 * scale)
        .bevel(18.0 * scale)
        .gap(8.0 * scale);
    slab.p1[2] = match material {
        RingMaterial::Clear => 0.12,
        RingMaterial::Frosted => 0.55,
        RingMaterial::Solid => 0.90,
    };
    (slab, GlassSettings::default())
}

fn push_closed_contour(mut path: Path, pts: &[[f32; 2]]) -> Path {
    if let Some((&first, rest)) = pts.split_first() {
        path = path.move_to(first);
        for &p in rest {
            path = path.line_to(p);
        }
        path = path.close();
    }
    path
}

/// Builds crisp 16x16 geometric vector icons for built-in and custom slices.
pub fn slice_icon_shape(icon_name: &str, color: Color) -> Shape {
    let w = 1.65;
    let s = Shape::new();
    match icon_name {
        "convert" => s
            .stroke([[3.0, 6.0], [13.0, 6.0]], w, color)
            .stroke([[10.0, 3.0], [13.0, 6.0], [10.0, 9.0]], w, color)
            .stroke([[13.0, 11.0], [3.0, 11.0]], w, color)
            .stroke([[6.0, 8.0], [3.0, 11.0], [6.0, 14.0]], w, color),
        "compress" => s
            .stroke([[2.5, 4.5], [6.5, 8.0], [2.5, 11.5]], w, color)
            .stroke([[13.5, 4.5], [9.5, 8.0], [13.5, 11.5]], w, color)
            .stroke([[8.0, 2.5], [8.0, 13.5]], 1.3, color.alpha(0.65)),
        "resize" => s
            .stroke_with(
                [[3.0, 3.0], [13.0, 3.0], [13.0, 13.0], [3.0, 13.0]],
                true,
                1.4,
                LineCap::Round,
                color.alpha(0.75),
            )
            .stroke([[6.5, 9.5], [11.0, 5.0]], w, color)
            .stroke([[8.0, 5.0], [11.0, 5.0], [11.0, 8.0]], w, color),
        "crop" => s
            .stroke([[5.0, 2.5], [5.0, 11.0], [13.5, 11.0]], w, color)
            .stroke([[2.5, 5.0], [11.0, 5.0], [11.0, 13.5]], w, color),
        "qr" => s
            .rounded_rect([2.5, 2.5, 4.2, 4.2], 0.8, color)
            .rounded_rect([9.3, 2.5, 4.2, 4.2], 0.8, color)
            .rounded_rect([2.5, 9.3, 4.2, 4.2], 0.8, color)
            .rounded_rect([9.3, 9.3, 2.0, 2.0], 0.4, color)
            .rounded_rect([11.8, 11.8, 1.8, 1.8], 0.4, color),
        "zip" => s
            .stroke_with(
                [[3.5, 3.0], [12.5, 3.0], [12.5, 13.0], [3.5, 13.0]],
                true,
                1.5,
                LineCap::Round,
                color,
            )
            .stroke([[8.0, 3.5], [8.0, 12.5]], 1.4, color.alpha(0.8))
            .stroke([[6.2, 6.0], [9.8, 6.0]], 1.3, color)
            .stroke([[6.2, 9.0], [9.8, 9.0]], 1.3, color),
        "copy-path" => s
            .stroke([[3.0, 12.5], [7.0, 3.5]], w, color)
            .stroke([[7.5, 12.5], [11.5, 3.5]], w, color)
            .stroke([[12.0, 11.5], [13.5, 11.5]], 2.0, color),
        "rename" => s
            .stroke(
                [
                    [3.0, 13.0],
                    [5.5, 12.5],
                    [12.5, 5.5],
                    [10.5, 3.5],
                    [3.5, 10.5],
                    [3.0, 13.0],
                ],
                1.5,
                color,
            )
            .stroke([[9.0, 5.0], [11.0, 7.0]], 1.3, color.alpha(0.8)),
        "move" => s.stroke([[3.0, 8.0], [13.0, 8.0]], w, color).stroke(
            [[9.0, 4.0], [13.0, 8.0], [9.0, 12.0]],
            w,
            color,
        ),
        "copy" => s
            .stroke_with(
                [[5.5, 5.5], [13.0, 5.5], [13.0, 13.0], [5.5, 13.0]],
                true,
                1.4,
                LineCap::Round,
                color,
            )
            .stroke(
                [[3.0, 10.5], [3.0, 3.0], [10.5, 3.0]],
                1.4,
                color.alpha(0.7),
            ),
        "clipboard" => s
            .stroke_with(
                [[4.0, 4.0], [12.0, 4.0], [12.0, 13.5], [4.0, 13.5]],
                true,
                1.4,
                LineCap::Round,
                color,
            )
            .rounded_rect([6.0, 2.2, 4.0, 2.4], 0.8, color),
        "color" => s
            .stroke([[4.0, 12.0], [11.5, 4.5]], w, color)
            .rounded_rect([9.5, 2.5, 4.0, 4.0], 2.0, color)
            .rounded_rect([2.5, 10.5, 3.0, 3.0], 1.5, color.alpha(0.75)),
        "settings" => s
            .stroke_with(
                [
                    [8.0, 3.0],
                    [12.5, 5.5],
                    [12.5, 10.5],
                    [8.0, 13.0],
                    [3.5, 10.5],
                    [3.5, 5.5],
                ],
                true,
                1.5,
                LineCap::Round,
                color,
            )
            .rounded_rect([6.5, 6.5, 3.0, 3.0], 1.5, color),
        "pdf-merge" => s
            .stroke_with(
                [[2.5, 3.0], [7.5, 3.0], [7.5, 13.0], [2.5, 13.0]],
                true,
                1.4,
                LineCap::Round,
                color.alpha(0.75),
            )
            .stroke_with(
                [[8.5, 3.0], [13.5, 3.0], [13.5, 13.0], [8.5, 13.0]],
                true,
                1.4,
                LineCap::Round,
                color,
            )
            .stroke([[5.5, 8.0], [10.5, 8.0]], w, color),
        "pdf-split" => s
            .stroke_with(
                [[2.5, 3.0], [6.5, 3.0], [6.5, 13.0], [2.5, 13.0]],
                true,
                1.4,
                LineCap::Round,
                color,
            )
            .stroke_with(
                [[9.5, 3.0], [13.5, 3.0], [13.5, 13.0], [9.5, 13.0]],
                true,
                1.4,
                LineCap::Round,
                color,
            )
            .stroke([[8.0, 2.0], [8.0, 14.0]], 1.2, color.alpha(0.6)),
        "pdf-images" => s
            .stroke_with(
                [[2.5, 3.0], [13.5, 3.0], [13.5, 13.0], [2.5, 13.0]],
                true,
                1.4,
                LineCap::Round,
                color,
            )
            .stroke(
                [
                    [3.5, 11.5],
                    [6.8, 7.8],
                    [9.2, 10.2],
                    [11.2, 8.2],
                    [13.0, 11.5],
                ],
                1.4,
                color,
            )
            .rounded_rect([4.5, 4.8, 2.2, 2.2], 1.1, color),
        "pdf-text" => s
            .stroke_with(
                [[3.5, 2.5], [12.5, 2.5], [12.5, 13.5], [3.5, 13.5]],
                true,
                1.4,
                LineCap::Round,
                color.alpha(0.8),
            )
            .stroke([[5.5, 5.5], [10.5, 5.5]], 1.4, color)
            .stroke([[5.5, 8.2], [10.5, 8.2]], 1.4, color)
            .stroke([[5.5, 10.8], [8.8, 10.8]], 1.4, color),
        "trim" => s
            .stroke([[3.0, 3.5], [3.0, 12.5]], w, color)
            .stroke([[13.0, 3.5], [13.0, 12.5]], w, color)
            .stroke([[3.0, 5.5], [13.0, 5.5]], 1.3, color.alpha(0.75))
            .stroke([[3.0, 10.5], [13.0, 10.5]], 1.3, color.alpha(0.75))
            .stroke([[8.0, 2.5], [8.0, 13.5]], 1.5, color),
        "gif" => s
            .stroke_with(
                [[2.5, 3.5], [13.5, 3.5], [13.5, 12.5], [2.5, 12.5]],
                true,
                1.4,
                LineCap::Round,
                color,
            )
            .stroke(
                [[6.5, 5.8], [10.5, 8.0], [6.5, 10.2], [6.5, 5.8]],
                1.4,
                color,
            ),
        "audio" => s
            .stroke([[3.0, 9.5], [3.0, 6.5]], w, color.alpha(0.75))
            .stroke([[6.3, 12.0], [6.3, 4.0]], w, color)
            .stroke([[9.7, 13.0], [9.7, 3.0]], w, color)
            .stroke([[13.0, 10.5], [13.0, 5.5]], w, color.alpha(0.85)),
        "speed" => s
            .stroke([[3.0, 4.5], [7.5, 8.0], [3.0, 11.5]], w, color)
            .stroke([[8.5, 4.5], [13.0, 8.0], [8.5, 11.5]], w, color),
        "pin" => s
            .stroke([[5.0, 2.8], [11.0, 2.8]], w, color)
            .stroke(
                [
                    [6.0, 2.8],
                    [6.0, 7.2],
                    [4.0, 9.5],
                    [12.0, 9.5],
                    [10.0, 7.2],
                    [10.0, 2.8],
                ],
                1.45,
                color,
            )
            .stroke([[8.0, 9.5], [8.0, 14.0]], 1.65, color),
        "terminal" => s
            .stroke_with(
                [[2.5, 3.0], [13.5, 3.0], [13.5, 13.0], [2.5, 13.0]],
                true,
                1.4,
                LineCap::Round,
                color.alpha(0.8),
            )
            .stroke([[4.5, 6.0], [7.2, 8.2], [4.5, 10.4]], w, color)
            .stroke([[8.2, 10.4], [11.5, 10.4]], w, color),
        "folder" => s.stroke_with(
            [
                [2.5, 4.0],
                [6.5, 4.0],
                [7.8, 5.5],
                [13.5, 5.5],
                [13.5, 12.5],
                [2.5, 12.5],
            ],
            true,
            1.45,
            LineCap::Round,
            color,
        ),
        "link" => s
            .stroke([[6.5, 9.5], [9.5, 6.5]], w, color)
            .stroke(
                [[8.5, 4.5], [10.8, 2.8], [13.2, 5.2], [11.5, 7.5]],
                1.45,
                color,
            )
            .stroke(
                [[7.5, 11.5], [5.2, 13.2], [2.8, 10.8], [4.5, 8.5]],
                1.45,
                color,
            ),
        "star" => s.stroke_with(
            [
                [8.0, 2.2],
                [9.6, 6.0],
                [13.6, 6.3],
                [10.5, 9.0],
                [11.5, 13.2],
                [8.0, 11.0],
                [4.5, 13.2],
                [5.5, 9.0],
                [2.4, 6.3],
                [6.4, 6.0],
            ],
            true,
            1.4,
            LineCap::Round,
            color,
        ),
        "cutout" => s
            // Framing corner ticks representing removed background
            .stroke(
                [[2.5, 5.2], [2.5, 2.5], [5.2, 2.5]],
                1.35,
                color.alpha(0.65),
            )
            .stroke(
                [[10.8, 2.5], [13.5, 2.5], [13.5, 5.2]],
                1.35,
                color.alpha(0.65),
            )
            .stroke(
                [[2.5, 10.8], [2.5, 13.5], [5.2, 13.5]],
                1.35,
                color.alpha(0.65),
            )
            .stroke(
                [[10.8, 13.5], [13.5, 13.5], [13.5, 10.8]],
                1.35,
                color.alpha(0.65),
            )
            // Centered isolated subject silhouette (head + shoulders)
            .rounded_rect([6.2, 4.4, 3.6, 3.6], 1.8, color)
            .stroke(
                [[4.6, 12.2], [5.8, 9.6], [10.2, 9.6], [11.4, 12.2]],
                w,
                color,
            ),
        "shield" => s
            .stroke_with(
                [
                    [8.0, 2.2],
                    [13.2, 4.2],
                    [12.6, 9.2],
                    [8.0, 13.8],
                    [3.4, 9.2],
                    [2.8, 4.2],
                ],
                true,
                1.5,
                LineCap::Round,
                color,
            )
            .stroke([[5.8, 8.0], [7.4, 9.6], [10.4, 6.4]], w, color),
        "ocr" => s
            // Viewfinder scan brackets
            .stroke([[2.5, 5.5], [2.5, 2.5], [5.5, 2.5]], 1.4, color.alpha(0.75))
            .stroke(
                [[10.5, 2.5], [13.5, 2.5], [13.5, 5.5]],
                1.4,
                color.alpha(0.75),
            )
            .stroke(
                [[2.5, 10.5], [2.5, 13.5], [5.5, 13.5]],
                1.4,
                color.alpha(0.75),
            )
            .stroke(
                [[10.5, 13.5], [13.5, 13.5], [13.5, 10.5]],
                1.4,
                color.alpha(0.75),
            )
            // Recognized text lines + horizontal scan beam
            .stroke([[5.2, 6.2], [10.8, 6.2]], 1.45, color)
            .stroke([[5.2, 9.8], [9.4, 9.8]], 1.45, color)
            .stroke([[3.2, 8.0], [12.8, 8.0]], 1.15, color.alpha(0.55)),
        _ => s
            .rounded_rect([5.0, 5.0, 6.0, 6.0], 3.0, color)
            .stroke([[8.0, 2.0], [8.0, 4.0]], 1.3, color.alpha(0.7))
            .stroke([[8.0, 12.0], [8.0, 14.0]], 1.3, color.alpha(0.7)),
    }
}

fn solar_orbit_radius(geo: RadialGeometry) -> f32 {
    geo.inner_radius + (geo.outer_radius - geo.inner_radius) * 0.64
}

fn solar_hub_radius(geo: RadialGeometry) -> f32 {
    (geo.inner_radius * 0.88).max(20.0)
}

fn solar_orb_radius(geo: RadialGeometry, n: usize) -> f32 {
    let orbit_r = solar_orbit_radius(geo);
    let max_by_chord = if n >= 2 {
        let chord = 2.0 * orbit_r * (std::f32::consts::PI / n as f32).sin();
        (chord * 0.42).max(14.0)
    } else {
        32.0
    };
    let max_by_radial = ((orbit_r - solar_hub_radius(geo)) * 0.52).max(14.0);
    max_by_chord.min(max_by_radial).min(33.0)
}

/// Scales the center hub opacity cleanly with the active `RingMaterial` so it feels
/// like part of the same optical glass lens rather than an opaque black plug.
fn hub_alpha(material: RingMaterial, bloom_alpha: f32) -> f32 {
    let base = match material {
        RingMaterial::Clear => 0.42,
        RingMaterial::Frosted => 0.74,
        RingMaterial::Solid => 0.95,
    };
    base * bloom_alpha
}

/// Builds the GPU vector `Shape` for the ring body, dividers, active wedge, and rim highlights.
pub fn build_ring_shape(p: &RadialRenderParams<'_>) -> Shape {
    let geo = p.geometry.scaled(p.bloom);
    let center = p.center;
    let alpha = p.bloom.clamp(0.0, 1.0);
    let accent = accent_to_color(p.look.accent);
    let neutral_white_accent = matches!(p.look.accent, AccentColor::White);
    let tokens = p.look.material_tokens();
    let mat_alpha = tokens.surface_alpha * alpha;
    let rim_alpha = tokens.rim_alpha * alpha;
    let center_hub_alpha = hub_alpha(p.look.material, alpha);
    let n = p.slices.len();
    let drop_active = matches!(p.phase, OverlayPhase::DropTargetActive);

    let mut shape = Shape::new();

    match p.look.style {
        RingStyle::Ring => {
            // Neutral iOS frosted smoky charcoal wheel body (~75% opacity in Frosted, zero blue cast).
            let outer = geo.circle_polygon(center, geo.outer_radius, 88);
            let inner = geo.circle_polygon(center, geo.inner_radius, 60);
            let body_path = push_closed_contour(push_closed_contour(Path::new(), &outer), &inner);
            let inner_t = (geo.inner_radius / geo.outer_radius.max(1.0)).clamp(0.1, 0.85);
            let body_grad = ShapeGradient::radial(
                center,
                geo.outer_radius.max(4.0),
                [
                    (inner_t, Color::srgb(0x1C1C1F).alpha(mat_alpha)),
                    (
                        inner_t + (1.0 - inner_t) * 0.55,
                        Color::srgb(0x252528).alpha(mat_alpha),
                    ),
                    (
                        1.0,
                        Color::srgb(0x1A1A1D).alpha((mat_alpha + 0.03).min(0.96)),
                    ),
                ],
            );
            shape = shape.fill_path_gradient_with(&body_path, FillRule::EvenOdd, body_grad);

            // Crisp 0.75px hairline sector dividers.
            for i in 0..n {
                let Some((a0, _)) = RadialGeometry::sector_angles(i, n) else {
                    continue;
                };
                let (s, c) = a0.sin_cos();
                let p0 = [
                    center[0] + (geo.inner_radius + 1.5) * c,
                    center[1] + (geo.inner_radius + 1.5) * s,
                ];
                let p1 = [
                    center[0] + (geo.outer_radius - 1.2) * c,
                    center[1] + (geo.outer_radius - 1.2) * s,
                ];
                shape = shape.segment(
                    p0,
                    p1,
                    0.75,
                    LineCap::Butt,
                    Color::WHITE.alpha(0.10 * alpha),
                );
            }

            // Luminous hovered wedge strictly clipped inside the wheel contour.
            if let Some(idx) = p.hovered {
                if let Some((a0, a1)) = RadialGeometry::sector_angles(idx, n) {
                    let gap_rad = 0.008_f32;
                    let mid_a = (a0 + a1) * 0.5;
                    let (ms, mc) = mid_a.sin_cos();
                    let wedge = geo.sector_wedge_polygon(
                        center,
                        a0 + gap_rad,
                        a1 - gap_rad,
                        geo.inner_radius + 1.5,
                        geo.outer_radius - 1.0,
                        20,
                    );
                    let wedge_path = push_closed_contour(Path::new(), &wedge);
                    let focus_r = geo.inner_radius + (geo.outer_radius - geo.inner_radius) * 0.72;
                    let focus = [center[0] + focus_r * mc, center[1] + focus_r * ms];
                    let (w0, w1, w2) = if neutral_white_accent {
                        // Velvety frosted-white elevation lift (no harsh blowout, zero blue).
                        (0.22 * alpha, 0.13 * alpha, 0.06 * alpha)
                    } else {
                        (0.44 * alpha, 0.22 * alpha, 0.10 * alpha)
                    };
                    let wedge_grad = ShapeGradient::radial(
                        focus,
                        (geo.outer_radius - geo.inner_radius).max(8.0) * 1.15,
                        [
                            (0.0, accent.alpha(w0)),
                            (0.55, accent.alpha(w1)),
                            (1.0, accent.alpha(w2)),
                        ],
                    );
                    shape =
                        shape.fill_path_gradient_with(&wedge_path, FillRule::EvenOdd, wedge_grad);

                    // Crisp inner specular highlight arc across the outer band of the active wedge.
                    let sheen_wedge = geo.sector_wedge_polygon(
                        center,
                        a0 + gap_rad * 1.8,
                        a1 - gap_rad * 1.8,
                        geo.inner_radius + (geo.outer_radius - geo.inner_radius) * 0.62,
                        geo.outer_radius - 2.6,
                        16,
                    );
                    shape = shape.fill(sheen_wedge, Color::WHITE.alpha(0.08 * alpha));

                    // Luminous outer and inner accent rim arcs strictly inside the wedge.
                    let outer_arc = geo.arc_polyline(
                        center,
                        a0 + gap_rad * 1.4,
                        a1 - gap_rad * 1.4,
                        geo.outer_radius - 1.6,
                        20,
                    );
                    shape = shape.stroke_with(
                        outer_arc,
                        false,
                        if neutral_white_accent { 2.0 } else { 2.5 },
                        LineCap::Round,
                        accent.alpha(if neutral_white_accent {
                            0.78 * alpha
                        } else {
                            0.96 * alpha
                        }),
                    );

                    let inner_arc = geo.arc_polyline(
                        center,
                        a0 + gap_rad * 2.0,
                        a1 - gap_rad * 2.0,
                        geo.inner_radius + 2.4,
                        14,
                    );
                    shape = shape.stroke_with(
                        inner_arc,
                        false,
                        1.4,
                        LineCap::Round,
                        accent.alpha(if neutral_white_accent {
                            0.48 * alpha
                        } else {
                            0.72 * alpha
                        }),
                    );
                }
            }

            // Crisp iOS frosted-capsule silver-white outer rim + top/bottom specular catch-lights.
            let rim_color = if drop_active {
                accent.alpha(0.92 * alpha)
            } else {
                Color::WHITE.alpha(0.19 * alpha)
            };
            shape = shape.stroke_with(
                outer,
                true,
                if drop_active { 2.2 } else { 1.05 },
                LineCap::Round,
                rim_color,
            );
            let bevel_arc = geo.arc_polyline(
                center,
                -FRAC_PI_2 - 1.15,
                -FRAC_PI_2 + 0.85,
                geo.outer_radius - 0.6,
                28,
            );
            shape = shape.stroke_with(
                bevel_arc,
                false,
                1.35,
                LineCap::Round,
                Color::WHITE.alpha(0.32 * alpha),
            );
            let bottom_bevel = geo.arc_polyline(
                center,
                FRAC_PI_2 - 0.95,
                FRAC_PI_2 + 0.95,
                geo.outer_radius - 0.6,
                20,
            );
            shape = shape.stroke_with(
                bottom_bevel,
                false,
                1.05,
                LineCap::Round,
                Color::WHITE.alpha(0.14 * alpha),
            );

            // Neutral smoky frosted inner hub with crisp 1px silver-white specular rim.
            let hub = geo.circle_polygon(center, geo.inner_radius - 0.8, 60);
            let hub_path = push_closed_contour(Path::new(), &hub);
            let hub_grad = ShapeGradient::radial(
                [
                    center[0] - geo.inner_radius * 0.22,
                    center[1] - geo.inner_radius * 0.22,
                ],
                (geo.inner_radius * 1.35).max(4.0),
                [
                    (0.0, OBSIDIAN_MID.alpha(center_hub_alpha)),
                    (1.0, OBSIDIAN_DEEP.alpha(center_hub_alpha)),
                ],
            );
            shape = shape.fill_path_gradient_with(&hub_path, FillRule::EvenOdd, hub_grad);
            shape = shape.stroke_with(
                hub,
                true,
                1.0,
                LineCap::Round,
                Color::WHITE.alpha((rim_alpha + 0.04).min(0.28)),
            );
            let hub_spec = geo.arc_polyline(
                center,
                -FRAC_PI_2 - 0.95,
                -FRAC_PI_2 + 0.65,
                geo.inner_radius - 0.8,
                18,
            );
            shape = shape.stroke_with(
                hub_spec,
                false,
                1.15,
                LineCap::Round,
                Color::WHITE.alpha(0.30 * alpha),
            );
        }

        RingStyle::Solar => {
            let orbit_r = solar_orbit_radius(geo);
            let hub_r = solar_hub_radius(geo);
            let base_orb_r = solar_orb_radius(geo, n);

            // Subtle neutral orbital guide circle connecting the orbiting orbs.
            let orbit_guide = geo.circle_polygon(center, orbit_r, 84);
            shape = shape.stroke_with(
                orbit_guide,
                true,
                0.85,
                LineCap::Round,
                if drop_active {
                    accent.alpha(0.68 * alpha)
                } else {
                    Color::WHITE.alpha(0.09 * alpha)
                },
            );

            // Orbiting neutral Apple graphite glass orbs (ZERO dark drop shadows).
            let bulge_k = p.bulge.clamp(0.0, 1.35);
            for i in 0..n {
                let Some(mid) = RadialGeometry::sector_mid_angle(i, n) else {
                    continue;
                };
                let (sin, cos) = mid.sin_cos();
                let orb_center = [center[0] + orbit_r * cos, center[1] + orbit_r * sin];
                let is_hovered = p.hovered == Some(i);
                let orb_r = if is_hovered {
                    base_orb_r * (1.0 + 0.14 * bulge_k)
                } else {
                    base_orb_r
                };

                let orb_poly = geo.circle_polygon(orb_center, orb_r, 52);
                let orb_path = push_closed_contour(Path::new(), &orb_poly);
                let sheen_origin = [orb_center[0] - orb_r * 0.28, orb_center[1] - orb_r * 0.30];

                if is_hovered {
                    let orb_grad = ShapeGradient::radial(
                        sheen_origin,
                        (orb_r * 1.45).max(4.0),
                        [
                            (
                                0.0,
                                Color {
                                    r: (0.16 + accent.r * 0.50).min(1.0),
                                    g: (0.16 + accent.g * 0.50).min(1.0),
                                    b: (0.17 + accent.b * 0.50).min(1.0),
                                    a: (mat_alpha + 0.14).min(0.96),
                                },
                            ),
                            (
                                0.60,
                                Color {
                                    r: 0.11 + accent.r * 0.32,
                                    g: 0.11 + accent.g * 0.32,
                                    b: 0.12 + accent.b * 0.32,
                                    a: (mat_alpha + 0.12).min(0.95),
                                },
                            ),
                            (1.0, OBSIDIAN_MID.alpha((mat_alpha + 0.10).min(0.95))),
                        ],
                    );
                    shape = shape.fill_path_gradient_with(&orb_path, FillRule::EvenOdd, orb_grad);

                    // Top-left glass specular crescent inside hovered orb.
                    let orb_spec = geo.arc_polyline(
                        orb_center,
                        -FRAC_PI_2 - 1.05,
                        -FRAC_PI_2 + 0.55,
                        orb_r - 1.4,
                        16,
                    );
                    shape = shape.stroke_with(
                        orb_spec,
                        false,
                        1.35,
                        LineCap::Round,
                        Color::WHITE.alpha(0.36 * alpha),
                    );

                    // Crisp double concentric accent halo strictly around the orb.
                    shape = shape.stroke_with(
                        orb_poly,
                        true,
                        2.0,
                        LineCap::Round,
                        accent.alpha(0.96 * alpha),
                    );
                    let outer_halo = geo.circle_polygon(orb_center, orb_r + 3.6, 56);
                    shape = shape.stroke_with(
                        outer_halo,
                        true,
                        1.2,
                        LineCap::Round,
                        accent.alpha(0.50 * alpha),
                    );
                } else {
                    let orb_grad = ShapeGradient::radial(
                        sheen_origin,
                        (orb_r * 1.45).max(4.0),
                        [
                            (0.0, OBSIDIAN_ELEVATED.alpha(mat_alpha)),
                            (0.55, OBSIDIAN_MID.alpha(mat_alpha)),
                            (1.0, OBSIDIAN_DEEP.alpha((mat_alpha + 0.04).min(0.95))),
                        ],
                    );
                    shape = shape.fill_path_gradient_with(&orb_path, FillRule::EvenOdd, orb_grad);
                    shape = shape.stroke_with(
                        orb_poly,
                        true,
                        1.0,
                        LineCap::Round,
                        Color::WHITE.alpha((rim_alpha + 0.04).min(0.30)),
                    );
                    let orb_spec = geo.arc_polyline(
                        orb_center,
                        -FRAC_PI_2 - 0.95,
                        -FRAC_PI_2 + 0.50,
                        orb_r - 0.8,
                        14,
                    );
                    shape = shape.stroke_with(
                        orb_spec,
                        false,
                        1.1,
                        LineCap::Round,
                        Color::WHITE.alpha(0.24 * alpha),
                    );
                }
            }

            // Detached neutral obsidian center hub with crisp specular rim.
            let hub = geo.circle_polygon(center, hub_r, 60);
            let hub_path = push_closed_contour(Path::new(), &hub);
            let hub_grad = ShapeGradient::radial(
                [center[0] - hub_r * 0.24, center[1] - hub_r * 0.24],
                (hub_r * 1.4).max(4.0),
                [
                    (0.0, Color::srgb(0x242426).alpha(center_hub_alpha)),
                    (1.0, OBSIDIAN_DEEP.alpha(center_hub_alpha)),
                ],
            );
            shape = shape.fill_path_gradient_with(&hub_path, FillRule::EvenOdd, hub_grad);
            shape = shape.stroke_with(
                hub,
                true,
                if drop_active { 2.0 } else { 1.2 },
                LineCap::Round,
                if drop_active || p.hovered.is_some() {
                    accent.alpha(0.64 * alpha)
                } else {
                    Color::WHITE.alpha((rim_alpha + 0.06).min(0.34))
                },
            );
            let hub_spec = geo.arc_polyline(
                center,
                -FRAC_PI_2 - 0.90,
                -FRAC_PI_2 + 0.60,
                hub_r - 0.8,
                16,
            );
            shape = shape.stroke_with(
                hub_spec,
                false,
                1.1,
                LineCap::Round,
                Color::WHITE.alpha(0.26 * alpha),
            );
        }

        RingStyle::Glass => {
            // Optical Liquid Glass wheel: 3-stop radial Fresnel glass depth + dual specular caustics
            // strictly inside the rim (zero outer shadows, zero center glow).
            let outer = geo.circle_polygon(center, geo.outer_radius, 88);
            let inner = geo.circle_polygon(center, geo.inner_radius, 60);
            let body = push_closed_contour(push_closed_contour(Path::new(), &outer), &inner);
            let inner_t = (geo.inner_radius / geo.outer_radius.max(1.0)).clamp(0.1, 0.85);
            let glass_alpha = mat_alpha;
            // Subtle luminous inner Fresnel highlight: Color::WHITE.alpha(0.08) blended over dark obsidian.
            let inner_fresnel = Color {
                r: OBSIDIAN_MID.r * 0.92 + 0.08,
                g: OBSIDIAN_MID.g * 0.92 + 0.08,
                b: OBSIDIAN_MID.b * 0.92 + 0.08,
                a: glass_alpha,
            };
            let body_grad = ShapeGradient::radial(
                center,
                geo.outer_radius.max(4.0),
                [
                    (inner_t, inner_fresnel),
                    (
                        inner_t + (1.0 - inner_t) * 0.50,
                        OBSIDIAN_MID.alpha((glass_alpha * 0.88).min(0.95)),
                    ),
                    (1.0, OBSIDIAN_ELEVATED.alpha((glass_alpha * 1.05).min(0.96))),
                ],
            );
            shape = shape.fill_path_gradient_with(&body, FillRule::EvenOdd, body_grad);

            // Subtle 0.75px glass radial dividers.
            for i in 0..n {
                let Some((a0, _)) = RadialGeometry::sector_angles(i, n) else {
                    continue;
                };
                let (s, c) = a0.sin_cos();
                let p0 = [
                    center[0] + (geo.inner_radius + 3.5) * c,
                    center[1] + (geo.inner_radius + 3.5) * s,
                ];
                let p1 = [
                    center[0] + (geo.outer_radius - 1.5) * c,
                    center[1] + (geo.outer_radius - 1.5) * s,
                ];
                shape = shape.segment(
                    p0,
                    p1,
                    0.75,
                    LineCap::Butt,
                    Color::WHITE.alpha(0.11 * alpha),
                );
            }

            // Glossy accent active sector with directional glass sheen highlight.
            if let Some(idx) = p.hovered {
                if let Some((a0, a1)) = RadialGeometry::sector_angles(idx, n) {
                    let wedge = geo.sector_wedge_polygon(
                        center,
                        a0 + 0.010,
                        a1 - 0.010,
                        geo.inner_radius + 3.0,
                        geo.outer_radius - 1.5,
                        20,
                    );
                    let wedge_path = push_closed_contour(Path::new(), &wedge);
                    let mid_a = (a0 + a1) * 0.5;
                    let (ms, mc) = mid_a.sin_cos();
                    let p_out = [
                        center[0] + geo.outer_radius * mc,
                        center[1] + geo.outer_radius * ms,
                    ];
                    let p_in = [
                        center[0] + geo.inner_radius * mc,
                        center[1] + geo.inner_radius * ms,
                    ];
                    let active_grad = ShapeGradient::linear(
                        p_out,
                        p_in,
                        [
                            (0.0, accent.alpha(0.50 * alpha)),
                            (0.55, accent.alpha(0.32 * alpha)),
                            (1.0, accent.alpha(0.18 * alpha)),
                        ],
                    );
                    shape =
                        shape.fill_path_gradient_with(&wedge_path, FillRule::EvenOdd, active_grad);

                    // Directional glass sheen highlight across the upper arc of the active sector.
                    let sheen = geo.sector_wedge_polygon(
                        center,
                        a0 + 0.020,
                        a1 - 0.020,
                        geo.inner_radius + (geo.outer_radius - geo.inner_radius) * 0.54,
                        geo.outer_radius - 2.6,
                        18,
                    );
                    let sheen_path = push_closed_contour(Path::new(), &sheen);
                    let sheen_grad = ShapeGradient::linear(
                        p_out,
                        p_in,
                        [
                            (0.0, Color::WHITE.alpha(0.22 * alpha)),
                            (0.55, Color::WHITE.alpha(0.06 * alpha)),
                            (1.0, Color::TRANSPARENT),
                        ],
                    );
                    shape =
                        shape.fill_path_gradient_with(&sheen_path, FillRule::EvenOdd, sheen_grad);

                    let hi_arc = geo.arc_polyline(
                        center,
                        a0 + 0.014,
                        a1 - 0.014,
                        geo.outer_radius - 1.4,
                        20,
                    );
                    shape = shape.stroke_with(
                        hi_arc,
                        false,
                        2.5,
                        LineCap::Round,
                        accent.alpha(0.96 * alpha),
                    );
                }
            }

            // Crisp outer glass rim + dual specular glass caustics strictly inside the rim.
            shape = shape.stroke_with(
                outer,
                true,
                if drop_active { 2.2 } else { 1.0 },
                LineCap::Round,
                if drop_active {
                    accent.alpha(0.92 * alpha)
                } else {
                    Color::WHITE.alpha(rim_alpha)
                },
            );
            // Top-left bright specular bevel arc (-150° .. -35°).
            let top_spec = geo.arc_polyline(
                center,
                (-150.0_f32).to_radians(),
                (-35.0_f32).to_radians(),
                geo.outer_radius - 0.7,
                28,
            );
            shape = shape.stroke_with(
                top_spec,
                false,
                1.0,
                LineCap::Round,
                Color::WHITE.alpha(0.48 * alpha),
            );
            // Subtle bottom-right counter-reflection caustic (+35° .. +125°).
            let bottom_spec = geo.arc_polyline(
                center,
                35.0_f32.to_radians(),
                125.0_f32.to_radians(),
                geo.outer_radius - 0.7,
                22,
            );
            shape = shape.stroke_with(
                bottom_spec,
                false,
                1.0,
                LineCap::Round,
                Color::WHITE.alpha(0.18 * alpha),
            );

            // Translucent center hub scaling with material + razor-clean 1.0px hairline border (NO center glow).
            let hub_fill = geo.circle_polygon(center, geo.inner_radius, 64);
            let hub_path = push_closed_contour(Path::new(), &hub_fill);
            let hub_grad = ShapeGradient::radial(
                [
                    center[0] - geo.inner_radius * 0.2,
                    center[1] - geo.inner_radius * 0.2,
                ],
                (geo.inner_radius * 1.3).max(4.0),
                [
                    (0.0, Color::srgb(0x242426).alpha(center_hub_alpha)),
                    (1.0, OBSIDIAN_DEEP.alpha(center_hub_alpha)),
                ],
            );
            shape = shape.fill_path_gradient_with(&hub_path, FillRule::EvenOdd, hub_grad);
            shape = shape.stroke_with(
                inner,
                true,
                1.0,
                LineCap::Round,
                Color::WHITE.alpha((rim_alpha * 0.65).min(0.28)),
            );
        }

        RingStyle::Liquid => {
            // Divider-free neutral obsidian wheel with organic Gaussian bulge (+14px, 128 segments) — ZERO outer halo!
            let outer_liquid = geo.liquid_outer_polygon(center, p.bulge_angle, p.bulge, n, 128);
            let inner_circle = geo.circle_polygon(center, geo.inner_radius, 64);

            let liquid_path = push_closed_contour(
                push_closed_contour(Path::new(), &outer_liquid),
                &inner_circle,
            );
            let inner_t =
                (geo.inner_radius / (geo.outer_radius + LIQUID_BULGE_PX).max(1.0)).clamp(0.1, 0.85);
            let base_grad = ShapeGradient::radial(
                center,
                (geo.outer_radius + LIQUID_BULGE_PX * p.bloom).max(8.0),
                [
                    (
                        inner_t,
                        Color::srgb(0x222224).alpha((mat_alpha + 0.08).min(0.95)),
                    ),
                    (1.0, OBSIDIAN_DEEP.alpha((mat_alpha + 0.10).min(0.96))),
                ],
            );
            shape = shape.fill_path_gradient_with(&liquid_path, FillRule::EvenOdd, base_grad);

            if let Some(bulge_a) = p.bulge_angle {
                let b_strength = p.bulge.clamp(0.0, 1.35);
                let pool_r = geo.inner_radius
                    + (geo.outer_radius - geo.inner_radius) * 0.68
                    + LIQUID_BULGE_PX * b_strength * p.bloom * 0.48;
                let (sin, cos) = bulge_a.sin_cos();
                let pool_center = [center[0] + pool_r * cos, center[1] + pool_r * sin];
                let grad = ShapeGradient::radial(
                    pool_center,
                    (96.0 * p.bloom).max(8.0),
                    [
                        (0.0, accent.alpha(0.48 * b_strength.min(1.0) * alpha)),
                        (0.42, accent.alpha(0.22 * b_strength.min(1.0) * alpha)),
                        (0.82, accent.alpha(0.06 * b_strength.min(1.0) * alpha)),
                        (1.0, Color::TRANSPARENT),
                    ],
                );
                shape = shape.fill_path_gradient_with(&liquid_path, FillRule::EvenOdd, grad);

                // Soft internal glossy liquid highlight strictly clipped inside `liquid_path`.
                let spec_r = geo.outer_radius + LIQUID_BULGE_PX * b_strength * p.bloom * 0.62 - 6.0;
                let spec_center = [center[0] + spec_r * cos, center[1] + spec_r * sin];
                let spec_grad = ShapeGradient::radial(
                    spec_center,
                    (42.0 * p.bloom).max(6.0),
                    [
                        (0.0, Color::WHITE.alpha(0.18 * b_strength.min(1.0) * alpha)),
                        (1.0, Color::TRANSPARENT),
                    ],
                );
                shape = shape.fill_path_gradient_with(&liquid_path, FillRule::EvenOdd, spec_grad);

                // Crisp glossy liquid specular arc tracing the exact `liquid_outer_polygon` contour.
                let sigma = if n > 0 { (TAU / n as f32) * 0.72 } else { 0.55 };
                let amp = LIQUID_BULGE_PX * b_strength;
                let crest: Vec<[f32; 2]> = (-16..=16)
                    .map(|k| {
                        let t = k as f32 / 16.0;
                        let da = t * 0.50;
                        let a = bulge_a + da;
                        let norm = da / sigma;
                        let local_bulge = (-norm * norm * 1.15).exp();
                        let r = geo.outer_radius + amp * local_bulge - 1.3;
                        let (s, c) = a.sin_cos();
                        [center[0] + r * c, center[1] + r * s]
                    })
                    .collect();
                shape = shape.stroke_with(
                    crest,
                    false,
                    2.6,
                    LineCap::Round,
                    accent.alpha(0.95 * alpha),
                );

                let specular_filament: Vec<[f32; 2]> = (-12..=12)
                    .map(|k| {
                        let t = k as f32 / 12.0;
                        let da = t * 0.34;
                        let a = bulge_a + da;
                        let norm = da / sigma;
                        let local_bulge = (-norm * norm * 1.15).exp();
                        let r = geo.outer_radius + amp * local_bulge - 3.6;
                        let (s, c) = a.sin_cos();
                        [center[0] + r * c, center[1] + r * s]
                    })
                    .collect();
                shape = shape.stroke_with(
                    specular_filament,
                    false,
                    1.1,
                    LineCap::Round,
                    Color::WHITE.alpha(0.42 * b_strength.min(1.0) * alpha),
                );
            }

            shape = shape.stroke_with(
                outer_liquid,
                true,
                if drop_active { 2.2 } else { 1.05 },
                LineCap::Round,
                if drop_active {
                    accent.alpha(0.92 * alpha)
                } else {
                    Color::WHITE.alpha((rim_alpha + 0.02).min(0.28))
                },
            );

            let hub = geo.circle_polygon(center, geo.inner_radius - 1.2, 60);
            let hub_path = push_closed_contour(Path::new(), &hub);
            let hub_grad = ShapeGradient::radial(
                [
                    center[0] - geo.inner_radius * 0.2,
                    center[1] - geo.inner_radius * 0.2,
                ],
                (geo.inner_radius * 1.3).max(4.0),
                [
                    (0.0, OBSIDIAN_MID.alpha(center_hub_alpha)),
                    (1.0, OBSIDIAN_DEEP.alpha(center_hub_alpha)),
                ],
            );
            shape = shape.fill_path_gradient_with(&hub_path, FillRule::EvenOdd, hub_grad);
            shape = shape.stroke_with(hub, true, 1.2, LineCap::Round, accent.alpha(0.44 * alpha));
        }

        RingStyle::Mono => {
            // Ultra-clean matte neutral graphite divider-free wheel (ZERO outer shadow).
            let outer = geo.circle_polygon(center, geo.outer_radius, 88);
            let inner = geo.circle_polygon(center, geo.inner_radius, 60);
            let body = push_closed_contour(push_closed_contour(Path::new(), &outer), &inner);
            let inner_t = (geo.inner_radius / geo.outer_radius.max(1.0)).clamp(0.1, 0.85);
            let body_grad = ShapeGradient::radial(
                center,
                geo.outer_radius.max(4.0),
                [
                    (inner_t, OBSIDIAN_MID.alpha((mat_alpha + 0.06).min(0.95))),
                    (1.0, OBSIDIAN_DEEP.alpha((mat_alpha + 0.08).min(0.96))),
                ],
            );
            shape = shape.fill_path_gradient_with(&body, FillRule::EvenOdd, body_grad);

            // Subtle tonal highlight wedge on hovered sector (divider-free).
            if let Some(idx) = p.hovered {
                if let Some((a0, a1)) = RadialGeometry::sector_angles(idx, n) {
                    let wedge = geo.sector_wedge_polygon(
                        center,
                        a0,
                        a1,
                        geo.inner_radius + 1.0,
                        geo.outer_radius - 1.0,
                        18,
                    );
                    shape = shape.fill(wedge, Color::WHITE.alpha(0.06 * alpha));
                }
            }

            // Razor-sharp 1px neutral titanium silver outer rim.
            shape = shape.stroke_with(
                outer,
                true,
                if drop_active { 2.0 } else { 1.0 },
                LineCap::Round,
                if drop_active {
                    accent.alpha(0.92 * alpha)
                } else {
                    Color::srgb(0xE5E5EA).alpha(0.24 * alpha)
                },
            );

            // Crisp precision radial tick indicator on the outer rim tracking the hovered angle.
            let tick_angle = p
                .hovered
                .and_then(|idx| RadialGeometry::sector_mid_angle(idx, n))
                .or(p.bulge_angle);
            if let Some(angle) = tick_angle {
                let (sin, cos) = angle.sin_cos();
                let r0 = geo.outer_radius - 11.0 * p.bloom;
                let r1 = geo.outer_radius - 0.5 * p.bloom;
                let p0 = [center[0] + r0 * cos, center[1] + r0 * sin];
                let p1 = [center[0] + r1 * cos, center[1] + r1 * sin];
                shape = shape.segment(
                    p0,
                    p1,
                    2.2,
                    LineCap::Round,
                    LABEL_PRIMARY.alpha(0.96 * alpha),
                );

                // Precision rim arc framing the tick.
                let rim_arc = geo.arc_polyline(
                    center,
                    angle - 0.14,
                    angle + 0.14,
                    geo.outer_radius - 0.4,
                    14,
                );
                shape = shape.stroke_with(
                    rim_arc,
                    false,
                    1.6,
                    LineCap::Round,
                    LABEL_PRIMARY.alpha(0.84 * alpha),
                );
            }

            // Matte obsidian center hub with razor-sharp 1px neutral silver rim.
            let hub = geo.circle_polygon(center, geo.inner_radius - 0.8, 60);
            shape = shape.fill(hub.clone(), OBSIDIAN_DEEP.alpha(center_hub_alpha));
            shape = shape.stroke_with(
                hub,
                true,
                1.0,
                LineCap::Round,
                Color::srgb(0xE5E5EA).alpha(0.18 * alpha),
            );
        }
    }

    // Smooth rotating inner-ring loading indicator along the center hub rim while background jobs run.
    if let Some(spin_angle) = p.loading_angle {
        let spinner_r = if p.look.style == RingStyle::Solar {
            solar_hub_radius(geo)
        } else {
            geo.inner_radius - 0.8
        };
        if spinner_r > 4.0 && alpha > 0.05 {
            let spinner_color = if p.look.style == RingStyle::Mono {
                LABEL_PRIMARY
            } else {
                accent
            };
            // Subtle trailing glow arc + crisp leading accent arc.
            let tail_arc = geo.arc_polyline(center, spin_angle - 2.15, spin_angle, spinner_r, 24);
            shape = shape.stroke_with(
                tail_arc,
                false,
                2.0,
                LineCap::Round,
                spinner_color.alpha(0.28 * alpha),
            );
            let lead_arc = geo.arc_polyline(center, spin_angle - 1.05, spin_angle, spinner_r, 18);
            shape = shape.stroke_with(
                lead_arc,
                false,
                2.3,
                LineCap::Round,
                spinner_color.alpha(0.95 * alpha),
            );
        }
    }

    shape
}

/// Builds the `rune-fx` GPU effect layers for the compositor.
///
/// Currently returns empty underlay/highlight layers so all 5 radial styles render
/// with crisp, glow-free Apple hairline borders and zero outer or center bloom halos.
#[allow(clippy::too_many_arguments)]
pub fn build_fx_layers(
    _geo: RadialGeometry,
    _center: [f32; 2],
    _look: LookConfig,
    _bloom: f32,
    _bulge: f32,
    _bulge_angle: Option<f32>,
    _time: f32,
) -> (Vec<FxLayer>, Vec<FxLayer>) {
    (Vec::new(), Vec::new())
}

/// Builds the complete Rune `El` tree for the radial wheel (effects + vector ring + slice badges + center hub).
pub fn build_radial_wheel_el<S: 'static>(
    p: &RadialRenderParams<'_>,
    on_toast: impl Fn(&mut S, ToastAction, &mut Tx) + Copy + 'static,
) -> El {
    let geo = p.geometry.scaled(p.bloom);
    let center = p.center;
    let accent = accent_to_color(p.look.accent);
    let n = p.slices.len();
    let total_h = if p.toast.is_some() {
        CANVAS_SIZE + TOAST_EXTRA_HEIGHT
    } else {
        CANVAS_SIZE
    };

    let mut root = el().key("radial-wheel-canvas").size(CANVAS_SIZE, total_h);

    // 1. GPU `rune-fx` underlay slot (kept wired for RadialCompositor, emits zero outer bleed).
    root = root.child(
        effect(FX_MARK_UNDERLAY)
            .key("fx-underlay")
            .absolute(0.0, 0.0)
            .size(CANVAS_SIZE, CANVAS_SIZE),
    );

    // 2. Native macOS circular NSGlassEffectView (`SystemMaterial::Glass`) for translucent wheels.
    // On Wayland/Linux and Windows, real behind-window compositor blur is driven by
    // `OverlaySpec::window_backdrop` (`WindowBackdrop::Blur` / `WindowBackdrop::Acrylic`).
    #[cfg(target_os = "macos")]
    if p.look.material != RingMaterial::Solid {
        let backdrop_r = if p.look.style == RingStyle::Solar {
            solar_hub_radius(geo)
        } else {
            geo.outer_radius
        };
        let d = backdrop_r * 2.0;
        root = root.child(
            el().key("material-backdrop")
                .absolute(center[0] - backdrop_r, center[1] - backdrop_r)
                .size(d, d)
                .radius(backdrop_r)
                .system_material(rune::SystemMaterial::Glass),
        );
    }

    // 3. Vector ring geometry (wedges, dividers, liquid bulge, hub border).
    let ring_shape = build_ring_shape(p);
    root = root.child(
        canvas(ring_shape)
            .key("ring-vector-layer")
            .absolute(0.0, 0.0)
            .size(CANVAS_SIZE, CANVAS_SIZE),
    );

    // 4. GPU `rune-fx` strictly interior highlight slot.
    root = root.child(
        effect(FX_MARK_HIGHLIGHT)
            .key("fx-highlight")
            .absolute(0.0, 0.0)
            .size(CANVAS_SIZE, CANVAS_SIZE),
    );

    // 5. Slice icons & labels positioned at each sector's radial anchor.
    let content_alpha = ((p.bloom - 0.45) / 0.40).clamp(0.0, 1.0);
    if content_alpha > 0.02 {
        for (idx, slice) in p.slices.iter().enumerate() {
            let is_hovered = p.hovered == Some(idx);
            let radial_frac = if p.look.style == RingStyle::Solar {
                0.64
            } else if p.look.style == RingStyle::Liquid && is_hovered {
                0.56 + 0.08 * p.bulge
            } else if is_hovered {
                0.54
            } else {
                0.51
            };
            let Some([ax, ay]) = geo.sector_anchor(center, idx, n, radial_frac) else {
                continue;
            };
            let icon_color = if is_hovered {
                if p.look.style == RingStyle::Mono {
                    LABEL_PRIMARY.alpha(content_alpha)
                } else {
                    accent.alpha(content_alpha)
                }
            } else if p.look.style == RingStyle::Mono {
                LABEL_PRIMARY.alpha(0.52 * content_alpha)
            } else {
                LABEL_PRIMARY.alpha(0.84 * content_alpha)
            };
            let label_color = if is_hovered {
                LABEL_PRIMARY.alpha(content_alpha)
            } else if p.look.style == RingStyle::Mono {
                LABEL_SECONDARY.alpha(0.46 * content_alpha)
            } else {
                LABEL_SECONDARY.alpha(0.72 * content_alpha)
            };
            let label_size = if p.look.style == RingStyle::Solar {
                if is_hovered {
                    9.5
                } else {
                    8.8
                }
            } else if is_hovered {
                10.5
            } else {
                9.5
            };

            let badge = col()
                .key(format!("slice-badge-{}", slice.id))
                .absolute(ax - 32.0, ay - 20.0)
                .size(64.0, 40.0)
                .center()
                .gap(2.0)
                .child(canvas(slice_icon_shape(&slice.icon, icon_color)).size(16.0, 16.0))
                .child(
                    text(slice.label.as_str())
                        .font(TextStyle::new(
                            label_size,
                            if is_hovered { 600.0 } else { 500.0 },
                        ))
                        .color(label_color),
                );
            root = root.child(badge);
        }

        // 6. Center hub readout.
        let mono_count_sub = if n == 1 {
            "1 action".to_owned()
        } else {
            format!("{n} actions")
        };
        let (hub_title, hub_sub) = if matches!(p.phase, OverlayPhase::DropTargetActive) {
            ("Drop Files".to_owned(), p.category.name().to_owned())
        } else if let Some(idx) = p.hovered.filter(|&i| i < n) {
            let sub = if let Some(busy) = p.busy_label {
                format!("{busy}…")
            } else if p.look.style == RingStyle::Mono {
                mono_count_sub
            } else {
                format!("{} · {}", p.category.name(), p.look.style.name())
            };
            (p.slices[idx].label.clone(), sub)
        } else if let Some(busy) = p.busy_label {
            (busy.to_owned(), "Running…".to_owned())
        } else if matches!(p.phase, OverlayPhase::Executing(_)) {
            ("Working".to_owned(), "Running…".to_owned())
        } else if p.toast.is_some() {
            (
                "Done".to_owned(),
                format!("{} · {}", p.look.style.name(), p.look.material.name()),
            )
        } else if p.look.style == RingStyle::Mono {
            ("Action".to_owned(), mono_count_sub)
        } else {
            (
                p.category.name().to_owned(),
                format!("{} · {}", p.look.style.name(), p.look.material.name()),
            )
        };

        let hub_base_r = if p.look.style == RingStyle::Solar {
            solar_hub_radius(geo)
        } else {
            geo.inner_radius
        };
        let hub_w = (hub_base_r * 1.72).max(20.0);
        let hub_h = (hub_base_r * 1.72).max(20.0);
        let hub_sub_color = if p.look.style == RingStyle::Mono {
            LABEL_SECONDARY.alpha(0.60 * content_alpha)
        } else {
            accent.alpha(0.92 * content_alpha)
        };
        let hub_content = col()
            .key("center-hub")
            .absolute(center[0] - hub_w * 0.5, center[1] - hub_h * 0.5)
            .size(hub_w, hub_h)
            .center()
            .gap(3.0)
            .child(
                text(hub_title)
                    .key("hub-title")
                    .font(TextStyle::new(13.0, 600.0))
                    .color(LABEL_PRIMARY.alpha(content_alpha)),
            )
            .child(
                text(hub_sub)
                    .key("hub-subtitle")
                    .font(TextStyle::new(9.5, 500.0))
                    .color(hub_sub_color),
            );
        root = root.child(hub_content);
    }

    // 7. In-overlay macOS floating pill toast positioned cleanly below the wheel.
    if let Some(toast) = &p.toast {
        let undo_id = toast.undo_id;
        let show_reveal = toast.has_output;
        let show_undo = undo_id > 0;
        let visible_buttons = usize::from(show_reveal) + usize::from(show_undo);
        let max_chars = match visible_buttons {
            2 => 24,
            1 => 32,
            _ => 40,
        };
        let display_message = truncate_toast_message(toast.message, max_chars);

        let pill_w = 356.0;
        let pill_h = 36.0;
        let mut pill = row()
            .key("toast-pill")
            .absolute((CANVAS_SIZE - pill_w) * 0.5, total_h - pill_h - 8.0)
            .size(pill_w, pill_h)
            .px(12.0)
            .gap(8.0)
            .center_y()
            .radius(RADIUS_PILL)
            .fill(sheet_bg(p.look.material))
            .border(1.0, SPECULAR_RIM)
            .child(
                el().key("toast-dot")
                    .size(7.0, 7.0)
                    .radius(RADIUS_PILL)
                    .fill(accent),
            )
            .child(
                col().grow(1.0).clip_x().child(
                    text(display_message)
                        .key("toast-message")
                        .font(TextStyle::new(11.5, 500.0))
                        .color(LABEL_PRIMARY),
                ),
            );

        if show_reveal {
            pill = pill.child(
                row()
                    .key("toast-reveal-btn")
                    .role("button")
                    .label("Reveal")
                    .h(22.0)
                    .px(9.0)
                    .center()
                    .radius(RADIUS_PILL)
                    .fill(CONTROL_BG)
                    .border(1.0, HAIRLINE)
                    .on_press(move |s: &mut S, tx: &mut Tx| {
                        on_toast(s, ToastAction::Reveal(undo_id), tx)
                    })
                    .child(text("Reveal").font(badge()).color(LABEL_PRIMARY)),
            );
        }

        if show_undo {
            pill = pill.child(
                row()
                    .key("toast-undo-btn")
                    .role("button")
                    .label("Undo")
                    .h(22.0)
                    .px(10.0)
                    .center()
                    .radius(RADIUS_PILL)
                    .fill(accent)
                    .on_press(move |s: &mut S, tx: &mut Tx| {
                        on_toast(s, ToastAction::Undo(undo_id), tx)
                    })
                    .child(text("Undo").font(badge()).color(on_accent_label(accent))),
            );
        }

        root = root.child(pill);
    }

    root
}

/// Convenience entry point matching the Phase 1 spec (`render_ring_style`).
pub fn render_ring_style<S: 'static>(
    params: &RadialRenderParams<'_>,
    on_toast: impl Fn(&mut S, ToastAction, &mut Tx) + Copy + 'static,
) -> El {
    build_radial_wheel_el(params, on_toast)
}

/// Trait implemented by app state so [`RadialCompositor`] can sample GPU FX parameters.
pub trait RadialFxState {
    fn radial_fx_snapshot(
        &self,
        now: f64,
    ) -> (
        RadialGeometry,
        [f32; 2],
        LookConfig,
        f32,
        f32,
        Option<f32>,
        bool,
    );
}

/// GPU compositor wiring `rune-fx` glow/aura layers into `El::effect` slots
/// while preserving transparent canvas output for both live overlays and headless `--snap`/`--strip`.
#[derive(Default)]
pub struct RadialCompositor {
    fx: Option<(
        rune::compose::DeviceKey,
        rune::wgpu::TextureFormat,
        FxRenderer,
    )>,
    animating: bool,
}

impl<S: RadialFxState + 'static> rune::compose::Compositor<S> for RadialCompositor {
    fn animating(&self) -> bool {
        self.animating
    }

    fn release_gpu(&mut self) {
        self.fx = None;
    }

    fn render(&mut self, f: &mut rune::compose::Frame<'_, S>) {
        let device_key = f.device_key();
        let format = f.format;
        let (w, h) = f.size;
        let scale = f.rt.env().scale;
        let now = f.rt.t;
        let t = now as f32;

        let (geometry, center, look, bloom, bulge, bulge_angle, still_animating) =
            f.rt.state.radial_fx_snapshot(now);
        let (underlay, highlight) =
            build_fx_layers(geometry, center, look, bloom, bulge, bulge_angle, t);
        let underlay_len = underlay.len();
        let mut all_layers = Vec::with_capacity(underlay.len() + highlight.len());
        all_layers.extend(underlay);
        all_layers.extend(highlight);

        let fx_ok = f
            .adapter()
            .is_none_or(|adapter| FxRenderer::supported(adapter, f.device).is_ok());

        let mut prepared_fx = false;
        if fx_ok && !all_layers.is_empty() {
            let needs_rebuild = self
                .fx
                .as_ref()
                .is_none_or(|(dk, fmt, _)| *dk != device_key || *fmt != format);
            if needs_rebuild {
                let mut renderer = FxRenderer::new(f.device, format, FxOptions { dither: true });
                renderer.set_srgb_blend(f.srgb_blend());
                self.fx = Some((device_key, format, renderer));
            }
            if let Some((_, _, fx)) = self.fx.as_mut() {
                fx.set_srgb_blend(f.srgb_blend());
                fx.prepare_with_encoder(
                    f.device,
                    f.queue,
                    f.encoder,
                    &FxFrame {
                        viewport: [w, h],
                        scale,
                        layers: &all_layers,
                        backdrop: None,
                        sources: &[],
                    },
                    &[],
                );
                prepared_fx = true;
            }
        }

        self.animating = still_animating;

        f.prepare_ui();
        let clear = [0.0, 0.0, 0.0, 0.0];
        let fx_ref = self.fx.as_ref().map(|(_, _, r)| r);
        f.ui.draw_with(f.encoder, f.target, clear, &mut |pass, site| {
            if !prepared_fx {
                return;
            }
            let Some(fx) = fx_ref else { return };
            match site.mark {
                FX_MARK_UNDERLAY => {
                    for i in 0..underlay_len {
                        fx.draw_layer(pass, i);
                    }
                }
                FX_MARK_HIGHLIGHT => {
                    for i in underlay_len..all_layers.len() {
                        fx.draw_layer(pass, i);
                    }
                }
                _ => {}
            }
        });
    }
}
