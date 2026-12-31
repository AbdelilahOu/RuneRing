use rune::{col, el, row, text, text_input, Color, El, TextEdit, Tx};
use runering_core::{LookConfig, ToolId};
use runering_workers::tools::images::ImageFormatTarget;
use runering_workers::tools::media::AudioFormat;

use crate::dispatch::ToolParams;
use crate::ring::accent_to_color;
use crate::ui::components::{format_byte_size, format_estimate_readout, truncate_preview};
use crate::ui::theme::{
    active_segment_fill, body, body_semibold, caption, on_accent_label, section_label, sheet_bg,
    subtitle, title, with_sheet_material, CARD_BG, CONTROL_BG, HAIRLINE, LABEL_PRIMARY,
    LABEL_SECONDARY, LABEL_TERTIARY, RADIUS_CARD, RADIUS_CONTROL, RADIUS_PILL,
    RADIUS_SEGMENT_THUMB, RADIUS_SHEET, RADIUS_TRACK, SEGMENT_TRACK_BG, SPECULAR_RIM,
};

/// Interactive actions emitted by the Inline Tool Parameter panel.
#[derive(Clone, Debug, PartialEq)]
pub enum ToolParamsAction {
    SetQuality(u8),
    SetResize(u32, u32),
    SetImageFormat(ImageFormatTarget),
    SetVideoCrf(u8),
    SetTrimDuration(f32),
    SetSpeed(f32),
    SetAudioFormat(AudioFormat),
    Run,
    Cancel,
}

/// State backing the inline `ActivePanel::ToolParams` panel.
pub struct ToolParamsState {
    pub slice_idx: usize,
    pub tool: ToolId,
    pub label: String,
    pub params: ToolParams,
    pub rename_edit: TextEdit,
    pub original_bytes: Option<u64>,
    pub estimated_bytes: Option<u64>,
    pub estimating: bool,
    pub estimate_seq: u64,
}

impl ToolParamsState {
    pub fn new(slice_idx: usize, tool: ToolId, label: String, params: ToolParams) -> Self {
        let initial_rename = match &params {
            ToolParams::FileRename { new_name } => new_name.clone(),
            _ => String::new(),
        };
        Self {
            slice_idx,
            tool,
            label,
            params,
            rename_edit: TextEdit::new(initial_rename),
            original_bytes: None,
            estimated_bytes: None,
            estimating: false,
            estimate_seq: 0,
        }
    }
}

fn tool_params_heading(tool: ToolId, fallback: &str) -> String {
    match tool {
        ToolId::ImageCompress => "Compress Image".to_owned(),
        ToolId::ImageResize => "Resize Image".to_owned(),
        ToolId::ImageConvert => "Convert Image".to_owned(),
        ToolId::VideoCompress => "Compress Video".to_owned(),
        ToolId::VideoTrim => "Trim Video".to_owned(),
        ToolId::AudioTrim => "Trim Audio".to_owned(),
        ToolId::VideoChangeSpeed => "Video Speed".to_owned(),
        ToolId::AudioChangeSpeed => "Audio Speed".to_owned(),
        ToolId::VideoExtractAudio => "Extract Audio".to_owned(),
        ToolId::AudioConvert => "Convert Audio".to_owned(),
        ToolId::FileRename => "Rename File".to_owned(),
        _ => fallback.to_owned(),
    }
}

fn param_segment<S: 'static>(
    key: String,
    label: &'static str,
    active: bool,
    accent: Color,
    action: ToolParamsAction,
    on_action: impl Fn(&mut S, ToolParamsAction, &mut Tx) + Copy + 'static,
) -> El {
    let mut seg = row()
        .key(key)
        .role("button")
        .label(label)
        .grow(1.0)
        .h(30.0)
        .px(6.0)
        .center()
        .radius(RADIUS_SEGMENT_THUMB)
        .on_press(move |s: &mut S, tx: &mut Tx| on_action(s, action.clone(), tx))
        .child(
            text(label)
                .font(if active { body_semibold() } else { body() })
                .color(if active {
                    LABEL_PRIMARY
                } else {
                    LABEL_SECONDARY
                }),
        );
    if active {
        seg = seg
            .fill(active_segment_fill(accent))
            .border(1.0, SPECULAR_RIM);
    }
    seg
}

