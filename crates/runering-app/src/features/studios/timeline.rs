use rune::shape::{FillRule, LineCap, Path, Shape};
use rune::{canvas, el, row, text, Color, Drag, El, Phase};

use crate::ui::theme::{
    badge, caption, section_label, LABEL_PRIMARY, LABEL_TERTIARY,
    SYSTEM_BLUE,
};

pub const RULER_H: f32 = 20.0;
pub const MIN_TIMELINE_SPAN_SECS: f64 = 0.2;
pub const HANDLE_WIDTH_PX: f32 = 14.0;

/// Interactive drag target on the Cap-inspired horizontal range timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineHandle {
    InHandle,
    OutHandle,
    MoveWindow,
    Scrub,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimelineDragState {
    pub handle: TimelineHandle,
    pub start_in: f64,
    pub start_out: f64,
    pub start_playhead: f64,
}

/// Shared timeline selection model for both Video Trim and Audio Trim studios.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimelineRange {
    pub duration_secs: f64,
    pub in_secs: f64,
    pub out_secs: f64,
    pub playhead_secs: f64,
    pub drag: Option<TimelineDragState>,
}

impl TimelineRange {
    pub fn new(duration_secs: f64) -> Self {
        let dur = if duration_secs.is_finite() && duration_secs > 0.0 {
            duration_secs
        } else {
            0.0
        };
        Self {
            duration_secs: dur,
            in_secs: 0.0,
            out_secs: dur,
            playhead_secs: 0.0,
            drag: None,
        }
    }

    pub fn selected_duration(&self) -> f64 {
        (self.out_secs - self.in_secs).max(0.0)
    }

    pub fn in_frac(&self) -> f32 {
        if self.duration_secs <= 0.0 {
            return 0.0;
        }
        (self.in_secs / self.duration_secs).clamp(0.0, 1.0) as f32
    }

    pub fn out_frac(&self) -> f32 {
        if self.duration_secs <= 0.0 {
            return 1.0;
        }
        (self.out_secs / self.duration_secs).clamp(0.0, 1.0) as f32
    }

    pub fn playhead_frac(&self) -> f32 {
        if self.duration_secs <= 0.0 {
            return 0.0;
        }
        (self.playhead_secs / self.duration_secs).clamp(0.0, 1.0) as f32
    }

    /// Hit-tests `x` in track coordinates `[0, track_w]`.
    pub fn hit_test(&self, x: f32, track_w: f32) -> TimelineHandle {
        if track_w <= 0.0 {
            return TimelineHandle::Scrub;
        }
        let in_x = self.in_frac() * track_w;
        let out_x = self.out_frac() * track_w;
        let hit_r = HANDLE_WIDTH_PX + 6.0;

        let dist_in = (x - in_x).abs();
        let dist_out = (x - out_x).abs();
        if dist_in <= hit_r && dist_in <= dist_out {
            TimelineHandle::InHandle
        } else if dist_out <= hit_r {
            TimelineHandle::OutHandle
        } else if x > in_x && x < out_x {
            TimelineHandle::MoveWindow
        } else {
            TimelineHandle::Scrub
        }
    }

    /// Computes updated `(in_secs, out_secs, playhead_secs)` for a drag step.
    pub fn apply_drag_math(
        start_in: f64,
        start_out: f64,
        duration: f64,
        handle: TimelineHandle,
        delta_frac: f64,
        pointer_frac: f64,
    ) -> (f64, f64, f64) {
        if duration <= 0.0 {
            return (0.0, 0.0, 0.0);
        }
        let min_span = MIN_TIMELINE_SPAN_SECS.min(duration);
        let delta_secs = delta_frac * duration;
        let ptr_secs = (pointer_frac.clamp(0.0, 1.0)) * duration;

        match handle {
            TimelineHandle::InHandle => {
                let new_in = (start_in + delta_secs).clamp(0.0, (start_out - min_span).max(0.0));
                (new_in, start_out, new_in)
            }
            TimelineHandle::OutHandle => {
                let new_out =
                    (start_out + delta_secs).clamp((start_in + min_span).min(duration), duration);
                (start_in, new_out, new_out)
            }
            TimelineHandle::MoveWindow => {
                let span = (start_out - start_in).clamp(min_span, duration);
                let new_in = (start_in + delta_secs).clamp(0.0, (duration - span).max(0.0));
                let new_out = (new_in + span).min(duration);
                let playhead = (new_in + span * 0.5).clamp(new_in, new_out);
                (new_in, new_out, playhead)
            }
            TimelineHandle::Scrub => (start_in, start_out, ptr_secs),
        }
    }

