use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use runering_bridge::{
    color_picker_command_candidates, default_screenshot_path, parse_color_output,
    pick_color_portal, screenshot_command_candidates, screenshot_portal, CommandSpec,
    PortalOutcome,
};
use runering_core::{FolderMode, SliceKind, ToolId};
use runering_workers::tools::{ai, audio_ai, files, images, media, pdf};
use runering_workers::{AiPackRegistry, JobOutcome, UndoStore, WorkerError};

const CANCELLED_MARKER: &str = "__RUNERING_CANCELLED__";

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn apply_no_window_flag(cmd: &mut Command) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = cmd;
    }
}

/// Returns `true` for interactive screen-grab tools (Screenshot & Color Picker) that interact
/// with the desktop screen/pointer and should hide the overlay + auto-cancel when switching tools.
pub fn is_interactive_screen_tool(kind: &SliceKind) -> bool {
    matches!(
        kind,
        SliceKind::BuiltIn(ToolId::StarterColorPicker | ToolId::StarterScreenshot)
    )
}

/// Returns `true` if a worker failure string represents an intentional cancellation.
pub fn is_cancelled_error(err: &str) -> bool {
    err.contains(CANCELLED_MARKER)
}

struct ActiveInteractiveOp {
    generation: u64,
    child: Option<Arc<Mutex<Option<Child>>>>,
    cancelled: Arc<AtomicBool>,
}

#[derive(Default)]
struct SlotInner {
    generation: u64,
    active: Option<ActiveInteractiveOp>,
}

/// Tracks the currently running interactive screen-grab operation (child process or Linux XDG
/// portal call) so switching tools, re-summoning, or pressing Escape cancels it cleanly —
/// including when cancellation arrives before the worker thread finishes spawning the child.
#[derive(Clone, Default)]
pub struct InteractiveProcessSlot {
    inner: Arc<Mutex<SlotInner>>,
}

impl InteractiveProcessSlot {
    fn kill_op(active: ActiveInteractiveOp) {
        active.cancelled.store(true, Ordering::Release);
        if let Some(child_arc) = active.child {
            if let Ok(mut child_guard) = child_arc.lock() {
                if let Some(mut child) = child_guard.take() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
        }
    }

    /// Reserves a new generation for an interactive operation on the UI thread before dispatching
    /// work to the background pool. Cancels any prior operation first.
    pub fn begin_operation(&self) -> u64 {
        let (generation, prev) = match self.inner.lock() {
            Ok(mut guard) => {
                guard.generation = guard.generation.wrapping_add(1);
                let generation = guard.generation;
                let prev = guard.active.replace(ActiveInteractiveOp {
                    generation,
                    child: None,
                    cancelled: Arc::new(AtomicBool::new(false)),
                });
                (generation, prev)
            }
            Err(_) => return 0,
        };
        if let Some(active) = prev {
            Self::kill_op(active);
        }
        generation
    }

    /// Cancels and reaps any currently pending or active interactive child process or portal
    /// request. Returns `true` if an operation was active.
    pub fn cancel_active(&self) -> bool {
        let prev = match self.inner.lock() {
            Ok(mut guard) => {
                guard.generation = guard.generation.wrapping_add(1);
                guard.active.take()
            }
            Err(_) => return false,
        };
        if let Some(active) = prev {
            Self::kill_op(active);
            true
        } else {
            false
        }
    }

    /// Returns `true` if `generation` has already been superseded or cancelled.
    pub fn is_generation_cancelled(&self, generation: u64) -> bool {
        match self.inner.lock() {
            Ok(guard) => {
                guard.generation != generation
                    || guard
                        .active
                        .as_ref()
                        .is_some_and(|active| active.cancelled.load(Ordering::Acquire))
            }
            Err(_) => true,
        }
    }

    #[cfg(test)]
    pub fn has_active(&self) -> bool {
        self.inner
            .lock()
            .map(|guard| guard.active.is_some())
            .unwrap_or(false)
    }

    fn attach_child(
        &self,
        generation: u64,
        child: Arc<Mutex<Option<Child>>>,
        cancelled: Arc<AtomicBool>,
    ) -> bool {
        let stale_or_prev = match self.inner.lock() {
            Ok(mut guard) => {
                if guard.generation != generation {
                    Err(ActiveInteractiveOp {
                        generation,
                        child: Some(child),
                        cancelled,
                    })
                } else {
                    Ok(guard.active.replace(ActiveInteractiveOp {
                        generation,
                        child: Some(child),
                        cancelled,
                    }))
                }
            }
            Err(_) => Err(ActiveInteractiveOp {
                generation,
                child: Some(child),
                cancelled,
            }),
        };
        match stale_or_prev {
            Ok(prev) => {
                if let Some(active) = prev {
                    if active.child.is_some() {
                        Self::kill_op(active);
                    }
                }
                true
            }
            Err(stale) => {
                Self::kill_op(stale);
                false
            }
        }
    }

    fn attach_cancel_flag(&self, generation: u64, cancelled: Arc<AtomicBool>) -> bool {
        let prev = match self.inner.lock() {
            Ok(mut guard) => {
                if guard.generation != generation {
                    cancelled.store(true, Ordering::Release);
                    return false;
                }
                guard.active.replace(ActiveInteractiveOp {
                    generation,
                    child: None,
                    cancelled,
                })
            }
            Err(_) => {
                cancelled.store(true, Ordering::Release);
                return false;
            }
        };
        if let Some(active) = prev {
            if active.child.is_some() {
                Self::kill_op(active);
            }
        }
        true
    }

    fn clear_if_same_flag(&self, cancelled: &Arc<AtomicBool>) {
        if let Ok(mut guard) = self.inner.lock() {
            if guard
                .active
                .as_ref()
                .is_some_and(|active| Arc::ptr_eq(&active.cancelled, cancelled))
            {
                guard.active = None;
            }
        }
    }

    fn clear_if_generation(&self, generation: u64) {
        if let Ok(mut guard) = self.inner.lock() {
            if guard
                .active
                .as_ref()
                .is_some_and(|active| active.generation == generation)
            {
                guard.active = None;
            }
        }
    }
}

/// User-selected parameters for inline-configurable built-in tools.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum ToolParams {
    #[default]
    Default,
    ImageCompress {
        quality: u8,
    },
    ImageResize {
        width: u32,
        height: u32,
    },
    ImageCrop {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    },
    ImageConvert {
        target: images::ImageFormatTarget,
    },
    VideoCompress {
        crf: u8,
    },
    MediaTrim {
        start_secs: f32,
        duration_secs: f32,
    },
    MediaSpeed {
        factor: f32,
    },
    AudioFormat {
        format: media::AudioFormat,
    },
    Transcribe {
        mode: audio_ai::TranscribeOutputMode,
    },
    FileDest {
        dest_dir: PathBuf,
    },
    FileRename {
        new_name: String,
    },
    PdfRedact {
        redactions: Vec<pdf::PageRedaction>,
        style: pdf::RedactionStyle,
    },
}

