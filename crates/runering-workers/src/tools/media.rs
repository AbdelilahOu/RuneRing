use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::WorkerError;
use crate::runner::JobOutcome;
use crate::save::{path_exists, unique_sibling_path};
use crate::undo::{UndoEntry, UndoStore};

/// Supported audio output formats for extraction and conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioFormat {
    Mp3,
    M4a,
    Wav,
    Flac,
}

impl AudioFormat {
    /// File extension (without leading dot) for this audio format.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::M4a => "m4a",
            Self::Wav => "wav",
            Self::Flac => "flac",
        }
    }

    /// FFmpeg codec and quality arguments for this audio format.
    pub fn codec_args(self) -> &'static [&'static str] {
        match self {
            Self::Mp3 => &["-c:a", "libmp3lame", "-q:a", "2"],
            Self::M4a => &["-c:a", "aac", "-b:a", "192k"],
            Self::Wav => &["-c:a", "pcm_s16le"],
            Self::Flac => &["-c:a", "flac"],
        }
    }
}

/// External `ffmpeg` CLI sidecar runner. Never statically linked.
#[derive(Debug, Clone)]
pub struct FfmpegRunner {
    binary: PathBuf,
}

impl Default for FfmpegRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl FfmpegRunner {
    /// Creates a runner invoking `"ffmpeg"` from `PATH`.
    pub fn new() -> Self {
        Self {
            binary: PathBuf::from("ffmpeg"),
        }
    }

    /// Creates a runner invoking an explicit `ffmpeg` binary path.
    pub fn with_binary(binary: impl Into<PathBuf>) -> Self {
        Self {
            binary: binary.into(),
        }
    }

    /// Returns the configured binary path.
    pub fn binary(&self) -> &Path {
        &self.binary
    }

    /// Returns `true` if the configured `ffmpeg` binary is executable and responds to `-version`.
    pub fn is_available(&self) -> bool {
        Command::new(&self.binary)
            .arg("-version")
            .output()
            .map(|out| out.status.success())
            .unwrap_or(false)
    }

    fn run(&self, args: &[OsString]) -> Result<(), WorkerError> {
        let output = match Command::new(&self.binary).args(args).output() {
            Ok(out) => out,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                return Err(WorkerError::CommandFailed {
                    cmd: self.binary.display().to_string(),
                    status: None,
                    stderr: format!(
                        "`{}` binary not found on PATH; install ffmpeg to use video/audio tools",
                        self.binary.display()
                    ),
                });
            }
            Err(err) => return Err(WorkerError::Io(err)),
        };

        if !output.status.success() {
            return Err(WorkerError::CommandFailed {
                cmd: self.binary.display().to_string(),
                status: output.status.code(),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
            });
        }

