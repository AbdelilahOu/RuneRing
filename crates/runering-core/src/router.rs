use std::path::{Path, PathBuf};

use crate::RingCategory;

/// Classifies a single file path by its extension (case-insensitive).
///
/// Unrecognized or missing extensions classify as [`RingCategory::Files`].
pub fn classify_path(path: &Path) -> RingCategory {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return RingCategory::Files;
    };

    match ext.to_ascii_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "avif" | "gif" | "bmp" | "tiff" | "heic" | "heif"
        | "hif" | "jxl" => RingCategory::Images,
        "mp4" | "mkv" | "mov" | "webm" | "avi" => RingCategory::Video,
        "mp3" | "wav" | "m4a" | "flac" | "ogg" | "aac" | "aiff" => RingCategory::Audio,
        "pdf" => RingCategory::Pdf,
        _ => RingCategory::Files,
    }
}

/// Routes a slice of file paths to the appropriate contextual [`RingCategory`].
///
/// - Empty slice -> [`RingCategory::Starter`]
/// - Homogeneous images / video / audio / pdf -> matching category
/// - Mixed types, unknown extensions, or extensionless files -> [`RingCategory::Files`]
pub fn route_files(paths: &[PathBuf]) -> RingCategory {
    let Some((first, rest)) = paths.split_first() else {
        return RingCategory::Starter;
    };

    let first_cat = classify_path(first);
    if first_cat == RingCategory::Files {
        return RingCategory::Files;
    }

    if rest.iter().all(|p| classify_path(p) == first_cat) {
        first_cat
    } else {
        RingCategory::Files
    }
}
