use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Computes a non-overwriting sibling path for `input` with the given `suffix` and `ext`.
///
/// For example, `photo.png` with suffix `"_compressed"` and ext `"jpg"` yields
/// `photo_compressed.jpg`. If that path already exists, it auto-increments to
/// `photo_compressed_2.jpg`, `photo_compressed_3.jpg`, etc.
pub fn unique_sibling_path(input: &Path, suffix: &str, ext: &str) -> PathBuf {
    let parent = input.parent().unwrap_or_else(|| Path::new(""));
    let stem = input
        .file_stem()
        .map(OsStr::to_os_string)
        .unwrap_or_else(|| OsString::from("output"));
    let clean_ext = ext.trim_start_matches('.');

    let build = |counter: Option<u32>| -> PathBuf {
        let mut name = stem.clone();
        name.push(suffix);
        if let Some(n) = counter {
            name.push(format!("_{n}"));
        }
        if !clean_ext.is_empty() {
            name.push(".");
            name.push(clean_ext);
        }
        if parent.as_os_str().is_empty() {
            PathBuf::from(name)
        } else {
            parent.join(name)
        }
    };

    let first = build(None);
    if !path_exists(&first) {
        return first;
    }

    let mut counter = 2u32;
    loop {
        let candidate = build(Some(counter));
        if !path_exists(&candidate) {
            return candidate;
        }
        counter = counter.saturating_add(1);
    }
}

/// Computes a non-overwriting path inside `dir` for the given `file_name`.
pub fn unique_path_in_dir(dir: &Path, file_name: &OsStr) -> PathBuf {
    let candidate = dir.join(file_name);
    let ext = candidate
        .extension()
        .and_then(OsStr::to_str)
        .unwrap_or("");
    unique_sibling_path(&candidate, "", ext)
}

/// Returns true if a file, directory, or symlink exists at `path` (including dangling symlinks).
pub(crate) fn path_exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Moves a file or directory from `from` to `to`, falling back to recursive copy + remove
/// when `fs::rename` fails across filesystems.
pub(crate) fn move_path(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(parent) = to.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(rename_err) => {
            // Fallback for cross-device moves (EXDEV) or platform rename limits.
            if copy_path_recursive(from, to).is_ok() {
                remove_path_any(from)?;
                Ok(())
            } else {
                Err(rename_err)
            }
        }
    }
}

/// Recursively copies a file or directory from `from` to `to`.
pub(crate) fn copy_path_recursive(from: &Path, to: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(from)?;
    if meta.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            let child_src = entry.path();
            let child_dst = to.join(entry.file_name());
            copy_path_recursive(&child_src, &child_dst)?;
        }
        Ok(())
    } else {
        if let Some(parent) = to.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::copy(from, to)?;
        Ok(())
    }
}

/// Removes a file, symlink, or directory tree.
pub(crate) fn remove_path_any(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}
