use std::path::PathBuf;

use rune::{canvas, col, el, row, text, Color, Drag, El, Pixels, SurfaceFit, Tx};
use runering_core::{LookConfig, SliceAction};

use crate::features::studios::chrome::{
    filename_label, studio_footer, studio_header,
};
use crate::features::studios::timeline::{
    build_timeline_overlay_shape, format_clip_duration, render_cap_ruler, render_timestamp_row,
    TimelineRange,
};
use crate::features::studios::{StudioAction, VIDEO_STUDIO_SIZE};
use crate::ui::theme::{
    sheet_bg, subtitle, with_sheet_material, HAIRLINE, LABEL_SECONDARY,
    LABEL_TERTIARY, RADIUS_SHEET, SPECULAR_RIM, SYSTEM_BLUE, SYSTEM_RED,
};

pub const VIDEO_STAGE_W: f32 = 600.0;
pub const VIDEO_STAGE_H: f32 = 242.0;
pub const VIDEO_TIMELINE_W: f32 = 580.0;
pub const VIDEO_TIMELINE_H: f32 = 54.0;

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

pub fn render_video_trim_studio<S: 'static>(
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
