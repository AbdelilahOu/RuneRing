use std::path::PathBuf;

use rune::shape::Shape;
use rune::{canvas, col, el, text, Color, Drag, El, Tx};
use runering_core::{LookConfig, SliceAction};

use crate::features::studios::chrome::{filename_label, studio_footer, studio_header};
use crate::features::studios::timeline::{
    build_timeline_overlay_shape, format_clip_duration, render_cap_ruler, render_timestamp_row,
    TimelineRange,
};
use crate::features::studios::{StudioAction, AUDIO_STUDIO_SIZE};
use crate::ui::theme::{
    sheet_bg, subtitle, with_sheet_material, HAIRLINE, LABEL_PRIMARY,
    LABEL_SECONDARY, RADIUS_SHEET, SPECULAR_RIM, SYSTEM_BLUE, SYSTEM_RED,
};

pub const AUDIO_TIMELINE_W: f32 = 500.0;
pub const AUDIO_TIMELINE_H: f32 = 64.0;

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

/// Builds the GPU vector audio waveform bars behind the Cap-inspired blue range overlay.
pub fn build_waveform_shape(peaks: &[f32], range: &TimelineRange, w: f32, h: f32) -> Shape {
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


pub fn render_audio_trim_studio<S: 'static>(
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