    /// Handles a Rune `Drag` event on the timeline track.
    /// Returns `Some(playhead_secs)` when the playhead changed (so Video Trim can request a frame).
    pub fn handle_drag(&mut self, d: &Drag) -> Option<f64> {
        if self.duration_secs <= 0.0 || d.w <= 0.0 {
            return None;
        }
        match d.phase {
            Phase::Down => {
                let handle = self.hit_test(d.x, d.w);
                self.drag = Some(TimelineDragState {
                    handle,
                    start_in: self.in_secs,
                    start_out: self.out_secs,
                    start_playhead: self.playhead_secs,
                });
                if handle == TimelineHandle::Scrub {
                    let ptr_frac = (d.x / d.w).clamp(0.0, 1.0) as f64;
                    self.playhead_secs = ptr_frac * self.duration_secs;
                    return Some(self.playhead_secs);
                }
                None
            }
            Phase::Move => {
                let drag = self.drag?;
                let delta_frac = ((d.x - d.start_x) / d.w) as f64;
                let ptr_frac = (d.x / d.w).clamp(0.0, 1.0) as f64;
                let (new_in, new_out, new_playhead) = Self::apply_drag_math(
                    drag.start_in,
                    drag.start_out,
                    self.duration_secs,
                    drag.handle,
                    delta_frac,
                    ptr_frac,
                );
                let changed = (new_playhead - self.playhead_secs).abs() > 0.015;
                self.in_secs = new_in;
                self.out_secs = new_out;
                self.playhead_secs = new_playhead;
                if changed {
                    Some(self.playhead_secs)
                } else {
                    None
                }
            }
            Phase::Up => {
                let prev = self.drag.take();
                if d.cancelled() {
                    if let Some(drag) = prev {
                        self.in_secs = drag.start_in;
                        self.out_secs = drag.start_out;
                        self.playhead_secs = drag.start_playhead;
                    }
                    return Some(self.playhead_secs);
                }
                Some(self.playhead_secs)
            }
        }
    }
}

/// Formats seconds as `MM:SS.d` (e.g. `00:04.2`, `01:18.6`).
pub fn format_timestamp(secs: f64) -> String {
    let clamped = if secs.is_finite() && secs >= 0.0 {
        secs
    } else {
        0.0
    };
    let tenths_total = (clamped * 10.0).round() as u64;
    let tenths = tenths_total % 10;
    let total_secs = tenths_total / 10;
    let mins = total_secs / 60;
    let rem_secs = total_secs % 60;
    format!("{mins:02}:{rem_secs:02}.{tenths}")
}

/// Formats a clip duration cleanly (`14.4s` or `1m 14.4s`).
pub fn format_clip_duration(secs: f64) -> String {
    let clamped = if secs.is_finite() && secs >= 0.0 {
        secs
    } else {
        0.0
    };
    if clamped >= 60.0 {
        let mins = (clamped / 60.0).floor() as u64;
        let rem = clamped - (mins as f64 * 60.0);
        format!("{mins}m {rem:.1}s")
    } else {
        format!("{clamped:.1}s")
    }
}

// ---------------------------------------------------------------------------
// Video Trim & Audio Trim Studio States

