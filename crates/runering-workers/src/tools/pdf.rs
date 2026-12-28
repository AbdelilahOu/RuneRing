use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use lopdf::{Document, Object, ObjectId};

use crate::error::WorkerError;
use crate::runner::JobOutcome;
use crate::save::{path_exists, unique_sibling_path};
use crate::undo::{UndoEntry, UndoStore};

/// Merges two or more PDF files in order into a non-destructive sibling PDF next to `inputs[0]`.
pub fn merge_pdfs(inputs: &[PathBuf], undo: &UndoStore) -> Result<JobOutcome, WorkerError> {
    if inputs.len() < 2 {
        return Err(WorkerError::InvalidInput(
            "at least 2 PDF files are required to merge".into(),
        ));
    }

    for path in inputs {
        if !path_exists(path) {
            return Err(WorkerError::InvalidInput(format!(
                "source PDF does not exist: {}",
                path.display()
            )));
        }
    }

    let mut max_id: u32 = 1;
    let mut ordered_pages: Vec<(ObjectId, Object)> = Vec::new();
    let mut documents_objects: BTreeMap<ObjectId, Object> = BTreeMap::new();
    let mut merged = Document::with_version("1.5");

    for path in inputs {
        let mut doc = Document::load(path)?;
        doc.renumber_objects_with(max_id);
        max_id = doc.max_id.saturating_add(1);

        // Preserve exact 1-indexed page order from each source document.
        let page_ids: Vec<ObjectId> = doc.get_pages().into_values().collect();
        for page_id in page_ids {
            let mut page_obj = doc.get_object(page_id)?.to_owned();
            // Copy inherited MediaBox / Resources from parent Pages node if missing on the Page.
            if let Ok(page_dict) = page_obj.as_dict_mut() {
                if let Ok(parent_id) = page_dict.get(b"Parent").and_then(Object::as_reference) {
                    if let Ok(parent_dict) = doc.get_dictionary(parent_id) {
                        for key in [b"MediaBox".as_slice(), b"Resources".as_slice()] {
                            if !page_dict.has(key) {
                                if let Ok(val) = parent_dict.get(key) {
                                    page_dict.set(key, val.clone());
                                }
                            }
                        }
                    }
                }
            }
            ordered_pages.push((page_id, page_obj));
        }

        documents_objects.extend(doc.objects);
    }

    let mut catalog_object: Option<(ObjectId, Object)> = None;
    let mut pages_object: Option<(ObjectId, Object)> = None;

    for (object_id, object) in documents_objects {
        match object.type_name().unwrap_or("") {
            "Catalog" => {
                if catalog_object.is_none() {
                    catalog_object = Some((object_id, object));
                }
            }
            "Pages" => {
                if pages_object.is_none() {
                    pages_object = Some((object_id, object));
                }
            }
            "Page" | "Outlines" | "Outline" => {}
            _ => {
                merged.objects.insert(object_id, object);
            }
        }
    }

    let (pages_id, pages_obj) = pages_object.ok_or_else(|| {
        WorkerError::Pdf("merged PDFs did not contain a root Pages dictionary".into())
    })?;
    let (catalog_id, catalog_obj) = catalog_object.ok_or_else(|| {
        WorkerError::Pdf("merged PDFs did not contain a root Catalog dictionary".into())
    })?;

    let mut kids = Vec::with_capacity(ordered_pages.len());
    for (page_id, page_obj) in ordered_pages {
        let mut page_dict = page_obj.as_dict()?.to_owned();
        page_dict.set("Parent", Object::Reference(pages_id));
        merged
            .objects
            .insert(page_id, Object::Dictionary(page_dict));
        kids.push(Object::Reference(page_id));
    }

    let total_pages = kids.len();
    let mut pages_dict = pages_obj.as_dict()?.to_owned();
    pages_dict.set("Count", Object::Integer(total_pages as i64));
    pages_dict.set("Kids", Object::Array(kids));
    merged
        .objects
        .insert(pages_id, Object::Dictionary(pages_dict));

    let mut catalog_dict = catalog_obj.as_dict()?.to_owned();
    catalog_dict.set("Pages", Object::Reference(pages_id));
    catalog_dict.remove(b"Outlines");
    merged
        .objects
        .insert(catalog_id, Object::Dictionary(catalog_dict));

    merged.trailer.set("Root", Object::Reference(catalog_id));
    merged.max_id = merged.objects.keys().map(|(id, _)| *id).max().unwrap_or(0);
    merged.renumber_objects();
    merged.adjust_zero_pages();

    let output_path = unique_sibling_path(&inputs[0], "_merged", "pdf");
    merged.save(&output_path)?;

    let undo_id = undo.record(&UndoEntry {
        action: format!("Merge {} PDFs", inputs.len()),
        created_outputs: vec![output_path.clone()],
        moved_pairs: vec![],
    })?;

    Ok(JobOutcome {
        summary: format!("Merged {} PDFs ({total_pages} pages)", inputs.len()),
        primary_output: Some(output_path),
        undo_id: Some(undo_id),
    })
}