        Ok(())
    }

    /// Compresses `input` video with H.264 (`libx264`) at `crf` (0..=51) into `_compressed.mp4`.
    pub fn compress_video(
        &self,
        input: &Path,
        crf: u8,
        undo: &UndoStore,
    ) -> Result<JobOutcome, WorkerError> {
        if crf > 51 {
            return Err(WorkerError::InvalidInput(format!(
                "CRF must be in 0..=51 (got {crf})"
            )));
        }
        ensure_input_exists(input)?;

        let output_path = unique_sibling_path(input, "_compressed", "mp4");
        let crf_str = crf.to_string();
        let args = os_args(&[
            "-y".as_ref(),
            "-i".as_ref(),
            input.as_os_str(),
            "-c:v".as_ref(),
            "libx264".as_ref(),
            "-crf".as_ref(),
            crf_str.as_ref(),
            "-preset".as_ref(),
            "medium".as_ref(),
            "-c:a".as_ref(),
            "aac".as_ref(),
            "-b:a".as_ref(),
            "128k".as_ref(),
            "-movflags".as_ref(),
            "+faststart".as_ref(),
            output_path.as_os_str(),
        ]);

        self.run(&args)?;

        let undo_id = undo.record(&UndoEntry {
            action: format!("Compress video (CRF {crf})"),
            created_outputs: vec![output_path.clone()],
            moved_pairs: vec![],
        })?;

        Ok(JobOutcome {
            summary: format!("Compressed video (CRF {crf})"),
            primary_output: Some(output_path),
            undo_id: Some(undo_id),
        })
    }

    /// Trims `input` media starting at `start_secs` for `duration_secs`, preserving extension
    /// into `_trimmed.<ext>`.
    pub fn trim_media(
        &self,
        input: &Path,
        start_secs: f32,
        duration_secs: f32,
        undo: &UndoStore,
    ) -> Result<JobOutcome, WorkerError> {
        if !start_secs.is_finite() || start_secs < 0.0 {
            return Err(WorkerError::InvalidInput(format!(
                "start_secs must be finite and >= 0.0 (got {start_secs})"
            )));
        }
        if !duration_secs.is_finite() || duration_secs <= 0.0 {
            return Err(WorkerError::InvalidInput(format!(
                "duration_secs must be finite and > 0.0 (got {duration_secs})"
            )));
        }
        ensure_input_exists(input)?;

        let ext = input
            .extension()
            .and_then(OsStr::to_str)
            .filter(|e| !e.is_empty())
            .unwrap_or("mp4");
        let output_path = unique_sibling_path(input, "_trimmed", ext);
        let start_str = format!("{start_secs:.3}");
        let dur_str = format!("{duration_secs:.3}");
        let args = os_args(&[
            "-y".as_ref(),
            "-ss".as_ref(),
            start_str.as_ref(),
            "-i".as_ref(),
            input.as_os_str(),
            "-t".as_ref(),
            dur_str.as_ref(),
            "-c".as_ref(),
            "copy".as_ref(),
            output_path.as_os_str(),
        ]);

        self.run(&args)?;

        let undo_id = undo.record(&UndoEntry {
            action: format!("Trim media ({start_secs:.2}s + {duration_secs:.2}s)"),
            created_outputs: vec![output_path.clone()],
            moved_pairs: vec![],
        })?;

        Ok(JobOutcome {
            summary: format!("Trimmed media ({duration_secs:.2}s from {start_secs:.2}s)"),
            primary_output: Some(output_path),
            undo_id: Some(undo_id),
        })
    }

    /// Converts `input` video to an animated `.gif` using a palettegen/paletteuse filtergraph.
    pub fn video_to_gif(
        &self,
        input: &Path,
        fps: u32,
        width: u32,
        undo: &UndoStore,
    ) -> Result<JobOutcome, WorkerError> {
        if fps == 0 {
            return Err(WorkerError::InvalidInput("fps must be > 0".into()));
        }
        if width == 0 {
            return Err(WorkerError::InvalidInput("width must be > 0".into()));
        }
        ensure_input_exists(input)?;

        let output_path = unique_sibling_path(input, "", "gif");
        let filter = format!(
            "fps={fps},scale={width}:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse"
        );
        let args = os_args(&[
            "-y".as_ref(),
            "-i".as_ref(),
            input.as_os_str(),
            "-vf".as_ref(),
            filter.as_ref(),
            "-loop".as_ref(),
            "0".as_ref(),
            output_path.as_os_str(),
        ]);

        self.run(&args)?;

        let undo_id = undo.record(&UndoEntry {
            action: format!("Convert video to GIF ({fps}fps, {width}px)"),
            created_outputs: vec![output_path.clone()],
            moved_pairs: vec![],
        })?;

        Ok(JobOutcome {
            summary: format!("Converted video to GIF ({fps}fps, {width}px wide)"),
            primary_output: Some(output_path),
            undo_id: Some(undo_id),
        })
    }

    /// Extracts the audio stream from `input` (`-vn`) into `_audio.<ext>`.
    pub fn extract_audio(
        &self,
        input: &Path,
        format: AudioFormat,
        undo: &UndoStore,
    ) -> Result<JobOutcome, WorkerError> {
        ensure_input_exists(input)?;

        let ext = format.extension();
        let output_path = unique_sibling_path(input, "_audio", ext);
        let mut args: Vec<OsString> = vec![
            OsString::from("-y"),
            OsString::from("-i"),
            input.as_os_str().to_os_string(),
            OsString::from("-vn"),
        ];
        args.extend(format.codec_args().iter().map(OsString::from));
        args.push(output_path.as_os_str().to_os_string());

        self.run(&args)?;

        let undo_id = undo.record(&UndoEntry {
            action: format!("Extract audio as {ext}"),
            created_outputs: vec![output_path.clone()],
            moved_pairs: vec![],
        })?;

        Ok(JobOutcome {
            summary: format!("Extracted audio to .{ext}"),
            primary_output: Some(output_path),
            undo_id: Some(undo_id),
        })
    }

    /// Converts an audio file `input` into `format`, saving to `_converted.<ext>`.
    pub fn convert_audio(
        &self,
        input: &Path,
        format: AudioFormat,
        undo: &UndoStore,
    ) -> Result<JobOutcome, WorkerError> {
        ensure_input_exists(input)?;

        let ext = format.extension();
        let output_path = unique_sibling_path(input, "_converted", ext);
        let mut args: Vec<OsString> = vec![
            OsString::from("-y"),
            OsString::from("-i"),
            input.as_os_str().to_os_string(),
        ];
        args.extend(format.codec_args().iter().map(OsString::from));
        args.push(output_path.as_os_str().to_os_string());

        self.run(&args)?;

        let undo_id = undo.record(&UndoEntry {
            action: format!("Convert audio to {ext}"),
            created_outputs: vec![output_path.clone()],
            moved_pairs: vec![],
        })?;

        Ok(JobOutcome {
            summary: format!("Converted audio to .{ext}"),
            primary_output: Some(output_path),
            undo_id: Some(undo_id),
        })
    }

    /// Adjusts playback speed of `input` by `factor` (valid range `0.25..=4.0`) into `_speed.<ext>`.
    pub fn change_media_speed(
        &self,
        input: &Path,
        factor: f32,
        undo: &UndoStore,
    ) -> Result<JobOutcome, WorkerError> {
        if !factor.is_finite() || !(0.25..=4.0).contains(&factor) {
            return Err(WorkerError::InvalidInput(format!(
                "speed factor must be in 0.25..=4.0 (got {factor})"
            )));
        }
        ensure_input_exists(input)?;

        let ext = input
            .extension()
            .and_then(OsStr::to_str)
            .filter(|e| !e.is_empty())
            .unwrap_or("mp4");
        let output_path = unique_sibling_path(input, "_speed", ext);
        let atempo = build_atempo_filter(factor);

        let mut args: Vec<OsString> = vec![
            OsString::from("-y"),
            OsString::from("-i"),
            input.as_os_str().to_os_string(),
        ];

        if !is_audio_only_extension(ext) {
            let pts_scale = 1.0_f64 / f64::from(factor);
            args.push(OsString::from("-vf"));
            args.push(OsString::from(format!("setpts={pts_scale:.6}*PTS")));
        }

        args.push(OsString::from("-af"));
        args.push(OsString::from(atempo));
        args.push(output_path.as_os_str().to_os_string());

        self.run(&args)?;

        let undo_id = undo.record(&UndoEntry {
            action: format!("Change media speed ({factor:.2}x)"),
            created_outputs: vec![output_path.clone()],
            moved_pairs: vec![],
        })?;

        Ok(JobOutcome {
            summary: format!("Changed media speed to {factor:.2}x"),
            primary_output: Some(output_path),
            undo_id: Some(undo_id),
        })
    }
}

