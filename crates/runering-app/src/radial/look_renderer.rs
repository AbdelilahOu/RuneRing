use std::f32::consts::FRAC_PI_2;

use rune::shape::{FillRule, Gradient as ShapeGradient, LineCap, Path, Shape};
use rune::{BackdropBlur, Color, El, TextStyle, Tx, canvas, col, effect, el, row, text};
use rune_fx::{Fx, FxFrame, FxLayer, FxOptions, FxRenderer, GlowParams, GlowStyle, Rgb, Shape as FxShape};
use rune_light::{Glass, GlassSettings};
use runering_core::{
    AccentColor, LIQUID_BULGE_PX, LookConfig, OverlayPhase, RadialGeometry, RingCategory,
    RingMaterial, RingStyle, SliceAction,
};

/// Default logical square canvas size for the radial overlay.
pub const CANVAS_SIZE: f32 = 360.0;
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
}

pub fn accent_to_color(accent: AccentColor) -> Color {
    let [r, g, b, a] = accent.to_rgba_f32();
    Color { r, g, b, a }
}

pub fn accent_to_fx_rgb(accent: AccentColor) -> Rgb {
    let [r, g, b, _] = accent.to_rgba_f32();
    Rgb([r, g, b])
}

/// Returns a matching `rune-light` thick-glass slab & settings preset for in-window
/// Look previews (e.g., Settings). Live transparent overlays use `El::backdrop_blur` +
/// `rune-fx` glow because `rune-light::GlassRenderer` refracts an in-window lit texture.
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
        "move" => s
            .stroke([[3.0, 8.0], [13.0, 8.0]], w, color)
            .stroke([[9.0, 4.0], [13.0, 8.0], [9.0, 12.0]], w, color),
        "copy" => s
            .stroke_with(
                [[5.5, 5.5], [13.0, 5.5], [13.0, 13.0], [5.5, 13.0]],
                true,
                1.4,
                LineCap::Round,
                color,
            )
            .stroke([[3.0, 10.5], [3.0, 3.0], [10.5, 3.0]], 1.4, color.alpha(0.7)),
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
                [[8.0, 3.0], [12.5, 5.5], [12.5, 10.5], [8.0, 13.0], [3.5, 10.5], [3.5, 5.5]],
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
            .stroke([[3.5, 11.5], [6.8, 7.8], [9.2, 10.2], [11.2, 8.2], [13.0, 11.5]], 1.4, color)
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
            .stroke([[6.5, 5.8], [10.5, 8.0], [6.5, 10.2], [6.5, 5.8]], 1.4, color),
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
        "folder" => s
            .stroke_with(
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

/// Builds the GPU vector `Shape` for the ring body, dividers, active wedge, and rim highlights.
pub fn build_ring_shape(p: &RadialRenderParams<'_>) -> Shape {
    let geo = p.geometry.scaled(p.bloom);
    let center = p.center;
    let alpha = p.bloom.clamp(0.0, 1.0);
    let accent = accent_to_color(p.look.accent);
    let tokens = p.look.material_tokens();
    let mat_alpha = tokens.surface_alpha * alpha;
    let rim_alpha = tokens.rim_alpha * alpha;
    let n = p.slices.len();
    let drop_active = matches!(p.phase, OverlayPhase::DropTargetActive);

    let mut shape = Shape::new();

    match p.look.style {
        RingStyle::Ring => {
            let shadow_outer = geo.circle_polygon(center, geo.outer_radius + 4.0, 72);
            let shadow_inner = geo.circle_polygon(center, (geo.inner_radius - 2.0).max(4.0), 48);
            let shadow_path = push_closed_contour(
                push_closed_contour(Path::new(), &shadow_outer),
                &shadow_inner,
            );
            shape = shape.fill_path_with(
                &shadow_path,
                FillRule::EvenOdd,
                Color::BLACK.alpha(0.32 * alpha),
            );

            let gap_rad = 0.016_f32;
            let base_fill = Color::srgb(0x141720).alpha(mat_alpha);
            for i in 0..n {
                let Some((a0, a1)) = RadialGeometry::sector_angles(i, n) else {
                    continue;
                };
                let is_hovered = p.hovered == Some(i);
                let pad_out = if is_hovered { 3.5 * p.bloom } else { 0.0 };
                let wedge = geo.sector_wedge_polygon(
                    center,
                    a0 + gap_rad,
                    a1 - gap_rad,
                    geo.inner_radius + 2.0,
                    geo.outer_radius + pad_out,
                    14,
                );
                let fill = if is_hovered {
                    Color {
                        r: base_fill.r * 0.45 + accent.r * 0.34,
                        g: base_fill.g * 0.45 + accent.g * 0.34,
                        b: base_fill.b * 0.45 + accent.b * 0.34,
                        a: (mat_alpha + 0.14).min(0.96),
                    }
                } else {
                    base_fill
                };
                shape = shape.fill(wedge, fill);

                if is_hovered {
                    let arc = geo.arc_polyline(
                        center,
                        a0 + gap_rad * 1.5,
                        a1 - gap_rad * 1.5,
                        geo.outer_radius + pad_out - 1.5,
                        18,
                    );
                    shape = shape.stroke_with(
                        arc,
                        false,
                        3.2,
                        LineCap::Round,
                        accent.alpha(0.96 * alpha),
                    );

                    let inner_arc = geo.arc_polyline(
                        center,
                        a0 + gap_rad * 2.0,
                        a1 - gap_rad * 2.0,
                        geo.inner_radius + 3.0,
                        12,
                    );
                    shape = shape.stroke_with(
                        inner_arc,
                        false,
                        1.8,
                        LineCap::Round,
                        accent.alpha(0.70 * alpha),
                    );
                }
            }

            let rim = geo.circle_polygon(center, geo.outer_radius, 72);
            let rim_color = if drop_active {
                accent.alpha(0.90 * alpha)
            } else {
                Color::WHITE.alpha(rim_alpha)
            };
            shape = shape.stroke_with(
                rim,
                true,
                if drop_active { 2.4 } else { 1.1 },
                LineCap::Round,
                rim_color,
            );

            let hub = geo.circle_polygon(center, geo.inner_radius - 1.0, 56);
            shape = shape.fill(hub.clone(), Color::srgb(0x0B0D12).alpha(0.92 * alpha));
            shape = shape.stroke_with(
                hub,
                true,
                1.2,
                LineCap::Round,
                Color::WHITE.alpha((rim_alpha + 0.04).min(0.45)),
            );
        }

        RingStyle::Solar => {
            let orbit_r = solar_orbit_radius(geo);
            let hub_r = solar_hub_radius(geo);
            let base_orb_r = solar_orb_radius(geo, n);

            // Subtle orbital guide circle connecting the orbiting orbs.
            let orbit_guide = geo.circle_polygon(center, orbit_r, 80);
            shape = shape.stroke_with(
                orbit_guide,
                true,
                1.0,
                LineCap::Round,
                if drop_active {
                    accent.alpha(0.65 * alpha)
                } else {
                    Color::WHITE.alpha(0.08 * alpha)
                },
            );

            // Orbiting circular orbs positioned at mid-radius.
            let base_fill = Color::srgb(0x141720).alpha(mat_alpha);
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

                // Soft shadow behind each orb.
                let shadow = geo.circle_polygon(orb_center, orb_r + 2.5, 44);
                shape = shape.fill(shadow, Color::BLACK.alpha(0.32 * alpha));

                let orb_poly = geo.circle_polygon(orb_center, orb_r, 48);
                let fill = if is_hovered {
                    Color {
                        r: base_fill.r * 0.42 + accent.r * 0.36,
                        g: base_fill.g * 0.42 + accent.g * 0.36,
                        b: base_fill.b * 0.42 + accent.b * 0.36,
                        a: (mat_alpha + 0.14).min(0.96),
                    }
                } else {
                    base_fill
                };
                shape = shape.fill(orb_poly.clone(), fill);

                if is_hovered {
                    // Inner accent sheen + crisp accent border + detached outer accent ring.
                    let sheen_grad = ShapeGradient::radial(
                        orb_center,
                        orb_r.max(4.0),
                        [
                            (0.0, accent.alpha(0.28 * alpha)),
                            (1.0, Color::TRANSPARENT),
                        ],
                    );
                    let orb_path = push_closed_contour(Path::new(), &orb_poly);
                    shape = shape.fill_path_gradient_with(
                        &orb_path,
                        FillRule::EvenOdd,
                        sheen_grad,
                    );
                    shape = shape.stroke_with(
                        orb_poly,
                        true,
                        2.1,
                        LineCap::Round,
                        accent.alpha(0.96 * alpha),
                    );
                    let outer_halo = geo.circle_polygon(orb_center, orb_r + 4.2, 52);
                    shape = shape.stroke_with(
                        outer_halo,
                        true,
                        1.5,
                        LineCap::Round,
                        accent.alpha(0.58 * alpha),
                    );
                } else {
                    shape = shape.stroke_with(
                        orb_poly,
                        true,
                        1.1,
                        LineCap::Round,
                        Color::WHITE.alpha((rim_alpha + 0.02).min(0.38)),
                    );
                }
            }

            // Detached dark center hub.
            let hub_shadow = geo.circle_polygon(center, hub_r + 3.5, 56);
            shape = shape.fill(hub_shadow, Color::BLACK.alpha(0.36 * alpha));
            let hub = geo.circle_polygon(center, hub_r, 56);
            shape = shape.fill(hub.clone(), Color::srgb(0x0B0D12).alpha(0.94 * alpha));
            shape = shape.stroke_with(
                hub,
                true,
                if drop_active { 2.2 } else { 1.3 },
                LineCap::Round,
                if drop_active || p.hovered.is_some() {
                    accent.alpha(0.60 * alpha)
                } else {
                    Color::WHITE.alpha((rim_alpha + 0.06).min(0.42))
                },
            );
        }

        RingStyle::Glass => {
            let outer = geo.circle_polygon(center, geo.outer_radius, 80);
            let inner = geo.circle_polygon(center, geo.inner_radius, 56);
            let body = push_closed_contour(push_closed_contour(Path::new(), &outer), &inner);
            shape = shape.fill_path_with(
                &body,
                FillRule::EvenOdd,
                Color::srgb(0x11151E).alpha((mat_alpha * 0.88).min(0.88)),
            );

            for i in 0..n {
                let Some((a0, _)) = RadialGeometry::sector_angles(i, n) else {
                    continue;
                };
                let (s, c) = a0.sin_cos();
                let p0 = [
                    center[0] + (geo.inner_radius + 4.0) * c,
                    center[1] + (geo.inner_radius + 4.0) * s,
                ];
                let p1 = [
                    center[0] + (geo.outer_radius - 2.0) * c,
                    center[1] + (geo.outer_radius - 2.0) * s,
                ];
                shape = shape.segment(p0, p1, 1.0, LineCap::Butt, Color::WHITE.alpha(0.11 * alpha));
            }

            if let Some(idx) = p.hovered {
                if let Some((a0, a1)) = RadialGeometry::sector_angles(idx, n) {
                    let wedge = geo.sector_wedge_polygon(
                        center,
                        a0 + 0.012,
                        a1 - 0.012,
                        geo.inner_radius + 3.0,
                        geo.outer_radius - 2.0,
                        18,
                    );
                    shape = shape.fill(wedge, accent.alpha(0.32 * alpha));

                    let sheen = geo.sector_wedge_polygon(
                        center,
                        a0 + 0.025,
                        a1 - 0.025,
                        geo.inner_radius + (geo.outer_radius - geo.inner_radius) * 0.56,
                        geo.outer_radius - 3.5,
                        16,
                    );
                    shape = shape.fill(sheen, Color::WHITE.alpha(0.14 * alpha));

                    let hi_arc = geo.arc_polyline(
                        center,
                        a0 + 0.015,
                        a1 - 0.015,
                        geo.outer_radius - 1.5,
                        18,
                    );
                    shape = shape.stroke_with(
                        hi_arc,
                        false,
                        2.8,
                        LineCap::Round,
                        accent.alpha(0.95 * alpha),
                    );
                }
            }

            let top_spec = geo.arc_polyline(
                center,
                -FRAC_PI_2 - 1.15,
                -FRAC_PI_2 + 0.85,
                geo.outer_radius - 0.8,
                28,
            );
            shape = shape.stroke_with(
                top_spec,
                false,
                1.8,
                LineCap::Round,
                Color::WHITE.alpha((rim_alpha + 0.32).min(0.70)),
            );
            shape = shape.stroke_with(
                outer,
                true,
                if drop_active { 2.4 } else { 1.15 },
                LineCap::Round,
                if drop_active {
                    accent.alpha(0.92 * alpha)
                } else {
                    Color::WHITE.alpha((rim_alpha + 0.06).min(0.42))
                },
            );

            let hub_fill = geo.circle_polygon(center, geo.inner_radius - 2.0, 56);
            shape = shape.fill(hub_fill, Color::srgb(0x161B26).alpha(0.84 * alpha));
            let frosted_ring_outer = geo.circle_polygon(center, geo.inner_radius + 1.5, 64);
            let frosted_ring_inner = geo.circle_polygon(center, geo.inner_radius - 1.5, 64);
            shape = shape.stroke_with(
                frosted_ring_outer,
                true,
                3.2,
                LineCap::Round,
                Color::WHITE.alpha(0.34 * alpha),
            );
            shape = shape.stroke_with(
                frosted_ring_inner,
                true,
                1.8,
                LineCap::Round,
                Color::WHITE.alpha(0.86 * alpha),
            );
        }

        RingStyle::Liquid => {
            let outer_liquid =
                geo.liquid_outer_polygon(center, p.bulge_angle, p.bulge, n, 128);
            let inner_circle = geo.circle_polygon(center, geo.inner_radius, 64);

            let halo_geo = RadialGeometry {
                outer_radius: geo.outer_radius + 3.0,
                ..geo
            };
            let halo_outer =
                halo_geo.liquid_outer_polygon(center, p.bulge_angle, p.bulge, n, 96);
            let halo_path = push_closed_contour(
                push_closed_contour(Path::new(), &halo_outer),
                &inner_circle,
            );
            shape = shape.fill_path_with(
                &halo_path,
                FillRule::EvenOdd,
                Color::BLACK.alpha(0.34 * alpha),
            );

            let liquid_path = push_closed_contour(
                push_closed_contour(Path::new(), &outer_liquid),
                &inner_circle,
            );
            shape = shape.fill_path_with(
                &liquid_path,
                FillRule::EvenOdd,
                Color::srgb(0x0E1017).alpha((mat_alpha + 0.08).min(0.95)),
            );

            if let Some(bulge_a) = p.bulge_angle {
                let b_strength = p.bulge.clamp(0.0, 1.35);
                let pool_r = geo.inner_radius
                    + (geo.outer_radius - geo.inner_radius) * 0.68
                    + LIQUID_BULGE_PX * b_strength * p.bloom * 0.45;
                let (sin, cos) = bulge_a.sin_cos();
                let pool_center = [center[0] + pool_r * cos, center[1] + pool_r * sin];
                let grad = ShapeGradient::radial(
                    pool_center,
                    (92.0 * p.bloom).max(8.0),
                    [
                        (0.0, accent.alpha(0.44 * b_strength.min(1.0) * alpha)),
                        (0.48, accent.alpha(0.18 * b_strength.min(1.0) * alpha)),
                        (1.0, Color::TRANSPARENT),
                    ],
                );
                shape = shape.fill_path_gradient_with(&liquid_path, FillRule::EvenOdd, grad);

                let crest: Vec<[f32; 2]> = (-12..=12)
                    .map(|k| {
                        let t = k as f32 / 12.0;
                        let a = bulge_a + t * 0.46;
                        let local_bulge = (-t * t * 2.2).exp();
                        let r = geo.outer_radius
                            + (LIQUID_BULGE_PX * b_strength * p.bloom * local_bulge)
                            - 1.4;
                        let (s, c) = a.sin_cos();
                        [center[0] + r * c, center[1] + r * s]
                    })
                    .collect();
                shape = shape.stroke_with(
                    crest,
                    false,
                    3.0,
                    LineCap::Round,
                    accent.alpha(0.92 * alpha),
                );
            }

            shape = shape.stroke_with(
                outer_liquid,
                true,
                if drop_active { 2.4 } else { 1.25 },
                LineCap::Round,
                if drop_active {
                    accent.alpha(0.92 * alpha)
                } else {
                    Color::WHITE.alpha(rim_alpha)
                },
            );

            let hub = geo.circle_polygon(center, geo.inner_radius - 1.5, 56);
            shape = shape.fill(hub.clone(), Color::srgb(0x090B10).alpha(0.92 * alpha));
            shape = shape.stroke_with(
                hub,
                true,
                1.35,
                LineCap::Round,
                accent.alpha(0.45 * alpha),
            );
        }

        RingStyle::Mono => {
            // Minimal flat dark circular ring with NO wedge dividers.
            let shadow_outer = geo.circle_polygon(center, geo.outer_radius + 3.0, 72);
            let shadow_inner = geo.circle_polygon(center, (geo.inner_radius - 1.5).max(4.0), 48);
            let shadow_path = push_closed_contour(
                push_closed_contour(Path::new(), &shadow_outer),
                &shadow_inner,
            );
            shape = shape.fill_path_with(
                &shadow_path,
                FillRule::EvenOdd,
                Color::BLACK.alpha(0.28 * alpha),
            );

            let outer = geo.circle_polygon(center, geo.outer_radius, 80);
            let inner = geo.circle_polygon(center, geo.inner_radius, 56);
            let body = push_closed_contour(push_closed_contour(Path::new(), &outer), &inner);
            shape = shape.fill_path_with(
                &body,
                FillRule::EvenOdd,
                Color::srgb(0x101218).alpha((mat_alpha + 0.05).min(0.94)),
            );

            // Clean minimal outer rim.
            shape = shape.stroke_with(
                outer,
                true,
                if drop_active { 2.2 } else { 1.0 },
                LineCap::Round,
                if drop_active {
                    accent.alpha(0.92 * alpha)
                } else {
                    Color::WHITE.alpha((rim_alpha * 0.85).max(0.14))
                },
            );

            // Thin crisp radial tick indicator on the outer rim tracking the hovered sector angle.
            let tick_angle = p
                .hovered
                .and_then(|idx| RadialGeometry::sector_mid_angle(idx, n))
                .or(p.bulge_angle);
            if let Some(angle) = tick_angle {
                let (sin, cos) = angle.sin_cos();
                let r0 = geo.outer_radius - 11.0 * p.bloom;
                let r1 = geo.outer_radius + 2.0 * p.bloom;
                let p0 = [center[0] + r0 * cos, center[1] + r0 * sin];
                let p1 = [center[0] + r1 * cos, center[1] + r1 * sin];
                shape = shape.segment(p0, p1, 2.4, LineCap::Round, accent.alpha(0.96 * alpha));

                // Subtle short rim arc framing the tick.
                let rim_arc = geo.arc_polyline(
                    center,
                    angle - 0.14,
                    angle + 0.14,
                    geo.outer_radius,
                    12,
                );
                shape = shape.stroke_with(
                    rim_arc,
                    false,
                    1.8,
                    LineCap::Round,
                    accent.alpha(0.72 * alpha),
                );
            }

            // Minimal flat dark center hub.
            let hub = geo.circle_polygon(center, geo.inner_radius - 1.0, 56);
            shape = shape.fill(hub.clone(), Color::srgb(0x090B0F).alpha(0.95 * alpha));
            shape = shape.stroke_with(
                hub,
                true,
                1.0,
                LineCap::Round,
                Color::WHITE.alpha(0.14 * alpha),
            );
        }
    }

    shape
}

