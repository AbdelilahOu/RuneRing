use std::ffi::OsStr;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::error::WorkerError;
use crate::runner::JobOutcome;
use crate::save::{
    copy_path_recursive, move_path, path_exists, unique_path_in_dir, unique_sibling_path,
};
use crate::undo::{UndoEntry, UndoStore};

/// Moves `inputs` into `dest_dir` without overwriting existing files, falling back to
/// copy+remove across devices, and records all `(from, to)` moves in `undo`.
pub fn move_with_undo(
    inputs: &[PathBuf],
    dest_dir: &Path,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    if inputs.is_empty() {
        return Err(WorkerError::InvalidInput("no input files provided".into()));
    }
    ensure_dest_dir(dest_dir)?;

    let mut moved_pairs = Vec::with_capacity(inputs.len());
    for src in inputs {
        if !path_exists(src) {
            return Err(WorkerError::InvalidInput(format!(
                "source path does not exist: {}",
                src.display()
            )));
        }
        let file_name = src.file_name().ok_or_else(|| {
            WorkerError::InvalidInput(format!("source has no file name: {}", src.display()))
        })?;
        let dst = unique_path_in_dir(dest_dir, file_name);
        move_path(src, &dst)?;
        moved_pairs.push((src.clone(), dst));
    }

    let primary_output = moved_pairs.first().map(|(_, to)| to.clone());
    let count = moved_pairs.len();
    let undo_id = undo.record(&UndoEntry {
        action: format!("Move {count} item(s)"),
        created_outputs: vec![],
        moved_pairs,
    })?;

    Ok(JobOutcome {
        summary: format!("Moved {count} item(s) to {}", dest_dir.display()),
        primary_output,
        undo_id: Some(undo_id),
    })
}

/// Copies `inputs` into `dest_dir` without overwriting existing files and records created
/// outputs in `undo`.
pub fn copy_with_undo(
    inputs: &[PathBuf],
    dest_dir: &Path,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    if inputs.is_empty() {
        return Err(WorkerError::InvalidInput("no input files provided".into()));
    }
    ensure_dest_dir(dest_dir)?;

    let mut created_outputs = Vec::with_capacity(inputs.len());
    for src in inputs {
        if !path_exists(src) {
            return Err(WorkerError::InvalidInput(format!(
                "source path does not exist: {}",
                src.display()
            )));
        }
        let file_name = src.file_name().ok_or_else(|| {
            WorkerError::InvalidInput(format!("source has no file name: {}", src.display()))
        })?;
        let dst = unique_path_in_dir(dest_dir, file_name);
        copy_path_recursive(src, &dst)?;
        created_outputs.push(dst);
    }

    let primary_output = created_outputs.first().cloned();
    let count = created_outputs.len();
    let undo_id = undo.record(&UndoEntry {
        action: format!("Copy {count} item(s)"),
        created_outputs,
        moved_pairs: vec![],
    })?;

    Ok(JobOutcome {
        summary: format!("Copied {count} item(s) to {}", dest_dir.display()),
        primary_output,
        undo_id: Some(undo_id),
    })
}

/// Creates a non-destructive `.zip` archive sibling to `inputs[0]` and records it in `undo`.
pub fn zip_files(
    inputs: &[PathBuf],
    archive_name: Option<&str>,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    if inputs.is_empty() {
        return Err(WorkerError::InvalidInput("no input files provided".into()));
    }
    for src in inputs {
        if !path_exists(src) {
            return Err(WorkerError::InvalidInput(format!(
                "source path does not exist: {}",
                src.display()
            )));
        }
    }

    let base_dir = inputs[0].parent().unwrap_or_else(|| Path::new("."));
    let archive_path = match archive_name {
        Some(name) => {
            let trimmed = name.trim();
            if trimmed.is_empty() || trimmed.contains('/') || trimmed.contains('\\') {
                return Err(WorkerError::InvalidInput(format!(
                    "invalid archive name: `{name}`"
                )));
            }
            let stem = trimmed
                .strip_suffix(".zip")
                .or_else(|| trimmed.strip_suffix(".ZIP"))
                .unwrap_or(trimmed);
            unique_sibling_path(&base_dir.join(stem), "", "zip")
        }
        None => {
            if inputs.len() == 1 {
                unique_sibling_path(&inputs[0], "", "zip")
            } else {
                unique_sibling_path(&base_dir.join("archive"), "", "zip")
            }
        }
    };

    let file = File::create(&archive_path)?;
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    for src in inputs {
        let root_name = src.file_name().ok_or_else(|| {
            WorkerError::InvalidInput(format!("source has no file name: {}", src.display()))
        })?;
        add_path_to_zip(&mut writer, src, Path::new(root_name), options)?;
    }

    writer.finish()?;

    let undo_id = undo.record(&UndoEntry {
        action: format!("Zip {} item(s)", inputs.len()),
        created_outputs: vec![archive_path.clone()],
        moved_pairs: vec![],
    })?;

    Ok(JobOutcome {
        summary: format!(
            "Created archive {}",
            archive_path
                .file_name()
                .and_then(OsStr::to_str)
                .unwrap_or("archive.zip")
        ),
        primary_output: Some(archive_path),
        undo_id: Some(undo_id),
    })
}

