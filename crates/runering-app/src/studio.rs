//! Cap-inspired Mini Visual Studios for Image Crop, Video Trim, and Audio Trim.
//!
//! All preview decoding, filmstrip frame extraction, waveform peak computation, and final
//! exports run off the UI thread on `WorkerPool` via `studio_inbox` + `ring.update(...)`.

use std::path::PathBuf;

use rune::shape::{FillRule, LineCap, Path, Shape};
use rune::{canvas, col, el, row, text, Color, Drag, El, Phase, Pixels, SurfaceFit, Tx};
use runering_core::{LookConfig, SliceAction};

use crate::apple_theme::{
    active_segment_fill, badge, body_semibold, caption, on_accent_label, section_label, sheet_bg,
    subtitle, title, with_sheet_material, CARD_BG, CONTROL_BG, HAIRLINE, LABEL_PRIMARY,
    LABEL_SECONDARY, LABEL_TERTIARY, RADIUS_CONTROL, RADIUS_PILL, RADIUS_SHEET, SEGMENT_TRACK_BG,
    SPECULAR_RIM, SYSTEM_BLUE, SYSTEM_RED,
};
use crate::icons::slice_icon_el;
use crate::radial::look_renderer::accent_to_color;

// ---------------------------------------------------------------------------
// Studio Dimensions & Constants
// ---------------------------------------------------------------------------

pub const IMAGE_STUDIO_SIZE: (f32, f32) = (640.0, 480.0);
pub const VIDEO_STUDIO_SIZE: (f32, f32) = (640.0, 480.0);
pub const AUDIO_STUDIO_SIZE: (f32, f32) = (560.0, 260.0);

const CROP_STAGE_W: f32 = 600.0;
const CROP_STAGE_H: f32 = 342.0;

const VIDEO_STAGE_W: f32 = 600.0;
const VIDEO_STAGE_H: f32 = 242.0;
const VIDEO_TIMELINE_W: f32 = 580.0;
const VIDEO_TIMELINE_H: f32 = 54.0;

const AUDIO_TIMELINE_W: f32 = 500.0;
const AUDIO_TIMELINE_H: f32 = 64.0;
const RULER_H: f32 = 20.0;

const MIN_CROP_ORIG_PX: u32 = 16;
const MIN_TIMELINE_SPAN_SECS: f64 = 0.2;
const HANDLE_WIDTH_PX: f32 = 14.0;

// ---------------------------------------------------------------------------
// Public Studio Types & Messages
// ---------------------------------------------------------------------------

/// Active Mini Visual Studio opened inside `ActivePanel::Studio`.
#[derive(Clone, Debug)]
pub enum StudioState {
    ImageCrop(ImageCropState),
    VideoTrim(VideoTrimState),
    AudioTrim(AudioTrimState),
}

impl StudioState {
    pub fn panel_size(&self) -> (f32, f32) {
        match self {
            Self::ImageCrop(_) => IMAGE_STUDIO_SIZE,
            Self::VideoTrim(_) => VIDEO_STUDIO_SIZE,
            Self::AudioTrim(_) => AUDIO_STUDIO_SIZE,
        }
    }

    pub fn can_save(&self) -> bool {
        match self {
            Self::ImageCrop(s) => !s.loading && s.error.is_none() && s.orig_w > 0 && s.orig_h > 0,
            Self::VideoTrim(s) => !s.loading && s.error.is_none() && s.timeline.duration_secs > 0.0,
            Self::AudioTrim(s) => !s.loading && s.error.is_none() && s.timeline.duration_secs > 0.0,
        }
    }
}

/// Off-thread worker completions delivered to `AppState::studio_inbox`.
#[derive(Debug)]
pub enum StudioEvent {
    ImagePreview {
        seq: u64,
        result: Result<(u32, u32, u32, u32, Vec<u8>), String>,
    },
    VideoInit {
        seq: u64,
        duration: Result<f64, String>,
        first_frame: Option<(u32, u32, Vec<u8>)>,
        filmstrip: Vec<(u32, u32, Vec<u8>)>,
    },
    VideoFrame {
        seq: u64,
        frame_seq: u64,
        result: Result<(u32, u32, Vec<u8>), String>,
    },
    AudioWaveform {
        seq: u64,
        result: Result<(f64, Vec<f32>), String>,
    },
}

/// Interactive button actions emitted by the Mini Visual Studio UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StudioAction {
    SetAspect(AspectPreset),
    Cancel,
    Save,
}

// ---------------------------------------------------------------------------
// Image Crop Math & State
// ---------------------------------------------------------------------------

/// Aspect ratio lock presets for the Image Crop Studio.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AspectPreset {
    #[default]
    Free,
    Square,
    Wide16x9,
    Classic4x3,
    Vertical9x16,
}

impl AspectPreset {
    pub const ALL: [Self; 5] = [
        Self::Free,
        Self::Square,
        Self::Wide16x9,
        Self::Classic4x3,
        Self::Vertical9x16,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Free => "Free",
            Self::Square => "1:1",
            Self::Wide16x9 => "16:9",
            Self::Classic4x3 => "4:3",
            Self::Vertical9x16 => "9:16",
        }
    }

    /// Target width / height ratio in original image pixels, or `None` for freeform.
    pub fn ratio(self) -> Option<f32> {
        match self {
            Self::Free => None,
            Self::Square => Some(1.0),
            Self::Wide16x9 => Some(16.0 / 9.0),
            Self::Classic4x3 => Some(4.0 / 3.0),
            Self::Vertical9x16 => Some(9.0 / 16.0),
        }
    }
}