/// Builds the `rune-fx` GPU effect layers (glow / aura / liquid halo) for the compositor.
#[allow(clippy::too_many_arguments)]
pub fn build_fx_layers(
    geo: RadialGeometry,
    center: [f32; 2],
    look: LookConfig,
    bloom: f32,
    bulge: f32,
    bulge_angle: Option<f32>,
    time: f32,
) -> (Vec<FxLayer>, Vec<FxLayer>) {
    let sgeo = geo.scaled(bloom);
    let alpha = bloom.clamp(0.0, 1.0);
    let accent_rgb = accent_to_fx_rgb(look.accent);
    let white_rgb = rune_fx::rgb(0xFFFFFF);
    let ice_rgb = rune_fx::rgb(0x93C5FD);

    let mut underlay = Vec::new();
    let mut highlight = Vec::new();

    match look.style {
        RingStyle::Ring => {
            let mut ring_glow = GlowParams::default();
            ring_glow.style = GlowStyle::Soft;
            ring_glow.color = accent_rgb;
            ring_glow.radius = 22.0 * bloom;
            ring_glow.intensity = 0.42 * alpha;
            ring_glow.occlusion = 0.0;
            let mut l = Fx::glow(ring_glow)
                .on(FxShape::circle(center[0], center[1], sgeo.outer_radius - 2.0));
            l.time = time;
            l.opacity = alpha;
            underlay.push(l);
        }
        RingStyle::Solar => {
            let hub_r = solar_hub_radius(sgeo);
            let mut hub_glow = GlowParams::default();
            hub_glow.style = GlowStyle::Soft;
            hub_glow.color = accent_rgb;
            hub_glow.radius = 18.0 * bloom;
            hub_glow.intensity = 0.34 * alpha;
            hub_glow.occlusion = 0.0;
            let mut hl = Fx::glow(hub_glow).on(FxShape::circle(center[0], center[1], hub_r));
            hl.time = time;
            hl.opacity = alpha;
            underlay.push(hl);

            if let Some(angle) = bulge_angle {
                let orbit_r = solar_orbit_radius(sgeo);
                let (sin, cos) = angle.sin_cos();
                let ox = center[0] + orbit_r * cos;
                let oy = center[1] + orbit_r * sin;

                let mut orb_glow = GlowParams::default();
                orb_glow.style = GlowStyle::Soft;
                orb_glow.color = accent_rgb;
                orb_glow.radius = 26.0 * bloom;
                orb_glow.intensity = (0.68 * bulge.clamp(0.25, 1.2)) * alpha;
                orb_glow.occlusion = 0.0;
                let mut ol = Fx::glow(orb_glow).on(FxShape::circle(ox, oy, 20.0 * bloom));
                ol.time = time;
                ol.opacity = alpha;
                underlay.push(ol);
            }
        }
        RingStyle::Glass => {
            let mut aura = GlowParams::default();
            aura.style = GlowStyle::Aura;
            aura.color = accent_rgb;
            aura.core = white_rgb;
            aura.third = ice_rgb;
            aura.radius = 16.0 * bloom;
            aura.intensity = 0.52 * alpha;
            aura.rim_width = 1.1;
            aura.occlusion = 0.0;
            let mut l =
                Fx::glow(aura).on(FxShape::circle(center[0], center[1], sgeo.outer_radius));
            l.time = time;
            l.opacity = alpha;
            underlay.push(l);

            let mut hub_glow = GlowParams::default();
            hub_glow.style = GlowStyle::Neon;
            hub_glow.color = white_rgb;
            hub_glow.core = white_rgb;
            hub_glow.radius = 10.0 * bloom;
            hub_glow.intensity = 0.42 * alpha;
            hub_glow.hot = 0.75;
            hub_glow.occlusion = 0.0;
            let mut hl =
                Fx::glow(hub_glow).on(FxShape::circle(center[0], center[1], sgeo.inner_radius));
            hl.time = time;
            hl.opacity = alpha;
            highlight.push(hl);
        }
        RingStyle::Liquid => {
            let mut base_glow = GlowParams::default();
            base_glow.style = GlowStyle::Aura;
            base_glow.color = accent_rgb;
            base_glow.core = white_rgb;
            base_glow.third = accent_rgb;
            base_glow.radius = 22.0 * bloom;
            base_glow.intensity = 0.58 * alpha;
            base_glow.rim_width = 1.2;
            base_glow.occlusion = 0.0;
            let mut l = Fx::glow(base_glow)
                .on(FxShape::circle(center[0], center[1], sgeo.outer_radius + 2.0));
            l.time = time;
            l.opacity = alpha;
            underlay.push(l);

            if let Some(angle) = bulge_angle {
                let r = sgeo.outer_radius + LIQUID_BULGE_PX * bulge * bloom * 0.4;
                let (sin, cos) = angle.sin_cos();
                let bx = center[0] + r * cos;
                let by = center[1] + r * sin;

                let mut drop_glow = GlowParams::default();
                drop_glow.style = GlowStyle::Soft;
                drop_glow.color = accent_rgb;
                drop_glow.radius = 30.0 * bloom;
                drop_glow.intensity = (0.72 * bulge.clamp(0.25, 1.2)) * alpha;
                drop_glow.occlusion = 0.0;
                let mut dl = Fx::glow(drop_glow).on(FxShape::circle(bx, by, 14.0 * bloom));
                dl.time = time;
                dl.opacity = alpha;
                underlay.push(dl);
            }
        }
        RingStyle::Mono => {
            if let Some(angle) = bulge_angle {
                let (sin, cos) = angle.sin_cos();
                let tx = center[0] + sgeo.outer_radius * cos;
                let ty = center[1] + sgeo.outer_radius * sin;

                let mut tick_glow = GlowParams::default();
                tick_glow.style = GlowStyle::Soft;
                tick_glow.color = accent_rgb;
                tick_glow.radius = 14.0 * bloom;
                tick_glow.intensity = 0.36 * alpha;
                tick_glow.occlusion = 0.0;
                let mut tl = Fx::glow(tick_glow).on(FxShape::circle(tx, ty, 5.0 * bloom));
                tl.time = time;
                tl.opacity = alpha;
                underlay.push(tl);
            }
        }
    }

    (underlay, highlight)
}

