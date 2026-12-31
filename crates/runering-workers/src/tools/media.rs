use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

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

    /// Removes the audio track from `input` (`-an -c:v copy`) into a non-destructive `_muted.<ext>`.
    pub fn remove_audio(&self, input: &Path, undo: &UndoStore) -> Result<JobOutcome, WorkerError> {
        ensure_input_exists(input)?;

        let ext = input
            .extension()
            .and_then(OsStr::to_str)
            .filter(|e| !e.is_empty())
            .unwrap_or("mp4");
        let output_path = unique_sibling_path(input, "_muted", ext);
        let args = os_args(&[
            "-y".as_ref(),
            "-i".as_ref(),
            input.as_os_str(),
            "-an".as_ref(),
            "-c:v".as_ref(),
            "copy".as_ref(),
            output_path.as_os_str(),
        ]);

        self.run(&args)?;

        let undo_id = undo.record(&UndoEntry {
            action: "Remove audio track".into(),
            created_outputs: vec![output_path.clone()],
            moved_pairs: vec![],
        })?;

        Ok(JobOutcome {
            summary: "Removed audio track".into(),
            primary_output: Some(output_path),
            undo_id: Some(undo_id),
        })
    }

    /// Extracts PNG frames from `input` at `fps` frames per second into a sibling `<stem>_frames/`
    /// folder (`frame_%04d.png`) and records all created PNGs (and folder) in `undo`.
    pub fn save_video_frames(
        &self,
        input: &Path,
        fps: f32,
        undo: &UndoStore,
    ) -> Result<JobOutcome, WorkerError> {
        if !fps.is_finite() || fps <= 0.0 {
            return Err(WorkerError::InvalidInput(format!(
                "fps must be finite and > 0.0 (got {fps})"
            )));
        }
        ensure_input_exists(input)?;

        let frames_dir = unique_sibling_path(input, "_frames", "");
        fs::create_dir_all(&frames_dir)?;

        let pattern = frames_dir.join("frame_%04d.png");
        let filter = format!("fps={fps}");
        let args = os_args(&[
            "-y".as_ref(),
            "-i".as_ref(),
            input.as_os_str(),
            "-vf".as_ref(),
            filter.as_ref(),
            pattern.as_os_str(),
        ]);

        if let Err(err) = self.run(&args) {
            let _ = fs::remove_dir_all(&frames_dir);
            return Err(err);
        }

        let mut created_pngs: Vec<PathBuf> = fs::read_dir(&frames_dir)?
            .filter_map(|e| e.ok().map(|entry| entry.path()))
            .filter(|p| {
                p.extension()
                    .and_then(OsStr::to_str)
                    .map(|e| e.eq_ignore_ascii_case("png"))
                    .unwrap_or(false)
            })
            .collect();
        created_pngs.sort();

        let frame_count = created_pngs.len();
        let mut created_outputs = created_pngs;
        created_outputs.push(frames_dir.clone());

        let undo_id = undo.record(&UndoEntry {
            action: format!("Save video frames ({frame_count} PNGs at {fps} fps)"),
            created_outputs,
            moved_pairs: vec![],
        })?;

        Ok(JobOutcome {
            summary: format!("Saved {frame_count} frame(s) to {}", frames_dir.display()),
            primary_output: Some(frames_dir),
            undo_id: Some(undo_id),
        })
    }

    /// Concatenates `inputs` (at least 2 clips) via FFmpeg's concat demuxer (`-c copy`) into a
    /// non-destructive sibling `_joined.<ext>`, cleaning up the temporary concat list file.
    pub fn join_media_clips(
        &self,
        inputs: &[PathBuf],
        undo: &UndoStore,
    ) -> Result<JobOutcome, WorkerError> {
        if inputs.len() < 2 {
            return Err(WorkerError::InvalidInput(format!(
                "join_media_clips requires at least 2 clips (got {})",
                inputs.len()
            )));
        }
        for path in inputs {
            ensure_input_exists(path)?;
        }

        let ext = inputs[0]
            .extension()
            .and_then(OsStr::to_str)
            .filter(|e| !e.is_empty())
            .unwrap_or("mp4");
        let output_path = unique_sibling_path(&inputs[0], "_joined", ext);

        let mut list_content = String::new();
        for path in inputs {
            let abs = fs::canonicalize(path).unwrap_or_else(|_| path.clone());
            let escaped = abs.to_string_lossy().replace('\'', "'\\''");
            list_content.push_str(&format!("file '{escaped}'\n"));
        }

        let list_path = unique_temp_concat_list();
        fs::write(&list_path, &list_content)?;

        let args = os_args(&[
            "-y".as_ref(),
            "-f".as_ref(),
            "concat".as_ref(),
            "-safe".as_ref(),
            "0".as_ref(),
            "-i".as_ref(),
            list_path.as_os_str(),
            "-c".as_ref(),
            "copy".as_ref(),
            output_path.as_os_str(),
        ]);

        let run_result = self.run(&args);
        let _ = fs::remove_file(&list_path);
        run_result?;

        let undo_id = undo.record(&UndoEntry {
            action: format!("Join {} media clips", inputs.len()),
            created_outputs: vec![output_path.clone()],
            moved_pairs: vec![],
        })?;

        Ok(JobOutcome {
            summary: format!("Joined {} clip(s)", inputs.len()),
            primary_output: Some(output_path),
            undo_id: Some(undo_id),
        })
    }

    /// Crops `input` video to `(width, height)` starting at `(x, y)` via `-vf crop=w:h:x:y`
    /// into a non-destructive sibling `_cropped.<ext>`.
    pub fn crop_video(
        &self,
        input: &Path,
        width: u32,
        height: u32,
        x: u32,
        y: u32,
        undo: &UndoStore,
    ) -> Result<JobOutcome, WorkerError> {
        if width == 0 || height == 0 {
            return Err(WorkerError::InvalidInput(format!(
                "crop dimensions must be non-zero (got {width}x{height})"
            )));
        }
        ensure_input_exists(input)?;

        let ext = input
            .extension()
            .and_then(OsStr::to_str)
            .filter(|e| !e.is_empty())
            .unwrap_or("mp4");
        let output_path = unique_sibling_path(input, "_cropped", ext);
        let filter = format!("crop={width}:{height}:{x}:{y}");
        let args = os_args(&[
            "-y".as_ref(),
            "-i".as_ref(),
            input.as_os_str(),
            "-vf".as_ref(),
            filter.as_ref(),
            "-c:a".as_ref(),
            "copy".as_ref(),
            output_path.as_os_str(),
        ]);

        self.run(&args)?;

        let undo_id = undo.record(&UndoEntry {
            action: format!("Crop video to {width}x{height} at ({x},{y})"),
            created_outputs: vec![output_path.clone()],
            moved_pairs: vec![],
        })?;

        Ok(JobOutcome {
            summary: format!("Cropped video to {width}x{height}"),
            primary_output: Some(output_path),
            undo_id: Some(undo_id),
        })
    }

    /// Probes the total duration (in seconds) of a video or audio file via `ffprobe`
    /// with an `ffmpeg` stderr fallback.
    pub fn probe_media_duration(&self, input: &Path) -> Result<f64, WorkerError> {
        ensure_input_exists(input)?;

        // Try sibling/PATH `ffprobe` first for fast, exact numeric output.
        let ffprobe_bin = sibling_ffprobe_binary(&self.binary);
        if let Ok(out) = Command::new(&ffprobe_bin)
            .args([
                OsStr::new("-v"),
                OsStr::new("error"),
                OsStr::new("-show_entries"),
                OsStr::new("format=duration"),
                OsStr::new("-of"),
                OsStr::new("default=noprint_wrappers=1:nokey=1"),
                input.as_os_str(),
            ])
            .output()
        {
            if out.status.success() {
                if let Ok(secs) = String::from_utf8_lossy(&out.stdout).trim().parse::<f64>() {
                    if secs.is_finite() && secs > 0.0 {
                        return Ok(secs);
                    }
                }
            }
        }

        // Fallback: invoke `ffmpeg -hide_banner -i <input>` and parse `Duration: HH:MM:SS.xx`.
        let out = match Command::new(&self.binary)
            .args([
                OsStr::new("-hide_banner"),
                OsStr::new("-i"),
                input.as_os_str(),
            ])
            .output()
        {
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

        let stderr = String::from_utf8_lossy(&out.stderr);
        if let Some(secs) = parse_ffmpeg_duration(&stderr) {
            return Ok(secs);
        }

        Err(WorkerError::CommandFailed {
            cmd: self.binary.display().to_string(),
            status: out.status.code(),
            stderr: format!(
                "could not determine media duration for {}: {}",
                input.display(),
                stderr.trim()
            ),
        })
    }

    /// Extracts a single decoded RGBA8 video frame near `timestamp_secs`, fitted within
    /// `max_w x max_h` preserving aspect ratio.
    pub fn extract_video_frame_rgba(
        &self,
        input: &Path,
        timestamp_secs: f64,
        max_w: u32,
        max_h: u32,
    ) -> Result<(u32, u32, Vec<u8>), WorkerError> {
        ensure_input_exists(input)?;
        if !timestamp_secs.is_finite() || timestamp_secs < 0.0 {
            return Err(WorkerError::InvalidInput(format!(
                "timestamp_secs must be finite and >= 0.0 (got {timestamp_secs})"
            )));
        }
        if max_w == 0 || max_h == 0 {
            return Err(WorkerError::InvalidInput(format!(
                "frame bounds must be non-zero (got {max_w}x{max_h})"
            )));
        }

        let attempt = |ts: f64| -> Result<Option<(u32, u32, Vec<u8>)>, WorkerError> {
            let ts_str = format!("{:.3}", ts.max(0.0));
            let scale_filter = format!(
                "scale='min({max_w},iw)':'min({max_h},ih)':force_original_aspect_ratio=decrease"
            );
            let out = match Command::new(&self.binary)
                .args([
                    OsStr::new("-v"),
                    OsStr::new("error"),
                    OsStr::new("-ss"),
                    OsStr::new(&ts_str),
                    OsStr::new("-i"),
                    input.as_os_str(),
                    OsStr::new("-frames:v"),
                    OsStr::new("1"),
                    OsStr::new("-vf"),
                    OsStr::new(&scale_filter),
                    OsStr::new("-f"),
                    OsStr::new("image2pipe"),
                    OsStr::new("-vcodec"),
                    OsStr::new("png"),
                    OsStr::new("-"),
                ])
                .output()
            {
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

            if !out.status.success() {
                return Err(WorkerError::CommandFailed {
                    cmd: self.binary.display().to_string(),
                    status: out.status.code(),
                    stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
                });
            }
            if out.stdout.is_empty() {
                return Ok(None);
            }
            let img = image::load_from_memory_with_format(&out.stdout, image::ImageFormat::Png)?;
            let rgba = img.to_rgba8();
            Ok(Some((rgba.width(), rgba.height(), rgba.into_raw())))
        };

        if let Some(frame) = attempt(timestamp_secs)? {
            return Ok(frame);
        }
        // Seeking right at the very end of a stream can yield 0 frames; step back slightly.
        if timestamp_secs > 0.05 {
            if let Some(frame) = attempt((timestamp_secs - 0.15).max(0.0))? {
                return Ok(frame);
            }
        }
        if let Some(frame) = attempt(0.0)? {
            return Ok(frame);
        }

        Err(WorkerError::Image(format!(
            "ffmpeg extracted no video frame from {} at {timestamp_secs:.3}s",
            input.display()
        )))
    }

    /// Extracts `count` evenly spaced compact RGBA thumbnails across `duration_secs` for a
    /// timeline filmstrip.
    pub fn extract_video_filmstrip(
        &self,
        input: &Path,
        duration_secs: f64,
        count: usize,
    ) -> Result<Vec<(u32, u32, Vec<u8>)>, WorkerError> {
        ensure_input_exists(input)?;
        if count == 0 {
            return Err(WorkerError::InvalidInput("count must be > 0".into()));
        }
        if !duration_secs.is_finite() || duration_secs <= 0.0 {
            return Err(WorkerError::InvalidInput(format!(
                "duration_secs must be finite and > 0.0 (got {duration_secs})"
            )));
        }

        let mut frames = Vec::with_capacity(count);
        let mut last_err = None;
        for i in 0..count {
            let frac = (i as f64 + 0.5) / count as f64;
            let ts = (frac * duration_secs).clamp(0.0, (duration_secs - 0.02).max(0.0));
            match self.extract_video_frame_rgba(input, ts, 120, 68) {
                Ok(frame) => frames.push(frame),
                Err(err) => last_err = Some(err),
            }
        }

        if frames.is_empty() {
            return Err(last_err.unwrap_or_else(|| {
                WorkerError::Image("failed to extract any filmstrip frames".into())
            }));
        }
        Ok(frames)
    }

    /// Decodes `input` audio to low-rate mono PCM via `ffmpeg` and computes `bars` normalized
    /// RMS peaks in `[0.0, 1.0]`, returning `(duration_secs, peaks)`.
    pub fn extract_audio_waveform(
        &self,
        input: &Path,
        bars: usize,
    ) -> Result<(f64, Vec<f32>), WorkerError> {
        ensure_input_exists(input)?;
        if bars == 0 {
            return Err(WorkerError::InvalidInput("bars must be > 0".into()));
        }

        let probed_duration = self.probe_media_duration(input).ok();

        const SAMPLE_RATE: f64 = 8000.0;
        let out = match Command::new(&self.binary)
            .args([
                OsStr::new("-v"),
                OsStr::new("error"),
                OsStr::new("-i"),
                input.as_os_str(),
                OsStr::new("-vn"),
                OsStr::new("-ac"),
                OsStr::new("1"),
                OsStr::new("-ar"),
                OsStr::new("8000"),
                OsStr::new("-f"),
                OsStr::new("s16le"),
                OsStr::new("-"),
            ])
            .output()
        {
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

        if !out.status.success() {
            return Err(WorkerError::CommandFailed {
                cmd: self.binary.display().to_string(),
                status: out.status.code(),
                stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
            });
        }

        let sample_count = out.stdout.len() / 2;
        let duration_secs = probed_duration
            .filter(|d| d.is_finite() && *d > 0.0)
            .unwrap_or_else(|| (sample_count as f64 / SAMPLE_RATE).max(0.1));

        if sample_count == 0 {
            return Ok((duration_secs, vec![0.08; bars]));
        }

        let mut rms_values = Vec::with_capacity(bars);
        let mut max_rms = 0.0_f64;
        for b in 0..bars {
            let start = (b * sample_count) / bars;
            let end = (((b + 1) * sample_count) / bars)
                .max(start + 1)
                .min(sample_count);
            let mut sum_sq = 0.0_f64;
            let mut n = 0usize;
            for idx in start..end {
                let lo = out.stdout[idx * 2];
                let hi = out.stdout[idx * 2 + 1];
                let sample = i16::from_le_bytes([lo, hi]) as f64 / 32768.0;
                sum_sq += sample * sample;
                n += 1;
            }
            let rms = if n > 0 {
                (sum_sq / n as f64).sqrt()
            } else {
                0.0
            };
            if rms > max_rms {
                max_rms = rms;
            }
            rms_values.push(rms);
        }

        let norm = max_rms.max(1e-4);
        let peaks = rms_values
            .into_iter()
            .map(|r| {
                let v = (r / norm) as f32;
                if max_rms < 1e-4 {
                    0.06
                } else {
                    v.clamp(0.06, 1.0)
                }
            })
            .collect();

        Ok((duration_secs, peaks))
    }
}

/// Probes media duration (seconds) using the default `ffprobe`/`ffmpeg` binary on `PATH`.
pub fn probe_media_duration(input: &Path) -> Result<f64, WorkerError> {
    FfmpegRunner::new().probe_media_duration(input)
}

/// Extracts a single RGBA8 video frame at `timestamp_secs` fitted inside `max_w x max_h`.
pub fn extract_video_frame_rgba(
    input: &Path,
    timestamp_secs: f64,
    max_w: u32,
    max_h: u32,
) -> Result<(u32, u32, Vec<u8>), WorkerError> {
    FfmpegRunner::new().extract_video_frame_rgba(input, timestamp_secs, max_w, max_h)
}

/// Extracts `count` evenly spaced compact RGBA thumbnails across `duration_secs`.
pub fn extract_video_filmstrip(
    input: &Path,
    duration_secs: f64,
    count: usize,
) -> Result<Vec<(u32, u32, Vec<u8>)>, WorkerError> {
    FfmpegRunner::new().extract_video_filmstrip(input, duration_secs, count)
}

/// Decodes `input` audio to mono PCM and computes `bars` normalized RMS peaks.
pub fn extract_audio_waveform(input: &Path, bars: usize) -> Result<(f64, Vec<f32>), WorkerError> {
    FfmpegRunner::new().extract_audio_waveform(input, bars)
}

fn sibling_ffprobe_binary(ffmpeg_bin: &Path) -> PathBuf {
    if let Some(parent) = ffmpeg_bin.parent().filter(|p| !p.as_os_str().is_empty()) {
        let name = if cfg!(windows) {
            "ffprobe.exe"
        } else {
            "ffprobe"
        };
        parent.join(name)
    } else {
        PathBuf::from("ffprobe")
    }
}

fn parse_ffmpeg_duration(stderr: &str) -> Option<f64> {
    let idx = stderr.find("Duration:")?;
    let rest = stderr[idx + "Duration:".len()..].trim_start();
    let token = rest.split(',').next()?.trim();
    let mut parts = token.split(':');
    let hours: f64 = parts.next()?.parse().ok()?;
    let mins: f64 = parts.next()?.parse().ok()?;
    let secs: f64 = parts.next()?.parse().ok()?;
    let total = hours * 3600.0 + mins * 60.0 + secs;
    if total.is_finite() && total > 0.0 {
        Some(total)
    } else {
        None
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

/// Removes the audio track from `input` using the default `ffmpeg` binary on `PATH`.
pub fn remove_audio(input: &Path, undo: &UndoStore) -> Result<JobOutcome, WorkerError> {
    FfmpegRunner::new().remove_audio(input, undo)
}

/// Extracts PNG frames from `input` at `fps` using the default `ffmpeg` binary on `PATH`.
pub fn save_video_frames(
    input: &Path,
    fps: f32,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    FfmpegRunner::new().save_video_frames(input, fps, undo)
}

/// Joins `inputs` clips using the default `ffmpeg` binary on `PATH`.
pub fn join_media_clips(inputs: &[PathBuf], undo: &UndoStore) -> Result<JobOutcome, WorkerError> {
    FfmpegRunner::new().join_media_clips(inputs, undo)
}

/// Crops `input` video to `(width, height)` at `(x, y)` using the default `ffmpeg` binary on `PATH`.
pub fn crop_video(
    input: &Path,
    width: u32,
    height: u32,
    x: u32,
    y: u32,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    FfmpegRunner::new().crop_video(input, width, height, x, y, undo)
}

fn unique_temp_concat_list() -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "runering-concat-{}-{nanos}-{seq}.txt",
        std::process::id()
    ))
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
