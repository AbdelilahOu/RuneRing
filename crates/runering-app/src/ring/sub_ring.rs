use std::collections::HashMap;
use std::path::PathBuf;

use runering_core::{SliceAction, SliceKind, ToolId};
use runering_workers::TranscribeOutputMode;

use crate::dispatch::ToolParams;

/// A single radial option inside a nested tool sub-ring (click to execute immediately).
#[derive(Clone, Debug)]
pub struct SubRingOption {
    pub params: ToolParams,
    pub preview: String,
}

/// Active nested radial sub-ring replacing modal dialogs for parameterized ring actions.
#[derive(Clone, Debug)]
pub struct ActiveSubRing {
    pub parent_slice_idx: usize,
    pub tool: ToolId,
    pub title: String,
    pub slices: Vec<SliceAction>,
    pub options: Vec<SubRingOption>,
    pub estimate_cache: HashMap<u8, Result<u64, String>>,
    pub original_bytes: Option<u64>,
    pub estimate_seq: u64,
    pub in_flight_quality: Option<u8>,
}

pub fn format_compact_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn sub_ring_option(
    id: &str,
    label: &str,
    icon: &str,
    tool: ToolId,
    digit: u8,
    params: ToolParams,
    preview: impl Into<String>,
) -> (SliceAction, SubRingOption) {
    (
        SliceAction {
            id: id.to_owned(),
            label: label.to_owned(),
            icon: icon.to_owned(),
            kind: SliceKind::BuiltIn(tool),
            hotkey_digit: Some(digit),
        },
        SubRingOption {
            params,
            preview: preview.into(),
        },
    )
}