/// Builds the complete Rune `El` tree for the radial wheel (effects + vector ring + slice badges + center hub).
pub fn build_radial_wheel_el<S: 'static>(
    p: &RadialRenderParams<'_>,
    on_toast: impl Fn(&mut S, ToastAction, &mut Tx) + Copy + 'static,
) -> El {
    let geo = p.geometry.scaled(p.bloom);
    let center = p.center;
    let accent = accent_to_color(p.look.accent);
    let tokens = p.look.material_tokens();
    let n = p.slices.len();

    let mut root = el()
        .key("radial-wheel-canvas")
        .size(CANVAS_SIZE, CANVAS_SIZE);

    // 1. GPU `rune-fx` underlay glow/aura slot.
    root = root.child(
        effect(FX_MARK_UNDERLAY)
            .key("fx-underlay")
            .absolute(0.0, 0.0)
            .size(CANVAS_SIZE, CANVAS_SIZE)
            .effect_bleed(28.0),
    );

    // 2. Backdrop blur layer governed by MaterialTokens (`Clear` / `Frosted` / `Solid`).
    // For `Solar`, keep the gaps between orbiting orbs transparent by blurring only the detached hub.
    let effective_blur = if p.look.style == RingStyle::Glass && tokens.blur_radius < 8.0 {
        8.0
    } else {
        tokens.blur_radius
    };
    if effective_blur > 0.5 {
        let backdrop_r = if p.look.style == RingStyle::Solar {
            solar_hub_radius(geo)
        } else {
            geo.outer_radius
        };
        let d = backdrop_r * 2.0;
        root = root.child(
            el()
                .key("material-backdrop")
                .absolute(center[0] - backdrop_r, center[1] - backdrop_r)
                .size(d, d)
                .radius(backdrop_r)
                .fill(Color::srgb(0x0E121A).alpha(tokens.backdrop_alpha * p.bloom.clamp(0.0, 1.0)))
                .backdrop_blur(BackdropBlur::new(effective_blur)),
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

    // 4. GPU `rune-fx` highlight slot.
    root = root.child(
        effect(FX_MARK_HIGHLIGHT)
            .key("fx-highlight")
            .absolute(0.0, 0.0)
            .size(CANVAS_SIZE, CANVAS_SIZE)
            .effect_bleed(28.0),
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
                accent.alpha(content_alpha)
            } else if p.look.style == RingStyle::Mono {
                Color::WHITE.alpha(0.62 * content_alpha)
            } else {
                Color::WHITE.alpha(0.84 * content_alpha)
            };
            let label_color = if is_hovered {
                Color::WHITE.alpha(content_alpha)
            } else if p.look.style == RingStyle::Mono {
                Color::WHITE.alpha(0.48 * content_alpha)
            } else {
                Color::WHITE.alpha(0.68 * content_alpha)
            };
            let label_size = if p.look.style == RingStyle::Solar {
                if is_hovered { 9.5 } else { 8.6 }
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
                            if is_hovered { 650.0 } else { 500.0 },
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
        let (hub_title, hub_sub) = match p.phase {
            OverlayPhase::DropTargetActive => ("Drop Files".to_owned(), p.category.name().to_owned()),
            OverlayPhase::Executing(id) => (format!("Job #{id}"), "Running".to_owned()),
            OverlayPhase::ToastFeedback(_) => (
                "Done".to_owned(),
                format!("{} · {}", p.look.style.name(), p.look.material.name()),
            ),
            _ => {
                if let Some(idx) = p.hovered.filter(|&i| i < n) {
                    let sub = if p.look.style == RingStyle::Mono {
                        mono_count_sub
                    } else {
                        format!("{} · {}", p.category.name(), p.look.style.name())
                    };
                    (p.slices[idx].label.clone(), sub)
                } else {
                    let sub = if p.look.style == RingStyle::Mono {
                        mono_count_sub
                    } else {
                        format!("{} · {}", p.look.style.name(), p.look.material.name())
                    };
                    (p.category.name().to_owned(), sub)
                }
            }
        };

        let hub_base_r = if p.look.style == RingStyle::Solar {
            solar_hub_radius(geo)
        } else {
            geo.inner_radius
        };
        let hub_w = (hub_base_r * 1.72).max(20.0);
        let hub_h = (hub_base_r * 1.72).max(20.0);
        let hub_content = col()
            .key("center-hub")
            .absolute(center[0] - hub_w * 0.5, center[1] - hub_h * 0.5)
            .size(hub_w, hub_h)
            .center()
            .gap(3.0)
            .child(
                text(hub_title)
                    .key("hub-title")
                    .font(TextStyle::new(12.5, 680.0))
                    .color(Color::WHITE.alpha(content_alpha)),
            )
            .child(
                text(hub_sub)
                    .key("hub-subtitle")
                    .font(TextStyle::new(9.0, 550.0))
                    .color(accent.alpha(0.92 * content_alpha)),
            );
        root = root.child(hub_content);
    }

    // 7. In-overlay toast feedback pill (Reveal + Undo actions).
    if let Some(toast) = &p.toast {
        let undo_id = toast.undo_id;
        let pill_w = 264.0;
        let pill_h = 38.0;
        let pill = row()
            .key("toast-pill")
            .absolute((CANVAS_SIZE - pill_w) * 0.5, CANVAS_SIZE - pill_h - 10.0)
            .size(pill_w, pill_h)
            .px(12.0)
            .gap(8.0)
            .center()
            .radius(19.0)
            .fill(Color::srgb(0x0D111A).alpha(0.94))
            .border(1.2, accent.alpha(0.65))
            .child(
                el().key("toast-dot")
                    .size(7.0, 7.0)
                    .radius(3.5)
                    .fill(accent),
            )
            .child(
                text(toast.message)
                    .key("toast-message")
                    .font(TextStyle::new(10.5, 580.0))
                    .color(Color::WHITE),
            )
            .child(
                row()
                    .key("toast-reveal-btn")
                    .role("button")
                    .label("Reveal")
                    .h(22.0)
                    .px(8.0)
                    .center()
                    .radius(11.0)
                    .fill(Color::WHITE.alpha(0.10))
                    .border(1.0, Color::WHITE.alpha(0.20))
                    .on_press(move |s: &mut S, tx: &mut Tx| {
                        on_toast(s, ToastAction::Reveal(undo_id), tx)
                    })
                    .child(
                        text("Reveal")
                            .font(TextStyle::new(9.5, 620.0))
                            .color(Color::WHITE),
                    ),
            )
            .child(
                row()
                    .key("toast-undo-btn")
                    .role("button")
                    .label("Undo")
                    .h(22.0)
                    .px(8.0)
                    .center()
                    .radius(11.0)
                    .fill(accent.alpha(0.24))
                    .border(1.0, accent.alpha(0.75))
                    .on_press(move |s: &mut S, tx: &mut Tx| {
                        on_toast(s, ToastAction::Undo(undo_id), tx)
                    })
                    .child(
                        text("Undo")
                            .font(TextStyle::new(9.5, 650.0))
                            .color(accent),
                    ),
            );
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
    fn radial_fx_snapshot(&self, now: f64) -> (RadialGeometry, [f32; 2], LookConfig, f32, f32, Option<f32>, bool);
}

/// GPU compositor wiring `rune-fx` glow/aura layers into `El::effect` slots
/// while preserving transparent canvas output for both live overlays and headless `--snap`/`--strip`.
pub struct RadialCompositor {
    fx: Option<(rune::compose::DeviceKey, rune::wgpu::TextureFormat, FxRenderer)>,
    animating: bool,
}

impl Default for RadialCompositor {
    fn default() -> Self {
        Self {
            fx: None,
            animating: false,
        }
    }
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
