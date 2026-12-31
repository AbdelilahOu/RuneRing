//! Cap-inspired Mini Visual Studios for Image Crop, Video Trim, and Audio Trim.
//!
//! All preview decoding, filmstrip frame extraction, waveform peak computation, and final
//! exports run off the UI thread on `WorkerPool` via `studio_inbox` + `ring.update(...)`.

pub mod chrome;
pub mod timeline;

use rune::{Drag, El, Tx};
use runering_core::LookConfig;

use crate::features::audio::trim_studio::{render_audio_trim_studio, AudioTrimState};
use crate::features::images::crop_studio::{
    render_image_crop_studio, AspectPreset, ImageCropState,
};
use crate::features::video::trim_studio::{render_video_trim_studio, VideoTrimState};

pub const IMAGE_STUDIO_SIZE: (f32, f32) = (640.0, 480.0);
pub const VIDEO_STUDIO_SIZE: (f32, f32) = (640.0, 480.0);
pub const AUDIO_STUDIO_SIZE: (f32, f32) = (560.0, 260.0);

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