/// Computes a clean major tick interval (in seconds) for the Cap-style time ruler.
fn ruler_major_step(duration_secs: f64) -> f64 {
    const STEPS: [f64; 10] = [0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0];
    let target = (duration_secs / 6.0).max(0.5);
    STEPS
        .iter()
        .copied()
        .find(|&s| s >= target)
        .unwrap_or(300.0)
}

/// Builds Cap's precision time ruler ticks hanging along the baseline above the track.
fn build_ruler_shape(duration_secs: f64, playhead_frac: f32, w: f32, h: f32) -> Shape {
    let mut shape = Shape::new();
    // Subtle baseline hairline
    shape = shape.stroke_with(
        vec![[0.0, h - 0.5], [w, h - 0.5]],
        false,
        1.0,
        LineCap::Butt,
        Color::WHITE.alpha(0.08),
    );
    if duration_secs <= 0.0 || w <= 1.0 {
        return shape;
    }

    let major = ruler_major_step(duration_secs);
    let minor = major * 0.25;
    let total_minors = ((duration_secs / minor).ceil() as usize).min(240);
    for i in 0..=total_minors {
        let t = i as f64 * minor;
        if t > duration_secs + 1e-6 {
            break;
        }
        let x = ((t / duration_secs) as f32 * w).clamp(0.5, w - 0.5);
        let is_major = i % 4 == 0;
        let tick_h = if is_major { 7.0 } else { 3.5 };
        let col = Color::WHITE.alpha(if is_major { 0.26 } else { 0.11 });
        shape = shape.stroke_with(
            vec![[x, h - tick_h], [x, h - 0.5]],
            false,
            1.0,
            LineCap::Butt,
            col,
        );
    }

    // Playhead cap seated on the ruler baseline (Cap-style inverted pill head).
    let px = (playhead_frac * w).clamp(5.0, w - 5.0);
    shape = shape
        .rounded_rect([px - 5.0, h - 9.0, 10.0, 8.0], 3.5, Color::WHITE)
        .rounded_rect([px - 1.0, h - 2.0, 2.0, 2.0], 0.5, Color::WHITE);

    shape
}

fn format_ruler_label(secs: f64) -> String {
    let total = secs.round() as u64;
    let m = total / 60;
    let s = total % 60;
    format!("{m}:{s:02}")
}

/// Renders Cap's precision time ruler with hanging ticks and evenly spaced timestamp labels.
pub fn render_cap_ruler(range: &TimelineRange, w: f32) -> El {
    let mut ruler = el()
        .size(w, RULER_H)
        .clip_x()
        .child(
            canvas(build_ruler_shape(
                range.duration_secs,
                range.playhead_frac(),
                w,
                RULER_H,
            ))
            .absolute(0.0, 0.0)
            .size(w, RULER_H),
        );

    if range.duration_secs > 0.0 {
        let major = ruler_major_step(range.duration_secs);
        let count = ((range.duration_secs / major).floor() as usize).min(12);
        for i in 0..=count {
            let t = i as f64 * major;
            let x = ((t / range.duration_secs) as f32 * w).clamp(2.0, (w - 30.0).max(2.0));
            ruler = ruler.child(
                el().absolute(x + 3.0, 0.0).child(
                    text(format_ruler_label(t))
                        .font(caption())
                        .color(LABEL_TERTIARY),
                ),
            );
        }
    }

    ruler
}

