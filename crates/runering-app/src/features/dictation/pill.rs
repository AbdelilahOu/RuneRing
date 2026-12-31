use rune::shape::Shape;
use rune::{canvas, el, row, text, Color, El, Tx};
use runering_core::LookConfig;

use crate::ring::accent_to_color;
use crate::ui::theme::{
    badge, body_semibold, on_accent_label, sheet_bg, with_sheet_material, CONTROL_BG, HAIRLINE,
    LABEL_PRIMARY, LABEL_SECONDARY, RADIUS_PILL, SPECULAR_RIM, SYSTEM_RED,
};

/// Interactive actions emitted by the compact Live Dictation pill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DictationPillAction {
    Finish,
    Cancel,
}

const WAVEFORM_W: f32 = 160.0;
const WAVEFORM_H: f32 = 28.0;

fn build_dictation_waveform_shape(
    levels: &[f32],
    scroll_phase: f32,
    now: f64,
    transcribing: bool,
    accent: Color,
) -> Shape {
    // Hex & iOS WhatsApp proportions: 5 px pitch (2.6 px rounded sticks, 2.4 px gap),
    // calm 8 bars/sec leftward glide with smooth edge fade-out on the left and bloom-in on the right.
    let bar_count = 32usize;
    let bar_w = 2.6_f32;
    let pitch = 5.0_f32;
    let cy = WAVEFORM_H * 0.5;
    let min_h = 3.0_f32;
    let max_h = WAVEFORM_H - 4.0;
    let t = now as f32;
    let shift_x = if transcribing {
        0.0
    } else {
        scroll_phase.clamp(0.0, 1.0) * pitch
    };

    let mut shape = Shape::new();
    for i in 0..bar_count {
        // Right-aligned bars gliding smoothly leftward by `shift_x`.
        let x = WAVEFORM_W - (bar_count - i) as f32 * pitch + (pitch - bar_w) * 0.5 - shift_x;
        if x + bar_w < 0.0 || x > WAVEFORM_W {
            continue;
        }

        // Smooth edge opacity fade (inspired by Hex's `fade.left` & WhatsApp iOS).
        let left_fade = (x / 24.0).clamp(0.0, 1.0);
        let right_fade = ((WAVEFORM_W - (x + bar_w)) / 10.0).clamp(0.0, 1.0);
        let edge_fade = left_fade * right_fade;
        if edge_fade <= 0.01 {
            continue;
        }

        let (norm, color) = if transcribing {
            // Calm, unhurried traveling shimmer while TinyASR decodes speech.
            let phase = t * 3.0 - i as f32 * 0.28;
            let wave = (phase.sin() * 0.5 + 0.5).powf(1.6);
            let h_norm = 0.12 + wave * 0.62;
            let alpha = (0.30 + wave * 0.64) * edge_fade;
            (h_norm, accent.alpha(alpha))
        } else {
            let raw = levels.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            // Smoothly bloom the newest bar on the right edge as it enters.
            let entry_ease = if i + 1 == bar_count {
                scroll_phase.clamp(0.15, 1.0).powf(0.55)
            } else {
                1.0
            };
            let h_norm = (raw * entry_ease).clamp(0.0, 1.0);
            let alpha = (0.34 + h_norm * 0.64) * edge_fade;
            (h_norm, LABEL_PRIMARY.alpha(alpha))
        };

        let bar_h = min_h + norm * (max_h - min_h);
        let y = cy - bar_h * 0.5;
        shape = shape.rounded_rect([x, y, bar_w, bar_h], bar_w * 0.5, color);
    }
    shape
}

fn build_recording_dot_shape(now: f64, transcribing: bool, accent: Color) -> Shape {
    let size = 16.0_f32;
    let cx = size * 0.5;
    let cy = size * 0.5;
    // Calm ~2.6s breathing pulse matching iOS WhatsApp / Voice Memos.
    let pulse = ((now as f32 * 2.4).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
    let base = if transcribing { accent } else { SYSTEM_RED };
    let halo_r = 4.4 + pulse * 2.6;
    let halo_alpha = if transcribing {
        0.14 + pulse * 0.16
    } else {
        0.12 + pulse * 0.24
    };
    let core_r = 3.3 + pulse * 0.35;

    Shape::new()
        .rounded_rect(
            [cx - halo_r, cy - halo_r, halo_r * 2.0, halo_r * 2.0],
            halo_r,
            base.alpha(halo_alpha),
        )
        .rounded_rect(
            [cx - core_r, cy - core_r, core_r * 2.0, core_r * 2.0],
            core_r,
            base,
        )
}

/// Renders the compact iOS WhatsApp / Hex-inspired animated Live Dictation waveform pill:
/// calm pulsing red dot + elapsed timer + smoothly gliding waveform sticks + minimal icon buttons.
pub fn render_dictation_pill<S: 'static>(
    elapsed_secs: u64,
    now: f64,
    levels: &[f32],
    scroll_phase: f32,
    transcribing: bool,
    look: LookConfig,
    on_action: impl Fn(&mut S, DictationPillAction, &mut Tx) + Copy + 'static,
) -> El {
    let accent = accent_to_color(look.accent);
    let mins = elapsed_secs / 60;
    let secs = elapsed_secs % 60;
    let timer_text = format!("{mins}:{secs:02}");

    let mut pill = row()
        .key("dictation-pill")
        .w_full()
        .h(46.0)
        .px(12.0)
        .gap(9.0)
        .center_y()
        .radius(RADIUS_PILL)
        .fill(sheet_bg(look.material))
        .border(1.0, SPECULAR_RIM)
        .child(
            canvas(build_recording_dot_shape(now, transcribing, accent))
                .key("dictation-dot")
                .size(16.0, 16.0),
        )
        .child(
            text(timer_text)
                .key("dictation-status")
                .font(body_semibold())
                .color(LABEL_PRIMARY),
        )
        .child(
            el().key("dictation-wave-wrap")
                .grow(1.0)
                .h(WAVEFORM_H)
                .center()
                .clip_x()
                .child(
                    canvas(build_dictation_waveform_shape(
                        levels,
                        scroll_phase,
                        now,
                        transcribing,
                        accent,
                    ))
                    .key("dictation-waveform")
                    .size(WAVEFORM_W, WAVEFORM_H),
                ),
        );

    if !transcribing {
        pill = pill
            .child(
                row()
                    .key("dictation-cancel-btn")
                    .role("button")
                    .label("Cancel dictation")
                    .size(24.0, 24.0)
                    .center()
                    .radius(RADIUS_PILL)
                    .fill(CONTROL_BG)
                    .border(1.0, HAIRLINE)
                    .on_press(move |s: &mut S, tx: &mut Tx| {
                        on_action(s, DictationPillAction::Cancel, tx)
                    })
                    .child(text("×").font(body_semibold()).color(LABEL_SECONDARY)),
            )
            .child(
                row()
                    .key("dictation-done-btn")
                    .role("button")
                    .label("Finish dictation")
                    .size(24.0, 24.0)
                    .center()
                    .radius(RADIUS_PILL)
                    .fill(accent)
                    .on_press(move |s: &mut S, tx: &mut Tx| {
                        on_action(s, DictationPillAction::Finish, tx)
                    })
                    .child(text("✓").font(badge()).color(on_accent_label(accent))),
            );
    }

    el().key("dictation-pill-frame")
        .w_full()
        .h_full()
        .px(6.0)
        .py(4.0)
        .center()
        .child(with_sheet_material(pill, look.material))
}