/// Renames `input` to `new_name` in the same parent directory without overwriting existing files.
pub fn rename_file(
    input: &Path,
    new_name: &str,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    let trimmed = new_name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
    {
        return Err(WorkerError::InvalidInput(format!(
            "invalid file name: `{new_name}`"
        )));
    }

    if !path_exists(input) {
        return Err(WorkerError::InvalidInput(format!(
            "source path does not exist: {}",
            input.display()
        )));
    }

    let parent = input.parent().unwrap_or_else(|| Path::new(""));
    let dst = if parent.as_os_str().is_empty() {
        PathBuf::from(trimmed)
    } else {
        parent.join(trimmed)
    };

    if dst == input {
        return Err(WorkerError::InvalidInput(
            "new name is identical to the current file name".into(),
        ));
    }

    if path_exists(&dst) {
        return Err(WorkerError::InvalidInput(format!(
            "target path already exists: {}",
            dst.display()
        )));
    }

    fs::rename(input, &dst)?;

    let undo_id = undo.record(&UndoEntry {
        action: format!("Rename to {trimmed}"),
        created_outputs: vec![],
        moved_pairs: vec![(input.to_path_buf(), dst.clone())],
    })?;

    Ok(JobOutcome {
        summary: format!("Renamed to {trimmed}"),
        primary_output: Some(dst),
        undo_id: Some(undo_id),
    })
}

/// Formats a list of paths as newline-separated text suitable for clipboard copy.
pub fn format_copy_paths(inputs: &[PathBuf]) -> String {
    inputs
        .iter()
        .map(|p| p.to_string_lossy())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Expands `{path}`, `{dir}`, `{stem}`, and `{ext}` placeholders in `template` using `path`.
pub fn expand_shell_template(template: &str, path: &Path) -> String {
    let full = path.to_string_lossy();
    let dir = path
        .parent()
        .map(|p| p.to_string_lossy())
        .unwrap_or_default();
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy())
        .unwrap_or_default();

    template
        .replace("{path}", &full)
        .replace("{dir}", &dir)
        .replace("{stem}", &stem)
        .replace("{ext}", &ext)
}

/// Executes a custom shell slice command with `{path}`/`{dir}`/`{stem}`/`{ext}`-expanded args.
pub fn run_shell_slice(
    cmd: &str,
    args: &[String],
    input: &Path,
) -> Result<JobOutcome, WorkerError> {
    if cmd.trim().is_empty() {
        return Err(WorkerError::InvalidInput(
            "command must not be empty".into(),
        ));
    }

    let expanded_args: Vec<String> = args
        .iter()
        .map(|arg| expand_shell_template(arg, input))
        .collect();

    let output = Command::new(cmd).args(&expanded_args).output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(WorkerError::CommandFailed {
            cmd: cmd.to_string(),
            status: output.status.code(),
            stderr,
        });
    }

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let summary = if stdout.is_empty() {
        format!("Ran `{cmd}`")
    } else {
        stdout
    };

    Ok(JobOutcome {
        summary,
        primary_output: None,
        undo_id: None,
    })
}

/// Metadata summary returned by [`file_info`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileInfoReport {
    pub name: String,
    pub size_bytes: u64,
    pub extension: String,
    pub is_dir: bool,
    pub image_dimensions: Option<(u32, u32)>,
    pub summary: String,
}