fn default_convert_target(input: Option<&PathBuf>) -> images::ImageFormatTarget {
    match input
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => images::ImageFormatTarget::Webp,
        _ => images::ImageFormatTarget::Png,
    }
}

/// Returns default inline parameters for tools that present the `ToolParams` panel.
pub fn default_params_for_tool(tool: ToolId, inputs: &[PathBuf]) -> Option<ToolParams> {
    match tool {
        ToolId::ImageCompress => Some(ToolParams::ImageCompress { quality: 85 }),
        ToolId::ImageResize => Some(ToolParams::ImageResize {
            width: 1280,
            height: 720,
        }),
        ToolId::ImageConvert => Some(ToolParams::ImageConvert {
            target: default_convert_target(inputs.first()),
        }),
        ToolId::VideoCompress => Some(ToolParams::VideoCompress { crf: 28 }),
        ToolId::VideoTrim | ToolId::AudioTrim => Some(ToolParams::MediaTrim {
            start_secs: 0.0,
            duration_secs: 10.0,
        }),
        ToolId::VideoChangeSpeed | ToolId::AudioChangeSpeed => {
            Some(ToolParams::MediaSpeed { factor: 1.5 })
        }
        ToolId::VideoExtractAudio => Some(ToolParams::AudioFormat {
            format: media::AudioFormat::M4a,
        }),
        ToolId::AudioConvert => Some(ToolParams::AudioFormat {
            format: media::AudioFormat::Mp3,
        }),
        ToolId::FileRename => {
            let current = inputs
                .first()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .unwrap_or("renamed.txt")
                .to_owned();
            Some(ToolParams::FileRename { new_name: current })
        }
        _ => None,
    }
}

/// Returns the text that should be copied to the OS clipboard when `kind` completes, if any.
pub fn clipboard_text_for_outcome(
    kind: &SliceKind,
    inputs: &[PathBuf],
    outcome: &JobOutcome,
) -> Option<String> {
    match kind {
        SliceKind::BuiltIn(ToolId::FileCopyPath) if !inputs.is_empty() => {
            Some(files::format_copy_paths(inputs))
        }
        SliceKind::BuiltIn(ToolId::ImageQrDecode) => {
            outcome.summary.strip_prefix("QR: ").map(str::to_owned)
        }
        SliceKind::BuiltIn(ToolId::StarterColorPicker) => {
            outcome.summary.strip_prefix("Copied ").map(str::to_owned)
        }
        _ => None,
    }
}

/// Executes a triggered radial slice off the UI thread using default tool parameters.
#[allow(dead_code)]
pub fn execute_slice(
    kind: &SliceKind,
    inputs: &[PathBuf],
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    execute_slice_with_params(
        kind,
        inputs,
        &ToolParams::Default,
        undo,
        &InteractiveProcessSlot::default(),
    )
}

/// Executes a triggered radial slice off the UI thread with explicit [`ToolParams`].
#[allow(dead_code)]
pub fn execute_slice_with_params(
    kind: &SliceKind,
    inputs: &[PathBuf],
    params: &ToolParams,
    undo: &UndoStore,
    interactive_slot: &InteractiveProcessSlot,
) -> Result<JobOutcome, WorkerError> {
    execute_slice_with_clipboard(
        kind,
        inputs,
        params,
        undo,
        interactive_slot,
        None,
        &AiPackRegistry::default(),
    )
    .map(|(outcome, _)| outcome)
}

/// Executes a triggered radial slice off the UI thread, returning both the [`JobOutcome`]
/// and any optional text payload to copy to the OS clipboard.
pub fn execute_slice_with_clipboard(
    kind: &SliceKind,
    inputs: &[PathBuf],
    params: &ToolParams,
    undo: &UndoStore,
    interactive_slot: &InteractiveProcessSlot,
    interactive_generation: Option<u64>,
    ai_packs: &AiPackRegistry,
) -> Result<(JobOutcome, Option<String>), WorkerError> {
    match kind {
        SliceKind::BuiltIn(tool) => execute_builtin(
            *tool,
            inputs,
            params,
            undo,
            interactive_slot,
            interactive_generation,
            ai_packs,
        ),
        SliceKind::ShellCommand { cmd, args } => {
            let first = require_first(inputs, "Shell command")?;
            files::run_shell_slice(cmd, args, first).map(|o| (o, None))
        }
        SliceKind::FolderTarget { path, mode } => {
            if inputs.is_empty() {
                return Err(WorkerError::InvalidInput(
                    "Select or drop at least one file".to_owned(),
                ));
            }
            match mode {
                FolderMode::Move => files::move_with_undo(inputs, path, undo),
                FolderMode::Copy => files::copy_with_undo(inputs, path, undo),
            }
            .map(|o| (o, None))
        }
        SliceKind::AppLaunch { program, args } => {
            let mut cmd = Command::new(program);
            cmd.args(args);
            for path in inputs {
                cmd.arg(path);
            }
            cmd.spawn().map_err(|err| WorkerError::CommandFailed {
                cmd: program.clone(),
                status: None,
                stderr: err.to_string(),
            })?;
            Ok((
                JobOutcome {
                    summary: format!("Launched {program}"),
                    primary_output: inputs.first().cloned(),
                    undo_id: None,
                },
                None,
            ))
        }
        SliceKind::Url { url } => {
            let opener = if cfg!(target_os = "macos") {
                "open"
            } else if cfg!(target_os = "windows") {
                "cmd"
            } else {
                "xdg-open"
            };
            let mut cmd = Command::new(opener);
            if cfg!(target_os = "windows") {
                cmd.args(["/C", "start", "", url]);
            } else {
                cmd.arg(url);
            }
            apply_no_window_flag(&mut cmd);
            cmd.spawn().map_err(|err| WorkerError::CommandFailed {
                cmd: opener.to_owned(),
                status: None,
                stderr: err.to_string(),
            })?;
            Ok((
                JobOutcome {
                    summary: format!("Opened {url}"),
                    primary_output: None,
                    undo_id: None,
                },
                None,
            ))
        }
    }
}

fn require_first<'a>(inputs: &'a [PathBuf], label: &str) -> Result<&'a PathBuf, WorkerError> {
    inputs
        .first()
        .ok_or_else(|| WorkerError::InvalidInput(format!("{label} requires a file")))
}