/// Renders the inline Tool Parameters macOS sheet (`ActivePanel::ToolParams`).
pub fn render_tool_params_panel<S: 'static>(
    tp: &ToolParamsState,
    input_hint: &str,
    look: LookConfig,
    get_rename_edit: fn(&mut S) -> &mut TextEdit,
    on_action: impl Fn(&mut S, ToolParamsAction, &mut Tx) + Copy + 'static,
) -> El {
    let accent = accent_to_color(look.accent);
    let heading = tool_params_heading(tp.tool, &tp.label);
    let subtitle_text = truncate_preview(input_hint, 36);

    let header = row()
        .key("tool-params-header")
        .w_full()
        .center_y()
        .gap(8.0)
        .child(
            col()
                .grow(1.0)
                .gap(2.0)
                .child(
                    text(heading)
                        .key("tool-params-title")
                        .font(title())
                        .color(LABEL_PRIMARY),
                )
                .child(
                    text(subtitle_text)
                        .key("tool-params-subtitle")
                        .font(subtitle())
                        .color(LABEL_SECONDARY),
                ),
        )
        .child(
            row()
                .key("tool-params-close-btn")
                .role("button")
                .label("Close")
                .h(26.0)
                .px(10.0)
                .center()
                .radius(RADIUS_PILL)
                .fill(CONTROL_BG)
                .border(1.0, SPECULAR_RIM)
                .on_press(move |s: &mut S, tx: &mut Tx| on_action(s, ToolParamsAction::Cancel, tx))
                .child(text("Close").font(caption()).color(LABEL_PRIMARY)),
        );

    let body_el = match &tp.params {
        ToolParams::ImageCompress { quality } => {
            let mut q_track = row()
                .key("tp-quality-row")
                .w_full()
                .px(3.0)
                .py(3.0)
                .gap(2.0)
                .radius(RADIUS_TRACK)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE);
            for (q, lbl) in [(60u8, "60"), (75, "75"), (85, "85"), (92, "92")] {
                q_track = q_track.child(param_segment(
                    format!("tp-quality-{q}"),
                    lbl,
                    *quality == q,
                    accent,
                    ToolParamsAction::SetQuality(q),
                    on_action,
                ));
            }

            let estimate_text =
                format_estimate_readout(tp.original_bytes, tp.estimated_bytes, tp.estimating);
            let orig_sub = match tp.original_bytes {
                Some(orig) => format!(
                    "Original {} · Non-destructive sibling output",
                    format_byte_size(orig)
                ),
                None => "Non-destructive sibling output · Undo supported".to_owned(),
            };

            let estimate_card = col()
                .key("tool-params-estimate")
                .w_full()
                .px(14.0)
                .py(12.0)
                .gap(5.0)
                .radius(RADIUS_CARD)
                .fill(CARD_BG)
                .border(1.0, HAIRLINE)
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(8.0)
                        .child(el().size(8.0, 8.0).radius(RADIUS_PILL).fill(accent))
                        .child(
                            text(estimate_text)
                                .key("tool-params-estimate-value")
                                .font(body_semibold())
                                .color(LABEL_PRIMARY),
                        ),
                )
                .child(
                    text(orig_sub)
                        .key("tool-params-estimate-sub")
                        .font(caption())
                        .color(LABEL_SECONDARY),
                );

            col()
                .w_full()
                .gap(12.0)
                .child(
                    col()
                        .w_full()
                        .gap(6.0)
                        .child(
                            text("QUALITY PRESET")
                                .font(section_label())
                                .color(LABEL_SECONDARY),
                        )
                        .child(q_track),
                )
                .child(estimate_card)
        }

        ToolParams::ImageResize { width, height } => {
            let row_top = row()
                .key("tp-resize-row-0")
                .w_full()
                .px(3.0)
                .py(3.0)
                .gap(2.0)
                .radius(RADIUS_TRACK)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE)
                .child(param_segment(
                    "tp-resize-1920x1080".to_owned(),
                    "1920×1080",
                    *width == 1920 && *height == 1080,
                    accent,
                    ToolParamsAction::SetResize(1920, 1080),
                    on_action,
                ))
                .child(param_segment(
                    "tp-resize-1280x720".to_owned(),
                    "1280×720",
                    *width == 1280 && *height == 720,
                    accent,
                    ToolParamsAction::SetResize(1280, 720),
                    on_action,
                ));
            let row_bot = row()
                .key("tp-resize-row-1")
                .w_full()
                .px(3.0)
                .py(3.0)
                .gap(2.0)
                .radius(RADIUS_TRACK)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE)
                .child(param_segment(
                    "tp-resize-1024x1024".to_owned(),
                    "1024×1024",
                    *width == 1024 && *height == 1024,
                    accent,
                    ToolParamsAction::SetResize(1024, 1024),
                    on_action,
                ))
                .child(param_segment(
                    "tp-resize-800x600".to_owned(),
                    "800×600",
                    *width == 800 && *height == 600,
                    accent,
                    ToolParamsAction::SetResize(800, 600),
                    on_action,
                ));

            col()
                .w_full()
                .gap(8.0)
                .child(
                    text("TARGET DIMENSIONS")
                        .font(section_label())
                        .color(LABEL_SECONDARY),
                )
                .child(row_top)
                .child(row_bot)
        }

        ToolParams::ImageConvert { target } => {
            let mut fmt_row = row()
                .key("tp-img-format-row")
                .w_full()
                .px(3.0)
                .py(3.0)
                .gap(2.0)
                .radius(RADIUS_TRACK)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE);
            for (fmt, lbl) in [
                (ImageFormatTarget::Png, "PNG"),
                (ImageFormatTarget::Jpg, "JPG"),
                (ImageFormatTarget::Webp, "WebP"),
            ] {
                fmt_row = fmt_row.child(param_segment(
                    format!("tp-img-fmt-{}", lbl.to_ascii_lowercase()),
                    lbl,
                    *target == fmt,
                    accent,
                    ToolParamsAction::SetImageFormat(fmt),
                    on_action,
                ));
            }
            col()
                .w_full()
                .gap(6.0)
                .child(
                    text("OUTPUT FORMAT")
                        .font(section_label())
                        .color(LABEL_SECONDARY),
                )
                .child(fmt_row)
        }

        ToolParams::VideoCompress { crf } => {
            let mut crf_row = row()
                .key("tp-crf-row")
                .w_full()
                .px(3.0)
                .py(3.0)
                .gap(2.0)
                .radius(RADIUS_TRACK)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE);
            for (val, lbl) in [(22u8, "22 High"), (28, "28 Balanced"), (34, "34 Compact")] {
                crf_row = crf_row.child(param_segment(
                    format!("tp-crf-{val}"),
                    lbl,
                    *crf == val,
                    accent,
                    ToolParamsAction::SetVideoCrf(val),
                    on_action,
                ));
            }
            col()
                .w_full()
                .gap(6.0)
                .child(
                    text("QUALITY PROFILE (H.264 CRF)")
                        .font(section_label())
                        .color(LABEL_SECONDARY),
                )
                .child(crf_row)
        }

        ToolParams::MediaTrim { duration_secs, .. } => {
            let mut dur_row = row()
                .key("tp-trim-row")
                .w_full()
                .px(3.0)
                .py(3.0)
                .gap(2.0)
                .radius(RADIUS_TRACK)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE);
            for (secs, lbl) in [(5.0f32, "5s"), (10.0, "10s"), (30.0, "30s"), (60.0, "60s")] {
                dur_row = dur_row.child(param_segment(
                    format!("tp-trim-{}s", secs as u32),
                    lbl,
                    (*duration_secs - secs).abs() < 0.01,
                    accent,
                    ToolParamsAction::SetTrimDuration(secs),
                    on_action,
                ));
            }
            col()
                .w_full()
                .gap(6.0)
                .child(
                    text("CLIP DURATION")
                        .font(section_label())
                        .color(LABEL_SECONDARY),
                )
                .child(dur_row)
        }

        ToolParams::MediaSpeed { factor } => {
            let mut spd_row = row()
                .key("tp-speed-row")
                .w_full()
                .px(3.0)
                .py(3.0)
                .gap(2.0)
                .radius(RADIUS_TRACK)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE);
            for (val, lbl) in [
                (0.5f32, "0.5×"),
                (0.75, "0.75×"),
                (1.25, "1.25×"),
                (1.5, "1.5×"),
                (2.0, "2.0×"),
            ] {
                spd_row = spd_row.child(param_segment(
                    format!("tp-speed-{}", (val * 100.0).round() as u32),
                    lbl,
                    (*factor - val).abs() < 0.01,
                    accent,
                    ToolParamsAction::SetSpeed(val),
                    on_action,
                ));
            }
            col()
                .w_full()
                .gap(6.0)
                .child(
                    text("PLAYBACK SPEED")
                        .font(section_label())
                        .color(LABEL_SECONDARY),
                )
                .child(spd_row)
        }

        ToolParams::AudioFormat { format } => {
            let mut aud_row = row()
                .key("tp-audio-row")
                .w_full()
                .px(3.0)
                .py(3.0)
                .gap(2.0)
                .radius(RADIUS_TRACK)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, HAIRLINE);
            for (fmt, lbl) in [
                (AudioFormat::Mp3, "MP3"),
                (AudioFormat::M4a, "M4A"),
                (AudioFormat::Wav, "WAV"),
                (AudioFormat::Flac, "FLAC"),
            ] {
                aud_row = aud_row.child(param_segment(
                    format!("tp-audio-{}", lbl.to_ascii_lowercase()),
                    lbl,
                    *format == fmt,
                    accent,
                    ToolParamsAction::SetAudioFormat(fmt),
                    on_action,
                ));
            }
            col()
                .w_full()
                .gap(6.0)
                .child(
                    text("AUDIO FORMAT")
                        .font(section_label())
                        .color(LABEL_SECONDARY),
                )
                .child(aud_row)
        }

        ToolParams::FileRename { .. } => {
            let input_box = el()
                .key("tp-rename-box")
                .w_full()
                .h(38.0)
                .px(12.0)
                .center_y()
                .radius(RADIUS_CONTROL)
                .fill(SEGMENT_TRACK_BG)
                .border(1.0, accent.alpha(0.55))
                .child(
                    text_input(&tp.rename_edit, body())
                        .key("tp-rename-input")
                        .label("New file name")
                        .w_full()
                        .color(LABEL_PRIMARY)
                        .on_edit(get_rename_edit)
                        .on_submit(move |s: &mut S, tx: &mut Tx| {
                            on_action(s, ToolParamsAction::Run, tx)
                        }),
                );

            col()
                .w_full()
                .gap(8.0)
                .child(
                    text("NEW FILE NAME")
                        .font(section_label())
                        .color(LABEL_SECONDARY),
                )
                .child(input_box)
        }

        ToolParams::Default
        | ToolParams::ImageCrop { .. }
        | ToolParams::PdfRedact { .. }
        | ToolParams::FileDest { .. }
        | ToolParams::Transcribe { .. } => col()
            .w_full()
            .child(text("Ready to execute").font(body()).color(LABEL_SECONDARY)),
    };

    let actions = row()
        .key("tool-params-actions")
        .w_full()
        .gap(10.0)
        .child(
            row()
                .key("tool-params-cancel-btn")
                .role("button")
                .label("Cancel")
                .grow(1.0)
                .h(36.0)
                .center()
                .radius(RADIUS_CONTROL)
                .fill(CONTROL_BG)
                .border(1.0, SPECULAR_RIM)
                .on_press(move |s: &mut S, tx: &mut Tx| on_action(s, ToolParamsAction::Cancel, tx))
                .child(text("Cancel").font(body_semibold()).color(LABEL_PRIMARY)),
        )
        .child(
            row()
                .key("tool-params-run-btn")
                .role("button")
                .label("Run")
                .grow(1.0)
                .h(36.0)
                .center()
                .radius(RADIUS_CONTROL)
                .fill(accent)
                .on_press(move |s: &mut S, tx: &mut Tx| on_action(s, ToolParamsAction::Run, tx))
                .child(
                    text("Run")
                        .font(body_semibold())
                        .color(on_accent_label(accent)),
                ),
        );

    let footer = text("Enter to run · Esc to cancel")
        .key("tool-params-footer")
        .font(caption())
        .color(LABEL_TERTIARY);

    col()
        .key("tool-params-panel-frame")
        .w_full()
        .h_full()
        .px(8.0)
        .py(8.0)
        .child(with_sheet_material(
            col()
                .key("tool-params-panel")
                .w_full()
                .px(18.0)
                .py(16.0)
                .gap(12.0)
                .radius(RADIUS_SHEET)
                .fill(sheet_bg(look.material))
                .border(1.0, SPECULAR_RIM)
                .child(header)
                .child(body_el)
                .child(actions)
                .child(footer),
            look.material,
        ))
}