/// Normalized crop rectangle in `[0.0, 1.0]` image space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Default for CropRect {
    fn default() -> Self {
        Self {
            x: 0.08,
            y: 0.08,
            w: 0.84,
            h: 0.84,
        }
    }
}

/// Interactive handle on the crop rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CropHandle {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Top,
    Bottom,
    Left,
    Right,
    Move,
}

#[derive(Clone, Copy, Debug)]
pub struct CropDragState {
    pub handle: CropHandle,
    pub start_rect: CropRect,
}

impl CropRect {
    fn min_norm_dims(orig_w: u32, orig_h: u32) -> (f32, f32) {
        let ow = orig_w.max(1) as f32;
        let oh = orig_h.max(1) as f32;
        let min_w = (MIN_CROP_ORIG_PX.min(orig_w.max(1)) as f32 / ow).clamp(0.01, 1.0);
        let min_h = (MIN_CROP_ORIG_PX.min(orig_h.max(1)) as f32 / oh).clamp(0.01, 1.0);
        (min_w, min_h)
    }

    /// Maps normalized crop coordinates into exact original image pixel coordinates `(x, y, w, h)`,
    /// enforcing the `>= 16x16` minimum size guard (clamped to tiny images) and image bounds.
    pub fn to_original_pixels(self, orig_w: u32, orig_h: u32) -> (u32, u32, u32, u32) {
        if orig_w == 0 || orig_h == 0 {
            return (0, 0, 0, 0);
        }
        let min_w = MIN_CROP_ORIG_PX.min(orig_w).max(1);
        let min_h = MIN_CROP_ORIG_PX.min(orig_h).max(1);

        let w = ((self.w.clamp(0.0, 1.0) * orig_w as f32).round() as u32).clamp(min_w, orig_w);
        let h = ((self.h.clamp(0.0, 1.0) * orig_h as f32).round() as u32).clamp(min_h, orig_h);
        let max_x = orig_w.saturating_sub(w);
        let max_y = orig_h.saturating_sub(h);
        let x = ((self.x.clamp(0.0, 1.0) * orig_w as f32).round() as u32).min(max_x);
        let y = ((self.y.clamp(0.0, 1.0) * orig_h as f32).round() as u32).min(max_y);
        (x, y, w, h)
    }

    /// Snaps the crop box centered to `aspect` (in original image pixel aspect space).
    pub fn snap_to_aspect(self, aspect: AspectPreset, orig_w: u32, orig_h: u32) -> Self {
        let Some(target_px_ratio) = aspect.ratio() else {
            return self;
        };
        let ow = orig_w.max(1) as f32;
        let oh = orig_h.max(1) as f32;
        // In normalized coords: (nw * ow) / (nh * oh) = target_px_ratio => nw / nh = target_px_ratio * (oh / ow).
        let norm_ratio = target_px_ratio * (oh / ow);
        let (min_w, min_h) = Self::min_norm_dims(orig_w, orig_h);

        // Fit the largest box with `norm_ratio` inside 0.88 of the image, centered.
        let max_box = 0.88_f32;
        let (mut nw, mut nh) = if norm_ratio >= 1.0 {
            let w = max_box;
            let h = w / norm_ratio;
            (w, h)
        } else {
            let h = max_box;
            let w = h * norm_ratio;
            (w, h)
        };

        // Ensure we don't exceed 1.0 on either axis.
        if nw > 1.0 {
            nw = 1.0;
            nh = nw / norm_ratio;
        }
        if nh > 1.0 {
            nh = 1.0;
            nw = nh * norm_ratio;
        }

        nw = nw.clamp(min_w, 1.0);
        nh = nh.clamp(min_h, 1.0);

        let cx = (self.x + self.w * 0.5).clamp(nw * 0.5, 1.0 - nw * 0.5);
        let cy = (self.y + self.h * 0.5).clamp(nh * 0.5, 1.0 - nh * 0.5);
        Self {
            x: (cx - nw * 0.5).clamp(0.0, 1.0 - nw),
            y: (cy - nh * 0.5).clamp(0.0, 1.0 - nh),
            w: nw,
            h: nh,
        }
    }

    /// Hit-tests a pointer coordinate `(px, py)` in display pixels inside an image of `(disp_w, disp_h)`.
    pub fn hit_test(self, px: f32, py: f32, disp_w: f32, disp_h: f32) -> Option<CropHandle> {
        if disp_w <= 0.0 || disp_h <= 0.0 {
            return None;
        }
        let l = self.x * disp_w;
        let t = self.y * disp_h;
        let r = (self.x + self.w) * disp_w;
        let b = (self.y + self.h) * disp_h;

        let corner_r = 16.0_f32;
        let edge_r = 10.0_f32;

        if (px - l).abs() <= corner_r && (py - t).abs() <= corner_r {
            return Some(CropHandle::TopLeft);
        }
        if (px - r).abs() <= corner_r && (py - t).abs() <= corner_r {
            return Some(CropHandle::TopRight);
        }
        if (px - l).abs() <= corner_r && (py - b).abs() <= corner_r {
            return Some(CropHandle::BottomLeft);
        }
        if (px - r).abs() <= corner_r && (py - b).abs() <= corner_r {
            return Some(CropHandle::BottomRight);
        }
        if py >= t - edge_r && py <= b + edge_r {
            if (px - l).abs() <= edge_r {
                return Some(CropHandle::Left);
            }
            if (px - r).abs() <= edge_r {
                return Some(CropHandle::Right);
            }
        }
        if px >= l - edge_r && px <= r + edge_r {
            if (py - t).abs() <= edge_r {
                return Some(CropHandle::Top);
            }
            if (py - b).abs() <= edge_r {
                return Some(CropHandle::Bottom);
            }
        }
        if px >= l && px <= r && py >= t && py <= b {
            return Some(CropHandle::Move);
        }
        None
    }