/// Extracts an inclusive 1-indexed page range `[start_page, end_page]` from `input`
/// into a non-destructive sibling PDF (`_pages_{start}-{end}.pdf`).
pub fn split_pdf(
    input: &Path,
    start_page: u32,
    end_page: u32,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    if start_page == 0 || start_page > end_page {
        return Err(WorkerError::InvalidInput(format!(
            "invalid page range {start_page}..={end_page} (pages are 1-indexed and start must be <= end)"
        )));
    }
    if !path_exists(input) {
        return Err(WorkerError::InvalidInput(format!(
            "source PDF does not exist: {}",
            input.display()
        )));
    }

    let mut doc = Document::load(input)?;
    let pages = doc.get_pages();
    let total_pages = pages.len() as u32;
    if total_pages == 0 || end_page > total_pages {
        return Err(WorkerError::InvalidInput(format!(
            "page range {start_page}..={end_page} exceeds document page count ({total_pages})"
        )));
    }

    let pages_to_delete: Vec<u32> = pages
        .keys()
        .copied()
        .filter(|&page_num| page_num < start_page || page_num > end_page)
        .collect();

    if !pages_to_delete.is_empty() {
        doc.delete_pages(&pages_to_delete);
        doc.prune_objects();
    }

    let suffix = format!("_pages_{start_page}-{end_page}");
    let output_path = unique_sibling_path(input, &suffix, "pdf");
    doc.save(&output_path)?;

    let kept = end_page - start_page + 1;
    let undo_id = undo.record(&UndoEntry {
        action: format!("Split PDF pages {start_page}-{end_page}"),
        created_outputs: vec![output_path.clone()],
        moved_pairs: vec![],
    })?;

    Ok(JobOutcome {
        summary: format!("Extracted {kept} page(s) ({start_page}-{end_page})"),
        primary_output: Some(output_path),
        undo_id: Some(undo_id),
    })
}

/// Prunes unused objects and compresses streams in `input`, saving to a non-destructive
/// sibling `_compressed.pdf`.
pub fn compress_pdf(input: &Path, undo: &UndoStore) -> Result<JobOutcome, WorkerError> {
    if !path_exists(input) {
        return Err(WorkerError::InvalidInput(format!(
            "source PDF does not exist: {}",
            input.display()
        )));
    }

    let mut doc = Document::load(input)?;
    doc.prune_objects();
    doc.compress();

    let output_path = unique_sibling_path(input, "_compressed", "pdf");
    doc.save(&output_path)?;

    let undo_id = undo.record(&UndoEntry {
        action: format!(
            "Compress PDF {}",
            input
                .file_name()
                .and_then(OsStr::to_str)
                .unwrap_or("document.pdf")
        ),
        created_outputs: vec![output_path.clone()],
        moved_pairs: vec![],
    })?;

    Ok(JobOutcome {
        summary: format!(
            "Compressed PDF to {}",
            output_path
                .file_name()
                .and_then(OsStr::to_str)
                .unwrap_or("compressed.pdf")
        ),
        primary_output: Some(output_path),
        undo_id: Some(undo_id),
    })
}

/// Extracts plain text across all pages of `input`.
pub fn extract_pdf_text(input: &Path) -> Result<String, WorkerError> {
    if !path_exists(input) {
        return Err(WorkerError::InvalidInput(format!(
            "source PDF does not exist: {}",
            input.display()
        )));
    }

    let doc = Document::load(input)?;
    let page_nums: Vec<u32> = doc.get_pages().keys().copied().collect();
    if page_nums.is_empty() {
        return Ok(String::new());
    }
    let text = doc.extract_text(&page_nums)?;
    Ok(text)
}

/// Rasterizes each page of `input` to PNG images using external `pdftoppm -png`
/// into a non-destructive sibling directory, recording all created PNGs in `undo`.
pub fn pdf_pages_to_images(input: &Path, undo: &UndoStore) -> Result<JobOutcome, WorkerError> {
    pdf_pages_to_images_with_binary("pdftoppm", input, undo)
}