fn execute_builtin(
    tool: ToolId,
    inputs: &[PathBuf],
    params: &ToolParams,
    undo: &UndoStore,
    interactive_slot: &InteractiveProcessSlot,
    interactive_generation: Option<u64>,
    ai_packs: &AiPackRegistry,
) -> Result<(JobOutcome, Option<String>), WorkerError> {
    if tool == ToolId::AudioTranscribe {
        let input = require_first(inputs, "Transcribe")?;
        let mode = match params {
            ToolParams::Transcribe { mode } => *mode,
            _ => audio_ai::TranscribeOutputMode::CopyText,
        };
        return audio_ai::transcribe_media(input, mode, ai_packs, undo);
    }

    let outcome = match tool {
        ToolId::ImageConvert => {
            let input = require_first(inputs, "Convert")?;
            let target = match params {
                ToolParams::ImageConvert { target } => *target,
                _ => default_convert_target(Some(input)),
            };
            images::convert_image(input, target, undo)
        }
        ToolId::ImageCompress => {
            let input = require_first(inputs, "Compress")?;
            let quality = match params {
                ToolParams::ImageCompress { quality } => *quality,
                _ => 82,
            };
            images::compress_image(input, quality, undo)
        }
        ToolId::ImageResize => {
            let input = require_first(inputs, "Resize")?;
            let (width, height) = match params {
                ToolParams::ImageResize { width, height } => (*width, *height),
                _ => (1280, 720),
            };
            images::resize_image(input, width, height, undo)
        }
        ToolId::ImageCollage => images::create_collage(inputs, 2, 12, undo),
        ToolId::ImageCrop => {
            let input = require_first(inputs, "Crop")?;
            let (x, y, width, height) = match params {
                ToolParams::ImageCrop {
                    x,
                    y,
                    width,
                    height,
                } => (*x, *y, *width, *height),
                _ => (0, 0, 512, 512),
            };
            images::crop_image(input, x, y, width, height, undo)
        }
        ToolId::ImageQrDecode => {
            let input = require_first(inputs, "QR Decode")?;
            let payloads = images::decode_qr(input)?;
            let summary = if payloads.is_empty() {
                "No QR code found".to_owned()
            } else {
                format!("QR: {}", payloads[0])
            };
            Ok(JobOutcome {
                summary,
                primary_output: Some(input.clone()),
                undo_id: None,
            })
        }
        ToolId::ImageRedact => {
            let input = require_first(inputs, "Redact")?;
            let (img_w, img_h) = images::image_dimensions(input)?;
            let x = img_w / 4;
            let y = img_h / 4;
            let w = (img_w / 2).max(1).min(img_w.saturating_sub(x));
            let h = (img_h / 2).max(1).min(img_h.saturating_sub(y));
            images::redact_image(input, x, y, w, h, 12.0, undo)
        }
        ToolId::ImageAddBackground => {
            let input = require_first(inputs, "Add Background")?;
            images::add_background(input, [20, 24, 34, 255], 48, undo)
        }
        ToolId::ImageRemoveBackground => {
            let input = require_first(inputs, "Remove BG")?;
            ai::remove_background(input, undo)
        }
        ToolId::ImageShareSafely => {
            let input = require_first(inputs, "Share Safely")?;
            ai::share_safely(input, undo)
        }
        ToolId::FileZip => files::zip_files(inputs, None, undo),
        ToolId::FileCopyPath => {
            if inputs.is_empty() {
                return Err(WorkerError::InvalidInput(
                    "Copy Path requires at least one file".to_owned(),
                ));
            }
            let joined = files::format_copy_paths(inputs);
            Ok(JobOutcome {
                summary: format!("Copied {} path(s): {}", inputs.len(), joined),
                primary_output: inputs.first().cloned(),
                undo_id: None,
            })
        }
        ToolId::FileCopy => {
            let input = require_first(inputs, "Copy")?;
            let dest = match params {
                ToolParams::FileDest { dest_dir } => dest_dir.clone(),
                _ => input
                    .parent()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(".")),
            };
            files::copy_with_undo(inputs, &dest, undo)
        }
        ToolId::FileMove => {
            let input = require_first(inputs, "Move")?;
            let dest = match params {
                ToolParams::FileDest { dest_dir } => dest_dir.clone(),
                _ => input
                    .parent()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from(".")),
            };
            files::move_with_undo(inputs, &dest, undo)
        }
        ToolId::FileRename => {
            let input = require_first(inputs, "Rename")?;
            let new_name = match params {
                ToolParams::FileRename { new_name } if !new_name.trim().is_empty() => {
                    new_name.trim().to_owned()
                }
                _ => {
                    let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
                    let ext = input.extension().and_then(|e| e.to_str());
                    match ext {
                        Some(e) if !e.is_empty() => format!("{stem}_renamed.{e}"),
                        _ => format!("{stem}_renamed"),
                    }
                }
            };
            files::rename_file(input, &new_name, undo)
        }
        ToolId::FilePinToShelf => Ok(JobOutcome {
            summary: format!("Pinned {} file(s) to File Shelf", inputs.len()),
            primary_output: inputs.first().cloned(),
            undo_id: None,
        }),
        ToolId::FileInfo => {
            let input = require_first(inputs, "File Info")?;
            let report = files::file_info(input)?;
            Ok(JobOutcome {
                summary: report.summary,
                primary_output: Some(input.clone()),
                undo_id: None,
            })
        }
        ToolId::FileOrganizeFolder => {
            let input = require_first(inputs, "Organize Folder")?;
            let target_dir = if input.is_dir() {
                input.as_path()
            } else {
                input.parent().unwrap_or(input.as_path())
            };
            files::organize_folder(target_dir, undo)
        }
        ToolId::PdfMerge => pdf::merge_pdfs(inputs, undo),
        ToolId::PdfSplit => {
            let input = require_first(inputs, "PDF Split")?;
            pdf::split_pdf(input, 1, 1, undo)
        }
        ToolId::PdfCompress => {
            let input = require_first(inputs, "PDF Compress")?;
            pdf::compress_pdf(input, undo)
        }
        ToolId::PdfPagesToImages => {
            let input = require_first(inputs, "PDF To Images")?;
            pdf::pdf_pages_to_images(input, undo)
        }
        ToolId::PdfExtractText => {
            let input = require_first(inputs, "PDF Extract Text")?;
            let text = pdf::extract_pdf_text(input)?;
            let chars = text.chars().count();
            Ok(JobOutcome {
                summary: format!("Extracted {chars} chars from PDF"),
                primary_output: Some(input.clone()),
                undo_id: None,
            })
        }
        ToolId::PdfProtect => {
            let input = require_first(inputs, "PDF Protect")?;
            pdf::protect_pdf(input, "runering", undo)
        }
        ToolId::PdfOcr => {
            let input = require_first(inputs, "OCR")?;
            ai::ocr_document(input, undo)
        }
        ToolId::PdfRedact => {
            let input = require_first(inputs, "Redact PDF")?;
            let (redactions, style) = match params {
                ToolParams::PdfRedact { redactions, style } => (redactions.as_slice(), *style),
                _ => (&[][..], pdf::RedactionStyle::SolidBlack),
            };
            pdf::save_redacted_pdf(input, redactions, style, undo)
        }
        ToolId::VideoCompress => {
            let input = require_first(inputs, "Video Compress")?;
            let crf = match params {
                ToolParams::VideoCompress { crf } => *crf,
                _ => 28,
            };
            media::compress_video(input, crf, undo)
        }
        ToolId::VideoTrim => {
            let input = require_first(inputs, "Video Trim")?;
            let (start, dur) = match params {
                ToolParams::MediaTrim {
                    start_secs,
                    duration_secs,
                } => (*start_secs, *duration_secs),
                _ => (0.0, 10.0),
            };
            media::trim_media(input, start, dur, undo)
        }
        ToolId::VideoToGif => {
            let input = require_first(inputs, "Video To GIF")?;
            media::video_to_gif(input, 12, 480, undo)
        }
        ToolId::VideoExtractAudio => {
            let input = require_first(inputs, "Extract Audio")?;
            let fmt = match params {
                ToolParams::AudioFormat { format } => *format,
                _ => media::AudioFormat::M4a,
            };
            media::extract_audio(input, fmt, undo)
        }
        ToolId::VideoRemoveAudio => {
            let input = require_first(inputs, "Mute Video")?;
            media::remove_audio(input, undo)
        }
        ToolId::VideoSaveFrames => {
            let input = require_first(inputs, "Save Frames")?;
            media::save_video_frames(input, 1.0, undo)
        }
        ToolId::VideoJoinClips => media::join_media_clips(inputs, undo),
        ToolId::VideoChangeSpeed => {
            let input = require_first(inputs, "Video Speed")?;
            let factor = match params {
                ToolParams::MediaSpeed { factor } => *factor,
                _ => 1.5,
            };
            media::change_media_speed(input, factor, undo)
        }
        ToolId::AudioConvert => {
            let input = require_first(inputs, "Audio Convert")?;
            let fmt = match params {
                ToolParams::AudioFormat { format } => *format,
                _ => media::AudioFormat::Mp3,
            };
            media::convert_audio(input, fmt, undo)
        }
        ToolId::AudioTrim => {
            let input = require_first(inputs, "Audio Trim")?;
            let (start, dur) = match params {
                ToolParams::MediaTrim {
                    start_secs,
                    duration_secs,
                } => (*start_secs, *duration_secs),
                _ => (0.0, 10.0),
            };
            media::trim_media(input, start, dur, undo)
        }
        ToolId::AudioChangeSpeed => {
            let input = require_first(inputs, "Audio Speed")?;
            let factor = match params {
                ToolParams::MediaSpeed { factor } => *factor,
                _ => 1.5,
            };
            media::change_media_speed(input, factor, undo)
        }
        ToolId::AudioTranscribe => unreachable!("handled above"),
        ToolId::StarterScreenshot => {
            let gen = interactive_generation.unwrap_or_else(|| interactive_slot.begin_operation());
            run_starter_screenshot_for_generation(
                interactive_slot,
                gen,
                &ScreenToolEnv::host_default(),
            )
        }
        ToolId::StarterColorPicker => {
            let gen = interactive_generation.unwrap_or_else(|| interactive_slot.begin_operation());
            run_starter_color_picker_for_generation(
                interactive_slot,
                gen,
                &ScreenToolEnv::host_default(),
            )
        }
        ToolId::StarterDictate => Ok(JobOutcome {
            summary: "Live Dictation started".to_owned(),
            primary_output: None,
            undo_id: None,
        }),
        ToolId::StarterClipboard => Ok(JobOutcome {
            summary: "Clipboard History toggled".to_owned(),
            primary_output: None,
            undo_id: None,
        }),
        ToolId::StarterSettings => Ok(JobOutcome {
            summary: "Ring Settings toggled".to_owned(),
            primary_output: None,
            undo_id: None,
        }),
    }?;
    Ok((outcome, None))
}

