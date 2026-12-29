pub mod clipboard;
pub mod config;
pub mod look;
pub mod router;
pub mod state;

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use serde::{Deserialize, Serialize};

pub use clipboard::{ClipboardEntry, ClipboardHistory, ClipboardKind};
pub use config::{
    expand_shell_template, hyprland_bind_line, load_rings_config, load_rings_config_str,
    normalize_shortcut, save_rings_config, FolderMode, RingDefinition, RingsConfig, ScreenPosition,
    SliceAction, SliceKind, ToolId,
};
pub use look::{
    parse_hex_rgba, AccentColor, LookConfig, LookError, MaterialTokens, RingMaterial, RingStyle,
};
pub use router::{classify_path, route_files};
pub use state::{step_overlay_phase, OverlayEvent, OverlayPhase};

pub const LIQUID_BULGE_PX: f32 = 10.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RingCategory {
    #[default]
    Starter,
    Images,
    Video,
    Audio,
    Pdf,
    Files,
}

impl RingCategory {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Starter => "Starter",
            Self::Images => "Images",
            Self::Video => "Video",
            Self::Audio => "Audio",
            Self::Pdf => "PDF",
            Self::Files => "Files",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HitResult {
    CenterHub,
    Slice(usize),
    Outside,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadialGeometry {
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub hover_margin: f32,
}

impl Default for RadialGeometry {
    fn default() -> Self {
        Self {
            inner_radius: 44.0,
            outer_radius: 108.0,
            hover_margin: 14.0,
        }
    }
}

impl RadialGeometry {
    /// Hit-tests pointer offset `(dx, dy)` relative to the ring center.
    ///
    /// - `0` radians is at 12 o'clock (`dx = 0, dy < 0`), increasing clockwise.
    /// - `r < inner_radius` returns [`HitResult::CenterHub`].
    /// - `r > outer_radius + hover_margin` returns [`HitResult::Outside`].
    /// - `slice_count == 0` never panics and returns [`HitResult::Outside`] outside the hub.
    pub fn hit_test(&self, dx: f32, dy: f32, slice_count: usize) -> HitResult {
        if !dx.is_finite() || !dy.is_finite() {
            return HitResult::Outside;
        }

        let r = dx.hypot(dy);
        if !r.is_finite() {
            return HitResult::Outside;
        }

        if r < self.inner_radius {
            return HitResult::CenterHub;
        }

        let max_radius = self.outer_radius + self.hover_margin.max(0.0);
        if r > max_radius || slice_count == 0 {
            return HitResult::Outside;
        }

        let theta = (dy.atan2(dx) + FRAC_PI_2).rem_euclid(TAU);
        let sector = TAU / (slice_count as f32);
        let idx = (theta / sector).floor() as usize % slice_count;
        HitResult::Slice(idx)
    }

    /// Hit-tests a canvas point `(x, y)` against a ring centered at `center`.
    pub fn hit_test_point(
        &self,
        center: [f32; 2],
        x: f32,
        y: f32,
        slice_count: usize,
    ) -> HitResult {
        self.hit_test(x - center[0], y - center[1], slice_count)
    }

    /// Returns a copy of this geometry scaled by `bloom` (clamped to `[0.05, 1.25]`).
    pub fn scaled(&self, bloom: f32) -> Self {
        let s = bloom.clamp(0.05, 1.25);
        Self {
            inner_radius: self.inner_radius * s,
            outer_radius: self.outer_radius * s,
            hover_margin: self.hover_margin * s,
        }
    }

    /// Returns `(start_angle, end_angle)` in screen radians (`+x = 0`, clockwise toward `+y`)
    /// where slice `0` starts at `-FRAC_PI_2` (12 o'clock).
    pub fn sector_angles(slice_idx: usize, slice_count: usize) -> Option<(f32, f32)> {
        if slice_count == 0 || slice_idx >= slice_count {
            return None;
        }
        let span = TAU / slice_count as f32;
        let start = -FRAC_PI_2 + slice_idx as f32 * span;
        let end = start + span;
        Some((start, end))
    }

    /// Returns the midpoint screen angle for `slice_idx`.
    pub fn sector_mid_angle(slice_idx: usize, slice_count: usize) -> Option<f32> {
        let (start, end) = Self::sector_angles(slice_idx, slice_count)?;
        Some((start + end) * 0.5)
    }

    /// Computes a point along the midpoint ray of `slice_idx`.
    /// `radius_fraction = 0.0` lies on `inner_radius`, `1.0` lies on `outer_radius`.
    pub fn sector_anchor(
        &self,
        center: [f32; 2],
        slice_idx: usize,
        slice_count: usize,
        radius_fraction: f32,
    ) -> Option<[f32; 2]> {
        let mid = Self::sector_mid_angle(slice_idx, slice_count)?;
        let r = self.inner_radius + (self.outer_radius - self.inner_radius) * radius_fraction;
        let (sin, cos) = mid.sin_cos();
        Some([center[0] + r * cos, center[1] + r * sin])
    }

    /// Generates a closed annular sector polygon for GPU vector filling.
    pub fn sector_wedge_polygon(
        &self,
        center: [f32; 2],
        start_angle: f32,
        end_angle: f32,
        inner_r: f32,
        outer_r: f32,
        arc_segments: usize,
    ) -> Vec<[f32; 2]> {
        let segs = arc_segments.max(4);
        let mut pts = Vec::with_capacity((segs + 1) * 2);
        let span = end_angle - start_angle;
        for i in 0..=segs {
            let a = start_angle + span * (i as f32 / segs as f32);
            let (s, c) = a.sin_cos();
            pts.push([center[0] + outer_r * c, center[1] + outer_r * s]);
        }
        for i in (0..=segs).rev() {
            let a = start_angle + span * (i as f32 / segs as f32);
            let (s, c) = a.sin_cos();
            pts.push([center[0] + inner_r * c, center[1] + inner_r * s]);
        }
        pts
    }

    /// Generates an open polyline arc along `radius` from `start_angle` to `end_angle`.
    pub fn arc_polyline(
        &self,
        center: [f32; 2],
        start_angle: f32,
        end_angle: f32,
        radius: f32,
        arc_segments: usize,
    ) -> Vec<[f32; 2]> {
        let segs = arc_segments.max(4);
        let span = end_angle - start_angle;
        (0..=segs)
            .map(|i| {
                let a = start_angle + span * (i as f32 / segs as f32);
                let (s, c) = a.sin_cos();
                [center[0] + radius * c, center[1] + radius * s]
            })
            .collect()
    }

    /// Generates a closed circle polygon centered at `center`.
    pub fn circle_polygon(&self, center: [f32; 2], radius: f32, segments: usize) -> Vec<[f32; 2]> {
        let segs = segments.max(16);
        (0..segs)
            .map(|i| {
                let a = TAU * (i as f32 / segs as f32);
                let (s, c) = a.sin_cos();
                [center[0] + radius * c, center[1] + radius * s]
            })
            .collect()
    }

    /// Generates the outer contour of a divider-free liquid ring where `bulge_angle`
    /// organically pushes outward by up to `LIQUID_BULGE_PX * bulge_amount`.
    pub fn liquid_outer_polygon(
        &self,
        center: [f32; 2],
        bulge_angle: Option<f32>,
        bulge_amount: f32,
        slice_count: usize,
        segments: usize,
    ) -> Vec<[f32; 2]> {
        let segs = segments.max(64);
        let sigma = if slice_count > 0 {
            (TAU / slice_count as f32) * 0.72
        } else {
            0.55
        };
        let amp = LIQUID_BULGE_PX * bulge_amount.clamp(0.0, 1.35);
        (0..segs)
            .map(|i| {
                let a = -FRAC_PI_2 + TAU * (i as f32 / segs as f32);
                let extra = match bulge_angle {
                    Some(target) if amp > 0.01 => {
                        let d = shortest_angle_diff(a, target);
                        let norm = d / sigma;
                        amp * (-norm * norm * 1.15).exp()
                    }
                    _ => 0.0,
                };
                let r = self.outer_radius + extra;
                let (s, c) = a.sin_cos();
                [center[0] + r * c, center[1] + r * s]
            })
            .collect()
    }
}

/// Signed shortest angular distance between two angles in radians, in `[-PI, PI]`.
pub fn shortest_angle_diff(a: f32, b: f32) -> f32 {
    let mut d = (a - b + PI).rem_euclid(TAU) - PI;
    if d < -PI {
        d += TAU;
    }
    d
}