/// Same as [`pdf_pages_to_images`] with an explicit `pdftoppm` binary path (useful for testing).
pub fn pdf_pages_to_images_with_binary(
    binary: &str,
    input: &Path,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    if !path_exists(input) {
        return Err(WorkerError::InvalidInput(format!(
            "source PDF does not exist: {}",
            input.display()
        )));
    }

    let out_dir = unique_sibling_path(input, "_pages", "");
    fs::create_dir_all(&out_dir)?;
    let prefix = out_dir.join("page");

    let output = match Command::new(binary)
        .arg("-png")
        .arg(input)
        .arg(&prefix)
        .output()
    {
        Ok(out) => out,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            let _ = fs::remove_dir_all(&out_dir);
            return Err(WorkerError::CommandFailed {
                cmd: binary.to_string(),
                status: None,
                stderr: format!(
                    "`{binary}` binary not found on PATH; install poppler-utils to render PDF pages to images"
                ),
            });
        }
        Err(err) => {
            let _ = fs::remove_dir_all(&out_dir);
            return Err(WorkerError::Io(err));
        }
    };

    if !output.status.success() {
        let _ = fs::remove_dir_all(&out_dir);
        return Err(WorkerError::CommandFailed {
            cmd: binary.to_string(),
            status: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        });
    }

    let mut pngs: Vec<PathBuf> = fs::read_dir(&out_dir)?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .and_then(OsStr::to_str)
                .map(|ext| ext.eq_ignore_ascii_case("png"))
                .unwrap_or(false)
        })
        .collect();
    pngs.sort();

    let count = pngs.len();
    let primary_output = pngs.first().cloned().or_else(|| Some(out_dir.clone()));

    let mut created_outputs = pngs;
    created_outputs.push(out_dir);

    let undo_id = undo.record(&UndoEntry {
        action: format!("Render {count} PDF page(s) to PNG"),
        created_outputs,
        moved_pairs: vec![],
    })?;

    Ok(JobOutcome {
        summary: format!("Rendered {count} PDF page(s) to PNG"),
        primary_output,
        undo_id: Some(undo_id),
    })
}

/// Password-protects `input` using AES-256 encryption via external `qpdf`, writing a
/// non-destructive `_protected.pdf` sibling and recording an undo entry.
pub fn protect_pdf(
    input: &Path,
    password: &str,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    protect_pdf_with_binary("qpdf", input, password, undo)
}

/// Same as [`protect_pdf`] with an explicit `qpdf` binary path (useful for testing).
pub fn protect_pdf_with_binary(
    binary: &str,
    input: &Path,
    password: &str,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    if password.trim().is_empty() {
        return Err(WorkerError::InvalidInput(
            "PDF password must not be empty".into(),
        ));
    }
    if !path_exists(input) {
        return Err(WorkerError::InvalidInput(format!(
            "source PDF does not exist: {}",
            input.display()
        )));
    }

    let output_path = unique_sibling_path(input, "_protected", "pdf");

    let output = match Command::new(binary)
        .args(["--encrypt", password, password, "256", "--"])
        .arg(input)
        .arg(&output_path)
        .output()
    {
        Ok(out) => out,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            let _ = fs::remove_file(&output_path);
            return Err(WorkerError::CommandFailed {
                cmd: binary.to_string(),
                status: None,
                stderr: format!(
                    "`{binary}` binary not found on PATH; install qpdf to password-protect PDFs"
                ),
            });
        }
        Err(err) => {
            let _ = fs::remove_file(&output_path);
            return Err(WorkerError::Io(err));
        }
    };

    if !output.status.success() {
        let _ = fs::remove_file(&output_path);
        return Err(WorkerError::CommandFailed {
            cmd: binary.to_string(),
            status: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        });
    }

    let undo_id = undo.record(&UndoEntry {
        action: format!(
            "Password-protect PDF {}",
            input
                .file_name()
                .and_then(OsStr::to_str)
                .unwrap_or("document.pdf")
        ),
        created_outputs: vec![output_path.clone()],
        moved_pairs: vec![],
    })?;

    Ok(JobOutcome {
        summary: format!(
            "Protected PDF as {}",
            output_path
                .file_name()
                .and_then(OsStr::to_str)
                .unwrap_or("protected.pdf")
        ),
        primary_output: Some(output_path),
        undo_id: Some(undo_id),
    })
}