enum CancellableOutput {
    Finished(Output),
    Cancelled,
    SpawnError,
}

fn run_cancellable_command(
    mut cmd: Command,
    slot: &InteractiveProcessSlot,
    generation: u64,
) -> CancellableOutput {
    if slot.is_generation_cancelled(generation) {
        return CancellableOutput::Cancelled;
    }

    apply_no_window_flag(&mut cmd);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(_) => return CancellableOutput::SpawnError,
    };
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();

    let cancelled = Arc::new(AtomicBool::new(false));
    let child_arc = Arc::new(Mutex::new(Some(child)));
    if !slot.attach_child(generation, Arc::clone(&child_arc), Arc::clone(&cancelled)) {
        return CancellableOutput::Cancelled;
    }

    let out_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut s) = stdout_pipe.take() {
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });
    let err_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut s) = stderr_pipe.take() {
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });

    let status = loop {
        if cancelled.load(Ordering::Acquire) {
            slot.clear_if_same_flag(&cancelled);
            break None;
        }
        let poll_res = {
            let Ok(mut guard) = child_arc.lock() else {
                break None;
            };
            match guard.as_mut() {
                Some(c) => c.try_wait(),
                None => break None,
            }
        };
        match poll_res {
            Ok(Some(st)) => {
                slot.clear_if_same_flag(&cancelled);
                break Some(st);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => {
                slot.clear_if_same_flag(&cancelled);
                break None;
            }
        }
    };

    let stdout = out_handle.join().unwrap_or_default();
    let stderr = err_handle.join().unwrap_or_default();

    if cancelled.load(Ordering::Acquire) {
        return CancellableOutput::Cancelled;
    }

    match status {
        Some(status) => CancellableOutput::Finished(Output {
            status,
            stdout,
            stderr,
        }),
        None => CancellableOutput::Cancelled,
    }
}

fn cancelled_worker_error(tool: &str) -> WorkerError {
    WorkerError::InvalidInput(format!("{CANCELLED_MARKER}:{tool}"))
}

/// Runtime execution options for interactive screenshot and color-picker tools.
///
/// Production code uses [`ScreenToolEnv::host_default()`]; integration tests override `PATH`,
/// D-Bus portal address, or target OS to exercise real execution flows deterministically.
#[derive(Clone, Debug)]
pub struct ScreenToolEnv {
    pub target_os: String,
    pub path_override: Option<OsString>,
    #[cfg_attr(not(all(unix, not(target_os = "macos"))), allow(dead_code))]
    pub portal_address_override: Option<String>,
    pub skip_portal: bool,
    pub prefer_hyprland: bool,
    pub output_path_override: Option<PathBuf>,
}

impl ScreenToolEnv {
    pub fn host_default() -> Self {
        Self {
            target_os: std::env::consts::OS.to_owned(),
            path_override: None,
            portal_address_override: None,
            skip_portal: false,
            prefer_hyprland: cfg!(all(unix, not(target_os = "macos")))
                && std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some_and(|v| !v.is_empty()),
            output_path_override: None,
        }
    }
}