fn push_rounded_rect_contour(
    mut path: Path,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
) -> Path {
    if w <= 0.0 || h <= 0.0 {
        return path;
    }
    let r = radius.clamp(0.0, (w * 0.5).min(h * 0.5));
    let segs = 6usize;
    let corners = [
        (x + w - r, y + r, -std::f32::consts::FRAC_PI_2, 0.0_f32),
        (x + w - r, y + h - r, 0.0_f32, std::f32::consts::FRAC_PI_2),
        (
            x + r,
            y + h - r,
            std::f32::consts::FRAC_PI_2,
            std::f32::consts::PI,
        ),
        (
            x + r,
            y + r,
            std::f32::consts::PI,
            std::f32::consts::PI + std::f32::consts::FRAC_PI_2,
        ),
    ];
    let mut started = false;
    for (cx, cy, a0, a1) in corners {
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let a = a0 + (a1 - a0) * t;
            let (s, c) = a.sin_cos();
            let pt = [cx + r * c, cy + r * s];
            if !started {
                path = path.move_to(pt);
                started = true;
            } else {
                path = path.line_to(pt);
            }
        }
    }
    path.close()
}

/// Builds ONE seamless, single-body molded trim selection frame (using an EvenOdd rounded-rect
/// outer contour with a rounded inner window cutout), matching RuneRing's `#0A84FF` blue.
pub fn build_timeline_overlay_shape(range: &TimelineRange, w: f32, h: f32) -> Shape {
    let in_x = (range.in_frac() * w).clamp(0.0, w);
    let out_x = (range.out_frac() * w).clamp(in_x, w);
    let play_x = (range.playhead_frac() * w).clamp(1.5, w - 1.5);
    let sel_w = (out_x - in_x).max(HANDLE_WIDTH_PX * 2.0);
    let is_dragging_range = matches!(
        range.drag.map(|d| d.handle),
        Some(TimelineHandle::InHandle | TimelineHandle::OutHandle | TimelineHandle::MoveWindow)
    );

    let scrim = Color::BLACK.alpha(0.62);
    let blue = SYSTEM_BLUE;
    let mut shape = Shape::new();

    // Dimmed outside trimmed-off regions.
    if in_x > 0.5 {
        shape = shape.rounded_rect([0.0, 0.0, in_x, h], 0.0, scrim);
    }
    if out_x < w - 0.5 {
        shape = shape.rounded_rect([out_x, 0.0, w - out_x, h], 0.0, scrim);
    }

    let bar_x = in_x.min((w - sel_w).max(0.0));
    let bar_w = (out_x - bar_x).max(HANDLE_WIDTH_PX * 2.0).min(w - bar_x);
    let bar_right = (bar_x + bar_w).min(w);
    let span_w = (bar_right - bar_x).max(HANDLE_WIDTH_PX * 2.0);

    // Subtle blue wash inside the kept window so the filmstrip/waveform stays crisp.
    let border_v = 3.5_f32;
    let inner_x = bar_x + HANDLE_WIDTH_PX;
    let inner_w = (span_w - HANDLE_WIDTH_PX * 2.0).max(0.0);
    let inner_h = (h - border_v * 2.0).max(0.0);
    if inner_w > 1.0 && inner_h > 1.0 {
        shape = shape.rounded_rect(
            [inner_x, border_v, inner_w, inner_h],
            5.0,
            blue.alpha(if is_dragging_range { 0.16 } else { 0.10 }),
        );
    }

    // ONE seamless molded blue frame (outer rounded rect minus inner rounded window cutout).
    let mut frame_path = push_rounded_rect_contour(Path::new(), bar_x, 0.0, span_w, h, 10.0);
    if inner_w > 2.0 && inner_h > 2.0 {
        frame_path = push_rounded_rect_contour(
            frame_path,
            inner_x,
            border_v,
            inner_w,
            inner_h,
            6.0,
        );
    }
    shape = shape.fill_path_with(&frame_path, FillRule::EvenOdd, blue);
    if is_dragging_range {
        shape = shape.fill_path_with(&frame_path, FillRule::EvenOdd, Color::WHITE.alpha(0.12));
    }

    // Crisp white grip pills integrated cleanly inside the left & right molded ends.
    let lh_x = bar_x;
    let rh_x = (bar_right - HANDLE_WIDTH_PX).max(lh_x);
    let grip_col = Color::WHITE.alpha(0.92);
    shape = shape
        .rounded_rect([lh_x + 4.2, h * 0.30, 1.8, h * 0.40], 0.9, grip_col)
        .rounded_rect([lh_x + 8.0, h * 0.30, 1.8, h * 0.40], 0.9, grip_col)
        .rounded_rect([rh_x + 4.2, h * 0.30, 1.8, h * 0.40], 0.9, grip_col)
        .rounded_rect([rh_x + 8.0, h * 0.30, 1.8, h * 0.40], 0.9, grip_col);

    // Crisp white vertical playhead needle extending cleanly down from the ruler head.
    shape = shape
        .rounded_rect([play_x - 2.0, 0.0, 4.0, h], 1.5, Color::BLACK.alpha(0.32))
        .rounded_rect([play_x - 1.0, 0.0, 2.0, h], 1.0, Color::WHITE);

    shape
}

