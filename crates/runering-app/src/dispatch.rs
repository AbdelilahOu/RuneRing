use std::path::PathBuf;
use std::process::Command;

use runering_core::{FolderMode, SliceKind, ToolId};
use runering_workers::tools::{files, images};
use runering_workers::{JobOutcome, UndoStore, WorkerError};

/// Executes a triggered radial slice off the UI thread.
pub fn execute_slice(
    kind: &SliceKind,
    inputs: &[PathBuf],
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    match kind {
        SliceKind::BuiltIn(tool) => execute_builtin(*tool, inputs, undo),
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
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    match tool {
        ToolId::ImageConvert => {
            let input = require_first(inputs, "Convert")?;
            let target = match input
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .as_deref()
            {
                Some("png") => images::ImageFormatTarget::Webp,
                _ => images::ImageFormatTarget::Png,
            };
            images::convert_image(input, target, undo)
        }
        ToolId::ImageCompress => {
            let input = require_first(inputs, "Compress")?;
            images::compress_image(input, 82, undo)
        }
        ToolId::ImageResize => {
            let input = require_first(inputs, "Resize")?;
            images::resize_image(input, 1280, 720, undo)
        }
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
            let dest = input
                .parent()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            files::copy_with_undo(inputs, &dest, undo)
        }
        ToolId::FileMove => {
            let input = require_first(inputs, "Move")?;
            let dest = input
                .parent()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            files::move_with_undo(inputs, &dest, undo)
        }
        ToolId::FileRename => {
            let input = require_first(inputs, "Rename")?;
            let stem = input
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("file");
            let ext = input.extension().and_then(|e| e.to_str());
            let new_name = match ext {
                Some(e) if !e.is_empty() => format!("{stem}_renamed.{e}"),
                _ => format!("{stem}_renamed"),
            };
            files::rename_file(input, &new_name, undo)
        }
        ToolId::PdfMerge => Ok(JobOutcome {
            summary: format!("PDF Merge queued ({} file(s))", inputs.len()),
            primary_output: inputs.first().cloned(),
            undo_id: None,
        }),
        ToolId::PdfSplit => Ok(JobOutcome {
            summary: "PDF Split queued".to_owned(),
            primary_output: inputs.first().cloned(),
            undo_id: None,
        }),
        ToolId::PdfCompress => Ok(JobOutcome {
            summary: "PDF Compress queued".to_owned(),
            primary_output: inputs.first().cloned(),
            undo_id: None,
        }),
        ToolId::PdfPagesToImages => Ok(JobOutcome {
            summary: "PDF To Images queued".to_owned(),
            primary_output: inputs.first().cloned(),
            undo_id: None,
        }),
        ToolId::PdfExtractText => Ok(JobOutcome {
            summary: "PDF Extract Text queued".to_owned(),
            primary_output: inputs.first().cloned(),
            undo_id: None,
        }),
        ToolId::VideoCompress => Ok(JobOutcome {
            summary: "Video Compress queued".to_owned(),
            primary_output: inputs.first().cloned(),
            undo_id: None,
        }),
        ToolId::VideoTrim => Ok(JobOutcome {
            summary: "Video Trim queued".to_owned(),
            primary_output: inputs.first().cloned(),
            undo_id: None,
        }),
        ToolId::VideoToGif => Ok(JobOutcome {
            summary: "Video To GIF queued".to_owned(),
            primary_output: inputs.first().cloned(),
            undo_id: None,
        }),
        ToolId::VideoExtractAudio => Ok(JobOutcome {
            summary: "Video Extract Audio queued".to_owned(),
            primary_output: inputs.first().cloned(),
            undo_id: None,
        }),
        ToolId::VideoChangeSpeed => Ok(JobOutcome {
            summary: "Video Speed queued".to_owned(),
            primary_output: inputs.first().cloned(),
            undo_id: None,
        }),
        ToolId::AudioConvert => Ok(JobOutcome {
            summary: "Audio Convert queued".to_owned(),
            primary_output: inputs.first().cloned(),
            undo_id: None,
        }),
        ToolId::AudioTrim => Ok(JobOutcome {
            summary: "Audio Trim queued".to_owned(),
            primary_output: inputs.first().cloned(),
            undo_id: None,
        }),
        ToolId::AudioChangeSpeed => Ok(JobOutcome {
            summary: "Audio Speed queued".to_owned(),
            primary_output: inputs.first().cloned(),
            undo_id: None,
        }),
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
