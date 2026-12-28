use std::f32::consts::{FRAC_PI_2, PI, TAU};

pub const CANVAS_SIZE: f32 = 360.0;
pub const DEFAULT_INNER_RADIUS: f32 = 54.0;
pub const DEFAULT_OUTER_RADIUS: f32 = 148.0;
pub const DEFAULT_HOVER_MARGIN: f32 = 18.0;
pub const LIQUID_BULGE_PX: f32 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitResult {
    CenterHub,
    Slice(usize),
    Outside,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadialGeometry {
    pub center: [f32; 2],
    pub inner_radius: f32,
    pub outer_radius: f32,
    pub hover_margin: f32,
}

impl Default for RadialGeometry {
    fn default() -> Self {
        Self {
            center: [CANVAS_SIZE * 0.5, CANVAS_SIZE * 0.5],
            inner_radius: DEFAULT_INNER_RADIUS,
            outer_radius: DEFAULT_OUTER_RADIUS,
            hover_margin: DEFAULT_HOVER_MARGIN,
        }
    }
}

impl RadialGeometry {
    /// Hit-tests a vector `(dx, dy)` relative to the ring center.
    ///
    /// Angle `0` is at 12 o'clock (`dx = 0, dy < 0`) and increases clockwise.
    /// Never panics or produces out-of-bounds indices, even at exact boundaries,
    /// non-finite coordinates, or `slice_count == 0`.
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
        if r > self.outer_radius + self.hover_margin || slice_count == 0 {
            return HitResult::Outside;
        }
        let theta = (dy.atan2(dx) + FRAC_PI_2).rem_euclid(TAU);
        let sector_span = TAU / slice_count as f32;
        let idx = ((theta / sector_span).floor() as usize) % slice_count;
        HitResult::Slice(idx)
    }

    /// Hit-tests a canvas point `(x, y)` against this ring's center.
    pub fn hit_test_point(&self, x: f32, y: f32, slice_count: usize) -> HitResult {
        self.hit_test(x - self.center[0], y - self.center[1], slice_count)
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
        slice_idx: usize,
        slice_count: usize,
        radius_fraction: f32,
    ) -> Option<[f32; 2]> {
        let mid = Self::sector_mid_angle(slice_idx, slice_count)?;
        let r = self.inner_radius + (self.outer_radius - self.inner_radius) * radius_fraction;
        let (sin, cos) = mid.sin_cos();
        Some([self.center[0] + r * cos, self.center[1] + r * sin])
    }

    /// Generates a closed annular sector polygon for GPU vector filling.
    pub fn sector_wedge_polygon(
        &self,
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
            pts.push([self.center[0] + outer_r * c, self.center[1] + outer_r * s]);
        }
        for i in (0..=segs).rev() {
            let a = start_angle + span * (i as f32 / segs as f32);
            let (s, c) = a.sin_cos();
            pts.push([self.center[0] + inner_r * c, self.center[1] + inner_r * s]);
        }
        pts
    }

    /// Generates an open polyline arc along `radius` from `start_angle` to `end_angle`.
    pub fn arc_polyline(
        &self,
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
                [self.center[0] + radius * c, self.center[1] + radius * s]
            })
            .collect()
    }

    /// Generates a closed circle polygon centered at `self.center`.
    pub fn circle_polygon(&self, radius: f32, segments: usize) -> Vec<[f32; 2]> {
        let segs = segments.max(16);
        (0..segs)
            .map(|i| {
                let a = TAU * (i as f32 / segs as f32);
                let (s, c) = a.sin_cos();
                [self.center[0] + radius * c, self.center[1] + radius * s]
            })
            .collect()
    }

    /// Generates the outer contour of a divider-free liquid ring where `bulge_angle`
    /// organically pushes outward by up to `LIQUID_BULGE_PX * bulge_amount`.
    pub fn liquid_outer_polygon(
        &self,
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
                [self.center[0] + r * c, self.center[1] + r * s]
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
