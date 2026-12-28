use std::f32::consts::FRAC_PI_2;

use rune::shape::{FillRule, Gradient as ShapeGradient, LineCap, Path, Shape};
use rune::{
    BackdropBlur, Color, El, TextStyle, canvas, col, effect, el, text,
};
use rune_fx::{Fx, FxLayer, GlowParams, GlowStyle, Rgb, Shape as FxShape};
use rune_light::{Glass, GlassSettings};

use crate::geometry::{CANVAS_SIZE, LIQUID_BULGE_PX, RadialGeometry};

/// Effect slot mark used by `RadialCompositor` to render `rune-fx` glow/aura passes behind the wheel.
pub const FX_MARK_UNDERLAY: u32 = 101;
/// Effect slot mark for `rune-fx` specular/liquid highlight accents above the ring body.
pub const FX_MARK_HIGHLIGHT: u32 = 102;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingStyle {
    Ring,
    Glass,
    Liquid,
}

impl RingStyle {
    pub const ALL: [Self; 3] = [Self::Ring, Self::Glass, Self::Liquid];

    pub fn next(self) -> Self {
        match self {
            Self::Ring => Self::Glass,
            Self::Glass => Self::Liquid,
            Self::Liquid => Self::Ring,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Ring => "Ring",
            Self::Glass => "Glass",
            Self::Liquid => "Liquid",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingMaterial {
    Clear,
    Frosted,
    Solid,
}

impl RingMaterial {
    pub fn next(self) -> Self {
        match self {
            Self::Clear => Self::Frosted,
            Self::Frosted => Self::Solid,
            Self::Solid => Self::Clear,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Clear => "Clear",
            Self::Frosted => "Frosted",
            Self::Solid => "Solid",
        }
    }

    /// Base ring opacity multiplier for the chosen material.
    pub fn surface_alpha(self) -> f32 {
        match self {
            Self::Clear => 0.62,
            Self::Frosted => 0.80,
            Self::Solid => 0.95,
        }
    }

    /// Returns a matching `rune-light` thick-glass slab & settings preset for in-window
    /// Look previews (e.g., Phase 1 Settings). Note: live transparent desktop overlays use
    /// `El::backdrop_blur` + `rune-fx` glow because `rune-light::GlassRenderer` refracts an
    /// in-window lit texture rather than the Wayland compositor desktop behind an overlay.
    pub fn glass_slab_preset(self, geo: RadialGeometry, scale: f32) -> (Glass, GlassSettings) {
        let d = geo.outer_radius * 2.0 * scale;
        let x = (geo.center[0] - geo.outer_radius) * scale;
        let y = (geo.center[1] - geo.outer_radius) * scale;
        let mut slab = Glass::rounded(x, y, d, d, geo.outer_radius * scale)
            .thickness(28.0 * scale)
            .bevel(18.0 * scale)
            .gap(8.0 * scale);
        slab.p1[2] = match self {
            Self::Clear => 0.12,
            Self::Frosted => 0.55,
            Self::Solid => 0.90,
        };
        (slab, GlassSettings::default())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AccentColor {
    White,
    Champagne,
    Amber,
    Ice,
    Custom(Color),
}

impl AccentColor {
    pub fn next(self) -> Self {
        match self {
            Self::Amber => Self::Ice,
            Self::Ice => Self::Champagne,
            Self::Champagne => Self::White,
            Self::White | Self::Custom(_) => Self::Amber,
        }
    }

    pub fn color(self) -> Color {
        match self {
            Self::White => Color::srgb(0xF8FAFC),
            Self::Champagne => Color::srgb(0xE7D3B0),
            Self::Amber => Color::srgb(0xF59E0B),
            Self::Ice => Color::srgb(0x38BDF8),
            Self::Custom(c) => c,
        }
    }

    pub fn fx_rgb(self) -> Rgb {
        let c = self.color();
        Rgb([c.r, c.g, c.b])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliceIcon {
    Convert,
    Compress,
    Resize,
    Crop,
    Qr,
    Zip,
    CopyPath,
    Rename,
}

#[derive(Clone, Debug)]
pub struct SliceItem {
    pub id: &'static str,
    pub title: &'static str,
    pub short_label: &'static str,
    pub shortcut: u8,
    pub icon: SliceIcon,
}

pub fn sample_slices() -> Vec<SliceItem> {
    vec![
        SliceItem { id: "convert", title: "Convert", short_label: "Convert", shortcut: 1, icon: SliceIcon::Convert },
        SliceItem { id: "compress", title: "Compress", short_label: "Compress", shortcut: 2, icon: SliceIcon::Compress },
        SliceItem { id: "resize", title: "Resize", short_label: "Resize", shortcut: 3, icon: SliceIcon::Resize },
        SliceItem { id: "crop", title: "Crop", short_label: "Crop", shortcut: 4, icon: SliceIcon::Crop },
        SliceItem { id: "qr", title: "QR Code", short_label: "QR", shortcut: 5, icon: SliceIcon::Qr },
        SliceItem { id: "zip", title: "Archive", short_label: "Zip", shortcut: 6, icon: SliceIcon::Zip },
        SliceItem { id: "copy-path", title: "Copy Path", short_label: "Path", shortcut: 7, icon: SliceIcon::CopyPath },
        SliceItem { id: "rename", title: "Rename", short_label: "Rename", shortcut: 8, icon: SliceIcon::Rename },
    ]
}

/// Parameters for rendering the radial wheel in a given frame.
pub struct RadialRenderParams<'a> {
    pub geometry: RadialGeometry,
    pub style: RingStyle,
    pub material: RingMaterial,
    pub accent: AccentColor,
    pub slices: &'a [SliceItem],
    pub hovered: Option<usize>,
    pub bloom: f32,
    pub bulge: f32,
    pub bulge_angle: Option<f32>,
    pub status_line: Option<&'a str>,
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

fn scaled_geometry(geo: RadialGeometry, bloom: f32) -> RadialGeometry {
    let s = bloom.clamp(0.05, 1.25);
    RadialGeometry {
        center: geo.center,
        inner_radius: geo.inner_radius * s,
        outer_radius: geo.outer_radius * s,
        hover_margin: geo.hover_margin * s,
    }
}

/// Builds crisp 16x16 geometric vector icons for each sample slice.
pub fn slice_icon_shape(icon: SliceIcon, color: Color) -> Shape {
    let w = 1.65;
    let s = Shape::new();
    match icon {
        SliceIcon::Convert => s
            .stroke([[3.0, 6.0], [13.0, 6.0]], w, color)
            .stroke([[10.0, 3.0], [13.0, 6.0], [10.0, 9.0]], w, color)
            .stroke([[13.0, 11.0], [3.0, 11.0]], w, color)
            .stroke([[6.0, 8.0], [3.0, 11.0], [6.0, 14.0]], w, color),
        SliceIcon::Compress => s
            .stroke([[2.5, 4.5], [6.5, 8.0], [2.5, 11.5]], w, color)
            .stroke([[13.5, 4.5], [9.5, 8.0], [13.5, 11.5]], w, color)
            .stroke([[8.0, 2.5], [8.0, 13.5]], 1.3, color.alpha(0.65)),
        SliceIcon::Resize => s
            .stroke_with([[3.0, 3.0], [13.0, 3.0], [13.0, 13.0], [3.0, 13.0]], true, 1.4, LineCap::Round, color.alpha(0.75))
            .stroke([[6.5, 9.5], [11.0, 5.0]], w, color)
            .stroke([[8.0, 5.0], [11.0, 5.0], [11.0, 8.0]], w, color),
        SliceIcon::Crop => s
            .stroke([[5.0, 2.5], [5.0, 11.0], [13.5, 11.0]], w, color)
            .stroke([[2.5, 5.0], [11.0, 5.0], [11.0, 13.5]], w, color),
        SliceIcon::Qr => s
            .rounded_rect([2.5, 2.5, 4.2, 4.2], 0.8, color)
            .rounded_rect([9.3, 2.5, 4.2, 4.2], 0.8, color)
            .rounded_rect([2.5, 9.3, 4.2, 4.2], 0.8, color)
            .rounded_rect([9.3, 9.3, 2.0, 2.0], 0.4, color)
            .rounded_rect([11.8, 11.8, 1.8, 1.8], 0.4, color),
        SliceIcon::Zip => s
            .stroke_with([[3.5, 3.0], [12.5, 3.0], [12.5, 13.0], [3.5, 13.0]], true, 1.5, LineCap::Round, color)
            .stroke([[8.0, 3.5], [8.0, 12.5]], 1.4, color.alpha(0.8))
            .stroke([[6.2, 6.0], [9.8, 6.0]], 1.3, color)
            .stroke([[6.2, 9.0], [9.8, 9.0]], 1.3, color),
        SliceIcon::CopyPath => s
            .stroke([[3.0, 12.5], [7.0, 3.5]], w, color)
            .stroke([[7.5, 12.5], [11.5, 3.5]], w, color)
            .stroke([[12.0, 11.5], [13.5, 11.5]], 2.0, color),
        SliceIcon::Rename => s
            .stroke([[3.0, 13.0], [5.5, 12.5], [12.5, 5.5], [10.5, 3.5], [3.5, 10.5], [3.0, 13.0]], 1.5, color)
            .stroke([[9.0, 5.0], [11.0, 7.0]], 1.3, color.alpha(0.8)),
    }
}

/// Builds the GPU vector `Shape` for the ring body, dividers, active wedge, and rim highlights.
pub fn build_ring_shape(p: &RadialRenderParams<'_>) -> Shape {
    let geo = scaled_geometry(p.geometry, p.bloom);
    let alpha = p.bloom.clamp(0.0, 1.0);
    let accent = p.accent.color();
    let mat_alpha = p.material.surface_alpha() * alpha;
    let n = p.slices.len();

    let mut shape = Shape::new();

    match p.style {
        RingStyle::Ring => {
            // Subtle outer dark shadow ring for crisp separation over any wallpaper.
            let shadow_outer = geo.circle_polygon(geo.outer_radius + 4.0, 72);
            let shadow_inner = geo.circle_polygon((geo.inner_radius - 2.0).max(4.0), 48);
            let shadow_path = push_closed_contour(push_closed_contour(Path::new(), &shadow_outer), &shadow_inner);
            shape = shape.fill_path_with(&shadow_path, FillRule::EvenOdd, Color::BLACK.alpha(0.32 * alpha));

            // Segmented circular sectors with crisp 1.4-degree angular gap.
            let gap_rad = 0.016_f32;
            let base_fill = Color::srgb(0x141720).alpha(mat_alpha);
            for i in 0..n {
                let Some((a0, a1)) = RadialGeometry::sector_angles(i, n) else { continue };
                let is_hovered = p.hovered == Some(i);
                let pad_out = if is_hovered { 3.5 * p.bloom } else { 0.0 };
                let wedge = geo.sector_wedge_polygon(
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
                    // Crisp accent outer highlight arc on the active sector.
                    let arc = geo.arc_polyline(
                        a0 + gap_rad * 1.5,
                        a1 - gap_rad * 1.5,
                        geo.outer_radius + pad_out - 1.5,
                        18,
                    );
                    shape = shape.stroke_with(arc, false, 3.2, LineCap::Round, accent.alpha(0.96 * alpha));

                    // Warm inner accent tick along hub edge.
                    let inner_arc = geo.arc_polyline(
                        a0 + gap_rad * 2.0,
                        a1 - gap_rad * 2.0,
                        geo.inner_radius + 3.0,
                        12,
                    );
                    shape = shape.stroke_with(inner_arc, false, 1.8, LineCap::Round, accent.alpha(0.70 * alpha));
                }
            }

            // Crisp outer hairline rim.
            let rim = geo.circle_polygon(geo.outer_radius, 72);
            shape = shape.stroke_with(rim, true, 1.0, LineCap::Round, Color::WHITE.alpha(0.14 * alpha));

            // Dark inner hub fill + crisp border.
            let hub = geo.circle_polygon(geo.inner_radius - 1.0, 56);
            shape = shape.fill(hub.clone(), Color::srgb(0x0B0D12).alpha(0.92 * alpha));
            shape = shape.stroke_with(hub, true, 1.2, LineCap::Round, Color::WHITE.alpha(0.18 * alpha));
        }

        RingStyle::Glass => {
            // Deep frosted translucent ring body.
            let outer = geo.circle_polygon(geo.outer_radius, 80);
            let inner = geo.circle_polygon(geo.inner_radius, 56);
            let body = push_closed_contour(push_closed_contour(Path::new(), &outer), &inner);
            shape = shape.fill_path_with(
                &body,
                FillRule::EvenOdd,
                Color::srgb(0x11151E).alpha((mat_alpha * 0.88).min(0.86)),
            );

            // Subtle frosted radial dividers.
            for i in 0..n {
                let Some((a0, _)) = RadialGeometry::sector_angles(i, n) else { continue };
                let (s, c) = a0.sin_cos();
                let p0 = [geo.center[0] + (geo.inner_radius + 4.0) * c, geo.center[1] + (geo.inner_radius + 4.0) * s];
                let p1 = [geo.center[0] + (geo.outer_radius - 2.0) * c, geo.center[1] + (geo.outer_radius - 2.0) * s];
                shape = shape.segment(p0, p1, 1.0, LineCap::Butt, Color::WHITE.alpha(0.11 * alpha));
            }

            // Bold glossy active wedge highlight.
            if let Some(idx) = p.hovered {
                if let Some((a0, a1)) = RadialGeometry::sector_angles(idx, n) {
                    let wedge = geo.sector_wedge_polygon(
                        a0 + 0.012,
                        a1 - 0.012,
                        geo.inner_radius + 3.0,
                        geo.outer_radius - 2.0,
                        18,
                    );
                    shape = shape.fill(wedge, accent.alpha(0.32 * alpha));

                    // Glossy inner specular sheen inside the active wedge.
                    let sheen = geo.sector_wedge_polygon(
                        a0 + 0.025,
                        a1 - 0.025,
                        geo.inner_radius + (geo.outer_radius - geo.inner_radius) * 0.56,
                        geo.outer_radius - 3.5,
                        16,
                    );
                    shape = shape.fill(sheen, Color::WHITE.alpha(0.14 * alpha));

                    // Luminous outer glass arc.
                    let hi_arc = geo.arc_polyline(a0 + 0.015, a1 - 0.015, geo.outer_radius - 1.5, 18);
                    shape = shape.stroke_with(hi_arc, false, 2.8, LineCap::Round, accent.alpha(0.95 * alpha));
                }
            }

            // Specular top-left glass bezel catch (simulating overhead directional light).
            let top_spec = geo.arc_polyline(-FRAC_PI_2 - 1.15, -FRAC_PI_2 + 0.85, geo.outer_radius - 0.8, 28);
            shape = shape.stroke_with(top_spec, false, 1.8, LineCap::Round, Color::WHITE.alpha(0.55 * alpha));
            shape = shape.stroke_with(outer, true, 1.1, LineCap::Round, Color::WHITE.alpha(0.24 * alpha));

            // Bright frosted-white inner hub ring (signature Glass style cue!).
            let hub_fill = geo.circle_polygon(geo.inner_radius - 2.0, 56);
            shape = shape.fill(hub_fill, Color::srgb(0x161B26).alpha(0.84 * alpha));
            let frosted_ring_outer = geo.circle_polygon(geo.inner_radius + 1.5, 64);
            let frosted_ring_inner = geo.circle_polygon(geo.inner_radius - 1.5, 64);
            shape = shape.stroke_with(frosted_ring_outer, true, 3.2, LineCap::Round, Color::WHITE.alpha(0.34 * alpha));
            shape = shape.stroke_with(frosted_ring_inner, true, 1.8, LineCap::Round, Color::WHITE.alpha(0.86 * alpha));
        }

        RingStyle::Liquid => {
            // Divider-free organic dark ring with hovered sector bulging outward by up to +14px.
            let outer_liquid = geo.liquid_outer_polygon(p.bulge_angle, p.bulge, n, 128);
            let inner_circle = geo.circle_polygon(geo.inner_radius, 64);

            // Soft outer halo silhouette.
            let halo_geo = RadialGeometry {
                outer_radius: geo.outer_radius + 3.0,
                ..geo
            };
            let halo_outer = halo_geo.liquid_outer_polygon(p.bulge_angle, p.bulge, n, 96);
            let halo_path = push_closed_contour(push_closed_contour(Path::new(), &halo_outer), &inner_circle);
            shape = shape.fill_path_with(&halo_path, FillRule::EvenOdd, Color::BLACK.alpha(0.34 * alpha));

            // Main divider-free dark obsidian liquid body.
            let liquid_path = push_closed_contour(push_closed_contour(Path::new(), &outer_liquid), &inner_circle);
            shape = shape.fill_path_with(
                &liquid_path,
                FillRule::EvenOdd,
                Color::srgb(0x0E1017).alpha((mat_alpha + 0.08).min(0.94)),
            );

            // Organic divider-free luminous liquid pool via smooth radial gradient masked to the exact liquid silhouette.
            if let Some(bulge_a) = p.bulge_angle {
                let b_strength = p.bulge.clamp(0.0, 1.35);
                let pool_r = geo.inner_radius + (geo.outer_radius - geo.inner_radius) * 0.68
                    + LIQUID_BULGE_PX * b_strength * p.bloom * 0.45;
                let (sin, cos) = bulge_a.sin_cos();
                let pool_center = [geo.center[0] + pool_r * cos, geo.center[1] + pool_r * sin];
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

                // Glowing liquid crest along the bulged outer rim.
                let crest: Vec<[f32; 2]> = (-12..=12)
                    .map(|k| {
                        let t = k as f32 / 12.0;
                        let a = bulge_a + t * 0.46;
                        let local_bulge = (-t * t * 2.2).exp();
                        let r = geo.outer_radius + (LIQUID_BULGE_PX * b_strength * p.bloom * local_bulge) - 1.4;
                        let (s, c) = a.sin_cos();
                        [geo.center[0] + r * c, geo.center[1] + r * s]
                    })
                    .collect();
                shape = shape.stroke_with(crest, false, 3.0, LineCap::Round, accent.alpha(0.92 * alpha));
            }

            // Smooth organic specular outer edge following the liquid contour.
            shape = shape.stroke_with(outer_liquid, true, 1.25, LineCap::Round, Color::WHITE.alpha(0.20 * alpha));

            // Dark velvet inner hub with subtle accent-tinted inner rim.
            let hub = geo.circle_polygon(geo.inner_radius - 1.5, 56);
            shape = shape.fill(hub.clone(), Color::srgb(0x090B10).alpha(0.92 * alpha));
            shape = shape.stroke_with(hub, true, 1.35, LineCap::Round, accent.alpha(0.45 * alpha));
        }
    }

    shape
}

/// Builds the `rune-fx` GPU effect layers (glow / aura / liquid halo) for the compositor.
pub fn build_fx_layers(
    geo: RadialGeometry,
    style: RingStyle,
    accent: AccentColor,
    hovered: Option<usize>,
    slice_count: usize,
    bloom: f32,
    bulge: f32,
    bulge_angle: Option<f32>,
    time: f32,
) -> (Vec<FxLayer>, Vec<FxLayer>) {
    let sgeo = scaled_geometry(geo, bloom);
    let alpha = bloom.clamp(0.0, 1.0);
    let accent_rgb = accent.fx_rgb();
    let white_rgb = rune_fx::rgb(0xFFFFFF);
    let ice_rgb = rune_fx::rgb(0x93C5FD);

    let mut underlay = Vec::new();
    let mut highlight = Vec::new();

    match style {
        RingStyle::Ring => {
            let mut ring_glow = GlowParams::default();
            ring_glow.style = GlowStyle::Soft;
            ring_glow.color = accent_rgb;
            ring_glow.radius = 22.0 * bloom;
            ring_glow.intensity = 0.42 * alpha;
            ring_glow.occlusion = 0.0;
            let mut l = Fx::glow(ring_glow).on(FxShape::circle(sgeo.center[0], sgeo.center[1], sgeo.outer_radius - 2.0));
            l.time = time;
            l.opacity = alpha;
            underlay.push(l);

            let _ = (hovered, slice_count);
        }
        RingStyle::Glass => {
            // Specular aura around the glass outer rim.
            let mut aura = GlowParams::default();
            aura.style = GlowStyle::Aura;
            aura.color = accent_rgb;
            aura.core = white_rgb;
            aura.third = ice_rgb;
            aura.radius = 16.0 * bloom;
            aura.intensity = 0.52 * alpha;
            aura.rim_width = 1.1;
            aura.occlusion = 0.0;
            let mut l = Fx::glow(aura).on(FxShape::circle(sgeo.center[0], sgeo.center[1], sgeo.outer_radius));
            l.time = time;
            l.opacity = alpha;
            underlay.push(l);

            // Bright frosted inner hub specular halo.
            let mut hub_glow = GlowParams::default();
            hub_glow.style = GlowStyle::Neon;
            hub_glow.color = white_rgb;
            hub_glow.core = white_rgb;
            hub_glow.radius = 10.0 * bloom;
            hub_glow.intensity = 0.42 * alpha;
            hub_glow.hot = 0.75;
            hub_glow.occlusion = 0.0;
            let mut hl = Fx::glow(hub_glow).on(FxShape::circle(sgeo.center[0], sgeo.center[1], sgeo.inner_radius));
            hl.time = time;
            hl.opacity = alpha;
            highlight.push(hl);
        }
        RingStyle::Liquid => {
            // Luminous liquid aura flowing behind the entire wheel.
            let mut base_glow = GlowParams::default();
            base_glow.style = GlowStyle::Aura;
            base_glow.color = accent_rgb;
            base_glow.core = white_rgb;
            base_glow.third = accent_rgb;
            base_glow.radius = 22.0 * bloom;
            base_glow.intensity = 0.58 * alpha;
            base_glow.rim_width = 1.2;
            base_glow.occlusion = 0.0;
            let mut l = Fx::glow(base_glow).on(FxShape::circle(sgeo.center[0], sgeo.center[1], sgeo.outer_radius + 2.0));
            l.time = time;
            l.opacity = alpha;
            underlay.push(l);

            // Soft exterior bulge halo behind the bulged sector (underlay so no hole over text).
            if let Some(angle) = bulge_angle {
                let r = sgeo.outer_radius + LIQUID_BULGE_PX * bulge * bloom * 0.4;
                let (sin, cos) = angle.sin_cos();
                let bx = sgeo.center[0] + r * cos;
                let by = sgeo.center[1] + r * sin;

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
    }

    (underlay, highlight)
}

/// Builds the complete Rune `El` tree for the radial wheel (effects + vector ring + slice badges + center hub).
pub fn build_radial_wheel_el(p: &RadialRenderParams<'_>) -> El {
    let geo = scaled_geometry(p.geometry, p.bloom);
    let accent = p.accent.color();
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

    // 2. Optional frosted backdrop circle for Glass / Frosted material.
    if p.style == RingStyle::Glass || p.material == RingMaterial::Frosted {
        let d = geo.outer_radius * 2.0;
        root = root.child(
            el()
                .key("glass-backdrop")
                .absolute(geo.center[0] - geo.outer_radius, geo.center[1] - geo.outer_radius)
                .size(d, d)
                .radius(geo.outer_radius)
                .backdrop_blur(BackdropBlur::new(14.0)),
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

    // 4. GPU `rune-fx` highlight slot (active sector glow / glass inner specular / liquid droplet).
    root = root.child(
        effect(FX_MARK_HIGHLIGHT)
            .key("fx-highlight")
            .absolute(0.0, 0.0)
            .size(CANVAS_SIZE, CANVAS_SIZE)
            .effect_bleed(28.0),
    );

    // 5. Slice icons & labels positioned at each sector's radial anchor.
    // Fade labels in smoothly once the wheel has bloomed past 45% so collapsed frames stay clean.
    let content_alpha = ((p.bloom - 0.45) / 0.40).clamp(0.0, 1.0);
    if content_alpha > 0.02 {
        for (idx, slice) in p.slices.iter().enumerate() {
            let is_hovered = p.hovered == Some(idx);
            let radial_frac = if p.style == RingStyle::Liquid && is_hovered {
                0.56 + 0.08 * p.bulge
            } else if is_hovered {
                0.54
            } else {
                0.51
            };
            let Some([ax, ay]) = geo.sector_anchor(idx, n, radial_frac) else {
                continue;
            };
            let icon_color = if is_hovered {
                accent.alpha(content_alpha)
            } else {
                Color::WHITE.alpha(0.84 * content_alpha)
            };
            let label_color = if is_hovered {
                Color::WHITE.alpha(content_alpha)
            } else {
                Color::WHITE.alpha(0.68 * content_alpha)
            };

            let badge = col()
                .key(format!("slice-badge-{}", slice.id))
                .absolute(ax - 32.0, ay - 20.0)
                .size(64.0, 40.0)
                .center()
                .gap(2.0)
                .child(
                    canvas(slice_icon_shape(slice.icon, icon_color))
                        .size(16.0, 16.0),
                )
                .child(
                    text(slice.short_label)
                        .font(TextStyle::new(if is_hovered { 10.5 } else { 9.5 }, if is_hovered { 650.0 } else { 500.0 }))
                        .color(label_color),
                );
            root = root.child(badge);
        }

        // 6. Center hub readout (active slice title, style pill, or feedback toast).
        let (hub_title, hub_sub) = if let Some(status) = p.status_line {
            (status, "Done · ESC")
        } else if let Some(idx) = p.hovered.filter(|&i| i < n) {
            (p.slices[idx].title, p.style.name())
        } else {
            ("RuneRing", p.style.name())
        };

        let hub_w = (geo.inner_radius * 1.72).max(20.0);
        let hub_h = (geo.inner_radius * 1.72).max(20.0);
        let hub_content = col()
            .key("center-hub")
            .absolute(geo.center[0] - hub_w * 0.5, geo.center[1] - hub_h * 0.5)
            .size(hub_w, hub_h)
            .center()
            .gap(3.0)
            .child(
                text(hub_title)
                    .key("hub-title")
                    .font(TextStyle::new(13.0, 680.0))
                    .color(Color::WHITE.alpha(content_alpha)),
            )
            .child(
                text(hub_sub)
                    .key("hub-subtitle")
                    .font(TextStyle::new(9.5, 550.0))
                    .color(accent.alpha(0.90 * content_alpha)),
            );
        root = root.child(hub_content);
    }

    root
}