pub fn build_sub_ring_for_tool(
    parent_slice_idx: usize,
    tool: ToolId,
    label: &str,
    inputs: &[PathBuf],
) -> Option<ActiveSubRing> {
    use runering_workers::tools::images::ImageFormatTarget;
    use runering_workers::tools::media::AudioFormat;

    let pairs: Vec<(SliceAction, SubRingOption)> = match tool {
        ToolId::ImageCompress => vec![
            sub_ring_option(
                "sub-q60",
                "60%",
                "compress",
                tool,
                1,
                ToolParams::ImageCompress { quality: 60 },
                "60% quality · Smallest file",
            ),
            sub_ring_option(
                "sub-q75",
                "75%",
                "compress",
                tool,
                2,
                ToolParams::ImageCompress { quality: 75 },
                "75% quality · Balanced",
            ),
            sub_ring_option(
                "sub-q85",
                "85%",
                "compress",
                tool,
                3,
                ToolParams::ImageCompress { quality: 85 },
                "85% quality · High quality",
            ),
            sub_ring_option(
                "sub-q95",
                "95%",
                "compress",
                tool,
                4,
                ToolParams::ImageCompress { quality: 95 },
                "95% quality · Near lossless",
            ),
        ],
        ToolId::ImageConvert => vec![
            sub_ring_option(
                "sub-fmt-png",
                "PNG",
                "convert",
                tool,
                1,
                ToolParams::ImageConvert {
                    target: ImageFormatTarget::Png,
                },
                "Convert image to lossless PNG",
            ),
            sub_ring_option(
                "sub-fmt-jpg",
                "JPG",
                "convert",
                tool,
                2,
                ToolParams::ImageConvert {
                    target: ImageFormatTarget::Jpg,
                },
                "Convert image to compact JPG",
            ),
            sub_ring_option(
                "sub-fmt-webp",
                "WebP",
                "convert",
                tool,
                3,
                ToolParams::ImageConvert {
                    target: ImageFormatTarget::Webp,
                },
                "Convert image to modern WebP",
            ),
        ],
        ToolId::ImageResize => vec![
            sub_ring_option(
                "sub-res-640",
                "640px",
                "resize",
                tool,
                1,
                ToolParams::ImageResize {
                    width: 640,
                    height: 360,
                },
                "Resize to 640 × 360 · Compact",
            ),
            sub_ring_option(
                "sub-res-1280",
                "1280px",
                "resize",
                tool,
                2,
                ToolParams::ImageResize {
                    width: 1280,
                    height: 720,
                },
                "Resize to 1280 × 720 · HD",
            ),
            sub_ring_option(
                "sub-res-1920",
                "1920px",
                "resize",
                tool,
                3,
                ToolParams::ImageResize {
                    width: 1920,
                    height: 1080,
                },
                "Resize to 1920 × 1080 · Full HD",
            ),
            sub_ring_option(
                "sub-res-2560",
                "2560px",
                "resize",
                tool,
                4,
                ToolParams::ImageResize {
                    width: 2560,
                    height: 1440,
                },
                "Resize to 2560 × 1440 · QHD",
            ),
        ],
        ToolId::VideoCompress => vec![
            sub_ring_option(
                "sub-crf-32",
                "Small",
                "compress",
                tool,
                1,
                ToolParams::VideoCompress { crf: 32 },
                "CRF 32 · Smallest file size",
            ),
            sub_ring_option(
                "sub-crf-28",
                "Balanced",
                "compress",
                tool,
                2,
                ToolParams::VideoCompress { crf: 28 },
                "CRF 28 · Balanced quality & size",
            ),
            sub_ring_option(
                "sub-crf-22",
                "High",
                "compress",
                tool,
                3,
                ToolParams::VideoCompress { crf: 22 },
                "CRF 22 · High visual quality",
            ),
            sub_ring_option(
                "sub-crf-18",
                "Best",
                "compress",
                tool,
                4,
                ToolParams::VideoCompress { crf: 18 },
                "CRF 18 · Visually lossless",
            ),
        ],
        ToolId::VideoChangeSpeed | ToolId::AudioChangeSpeed => vec![
            sub_ring_option(
                "sub-spd-05",
                "0.5×",
                "speed",
                tool,
                1,
                ToolParams::MediaSpeed { factor: 0.5 },
                "0.5× · Half speed (slow-mo)",
            ),
            sub_ring_option(
                "sub-spd-075",
                "0.75×",
                "speed",
                tool,
                2,
                ToolParams::MediaSpeed { factor: 0.75 },
                "0.75× · Slightly slower",
            ),
            sub_ring_option(
                "sub-spd-125",
                "1.25×",
                "speed",
                tool,
                3,
                ToolParams::MediaSpeed { factor: 1.25 },
                "1.25× · Slightly faster",
            ),
            sub_ring_option(
                "sub-spd-15",
                "1.5×",
                "speed",
                tool,
                4,
                ToolParams::MediaSpeed { factor: 1.5 },
                "1.5× · Fast playback",
            ),
            sub_ring_option(
                "sub-spd-20",
                "2.0×",
                "speed",
                tool,
                5,
                ToolParams::MediaSpeed { factor: 2.0 },
                "2.0× · Double speed",
            ),
        ],
        ToolId::VideoExtractAudio | ToolId::AudioConvert => vec![
            sub_ring_option(
                "sub-aud-mp3",
                "MP3",
                "audio",
                tool,
                1,
                ToolParams::AudioFormat {
                    format: AudioFormat::Mp3,
                },
                "Export audio as MP3",
            ),
            sub_ring_option(
                "sub-aud-m4a",
                "M4A",
                "audio",
                tool,
                2,
                ToolParams::AudioFormat {
                    format: AudioFormat::M4a,
                },
                "Export audio as AAC M4A",
            ),
            sub_ring_option(
                "sub-aud-wav",
                "WAV",
                "audio",
                tool,
                3,
                ToolParams::AudioFormat {
                    format: AudioFormat::Wav,
                },
                "Export uncompressed WAV",
            ),
            sub_ring_option(
                "sub-aud-flac",
                "FLAC",
                "audio",
                tool,
                4,
                ToolParams::AudioFormat {
                    format: AudioFormat::Flac,
                },
                "Export lossless FLAC",
            ),
        ],
        ToolId::AudioTranscribe => vec![
            sub_ring_option(
                "sub-transcribe-copy",
                "Copy",
                "copy-path",
                tool,
                1,
                ToolParams::Transcribe {
                    mode: TranscribeOutputMode::CopyText,
                },
                "Transcribe & copy clean text",
            ),
            sub_ring_option(
                "sub-transcribe-txt",
                ".txt",
                "pdf-text",
                tool,
                2,
                ToolParams::Transcribe {
                    mode: TranscribeOutputMode::TxtFile,
                },
                "Save <name>_transcript.txt",
            ),
            sub_ring_option(
                "sub-transcribe-srt",
                ".srt",
                "captions",
                tool,
                3,
                ToolParams::Transcribe {
                    mode: TranscribeOutputMode::SrtFile,
                },
                "Save <name>.srt subtitles",
            ),
        ],
        _ => return None,
    };

    let (slices, options): (Vec<_>, Vec<_>) = pairs.into_iter().unzip();
    let original_bytes = inputs
        .first()
        .and_then(|p| std::fs::metadata(p).ok())
        .map(|m| m.len());

    Some(ActiveSubRing {
        parent_slice_idx,
        tool,
        title: label.to_owned(),
        slices,
        options,
        estimate_cache: HashMap::new(),
        original_bytes,
        estimate_seq: 0,
        in_flight_quality: None,
    })
}