    /// Applies a normalized pointer delta `(dnx, dny)` from `start` for `handle`,
    /// respecting `aspect`, `[0.0, 1.0]` image bounds, and minimum `16x16` original pixels.
    pub fn apply_drag(
        start: Self,
        handle: CropHandle,
        dnx: f32,
        dny: f32,
        aspect: AspectPreset,
        orig_w: u32,
        orig_h: u32,
    ) -> Self {
        let (min_w, min_h) = Self::min_norm_dims(orig_w, orig_h);

        if handle == CropHandle::Move {
            let x = (start.x + dnx).clamp(0.0, (1.0 - start.w).max(0.0));
            let y = (start.y + dny).clamp(0.0, (1.0 - start.h).max(0.0));
            return Self {
                x,
                y,
                w: start.w,
                h: start.h,
            };
        }

        let mut left = start.x;
        let mut top = start.y;
        let mut right = start.x + start.w;
        let mut bottom = start.y + start.h;

        match handle {
            CropHandle::TopLeft => {
                left = (start.x + dnx).clamp(0.0, right - min_w);
                top = (start.y + dny).clamp(0.0, bottom - min_h);
            }
            CropHandle::TopRight => {
                right = (start.x + start.w + dnx).clamp(left + min_w, 1.0);
                top = (start.y + dny).clamp(0.0, bottom - min_h);
            }
            CropHandle::BottomLeft => {
                left = (start.x + dnx).clamp(0.0, right - min_w);
                bottom = (start.y + start.h + dny).clamp(top + min_h, 1.0);
            }
            CropHandle::BottomRight => {
                right = (start.x + start.w + dnx).clamp(left + min_w, 1.0);
                bottom = (start.y + start.h + dny).clamp(top + min_h, 1.0);
            }
            CropHandle::Left => {
                left = (start.x + dnx).clamp(0.0, right - min_w);
            }
            CropHandle::Right => {
                right = (start.x + start.w + dnx).clamp(left + min_w, 1.0);
            }
            CropHandle::Top => {
                top = (start.y + dny).clamp(0.0, bottom - min_h);
            }
            CropHandle::Bottom => {
                bottom = (start.y + start.h + dny).clamp(top + min_h, 1.0);
            }
            CropHandle::Move => unreachable!(),
        }

        if let Some(target_px_ratio) = aspect.ratio() {
            let ow = orig_w.max(1) as f32;
            let oh = orig_h.max(1) as f32;
            let norm_ratio = target_px_ratio * (oh / ow);

            let (anchor_x, anchor_y, grow_left, grow_up) = match handle {
                CropHandle::TopLeft => (start.x + start.w, start.y + start.h, true, true),
                CropHandle::TopRight => (start.x, start.y + start.h, false, true),
                CropHandle::BottomLeft => (start.x + start.w, start.y, true, false),
                CropHandle::BottomRight => (start.x, start.y, false, false),
                CropHandle::Left => (start.x + start.w, start.y, true, false),
                CropHandle::Right => (start.x, start.y, false, false),
                CropHandle::Top => (start.x, start.y + start.h, false, true),
                CropHandle::Bottom => (start.x, start.y, false, false),
                CropHandle::Move => unreachable!(),
            };

            let max_w = if grow_left { anchor_x } else { 1.0 - anchor_x };
            let max_h = if grow_up { anchor_y } else { 1.0 - anchor_y };
            let max_w_from_h = max_h * norm_ratio;
            let allowed_w = max_w.min(max_w_from_h).max(min_w);

            let desired_w = match handle {
                CropHandle::Top | CropHandle::Bottom => (bottom - top) * norm_ratio,
                _ => right - left,
            };
            let w = desired_w.clamp(min_w.max(min_h * norm_ratio), allowed_w);
            let h = (w / norm_ratio).clamp(min_h, max_h);
            let w = (h * norm_ratio).min(max_w);

            left = if grow_left { anchor_x - w } else { anchor_x };
            right = left + w;
            top = if grow_up { anchor_y - h } else { anchor_y };
            bottom = top + h;
        }

        Self {
            x: left.clamp(0.0, 1.0),
            y: top.clamp(0.0, 1.0),
            w: (right - left).clamp(min_w, 1.0),
            h: (bottom - top).clamp(min_h, 1.0),
        }
    }
}

/// State for the interactive Image Crop Mini Studio.
#[derive(Clone, Debug)]
pub struct ImageCropState {
    pub seq: u64,
    pub input: PathBuf,
    pub slice_idx: usize,
    pub slice: SliceAction,
    pub loading: bool,
    pub error: Option<String>,
    pub orig_w: u32,
    pub orig_h: u32,
    pub preview_w: u32,
    pub preview_h: u32,
    pub preview_pixels: Option<Pixels>,
    pub crop: CropRect,
    pub aspect: AspectPreset,
    pub drag: Option<CropDragState>,
}