/// Compresses `input` video using the default `ffmpeg` binary on `PATH`.
pub fn compress_video(input: &Path, crf: u8, undo: &UndoStore) -> Result<JobOutcome, WorkerError> {
    FfmpegRunner::new().compress_video(input, crf, undo)
}

/// Trims `input` media using the default `ffmpeg` binary on `PATH`.
pub fn trim_media(
    input: &Path,
    start_secs: f32,
    duration_secs: f32,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    FfmpegRunner::new().trim_media(input, start_secs, duration_secs, undo)
}

/// Converts `input` video to an animated `.gif` using the default `ffmpeg` binary on `PATH`.
pub fn video_to_gif(
    input: &Path,
    fps: u32,
    width: u32,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    FfmpegRunner::new().video_to_gif(input, fps, width, undo)
}

/// Extracts audio from `input` using the default `ffmpeg` binary on `PATH`.
pub fn extract_audio(
    input: &Path,
    format: AudioFormat,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    FfmpegRunner::new().extract_audio(input, format, undo)
}

/// Converts audio `input` to `format` using the default `ffmpeg` binary on `PATH`.
pub fn convert_audio(
    input: &Path,
    format: AudioFormat,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    FfmpegRunner::new().convert_audio(input, format, undo)
}

/// Changes playback speed of `input` using the default `ffmpeg` binary on `PATH`.
pub fn change_media_speed(
    input: &Path,
    factor: f32,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    FfmpegRunner::new().change_media_speed(input, factor, undo)
}

fn ensure_input_exists(input: &Path) -> Result<(), WorkerError> {
    if !path_exists(input) {
        return Err(WorkerError::InvalidInput(format!(
            "source media file does not exist: {}",
            input.display()
        )));
    }
    Ok(())
}

fn os_args(parts: &[&OsStr]) -> Vec<OsString> {
    parts.iter().map(|s| s.to_os_string()).collect()
}

fn is_audio_only_extension(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "mp3" | "m4a" | "wav" | "flac" | "aac" | "ogg" | "opus"
    )
}

/// Chains FFmpeg `atempo` filters (each strictly within `0.5..=2.0`) to achieve any factor in `0.25..=4.0`.
fn build_atempo_filter(factor: f32) -> String {
    let mut remaining = f64::from(factor);
    let mut stages = Vec::new();

    while remaining < 0.5 {
        stages.push("atempo=0.5".to_string());
        remaining /= 0.5;
    }
    while remaining > 2.0 {
        stages.push("atempo=2.0".to_string());
        remaining /= 2.0;
    }
    stages.push(format!("atempo={remaining:.6}"));
    stages.join(",")
}