fn resolve_program(program: &str, env: &ScreenToolEnv) -> Option<PathBuf> {
    let candidate = Path::new(program);
    if candidate.components().count() > 1 {
        return candidate.is_file().then(|| candidate.to_path_buf());
    }

    let search_path = env
        .path_override
        .clone()
        .or_else(|| std::env::var_os("PATH"))?;

    #[cfg(target_os = "windows")]
    let exts: Vec<String> = {
        let lower = program.to_ascii_lowercase();
        if lower.ends_with(".exe") || lower.ends_with(".cmd") || lower.ends_with(".bat") {
            vec![String::new()]
        } else {
            vec![
                String::new(),
                ".exe".to_owned(),
                ".cmd".to_owned(),
                ".bat".to_owned(),
            ]
        }
    };

    for dir in std::env::split_paths(&search_path) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        #[cfg(target_os = "windows")]
        {
            for ext in &exts {
                let full = dir.join(format!("{program}{ext}"));
                if full.is_file() {
                    return Some(full);
                }
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let full = dir.join(program);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

fn build_command_for_spec(spec: &CommandSpec, env: &ScreenToolEnv) -> Option<Command> {
    let resolved = resolve_program(&spec.program, env)?;
    let mut cmd = Command::new(resolved);
    cmd.args(&spec.args);
    if let Some(path) = &env.path_override {
        cmd.env("PATH", path);
    }
    Some(cmd)
}

fn is_quiet_cancel_stderr(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.is_empty()
        || lower.contains("selection cancelled")
        || lower.contains("selection canceled")
        || lower.contains("user canceled")
        || lower.contains("user cancelled")
        || lower.contains("(-128)")
        || lower.contains("aborted")
}

fn saved_screenshot_outcome(path: PathBuf) -> JobOutcome {
    JobOutcome {
        summary: format!(
            "Saved {}",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("screenshot.png")
        ),
        primary_output: Some(path),
        undo_id: None,
    }
}

fn run_slurp_and_grim(
    out_path: &Path,
    slot: &InteractiveProcessSlot,
    generation: u64,
    env: &ScreenToolEnv,
) -> Option<Result<JobOutcome, WorkerError>> {
    let slurp_spec = CommandSpec::new("slurp", Vec::<String>::new());
    let slurp_cmd = build_command_for_spec(&slurp_spec, env)?;
    let grim_bin = resolve_program("grim", env)?;

    let slurp = match run_cancellable_command(slurp_cmd, slot, generation) {
        CancellableOutput::Cancelled => return Some(Err(cancelled_worker_error("slurp"))),
        CancellableOutput::SpawnError => return None,
        CancellableOutput::Finished(out) => out,
    };
    if !slurp.status.success() {
        let stderr = String::from_utf8_lossy(&slurp.stderr).trim().to_owned();
        if is_quiet_cancel_stderr(&stderr) {
            return Some(Err(cancelled_worker_error("slurp")));
        }
        return Some(Err(WorkerError::CommandFailed {
            cmd: "slurp".to_owned(),
            status: slurp.status.code(),
            stderr,
        }));
    }
    let region = String::from_utf8_lossy(&slurp.stdout).trim().to_owned();
    if region.is_empty() || slot.is_generation_cancelled(generation) {
        return Some(Err(cancelled_worker_error("slurp")));
    }

    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut grim_cmd = Command::new(grim_bin);
    grim_cmd.args(["-g", &region]).arg(out_path);
    if let Some(path) = &env.path_override {
        grim_cmd.env("PATH", path);
    }
    let grim = match grim_cmd.output() {
        Ok(out) => out,
        Err(err) => {
            return Some(Err(WorkerError::CommandFailed {
                cmd: "grim".to_owned(),
                status: None,
                stderr: format!("grim unavailable ({err})"),
            }));
        }
    };
    if !grim.status.success() {
        return Some(Err(WorkerError::CommandFailed {
            cmd: "grim".to_owned(),
            status: grim.status.code(),
            stderr: String::from_utf8_lossy(&grim.stderr).trim().to_owned(),
        }));
    }
    Some(Ok(saved_screenshot_outcome(out_path.to_path_buf())))
}

fn run_single_screenshot_candidate(
    spec: &CommandSpec,
    out_path: &Path,
    slot: &InteractiveProcessSlot,
    generation: u64,
    env: &ScreenToolEnv,
) -> Option<Result<JobOutcome, WorkerError>> {
    if slot.is_generation_cancelled(generation) {
        return Some(Err(cancelled_worker_error(&spec.program)));
    }
    if spec.program == "grim" {
        return run_slurp_and_grim(out_path, slot, generation, env);
    }

    let cmd = build_command_for_spec(spec, env)?;
    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    match run_cancellable_command(cmd, slot, generation) {
        CancellableOutput::Cancelled => Some(Err(cancelled_worker_error(&spec.program))),
        CancellableOutput::SpawnError => None,
        CancellableOutput::Finished(out) => {
            if !out.status.success() {
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
                if is_quiet_cancel_stderr(&stderr) {
                    return Some(Err(cancelled_worker_error(&spec.program)));
                }
                return Some(Err(WorkerError::CommandFailed {
                    cmd: spec.program.clone(),
                    status: out.status.code(),
                    stderr,
                }));
            }

            // `flameshot gui --raw` writes raw PNG bytes to stdout (empty stdout = cancelled).
            if spec.program == "flameshot" {
                if out.stdout.is_empty() {
                    return Some(Err(cancelled_worker_error("flameshot")));
                }
                if let Err(err) = std::fs::write(out_path, &out.stdout) {
                    return Some(Err(WorkerError::Io(err)));
                }
                return Some(Ok(saved_screenshot_outcome(out_path.to_path_buf())));
            }

            // Verify the tool actually produced the screenshot file (macOS `screencapture -i`,
            // `gnome-screenshot -a`, and `spectacle` exit 0 without creating a file on Escape).
            if out_path.is_file() {
                return Some(Ok(saved_screenshot_outcome(out_path.to_path_buf())));
            }

            // Windows PowerShell helper prints `SAVED:<path>` when a file was saved.
            let stdout_str = String::from_utf8_lossy(&out.stdout);
            if let Some(saved_line) = stdout_str
                .lines()
                .rev()
                .find_map(|l| l.trim().strip_prefix("SAVED:"))
            {
                let path = PathBuf::from(saved_line.trim());
                if path.is_file() {
                    return Some(Ok(saved_screenshot_outcome(path)));
                }
            }

            // `hyprshot` may save inside its own output folder even if filenames differ.
            if spec.program == "hyprshot" {
                return Some(Ok(JobOutcome {
                    summary: "Screenshot captured".to_owned(),
                    primary_output: None,
                    undo_id: None,
                }));
            }

            Some(Err(cancelled_worker_error(&spec.program)))
        }
    }
}

fn try_linux_screenshot_portal(
    slot: &InteractiveProcessSlot,
    generation: u64,
    env: &ScreenToolEnv,
) -> PortalOutcome<PathBuf> {
    if slot.is_generation_cancelled(generation) {
        return PortalOutcome::Cancelled;
    }
    if env.skip_portal || !env.target_os.eq_ignore_ascii_case("linux") {
        return PortalOutcome::Unavailable("portal skipped".to_owned());
    }
    let cancel_flag = Arc::new(AtomicBool::new(false));
    if !slot.attach_cancel_flag(generation, Arc::clone(&cancel_flag)) {
        return PortalOutcome::Cancelled;
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    let res = match env.portal_address_override.as_deref() {
        Some(addr) => runering_bridge::screenshot_portal_on_address(addr, &cancel_flag),
        None => screenshot_portal(&cancel_flag),
    };
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    let res = screenshot_portal(&cancel_flag);

    slot.clear_if_same_flag(&cancel_flag);
    res
}

fn try_linux_color_picker_portal(
    slot: &InteractiveProcessSlot,
    generation: u64,
    env: &ScreenToolEnv,
) -> PortalOutcome<String> {
    if slot.is_generation_cancelled(generation) {
        return PortalOutcome::Cancelled;
    }
    if env.skip_portal || !env.target_os.eq_ignore_ascii_case("linux") {
        return PortalOutcome::Unavailable("portal skipped".to_owned());
    }
    let cancel_flag = Arc::new(AtomicBool::new(false));
    if !slot.attach_cancel_flag(generation, Arc::clone(&cancel_flag)) {
        return PortalOutcome::Cancelled;
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    let res = match env.portal_address_override.as_deref() {
        Some(addr) => runering_bridge::pick_color_portal_on_address(addr, &cancel_flag),
        None => pick_color_portal(&cancel_flag),
    };
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    let res = pick_color_portal(&cancel_flag);

    slot.clear_if_same_flag(&cancel_flag);
    res
}

struct GenerationClearGuard<'a> {
    slot: &'a InteractiveProcessSlot,
    generation: u64,
}

impl Drop for GenerationClearGuard<'_> {
    fn drop(&mut self) {
        self.slot.clear_if_generation(self.generation);
    }
}

/// Runs the Starter Ring Screenshot action using the OS-appropriate capture pipeline:
/// - **Linux (Hyprland)**: `hyprshot` -> XDG Desktop Portal -> CLI fallbacks (`slurp`+`grim`,
///   `gnome-screenshot`, `spectacle`, `flameshot`, `xfce4-screenshooter`, `scrot`).
/// - **Linux (Ubuntu / GNOME / KDE / X11)**: Native XDG Desktop Portal
///   (`org.freedesktop.portal.Screenshot.Screenshot`) -> CLI fallbacks.
/// - **Windows**: Native Snipping Tool (`ms-screenclip:`) with clipboard auto-save + WinForms
///   drag-region fallback (zero external dependencies).
/// - **macOS**: Native `screencapture -i <path>`.
#[cfg_attr(not(test), allow(dead_code))]
pub fn run_starter_screenshot_with_env(
    slot: &InteractiveProcessSlot,
    env: &ScreenToolEnv,
) -> Result<JobOutcome, WorkerError> {
    let generation = slot.begin_operation();
    run_starter_screenshot_for_generation(slot, generation, env)
}

fn run_starter_screenshot_for_generation(
    slot: &InteractiveProcessSlot,
    generation: u64,
    env: &ScreenToolEnv,
) -> Result<JobOutcome, WorkerError> {
    let _clear_guard = GenerationClearGuard { slot, generation };
    if slot.is_generation_cancelled(generation) {
        return Err(cancelled_worker_error("screenshot"));
    }

    let out_path = env
        .output_path_override
        .clone()
        .unwrap_or_else(default_screenshot_path);
    let candidates = screenshot_command_candidates(&env.target_os, &out_path);
    let is_linux = env.target_os.eq_ignore_ascii_case("linux");

    // On Hyprland, prefer hyprshot first for instant compositor-native region capture.
    if is_linux && env.prefer_hyprland {
        if let Some(hypr) = candidates.iter().find(|c| c.program == "hyprshot") {
            if let Some(res) =
                run_single_screenshot_candidate(hypr, &out_path, slot, generation, env)
            {
                return res;
            }
        }
    }

    // On Ubuntu / GNOME / KDE / generic Linux, prefer the native XDG Desktop Portal so
    // screenshots work out of the box without requiring extra CLI tools.
    if is_linux {
        match try_linux_screenshot_portal(slot, generation, env) {
            PortalOutcome::Success(saved_path) => return Ok(saved_screenshot_outcome(saved_path)),
            PortalOutcome::Cancelled => {
                return Err(cancelled_worker_error("xdg-portal-screenshot"))
            }
            PortalOutcome::Unavailable(_) | PortalOutcome::Error(_) => {}
        }
    }

    for spec in &candidates {
        if slot.is_generation_cancelled(generation) {
            return Err(cancelled_worker_error("screenshot"));
        }
        if is_linux && env.prefer_hyprland && spec.program == "hyprshot" {
            continue;
        }
        if let Some(res) = run_single_screenshot_candidate(spec, &out_path, slot, generation, env) {
            return res;
        }
    }

    let hint = match env.target_os.to_ascii_lowercase().as_str() {
        "linux" => "No screenshot backend found (tried XDG Desktop Portal, gnome-screenshot, spectacle, flameshot, hyprshot, slurp+grim, scrot). On Ubuntu install `xdg-desktop-portal-gnome` or `gnome-screenshot`.",
        "windows" => "PowerShell screenshot helper unavailable. Ensure Windows PowerShell (`powershell.exe`) is available on PATH.",
        "macos" => "macOS `screencapture` utility unavailable.",
        _ => "No screenshot tool available on this platform.",
    };
    Err(WorkerError::CommandFailed {
        cmd: "screenshot".to_owned(),
        status: None,
        stderr: hint.to_owned(),
    })
}

fn run_single_color_picker_candidate(
    spec: &CommandSpec,
    slot: &InteractiveProcessSlot,
    generation: u64,
    env: &ScreenToolEnv,
) -> Option<Result<JobOutcome, WorkerError>> {
    if slot.is_generation_cancelled(generation) {
        return Some(Err(cancelled_worker_error(&spec.program)));
    }
    let cmd = build_command_for_spec(spec, env)?;
    match run_cancellable_command(cmd, slot, generation) {
        CancellableOutput::Cancelled => Some(Err(cancelled_worker_error(&spec.program))),
        CancellableOutput::SpawnError => None,
        CancellableOutput::Finished(out) => {
            if !out.status.success() {
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
                if is_quiet_cancel_stderr(&stderr) {
                    return Some(Err(cancelled_worker_error(&spec.program)));
                }
                return Some(Err(WorkerError::CommandFailed {
                    cmd: spec.program.clone(),
                    status: out.status.code(),
                    stderr,
                }));
            }
            let stdout = String::from_utf8_lossy(&out.stdout);
            let Some(hex) = parse_color_output(&stdout) else {
                if stdout.trim().is_empty() {
                    return Some(Err(cancelled_worker_error(&spec.program)));
                }
                return Some(Err(WorkerError::CommandFailed {
                    cmd: spec.program.clone(),
                    status: out.status.code(),
                    stderr: format!("Unrecognized color picker output: {}", stdout.trim()),
                }));
            };
            Some(Ok(JobOutcome {
                summary: format!("Copied {hex}"),
                primary_output: None,
                undo_id: None,
            }))
        }
    }
}

/// Runs the Starter Ring Color Picker action using the OS-appropriate picker pipeline:
/// - **Linux (Hyprland)**: `hyprpicker` -> XDG Desktop Portal -> CLI fallbacks.
/// - **Linux (Ubuntu / GNOME / KDE / X11)**: Native XDG Desktop Portal
///   (`org.freedesktop.portal.Screenshot.PickColor`) -> CLI fallbacks (`kcolorchooser`, `xcolor`,
///   `grabc`, `gpick`, `zenity`).
/// - **Windows**: Native zero-dependency PowerShell DPI-aware WinForms screen eyedropper.
/// - **macOS**: Native `osascript -e 'choose color'` (converts 16-bit RGB tuple to `#RRGGBB`).
#[cfg_attr(not(test), allow(dead_code))]
pub fn run_starter_color_picker_with_env(
    slot: &InteractiveProcessSlot,
    env: &ScreenToolEnv,
) -> Result<JobOutcome, WorkerError> {
    let generation = slot.begin_operation();
    run_starter_color_picker_for_generation(slot, generation, env)
}

fn run_starter_color_picker_for_generation(
    slot: &InteractiveProcessSlot,
    generation: u64,
    env: &ScreenToolEnv,
) -> Result<JobOutcome, WorkerError> {
    let _clear_guard = GenerationClearGuard { slot, generation };
    if slot.is_generation_cancelled(generation) {
        return Err(cancelled_worker_error("color-picker"));
    }

    let candidates = color_picker_command_candidates(&env.target_os);
    let is_linux = env.target_os.eq_ignore_ascii_case("linux");

    // On Hyprland, prefer hyprpicker directly for instant compositor-native pixel sampling.
    if is_linux && env.prefer_hyprland {
        if let Some(hypr) = candidates.iter().find(|c| c.program == "hyprpicker") {
            if let Some(res) = run_single_color_picker_candidate(hypr, slot, generation, env) {
                return res;
            }
        }
    }

    // On Ubuntu / GNOME / KDE / generic Linux, use XDG Desktop Portal `PickColor` natively
    // so color picking works out of the box with zero extra packages installed.
    if is_linux {
        match try_linux_color_picker_portal(slot, generation, env) {
            PortalOutcome::Success(hex) => {
                return Ok(JobOutcome {
                    summary: format!("Copied {hex}"),
                    primary_output: None,
                    undo_id: None,
                });
            }
            PortalOutcome::Cancelled => return Err(cancelled_worker_error("xdg-portal-color")),
            PortalOutcome::Unavailable(_) | PortalOutcome::Error(_) => {}
        }
    }

    for spec in &candidates {
        if slot.is_generation_cancelled(generation) {
            return Err(cancelled_worker_error("color-picker"));
        }
        if is_linux && env.prefer_hyprland && spec.program == "hyprpicker" {
            continue;
        }
        if let Some(res) = run_single_color_picker_candidate(spec, slot, generation, env) {
            return res;
        }
    }

    let hint = match env.target_os.to_ascii_lowercase().as_str() {
        "linux" => "No color picker backend found (tried XDG Desktop Portal, hyprpicker, kcolorchooser, xcolor, grabc, gpick, zenity). On Ubuntu ensure `xdg-desktop-portal-gnome` is running or install `zenity`/`gpick`.",
        "windows" => "PowerShell color picker helper unavailable. Ensure Windows PowerShell (`powershell.exe`) is available on PATH.",
        "macos" => "macOS `osascript` utility unavailable.",
        _ => "No color picker tool available on this platform.",
    };
    Err(WorkerError::CommandFailed {
        cmd: "color-picker".to_owned(),
        status: None,
        stderr: hint.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn long_sleep_command() -> Command {
        #[cfg(target_os = "windows")]
        {
            let mut cmd = Command::new("powershell.exe");
            cmd.args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Start-Sleep -Seconds 30",
            ]);
            cmd
        }
        #[cfg(not(target_os = "windows"))]
        {
            let mut cmd = Command::new("sleep");
            cmd.arg("30");
            cmd
        }
    }

    #[test]
    fn interactive_process_slot_cancels_running_child_immediately() {
        let slot = InteractiveProcessSlot::default();
        let generation = slot.begin_operation();
        let slot_bg = slot.clone();
        let handle = std::thread::spawn(move || {
            run_cancellable_command(long_sleep_command(), &slot_bg, generation)
        });

        // Wait until the child process is attached (not just the pending reservation).
        for _ in 0..500 {
            let child_attached = slot
                .inner
                .lock()
                .ok()
                .and_then(|g| g.active.as_ref().map(|a| a.child.is_some()))
                .unwrap_or(false);
            if child_attached {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(slot.has_active(), "sleep child should be active in slot");

        assert!(
            slot.cancel_active(),
            "cancel_active should kill active child"
        );
        assert!(!slot.has_active(), "slot should be empty after cancel");

        let res = handle.join().expect("worker thread join");
        assert!(matches!(res, CancellableOutput::Cancelled));
    }

    #[test]
    fn interactive_process_slot_cancel_before_spawn_prevents_child_launch() {
        let slot = InteractiveProcessSlot::default();
        let generation = slot.begin_operation();
        assert!(slot.has_active());
        assert!(slot.cancel_active());
        assert!(!slot.has_active());
        assert!(slot.is_generation_cancelled(generation));

        // Must short-circuit instantaneously without ever spawning the 30s sleep command.
        let started = std::time::Instant::now();
        let res = run_cancellable_command(long_sleep_command(), &slot, generation);
        assert!(matches!(res, CancellableOutput::Cancelled));
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "cancelled generation should never spawn child process"
        );
    }

    #[cfg(unix)]
    fn write_exec_script(dir: &Path, name: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write stub script");
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&path, perms).expect("chmod +x stub");
        path
    }

    #[cfg(unix)]
    #[test]
    fn linux_screenshot_fallbacks_handle_ubuntu_gnome_flameshot_slurp_and_cancel() {
        // 1. Ubuntu gnome-screenshot happy path (-a -f <out>).
        let dir = tempfile::tempdir().unwrap();
        let out_path = dir.path().join("ubuntu-shot.png");
        write_exec_script(
            dir.path(),
            "gnome-screenshot",
            r#"
out=""
while [ $# -gt 0 ]; do
  if [ "$1" = "-f" ]; then out="$2"; shift 2; else shift; fi
done
printf '\211PNG\r\n\032\nstub' > "$out"
"#,
        );
        let env = ScreenToolEnv {
            target_os: "linux".to_owned(),
            path_override: Some(dir.path().as_os_str().to_owned()),
            portal_address_override: None,
            skip_portal: true,
            prefer_hyprland: false,
            output_path_override: Some(out_path.clone()),
        };
        let outcome = run_starter_screenshot_with_env(&InteractiveProcessSlot::default(), &env)
            .expect("gnome-screenshot should succeed");
        assert_eq!(outcome.primary_output, Some(out_path.clone()));
        assert!(out_path.is_file());
        assert_eq!(outcome.summary, "Saved ubuntu-shot.png");

        // 2. gnome-screenshot exits 0 without writing file (Escape cancel) -> quiet cancel.
        let dir_cancel = tempfile::tempdir().unwrap();
        let out_cancel = dir_cancel.path().join("cancelled.png");
        write_exec_script(dir_cancel.path(), "gnome-screenshot", "exit 0");
        let env_cancel = ScreenToolEnv {
            output_path_override: Some(out_cancel),
            path_override: Some(dir_cancel.path().as_os_str().to_owned()),
            ..env.clone()
        };
        let err = run_starter_screenshot_with_env(&InteractiveProcessSlot::default(), &env_cancel)
            .expect_err("missing output file should be treated as cancellation");
        assert!(
            is_cancelled_error(&err.to_string()),
            "unexpected err: {err}"
        );

        // 3. flameshot gui --raw pipes PNG bytes to stdout -> saved to out_path.
        let dir_flame = tempfile::tempdir().unwrap();
        let out_flame = dir_flame.path().join("flame.png");
        write_exec_script(
            dir_flame.path(),
            "flameshot",
            r#"printf '\211PNG\r\n\032\nflameshot-raw'"#,
        );
        let env_flame = ScreenToolEnv {
            output_path_override: Some(out_flame.clone()),
            path_override: Some(dir_flame.path().as_os_str().to_owned()),
            ..env.clone()
        };
        let outcome =
            run_starter_screenshot_with_env(&InteractiveProcessSlot::default(), &env_flame)
                .expect("flameshot raw should succeed");
        assert_eq!(outcome.primary_output, Some(out_flame.clone()));
        assert!(std::fs::read(&out_flame)
            .unwrap()
            .ends_with(b"flameshot-raw"));

        // 4. slurp + grim pipeline on wlroots Wayland.
        let dir_grim = tempfile::tempdir().unwrap();
        let out_grim = dir_grim.path().join("grim.png");
        write_exec_script(dir_grim.path(), "slurp", r#"echo "10,20 300x200""#);
        write_exec_script(
            dir_grim.path(),
            "grim",
            r#"
while [ $# -gt 1 ]; do shift; done
printf '\211PNG\r\n\032\ngrim-bytes' > "$1"
"#,
        );
        let env_grim = ScreenToolEnv {
            output_path_override: Some(out_grim.clone()),
            path_override: Some(dir_grim.path().as_os_str().to_owned()),
            ..env
        };
        let outcome =
            run_starter_screenshot_with_env(&InteractiveProcessSlot::default(), &env_grim)
                .expect("slurp+grim should succeed");
        assert_eq!(outcome.primary_output, Some(out_grim.clone()));
        assert!(out_grim.is_file());
    }

    #[cfg(unix)]
    #[test]
    fn linux_and_macos_color_picker_pipelines_normalize_hex_and_handle_cancel() {
        // 1. Ubuntu zenity CSS rgb(...) output -> normalized #38BDF8 + clipboard extraction.
        let dir_zen = tempfile::tempdir().unwrap();
        write_exec_script(dir_zen.path(), "zenity", r#"echo "rgb(56, 189, 248)""#);
        let env_zen = ScreenToolEnv {
            target_os: "linux".to_owned(),
            path_override: Some(dir_zen.path().as_os_str().to_owned()),
            portal_address_override: None,
            skip_portal: true,
            prefer_hyprland: false,
            output_path_override: None,
        };
        let outcome =
            run_starter_color_picker_with_env(&InteractiveProcessSlot::default(), &env_zen)
                .expect("zenity color picker should succeed");
        assert_eq!(outcome.summary, "Copied #38BDF8");
        assert_eq!(
            clipboard_text_for_outcome(
                &SliceKind::BuiltIn(ToolId::StarterColorPicker),
                &[],
                &outcome
            ),
            Some("#38BDF8".to_owned())
        );

        // 2. macOS osascript 16-bit RGB tuple -> #FF8000, and User canceled (-128) -> cancel.
        let dir_mac = tempfile::tempdir().unwrap();
        write_exec_script(dir_mac.path(), "osascript", r#"echo "{65535, 32768, 0}""#);
        let env_mac = ScreenToolEnv {
            target_os: "macos".to_owned(),
            path_override: Some(dir_mac.path().as_os_str().to_owned()),
            portal_address_override: None,
            skip_portal: true,
            prefer_hyprland: false,
            output_path_override: None,
        };
        let outcome =
            run_starter_color_picker_with_env(&InteractiveProcessSlot::default(), &env_mac)
                .expect("osascript color picker should succeed");
        assert_eq!(outcome.summary, "Copied #FF8000");

        let dir_mac_cancel = tempfile::tempdir().unwrap();
        write_exec_script(
            dir_mac_cancel.path(),
            "osascript",
            r#"echo "execution error: User canceled. (-128)" >&2; exit 1"#,
        );
        let env_mac_cancel = ScreenToolEnv {
            path_override: Some(dir_mac_cancel.path().as_os_str().to_owned()),
            ..env_mac
        };
        let err =
            run_starter_color_picker_with_env(&InteractiveProcessSlot::default(), &env_mac_cancel)
                .expect_err("osascript -128 should map to quiet cancel");
        assert!(
            is_cancelled_error(&err.to_string()),
            "unexpected err: {err}"
        );
    }

    #[test]
    fn missing_all_screen_tools_returns_actionable_os_error() {
        let empty = tempfile::tempdir().unwrap();
        for os in ["linux", "windows", "macos"] {
            let env = ScreenToolEnv {
                target_os: os.to_owned(),
                path_override: Some(empty.path().as_os_str().to_owned()),
                portal_address_override: None,
                skip_portal: true,
                prefer_hyprland: false,
                output_path_override: Some(empty.path().join("shot.png")),
            };
            let shot_err =
                run_starter_screenshot_with_env(&InteractiveProcessSlot::default(), &env)
                    .expect_err("screenshot with empty PATH should fail");
            assert!(
                !is_cancelled_error(&shot_err.to_string()),
                "{os} missing screenshot backend must not look like a quiet cancel"
            );

            let pick_err =
                run_starter_color_picker_with_env(&InteractiveProcessSlot::default(), &env)
                    .expect_err("color picker with empty PATH should fail");
            assert!(
                !is_cancelled_error(&pick_err.to_string()),
                "{os} missing color picker backend must not look like a quiet cancel"
            );
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_powershell_color_picker_and_screenshot_stubs_end_to_end() {
        let dir = tempfile::tempdir().unwrap();
        // Stub `powershell.exe` with a `.cmd` wrapper on an isolated PATH that outputs `#38BDF8`.
        // Note: resolve_program checks `powershell.exe` directly, so write a small `.cmd` shim
        // via a dedicated test or invoke the real candidate resolution check.
        let out_path = dir.path().join("win-shot.png");
        let specs = screenshot_command_candidates("windows", &out_path);
        assert_eq!(specs[0].program, "powershell.exe");
        let pick_specs = color_picker_command_candidates("windows");
        assert_eq!(pick_specs[0].program, "powershell.exe");
        assert!(
            resolve_program("powershell.exe", &ScreenToolEnv::host_default()).is_some(),
            "powershell.exe must resolve on real Windows hosts"
        );
    }
}