impl ImageCropState {
    pub fn new(seq: u64, input: PathBuf, slice_idx: usize, slice: SliceAction) -> Self {
        Self {
            seq,
            input,
            slice_idx,
            slice,
            loading: true,
            error: None,
            orig_w: 0,
            orig_h: 0,
            preview_w: 0,
            preview_h: 0,
            preview_pixels: None,
            crop: CropRect::default(),
            aspect: AspectPreset::Free,
            drag: None,
        }
    }

    pub fn set_aspect(&mut self, aspect: AspectPreset) {
        self.aspect = aspect;
        if self.orig_w > 0 && self.orig_h > 0 {
            self.crop = self.crop.snap_to_aspect(aspect, self.orig_w, self.orig_h);
        }
    }

    /// Computes `(x, y, w, h)` of the fitted preview image inside the stage box.
    pub fn fitted_image_rect(&self) -> (f32, f32, f32, f32) {
        fit_rect_centered(
            self.preview_w.max(1) as f32,
            self.preview_h.max(1) as f32,
            CROP_STAGE_W,
            CROP_STAGE_H,
        )
    }

    pub fn handle_drag(&mut self, d: &Drag) {
        if self.loading || self.orig_w == 0 || self.orig_h == 0 || d.w <= 0.0 || d.h <= 0.0 {
            return;
        }
        match d.phase {
            Phase::Down => {
                if let Some(handle) = self.crop.hit_test(d.x, d.y, d.w, d.h) {
                    self.drag = Some(CropDragState {
                        handle,
                        start_rect: self.crop,
                    });
                } else {
                    self.drag = None;
                }
            }
            Phase::Move => {
                if let Some(drag) = self.drag {
                    let dnx = (d.x - d.start_x) / d.w;
                    let dny = (d.y - d.start_y) / d.h;
                    self.crop = CropRect::apply_drag(
                        drag.start_rect,
                        drag.handle,
                        dnx,
                        dny,
                        self.aspect,
                        self.orig_w,
                        self.orig_h,
                    );
                }
            }
            Phase::Up => {
                if d.cancelled() {
                    if let Some(drag) = self.drag {
                        self.crop = drag.start_rect;
                    }
                }
                self.drag = None;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Cap-Inspired Blue Range Timeline Math & State (Shared by Video & Audio)
// ---------------------------------------------------------------------------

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
// ---------------------------------------------------------------------------

/// State for the Cap-inspired Video Trim Mini Studio.
#[derive(Clone, Debug)]
pub struct VideoTrimState {
    pub seq: u64,
    pub input: PathBuf,
    pub slice_idx: usize,
    pub slice: SliceAction,
    pub loading: bool,
    pub error: Option<String>,
    pub timeline: TimelineRange,
    pub preview_pixels: Option<Pixels>,
    pub preview_w: u32,
    pub preview_h: u32,
    pub filmstrip: Vec<Pixels>,
    pub frame_req_seq: u64,
    pub frame_in_flight: bool,
    pub pending_frame_ts: Option<f64>,
    pub last_frame_req_at: f64,
}

impl VideoTrimState {
    pub fn new(seq: u64, input: PathBuf, slice_idx: usize, slice: SliceAction) -> Self {
        Self {
            seq,
            input,
            slice_idx,
            slice,
            loading: true,
            error: None,
            timeline: TimelineRange::new(0.0),
            preview_pixels: None,
            preview_w: 0,
            preview_h: 0,
            filmstrip: Vec::new(),
            frame_req_seq: 0,
            frame_in_flight: false,
            pending_frame_ts: None,
            last_frame_req_at: -10.0,
        }
    }
}

/// State for the Cap-inspired Audio Trim Mini Studio.
#[derive(Clone, Debug)]
pub struct AudioTrimState {
    pub seq: u64,
    pub input: PathBuf,
    pub slice_idx: usize,
    pub slice: SliceAction,
    pub loading: bool,
    pub error: Option<String>,
    pub timeline: TimelineRange,
    pub waveform: Vec<f32>,
}

impl AudioTrimState {
    pub fn new(seq: u64, input: PathBuf, slice_idx: usize, slice: SliceAction) -> Self {
        Self {
            seq,
            input,
            slice_idx,
            slice,
            loading: true,
            error: None,
            timeline: TimelineRange::new(0.0),
            waveform: Vec::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Geometry & GPU Vector Shapes
// ---------------------------------------------------------------------------

fn fit_rect_centered(src_w: f32, src_h: f32, box_w: f32, box_h: f32) -> (f32, f32, f32, f32) {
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

/// Builds the Cap-inspired GPU vector crop overlay: deep spotlight scrim, adaptive
/// rule-of-thirds grid (brightens while dragging), crisp white border, sculpted L-brackets,
/// and subtle white edge midpoint grips.
fn build_crop_overlay_shape(crop: CropRect, w: f32, h: f32, dragging: bool) -> Shape {
    let l = (crop.x * w).clamp(0.0, w);
    let t = (crop.y * h).clamp(0.0, h);
    let r = ((crop.x + crop.w) * w).clamp(l, w);
    let b = ((crop.y + crop.h) * h).clamp(t, h);
    let cw = (r - l).max(1.0);
    let ch = (b - t).max(1.0);

    let scrim = Color::BLACK.alpha(0.64);
    let mut shape = Shape::new();

    // 4-part exterior spotlight scrim around the crop rectangle.
    if t > 0.5 {
        shape = shape.rounded_rect([0.0, 0.0, w, t], 0.0, scrim);
    }
    if b < h - 0.5 {
        shape = shape.rounded_rect([0.0, b, w, h - b], 0.0, scrim);
    }
    if l > 0.5 {
        shape = shape.rounded_rect([0.0, t, l, ch], 0.0, scrim);
    }
    if r < w - 0.5 {
        shape = shape.rounded_rect([r, t, w - r, ch], 0.0, scrim);
    }

    // Rule-of-thirds interior hairlines (subtle at rest, clearer while dragging like Cap & iOS Photos).
    let grid = Color::WHITE.alpha(if dragging { 0.38 } else { 0.16 });
    let x1 = l + cw / 3.0;
    let x2 = l + cw * 2.0 / 3.0;
    let y1 = t + ch / 3.0;
    let y2 = t + ch * 2.0 / 3.0;
    shape = shape
        .stroke_with(vec![[x1, t], [x1, b]], false, 0.85, LineCap::Butt, grid)
        .stroke_with(vec![[x2, t], [x2, b]], false, 0.85, LineCap::Butt, grid)
        .stroke_with(vec![[l, y1], [r, y1]], false, 0.85, LineCap::Butt, grid)
        .stroke_with(vec![[l, y2], [r, y2]], false, 0.85, LineCap::Butt, grid);

    // Crisp outer frame border.
    let border_pts = vec![[l, t], [r, t], [r, b], [l, b]];
    shape = shape.stroke_with(
        border_pts,
        true,
        if dragging { 1.6 } else { 1.25 },
        LineCap::Round,
        Color::WHITE.alpha(if dragging { 0.96 } else { 0.85 }),
    );

    // Sculpted white L-bracket corner handles.
    let arm = 16.0_f32.min(cw * 0.32).min(ch * 0.32).max(6.0);
    let stroke_w = 3.2_f32;
    shape = shape
        .stroke_with(
            vec![[l, t + arm], [l, t], [l + arm, t]],
            false,
            stroke_w,
            LineCap::Round,
            Color::WHITE,
        )
        .stroke_with(
            vec![[r - arm, t], [r, t], [r, t + arm]],
            false,
            stroke_w,
            LineCap::Round,
            Color::WHITE,
        )
        .stroke_with(
            vec![[l, b - arm], [l, b], [l + arm, b]],
            false,
            stroke_w,
            LineCap::Round,
            Color::WHITE,
        )
        .stroke_with(
            vec![[r - arm, b], [r, b], [r, b - arm]],
            false,
            stroke_w,
            LineCap::Round,
            Color::WHITE,
        );

    // Sleek white edge midpoint pill grips.
    let grip_len = 16.0_f32.min(cw * 0.22).min(ch * 0.22).max(5.0);
    let mx = (l + r) * 0.5;
    let my = (t + b) * 0.5;
    let grip_col = Color::WHITE.alpha(if dragging { 0.95 } else { 0.78 });
    shape = shape
        .rounded_rect([mx - grip_len * 0.5, t - 1.5, grip_len, 3.0], 1.5, grip_col)
        .rounded_rect([mx - grip_len * 0.5, b - 1.5, grip_len, 3.0], 1.5, grip_col)
        .rounded_rect([l - 1.5, my - grip_len * 0.5, 3.0, grip_len], 1.5, grip_col)
        .rounded_rect([r - 1.5, my - grip_len * 0.5, 3.0, grip_len], 1.5, grip_col);

    shape
}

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
fn render_cap_ruler(range: &TimelineRange, w: f32) -> El {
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
fn build_timeline_overlay_shape(range: &TimelineRange, w: f32, h: f32) -> Shape {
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

/// Builds the GPU vector audio waveform bars behind the Cap-inspired blue range overlay.
fn build_waveform_shape(peaks: &[f32], range: &TimelineRange, w: f32, h: f32) -> Shape {
    let mut shape = Shape::new();
    let count = peaks.len().max(1);
    let pad_x = 8.0_f32;
    let inner_w = (w - pad_x * 2.0).max(1.0);
    let step = inner_w / count as f32;
    let bar_w = (step * 0.56).clamp(2.0, 5.0);
    let max_h = (h - 16.0).max(8.0);
    let cy = h * 0.5;
    let in_f = range.in_frac();
    let out_f = range.out_frac();

    for (i, &peak) in peaks.iter().enumerate() {
        let frac = (i as f32 + 0.5) / count as f32;
        let in_selection = frac >= in_f && frac <= out_f;
        let norm = peak.clamp(0.06, 1.0);
        let bh = (norm * max_h).max(4.0);
        let x = pad_x + i as f32 * step + (step - bar_w) * 0.5;
        let y = cy - bh * 0.5;
        let color = if in_selection {
            LABEL_PRIMARY.alpha(0.92)
        } else {
            LABEL_SECONDARY.alpha(0.42)
        };
        shape = shape.rounded_rect([x, y, bar_w, bh], bar_w * 0.5, color);
    }

    shape
}

// ---------------------------------------------------------------------------
// Studio Sheet Renderers
// ---------------------------------------------------------------------------

/// Renders the active Mini Visual Studio (`ActivePanel::Studio`).
pub fn render_studio_panel<S: 'static>(
    studio: &StudioState,
    look: LookConfig,
    on_action: impl Fn(&mut S, StudioAction, &mut Tx) + Copy + 'static,
    on_crop_drag: impl Fn(&mut S, &Drag, &mut Tx) + Copy + 'static,
    on_timeline_drag: impl Fn(&mut S, &Drag, &mut Tx) + Copy + 'static,
) -> El {
    match studio {
        StudioState::ImageCrop(state) => {
            render_image_crop_studio(state, look, on_action, on_crop_drag)
        }
        StudioState::VideoTrim(state) => {
            render_video_trim_studio(state, look, on_action, on_timeline_drag)
        }
        StudioState::AudioTrim(state) => {
            render_audio_trim_studio(state, look, on_action, on_timeline_drag)
        }
    }
}

fn studio_header<S: 'static>(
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

fn studio_footer<S: 'static>(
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

fn filename_label(path: &std::path::Path) -> String {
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

fn render_image_crop_studio<S: 'static>(
    s: &ImageCropState,
    look: LookConfig,
    on_action: impl Fn(&mut S, StudioAction, &mut Tx) + Copy + 'static,
    on_crop_drag: impl Fn(&mut S, &Drag, &mut Tx) + Copy + 'static,
) -> El {
    let accent = accent_to_color(look.accent);
    let fname = filename_label(&s.input);
    let (_, _, px_w, px_h) = s.crop.to_original_pixels(s.orig_w, s.orig_h);

    // Stage container
    let mut stage = el()
        .key("crop-stage")
        .size(CROP_STAGE_W, CROP_STAGE_H)
        .radius(12.0)
        .fill(Color::srgb(0x0D0D10).alpha(0.96))
        .border(1.0, HAIRLINE)
        .clip_x();

    if s.loading {
        stage = stage.center().child(
            text("Decoding preview…")
                .font(subtitle())
                .color(LABEL_SECONDARY),
        );
    } else if let Some(err) = &s.error {
        stage = stage.center().px(20.0).child(
            text(format!("Could not open image: {err}"))
                .font(subtitle())
                .color(SYSTEM_RED),
        );
    } else if let Some(px) = &s.preview_pixels {
        let (ix, iy, iw, ih) = s.fitted_image_rect();
        let overlay_shape = build_crop_overlay_shape(s.crop, iw, ih, s.drag.is_some());

        stage = stage
            .child(
                el().key("crop-preview-img")
                    .absolute(ix, iy)
                    .size(iw, ih)
                    .pixels(px),
            )
            .child(
                canvas(overlay_shape)
                    .key("crop-overlay-canvas")
                    .absolute(ix, iy)
                    .size(iw, ih)
                    .hit()
                    .on_drag(move |state: &mut S, d: &mut Drag, tx: &mut Tx| {
                        on_crop_drag(state, d, tx);
                    }),
            );
    }

    // Cap-style segmented aspect ratio pills tucked cleanly into the footer
    let mut ratio_pills = row()
        .items_center()
        .gap(3.0)
        .px(3.0)
        .py(3.0)
        .radius(RADIUS_CONTROL)
        .fill(SEGMENT_TRACK_BG)
        .border(1.0, HAIRLINE);
    for preset in AspectPreset::ALL {
        let active = s.aspect == preset;
        ratio_pills = ratio_pills.child(
            el().key(format!("aspect-{}", preset.label()))
                .px(9.0)
                .py(4.0)
                .radius(5.0)
                .fill(if active {
                    active_segment_fill(accent)
                } else {
                    Color::TRANSPARENT
                })
                .border(
                    1.0,
                    if active {
                        SPECULAR_RIM
                    } else {
                        Color::TRANSPARENT
                    },
                )
                .hit()
                .on_press(move |state: &mut S, tx: &mut Tx| {
                    on_action(state, StudioAction::SetAspect(preset), tx);
                })
                .child(text(preset.label()).font(badge()).color(if active {
                    LABEL_PRIMARY
                } else {
                    LABEL_SECONDARY
                })),
        );
    }

    let dim_badge = if s.orig_w > 0 && s.orig_h > 0 {
        Some(format!("{px_w} × {px_h} px"))
    } else {
        None
    };

    let card = col()
        .key("image-crop-studio")
        .size(IMAGE_STUDIO_SIZE.0, IMAGE_STUDIO_SIZE.1)
        .px(20.0)
        .py(18.0)
        .gap(12.0)
        .radius(RADIUS_SHEET)
        .fill(sheet_bg(look.material))
        .border(1.0, SPECULAR_RIM)
        .child(studio_header(
            "crop",
            "Crop Image",
            &fname,
            dim_badge,
            accent,
            on_action,
        ))
        .child(stage)
        .child(studio_footer(
            ratio_pills,
            "Save Crop",
            !s.loading && s.error.is_none() && s.orig_w > 0,
            SYSTEM_BLUE,
            on_action,
        ));

    with_sheet_material(card, look.material)
}

fn render_video_trim_studio<S: 'static>(
    s: &VideoTrimState,
    look: LookConfig,
    on_action: impl Fn(&mut S, StudioAction, &mut Tx) + Copy + 'static,
    on_timeline_drag: impl Fn(&mut S, &Drag, &mut Tx) + Copy + 'static,
) -> El {
    let fname = filename_label(&s.input);

    // Top video preview viewport framed inside Cap's dark matte stage
    let mut stage = el()
        .key("video-trim-stage")
        .size(VIDEO_STAGE_W, VIDEO_STAGE_H)
        .radius(12.0)
        .fill(Color::srgb(0x0D0D10).alpha(0.96))
        .border(1.0, HAIRLINE)
        .clip_x()
        .center();

    if s.loading {
        stage = stage.child(
            text("Loading video preview & filmstrip…")
                .font(subtitle())
                .color(LABEL_SECONDARY),
        );
    } else if let Some(err) = &s.error {
        stage = stage.px(20.0).child(
            text(format!("Could not inspect video: {err}"))
                .font(subtitle())
                .color(SYSTEM_RED),
        );
    } else if let Some(px) = &s.preview_pixels {
        stage = stage.child(
            el().key("video-frame-preview")
                .size(VIDEO_STAGE_W, VIDEO_STAGE_H)
                .pixels_fit(px, SurfaceFit::Fit),
        );
    } else {
        stage = stage.child(
            text("No preview frame available")
                .font(subtitle())
                .color(LABEL_TERTIARY),
        );
    }

    // Cap-inspired recessed dark timeline card: precision time ruler + filmstrip + cobalt blue tape
    let mut track = el()
        .key("video-timeline-track")
        .size(VIDEO_TIMELINE_W, VIDEO_TIMELINE_H)
        .radius(10.0)
        .fill(Color::srgb(0x18181D))
        .border(1.0, HAIRLINE)
        .clip_x();

    if !s.filmstrip.is_empty() {
        let count = s.filmstrip.len();
        let tile_w = VIDEO_TIMELINE_W / count as f32;
        let mut strip_row = row()
            .absolute(0.0, 0.0)
            .size(VIDEO_TIMELINE_W, VIDEO_TIMELINE_H);
        for (i, thumb) in s.filmstrip.iter().enumerate() {
            strip_row = strip_row.child(
                el().key(format!("filmstrip-thumb-{i}"))
                    .size(tile_w, VIDEO_TIMELINE_H)
                    .pixels_fit(thumb, SurfaceFit::Fill),
            );
        }
        track = track.child(strip_row);
    }

    if !s.loading && s.error.is_none() && s.timeline.duration_secs > 0.0 {
        let overlay = build_timeline_overlay_shape(&s.timeline, VIDEO_TIMELINE_W, VIDEO_TIMELINE_H);
        track = track.child(
            canvas(overlay)
                .key("video-timeline-overlay")
                .absolute(0.0, 0.0)
                .size(VIDEO_TIMELINE_W, VIDEO_TIMELINE_H)
                .hit()
                .on_drag(move |state: &mut S, d: &mut Drag, tx: &mut Tx| {
                    on_timeline_drag(state, d, tx);
                }),
        );
    }

    let timeline_card = col()
        .key("video-timeline-card")
        .w(VIDEO_STAGE_W)
        .px(10.0)
        .py(8.0)
        .gap(5.0)
        .radius(12.0)
        .fill(Color::srgb(0x111114).alpha(0.94))
        .border(1.0, HAIRLINE)
        .child(render_cap_ruler(&s.timeline, VIDEO_TIMELINE_W))
        .child(track);

    let dur_badge = if !s.loading && s.timeline.duration_secs > 0.0 {
        Some(format_clip_duration(s.timeline.selected_duration()))
    } else {
        None
    };

    let timestamps = render_timestamp_row(&s.timeline);

    let card = col()
        .key("video-trim-studio")
        .size(VIDEO_STUDIO_SIZE.0, VIDEO_STUDIO_SIZE.1)
        .px(20.0)
        .py(18.0)
        .gap(11.0)
        .radius(RADIUS_SHEET)
        .fill(sheet_bg(look.material))
        .border(1.0, SPECULAR_RIM)
        .child(studio_header(
            "trim",
            "Trim Video",
            &fname,
            dur_badge,
            SYSTEM_BLUE,
            on_action,
        ))
        .child(stage)
        .child(timeline_card)
        .child(studio_footer(
            timestamps,
            "Save Clip",
            !s.loading && s.error.is_none() && s.timeline.duration_secs > 0.0,
            SYSTEM_BLUE,
            on_action,
        ));

    with_sheet_material(card, look.material)
}

fn render_audio_trim_studio<S: 'static>(
    s: &AudioTrimState,
    look: LookConfig,
    on_action: impl Fn(&mut S, StudioAction, &mut Tx) + Copy + 'static,
    on_timeline_drag: impl Fn(&mut S, &Drag, &mut Tx) + Copy + 'static,
) -> El {
    let fname = filename_label(&s.input);

    let mut track = el()
        .key("audio-timeline-track")
        .size(AUDIO_TIMELINE_W, AUDIO_TIMELINE_H)
        .radius(10.0)
        .fill(Color::srgb(0x16161B))
        .border(1.0, HAIRLINE)
        .clip_x();

    if s.loading {
        track = track.center().child(
            text("Analyzing audio waveform…")
                .font(subtitle())
                .color(LABEL_SECONDARY),
        );
    } else if let Some(err) = &s.error {
        track = track.center().px(16.0).child(
            text(format!("Could not read audio: {err}"))
                .font(subtitle())
                .color(SYSTEM_RED),
        );
    } else {
        let wf_shape =
            build_waveform_shape(&s.waveform, &s.timeline, AUDIO_TIMELINE_W, AUDIO_TIMELINE_H);
        let overlay = build_timeline_overlay_shape(&s.timeline, AUDIO_TIMELINE_W, AUDIO_TIMELINE_H);
        track = track
            .child(
                canvas(wf_shape)
                    .key("audio-waveform-canvas")
                    .absolute(0.0, 0.0)
                    .size(AUDIO_TIMELINE_W, AUDIO_TIMELINE_H),
            )
            .child(
                canvas(overlay)
                    .key("audio-timeline-overlay")
                    .absolute(0.0, 0.0)
                    .size(AUDIO_TIMELINE_W, AUDIO_TIMELINE_H)
                    .hit()
                    .on_drag(move |state: &mut S, d: &mut Drag, tx: &mut Tx| {
                        on_timeline_drag(state, d, tx);
                    }),
            );
    }

    let timeline_card = col()
        .key("audio-timeline-card")
        .w(AUDIO_TIMELINE_W + 20.0)
        .px(10.0)
        .py(8.0)
        .gap(5.0)
        .radius(12.0)
        .fill(Color::srgb(0x111114).alpha(0.94))
        .border(1.0, HAIRLINE)
        .child(render_cap_ruler(&s.timeline, AUDIO_TIMELINE_W))
        .child(track);

    let dur_badge = if !s.loading && s.timeline.duration_secs > 0.0 {
        Some(format_clip_duration(s.timeline.selected_duration()))
    } else {
        None
    };

    let timestamps = render_timestamp_row(&s.timeline);

    let card = col()
        .key("audio-trim-studio")
        .size(AUDIO_STUDIO_SIZE.0, AUDIO_STUDIO_SIZE.1)
        .px(20.0)
        .py(18.0)
        .gap(12.0)
        .radius(RADIUS_SHEET)
        .fill(sheet_bg(look.material))
        .border(1.0, SPECULAR_RIM)
        .child(studio_header(
            "trim",
            "Trim Audio",
            &fname,
            dur_badge,
            SYSTEM_BLUE,
            on_action,
        ))
        .child(timeline_card)
        .child(studio_footer(
            timestamps,
            "Save Clip",
            !s.loading && s.error.is_none() && s.timeline.duration_secs > 0.0,
            SYSTEM_BLUE,
            on_action,
        ));

    with_sheet_material(card, look.material)
}

fn render_timestamp_row(range: &TimelineRange) -> El {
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

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_rect_maps_normalized_to_original_pixels_with_min_guard() {
        let rect = CropRect {
            x: 0.25,
            y: 0.5,
            w: 0.5,
            h: 0.25,
        };
        assert_eq!(rect.to_original_pixels(1000, 800), (250, 400, 500, 200));

        // Tiny normalized rect enforces >= 16x16 original pixel minimum.
        let tiny = CropRect {
            x: 0.99,
            y: 0.99,
            w: 0.001,
            h: 0.001,
        };
        let (x, y, w, h) = tiny.to_original_pixels(400, 300);
        assert_eq!(w, 16);
        assert_eq!(h, 16);
        assert!(x + w <= 400);
        assert!(y + h <= 300);
    }

    #[test]
    fn crop_rect_aspect_snap_matches_target_pixel_ratio() {
        let start = CropRect::default();
        let snapped = start.snap_to_aspect(AspectPreset::Square, 1600, 900);
        let (_, _, w, h) = snapped.to_original_pixels(1600, 900);
        assert!(
            (w as i32 - h as i32).abs() <= 2,
            "1:1 crop on 1600x900 should be square, got {w}x{h}"
        );

        let vertical = start.snap_to_aspect(AspectPreset::Vertical9x16, 1600, 900);
        let (_, _, vw, vh) = vertical.to_original_pixels(1600, 900);
        let actual_ratio = vw as f32 / vh as f32;
        assert!(
            (actual_ratio - 9.0 / 16.0).abs() < 0.02,
            "expected 9:16 ratio, got {vw}x{vh} ({actual_ratio})"
        );
    }

    #[test]
    fn crop_drag_move_and_corner_resize_clamp_cleanly() {
        let start = CropRect {
            x: 0.2,
            y: 0.2,
            w: 0.4,
            h: 0.4,
        };

        // Moving far past right/bottom edge clamps within [0, 1] preserving size.
        let moved = CropRect::apply_drag(
            start,
            CropHandle::Move,
            0.9,
            0.9,
            AspectPreset::Free,
            1000,
            1000,
        );
        assert!((moved.x - 0.6).abs() < 1e-4);
        assert!((moved.y - 0.6).abs() < 1e-4);
        assert!((moved.w - 0.4).abs() < 1e-4);
        assert!((moved.h - 0.4).abs() < 1e-4);

        // Resizing bottom-right corner past left/top clamps to minimum 16px.
        let shrunk = CropRect::apply_drag(
            start,
            CropHandle::BottomRight,
            -0.9,
            -0.9,
            AspectPreset::Free,
            1000,
            1000,
        );
        let (_, _, w, h) = shrunk.to_original_pixels(1000, 1000);
        assert_eq!(w, 16);
        assert_eq!(h, 16);

        // Resizing with 1:1 aspect lock keeps pixel aspect ratio locked.
        let locked = CropRect::apply_drag(
            CropRect {
                x: 0.2,
                y: 0.2,
                w: 0.3,
                h: 0.3,
            },
            CropHandle::BottomRight,
            0.25,
            0.05,
            AspectPreset::Square,
            1000,
            1000,
        );
        let (_, _, lw, lh) = locked.to_original_pixels(1000, 1000);
        assert!((lw as i32 - lh as i32).abs() <= 1, "got {lw}x{lh}");
    }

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
