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
        ToolId::StarterClipboard
        | ToolId::StarterScreenshot
        | ToolId::StarterColorPicker
        | ToolId::StarterSettings => {
            Ok(JobOutcome {
                summary: format!("{tool:?} ready in Phase 2"),
                primary_output: None,
                undo_id: None,
            })
        }
    }
}
