use std::f32::consts::{FRAC_PI_2, TAU};

use serde::{Deserialize, Serialize};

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RingStyle {
    #[default]
    Ring,
    Glass,
    Liquid,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RingMaterial {
    Clear,
    #[default]
    Frosted,
    Solid,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AccentColor {
    #[default]
    White,
    Champagne,
    Amber,
    Ice,
    Custom([u8; 4]),
}

impl AccentColor {
    pub const fn to_rgba_u8(self) -> [u8; 4] {
        match self {
            Self::White => [0xF8, 0xFA, 0xFC, 0xFF],
            Self::Champagne => [0xE7, 0xD3, 0xB0, 0xFF],
            Self::Amber => [0xF5, 0x9E, 0x0B, 0xFF],
            Self::Ice => [0x38, 0xBD, 0xF8, 0xFF],
            Self::Custom(rgba) => rgba,
        }
    }

    pub fn to_rgba_f32(self) -> [f32; 4] {
        let [r, g, b, a] = self.to_rgba_u8();
        [
            f32::from(r) / 255.0,
            f32::from(g) / 255.0,
            f32::from(b) / 255.0,
            f32::from(a) / 255.0,
        ]
    }
}

/// Explicit modal phase of the RuneRing overlay (compatible with `rune::machine`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OverlayPhase {
    #[default]
    Hidden,
    Summoned,
    HoveringSlice(usize),
    DropTargetActive,
    Executing(u64),
    ToastFeedback(u64),
}

/// Pure transition events for [`OverlayPhase`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OverlayEvent {
    Summon,
    PointerHit(HitResult),
    DropHover(bool),
    DropCommitted,
    StartExecution(u64),
    FinishExecution { undo_id: u64 },
    Dismiss,
}

/// Pure state transition function for [`OverlayPhase`].
pub fn step_overlay_phase(phase: &mut OverlayPhase, event: OverlayEvent) {
    *phase = match (*phase, event) {
        (_, OverlayEvent::Dismiss) => OverlayPhase::Hidden,
        (_, OverlayEvent::Summon) => OverlayPhase::Summoned,
        (_, OverlayEvent::DropHover(true)) => OverlayPhase::DropTargetActive,
        (OverlayPhase::DropTargetActive, OverlayEvent::DropHover(false)) => OverlayPhase::Summoned,
        (_, OverlayEvent::DropCommitted) => OverlayPhase::Summoned,
        (
            OverlayPhase::Summoned | OverlayPhase::HoveringSlice(_),
            OverlayEvent::PointerHit(HitResult::Slice(idx)),
        ) => OverlayPhase::HoveringSlice(idx),
        (OverlayPhase::HoveringSlice(_), OverlayEvent::PointerHit(_)) => OverlayPhase::Summoned,
        (
            OverlayPhase::Summoned | OverlayPhase::HoveringSlice(_) | OverlayPhase::DropTargetActive,
            OverlayEvent::StartExecution(job_id),
        ) => OverlayPhase::Executing(job_id),
        (OverlayPhase::Executing(_), OverlayEvent::FinishExecution { undo_id }) => {
            OverlayPhase::ToastFeedback(undo_id)
        }
        (current, _) => current,
    };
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
            inner_radius: 54.0,
            outer_radius: 148.0,
            hover_margin: 16.0,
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
}