/// Reads metadata for `input`, formats a human-readable size, and detects image dimensions
/// if `input` is an image file.
pub fn file_info(input: &Path) -> Result<FileInfoReport, WorkerError> {
    if !path_exists(input) {
        return Err(WorkerError::InvalidInput(format!(
            "path does not exist: {}",
            input.display()
        )));
    }

    let meta = fs::metadata(input)?;
    let is_dir = meta.is_dir();
    let size_bytes = if is_dir { 0 } else { meta.len() };
    let name = input
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| input.display().to_string());
    let extension = if is_dir {
        String::new()
    } else {
        input
            .extension()
            .and_then(OsStr::to_str)
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default()
    };
    let image_dimensions = if is_dir {
        None
    } else {
        image::image_dimensions(input).ok()
    };

    let summary = if is_dir {
        format!("{name} (Directory)")
    } else {
        let human = format_human_size(size_bytes);
        if let Some((w, h)) = image_dimensions {
            format!("{name} — {human} ({w}x{h})")
        } else {
            format!("{name} — {human}")
        }
    };

    Ok(FileInfoReport {
        name,
        size_bytes,
        extension,
        is_dir,
        image_dimensions,
        summary,
    })
}

/// Classifies top-level regular files in `dir` into `Images/`, `Videos/`, `Audio/`,
/// `Documents/`, `Archives/`, and `Other/`, moving them non-destructively and recording
/// every `(from, to)` move in `undo` so one-click Undo restores the entire folder.
pub fn organize_folder(dir: &Path, undo: &UndoStore) -> Result<JobOutcome, WorkerError> {
    if !dir.exists() || !dir.is_dir() {
        return Err(WorkerError::InvalidInput(format!(
            "path is not an existing directory: {}",
            dir.display()
        )));
    }

    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());

    let mut moved_pairs = Vec::new();
    for entry in entries {
        let file_type = entry.file_type()?;
        if !file_type.is_file() {
            continue;
        }
        let src = entry.path();
        let category = classify_extension(src.extension().and_then(OsStr::to_str));
        let dest_dir = dir.join(category);
        fs::create_dir_all(&dest_dir)?;
        let dst = unique_path_in_dir(&dest_dir, &entry.file_name());
        move_path(&src, &dst)?;
        moved_pairs.push((src, dst));
    }

    if moved_pairs.is_empty() {
        return Ok(JobOutcome {
            summary: format!("No files to organize in {}", dir.display()),
            primary_output: Some(dir.to_path_buf()),
            undo_id: None,
        });
    }

    let count = moved_pairs.len();
    let undo_id = undo.record(&UndoEntry {
        action: format!("Organize folder ({count} file(s))"),
        created_outputs: vec![],
        moved_pairs,
    })?;

    Ok(JobOutcome {
        summary: format!("Organized {count} file(s) in {}", dir.display()),
        primary_output: Some(dir.to_path_buf()),
        undo_id: Some(undo_id),
    })
}

fn format_human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;

    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn classify_extension(ext: Option<&str>) -> &'static str {
    let Some(ext) = ext else {
        return "Other";
    };
    match ext.to_ascii_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "tiff" | "tif" | "svg" | "ico"
        | "heic" | "heif" | "avif" => "Images",
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "flv" | "wmv" | "m4v" | "mpg" | "mpeg" => "Videos",
        "mp3" | "wav" | "flac" | "m4a" | "aac" | "ogg" | "opus" | "wma" | "aiff" => "Audio",
        "pdf" | "doc" | "docx" | "txt" | "md" | "rtf" | "odt" | "xls" | "xlsx" | "csv" | "ppt"
        | "pptx" | "epub" | "json" | "toml" | "yaml" | "yml" | "xml" | "html" | "htm" => {
            "Documents"
        }
        "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "7z" | "rar" | "zst" => "Archives",
        _ => "Other",
    }
}

fn ensure_dest_dir(dest_dir: &Path) -> Result<(), WorkerError> {
    if dest_dir.exists() {
        if !dest_dir.is_dir() {
            return Err(WorkerError::InvalidInput(format!(
                "destination is not a directory: {}",
                dest_dir.display()
            )));
        }
    } else {
        fs::create_dir_all(dest_dir)?;
    }
    Ok(())
}

fn add_path_to_zip(
    writer: &mut ZipWriter<File>,
    src: &Path,
    rel_name: &Path,
    options: SimpleFileOptions,
) -> Result<(), WorkerError> {
    let meta = fs::metadata(src)?;
    if meta.is_dir() {
        let dir_entry = format!("{}/", zip_entry_name(rel_name));
        writer.add_directory(dir_entry, options)?;
        let mut entries: Vec<_> = fs::read_dir(src)?.collect::<Result<_, _>>()?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let child_src = entry.path();
            let child_rel = rel_name.join(entry.file_name());
            add_path_to_zip(writer, &child_src, &child_rel, options)?;
        }
    } else {
        writer.start_file(zip_entry_name(rel_name), options)?;
        let mut f = File::open(src)?;
        io::copy(&mut f, writer)?;
    }
    Ok(())
}

fn zip_entry_name(rel: &Path) -> String {
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}
