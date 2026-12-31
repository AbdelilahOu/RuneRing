use std::path::PathBuf;

use rune::shape::{LineCap, Shape};
use rune::{canvas, col, el, row, text, Color, Drag, El, Phase, Pixels, Tx};
use runering_core::{LookConfig, SliceAction};

use crate::features::studios::chrome::{
    filename_label, fit_rect_centered, studio_footer, studio_header,
};
use crate::features::studios::{StudioAction, IMAGE_STUDIO_SIZE};
use crate::ring::accent_to_color;
use crate::ui::theme::{
    active_segment_fill, badge, sheet_bg,
    subtitle, with_sheet_material, HAIRLINE, LABEL_PRIMARY, LABEL_SECONDARY,
    RADIUS_CONTROL, RADIUS_SHEET, SEGMENT_TRACK_BG, SPECULAR_RIM, SYSTEM_BLUE,
    SYSTEM_RED,
};

pub const CROP_STAGE_W: f32 = 600.0;
pub const CROP_STAGE_H: f32 = 342.0;
const MIN_CROP_ORIG_PX: u32 = 16;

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

/// Builds the Cap-inspired GPU vector crop overlay: deep spotlight scrim, adaptive
/// rule-of-thirds grid (brightens while dragging), crisp white border, sculpted L-brackets,
/// and subtle white edge midpoint grips.
pub fn build_crop_overlay_shape(crop: CropRect, w: f32, h: f32, dragging: bool) -> Shape {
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

pub fn render_image_crop_studio<S: 'static>(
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
}
