use std::path::PathBuf;
use std::process::Command;

use runering_core::{FolderMode, SliceKind, ToolId};
use runering_workers::tools::{ai, files, images, media, pdf};
use runering_workers::{JobOutcome, UndoStore, WorkerError};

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
    FileDest {
        dest_dir: PathBuf,
    },
    FileRename {
        new_name: String,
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
    execute_slice_with_params(kind, inputs, &ToolParams::Default, undo)
}

/// Executes a triggered radial slice off the UI thread with explicit [`ToolParams`].
pub fn execute_slice_with_params(
    kind: &SliceKind,
    inputs: &[PathBuf],
    params: &ToolParams,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    match kind {
        SliceKind::BuiltIn(tool) => execute_builtin(*tool, inputs, params, undo),
        SliceKind::ShellCommand { cmd, args } => {
            let first = require_first(inputs, "Shell command")?;
            files::run_shell_slice(cmd, args, first)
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
            Ok(JobOutcome {
                summary: format!("Launched {program}"),
                primary_output: inputs.first().cloned(),
                undo_id: None,
            })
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
            cmd.spawn().map_err(|err| WorkerError::CommandFailed {
                cmd: opener.to_owned(),
                status: None,
                stderr: err.to_string(),
            })?;
            Ok(JobOutcome {
                summary: format!("Opened {url}"),
                primary_output: None,
                undo_id: None,
            })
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
) -> Result<JobOutcome, WorkerError> {
    match tool {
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
            images::crop_image(input, 0, 0, 512, 512, undo)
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
                    let stem = input
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("file");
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
        ToolId::StarterScreenshot => run_starter_screenshot(),
        ToolId::StarterColorPicker => run_starter_color_picker(),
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
    }
}

fn default_screenshot_path() -> PathBuf {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let base = std::env::var("HOME")
        .ok()
        .filter(|h| !h.is_empty())
        .map(|h| PathBuf::from(h).join("Pictures"))
        .filter(|p| p.exists())
        .unwrap_or_else(std::env::temp_dir);
    base.join(format!("runering_screenshot_{ts}.png"))
}

fn run_starter_screenshot() -> Result<JobOutcome, WorkerError> {
    // Prefer hyprshot on Hyprland, falling back to slurp + grim on generic Wayland.
    let hyprshot = Command::new("hyprshot").args(["-m", "region"]).output();
    match hyprshot {
        Ok(out) if out.status.success() => {
            return Ok(JobOutcome {
                summary: "Screenshot captured".to_owned(),
                primary_output: None,
                undo_id: None,
            });
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            if !stderr.is_empty() {
                return Err(WorkerError::CommandFailed {
                    cmd: "hyprshot".to_owned(),
                    status: out.status.code(),
                    stderr,
                });
            }
        }
        Err(_) => {}
    }

    let slurp = Command::new("slurp").output().map_err(|err| {
        WorkerError::CommandFailed {
            cmd: "hyprshot / slurp".to_owned(),
            status: None,
            stderr: format!("Screenshot tool unavailable ({err})"),
        }
    })?;
    if !slurp.status.success() {
        return Err(WorkerError::CommandFailed {
            cmd: "slurp".to_owned(),
            status: slurp.status.code(),
            stderr: String::from_utf8_lossy(&slurp.stderr).trim().to_owned(),
        });
    }
    let region = String::from_utf8_lossy(&slurp.stdout).trim().to_owned();
    if region.is_empty() {
        return Err(WorkerError::InvalidInput(
            "Screenshot region cancelled".to_owned(),
        ));
    }

    let out_path = default_screenshot_path();
    let grim = Command::new("grim")
        .args(["-g", &region])
        .arg(&out_path)
        .output()
        .map_err(|err| WorkerError::CommandFailed {
            cmd: "grim".to_owned(),
            status: None,
            stderr: format!("grim unavailable ({err})"),
        })?;
    if !grim.status.success() {
        return Err(WorkerError::CommandFailed {
            cmd: "grim".to_owned(),
            status: grim.status.code(),
            stderr: String::from_utf8_lossy(&grim.stderr).trim().to_owned(),
        });
    }

    Ok(JobOutcome {
        summary: format!(
            "Saved {}",
            out_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("screenshot.png")
        ),
        primary_output: Some(out_path),
        undo_id: None,
    })
}

fn run_starter_color_picker() -> Result<JobOutcome, WorkerError> {
    let out = Command::new("hyprpicker")
        .arg("-a")
        .output()
        .map_err(|err| WorkerError::CommandFailed {
            cmd: "hyprpicker".to_owned(),
            status: None,
            stderr: format!("hyprpicker unavailable ({err})"),
        })?;
    if !out.status.success() {
        return Err(WorkerError::CommandFailed {
            cmd: "hyprpicker".to_owned(),
            status: out.status.code(),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        });
    }
    let picked = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    let summary = if picked.is_empty() {
        "Color copied to clipboard".to_owned()
    } else {
        format!("Picked {picked}")
    };
    Ok(JobOutcome {
        summary,
        primary_output: None,
        undo_id: None,
    })
}