pub fn render_timestamp_row(range: &TimelineRange) -> El {
    let start = format_timestamp(range.in_secs);
    let end = format_timestamp(range.out_secs);
    let dur = format_clip_duration(range.selected_duration());

    row()
        .items_center()
        .gap(8.0)
        .child(
            row()
                .items_center()
                .gap(4.0)
                .child(text("Start").font(section_label()).color(LABEL_TERTIARY))
                .child(text(start).font(caption()).color(LABEL_PRIMARY)),
        )
        .child(text("·").font(caption()).color(LABEL_TERTIARY))
        .child(
            row()
                .items_center()
                .gap(4.0)
                .child(text("End").font(section_label()).color(LABEL_TERTIARY))
                .child(text(end).font(caption()).color(LABEL_PRIMARY)),
        )
        .child(text("·").font(caption()).color(LABEL_TERTIARY))
        .child(
            el().px(7.0)
                .py(2.0)
                .radius(5.0)
                .fill(SYSTEM_BLUE.alpha(0.18))
                .border(1.0, SYSTEM_BLUE.alpha(0.38))
                .child(text(dur).font(badge()).color(LABEL_PRIMARY)),
        )
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeline_range_clamping_window_slide_and_timestamps() {
        // In handle cannot cross Out handle - min_span.
        let (in_s, out_s, play_s) =
            TimelineRange::apply_drag_math(2.0, 10.0, 20.0, TimelineHandle::InHandle, 0.9, 0.95);
        assert!((out_s - 10.0).abs() < 1e-6);
        assert!((in_s - (10.0 - MIN_TIMELINE_SPAN_SECS)).abs() < 1e-6);
        assert!((play_s - in_s).abs() < 1e-6);

        // Out handle clamps to duration.
        let (in_s, out_s, play_s) =
            TimelineRange::apply_drag_math(2.0, 10.0, 20.0, TimelineHandle::OutHandle, 0.8, 1.2);
        assert!((in_s - 2.0).abs() < 1e-6);
        assert!((out_s - 20.0).abs() < 1e-6);
        assert!((play_s - 20.0).abs() < 1e-6);

        // MoveWindow preserves span and clamps cleanly to [0, duration].
        let (in_s, out_s, _) =
            TimelineRange::apply_drag_math(4.0, 10.0, 20.0, TimelineHandle::MoveWindow, 0.9, 0.9);
        assert!((in_s - 14.0).abs() < 1e-6);
        assert!((out_s - 20.0).abs() < 1e-6);

        let (in_s, out_s, _) =
            TimelineRange::apply_drag_math(4.0, 10.0, 20.0, TimelineHandle::MoveWindow, -0.9, 0.0);
        assert!((in_s - 0.0).abs() < 1e-6);
        assert!((out_s - 6.0).abs() < 1e-6);

        // Timestamp and duration formatting.
        assert_eq!(format_timestamp(4.24), "00:04.2");
        assert_eq!(format_timestamp(78.6), "01:18.6");
        assert_eq!(format_clip_duration(14.4), "14.4s");
        assert_eq!(format_clip_duration(74.4), "1m 14.4s");
    }
}
