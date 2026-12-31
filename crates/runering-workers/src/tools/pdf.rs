use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageEncoder, Rgba};
use lopdf::{dictionary, Document, Object, ObjectId, Stream};

use crate::error::WorkerError;
use crate::runner::JobOutcome;
use crate::save::{path_exists, unique_sibling_path};
use crate::tools::ai::{detect_normalized_pii_boxes, NormalizedRedactionBox};
use crate::undo::{UndoEntry, UndoStore};

static PDF_TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Preview raster + offline AI redaction suggestions for a single PDF page.
#[derive(Clone, Debug)]
pub struct PdfPagePreview {
    pub page_index: usize,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub ai_boxes: Vec<NormalizedRedactionBox>,
}

/// Visual style applied when permanently burning redactions into PDF pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RedactionStyle {
    #[default]
    SolidBlack,
    Blur,
}

/// A single active normalized `[0.0..=1.0]` redaction region on a 0-indexed PDF page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageRedaction {
    pub page_index: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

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

fn render_pdf_pages_to_temp_pngs(
    binary: &str,
    input: &Path,
    dpi: u32,
) -> Result<(TempDirGuard, Vec<PathBuf>), WorkerError> {
    if !path_exists(input) {
        return Err(WorkerError::InvalidInput(format!(
            "source PDF does not exist: {}",
            input.display()
        )));
    }

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = PDF_TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "runering-pdf-redact-{}-{seq}-{nonce}",
        std::process::id()
    ));
    fs::create_dir_all(&tmp_dir)?;
    let guard = TempDirGuard(tmp_dir.clone());
    let prefix = tmp_dir.join("page");

    let dpi_str = dpi.to_string();
    let output = match Command::new(binary)
        .args(["-png", "-r", &dpi_str])
        .arg(input)
        .arg(&prefix)
        .output()
    {
        Ok(out) => out,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err(WorkerError::CommandFailed {
                cmd: binary.to_string(),
                status: None,
                stderr: format!(
                    "`{binary}` binary not found on PATH; install poppler-utils to redact PDF pages"
                ),
            });
        }
        Err(err) => return Err(WorkerError::Io(err)),
    };

    if !output.status.success() {
        return Err(WorkerError::CommandFailed {
            cmd: binary.to_string(),
            status: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        });
    }

    let mut pngs: Vec<PathBuf> = fs::read_dir(&tmp_dir)?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .and_then(OsStr::to_str)
                .map(|ext| ext.eq_ignore_ascii_case("png"))
                .unwrap_or(false)
        })
        .collect();
    pngs.sort();

    if pngs.is_empty() {
        return Err(WorkerError::Pdf("PDF contains no renderable pages".into()));
    }

    Ok((guard, pngs))
}

/// Renders all pages of `input` at preview resolution (`110 DPI`), runs offline AI PII/face
/// detection on each page image, and downscales each page RGBA buffer to fit `max_w × max_h`
/// for responsive display inside the PDF Redaction Studio.
pub fn render_pdf_preview_pages(
    input: &Path,
    max_w: u32,
    max_h: u32,
) -> Result<Vec<PdfPagePreview>, WorkerError> {
    let (_guard, pngs) = render_pdf_pages_to_temp_pngs("pdftoppm", input, 150)?;
    let max_w = max_w.max(1);
    let max_h = max_h.max(1);

    let mut previews = Vec::with_capacity(pngs.len());
    for (page_index, png_path) in pngs.iter().enumerate() {
        let ai_boxes = detect_normalized_pii_boxes(png_path);
        let img = image::open(png_path)?;
        let fitted = if img.width() > max_w || img.height() > max_h {
            img.resize(max_w, max_h, FilterType::Lanczos3)
        } else {
            img
        };
        let rgba = fitted.to_rgba8();
        previews.push(PdfPagePreview {
            page_index,
            width: rgba.width(),
            height: rgba.height(),
            rgba: rgba.into_raw(),
            ai_boxes,
        });
    }
    Ok(previews)
}

/// Permanently redacts `input` by rasterizing every page at `150 DPI`, destroying pixels inside
/// every active [`PageRedaction`] using `style` (`SolidBlack` fill or `Blur` sigma `16.0`), and
/// assembling a brand-new image-only PDF sibling (`_redacted.pdf`) with zero underlying text layer.
pub fn save_redacted_pdf(
    input: &Path,
    redactions: &[PageRedaction],
    style: RedactionStyle,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    save_redacted_pdf_with_binary("pdftoppm", input, redactions, style, undo)
}

/// Same as [`save_redacted_pdf`] with an explicit `pdftoppm` binary path (useful for testing).
pub fn save_redacted_pdf_with_binary(
    binary: &str,
    input: &Path,
    redactions: &[PageRedaction],
    style: RedactionStyle,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    const EXPORT_DPI: f32 = 150.0;
    let (_guard, pngs) = render_pdf_pages_to_temp_pngs(binary, input, EXPORT_DPI as u32)?;

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut kid_refs: Vec<Object> = Vec::with_capacity(pngs.len());

    for (page_index, png_path) in pngs.iter().enumerate() {
        let mut rgba = image::open(png_path)?.to_rgba8();
        let (img_w, img_h) = (rgba.width(), rgba.height());
        if img_w == 0 || img_h == 0 {
            continue;
        }

        for r in redactions.iter().filter(|r| r.page_index == page_index) {
            let rx =
                ((r.x.clamp(0.0, 1.0) * img_w as f32).floor() as u32).min(img_w.saturating_sub(1));
            let ry =
                ((r.y.clamp(0.0, 1.0) * img_h as f32).floor() as u32).min(img_h.saturating_sub(1));
            let rw = ((r.w.clamp(0.0, 1.0) * img_w as f32).ceil() as u32)
                .clamp(1, img_w.saturating_sub(rx).max(1));
            let rh = ((r.h.clamp(0.0, 1.0) * img_h as f32).ceil() as u32)
                .clamp(1, img_h.saturating_sub(ry).max(1));

            match style {
                RedactionStyle::SolidBlack => {
                    for y in ry..(ry + rh).min(img_h) {
                        for x in rx..(rx + rw).min(img_w) {
                            rgba.put_pixel(x, y, Rgba([0, 0, 0, 255]));
                        }
                    }
                }
                RedactionStyle::Blur => {
                    let sub = image::imageops::crop_imm(&rgba, rx, ry, rw, rh).to_image();
                    let blurred = image::imageops::blur(&sub, 16.0);
                    image::imageops::replace(&mut rgba, &blurred, i64::from(rx), i64::from(ry));
                }
            }
        }

        let rgb = DynamicImage::ImageRgba8(rgba).to_rgb8();
        let mut jpeg_bytes = Vec::new();
        let encoder = JpegEncoder::new_with_quality(&mut jpeg_bytes, 90);
        encoder.write_image(
            rgb.as_raw(),
            rgb.width(),
            rgb.height(),
            image::ExtendedColorType::Rgb8,
        )?;

        let img_stream = Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => i64::from(img_w),
                "Height" => i64::from(img_h),
                "ColorSpace" => "DeviceRGB",
                "BitsPerComponent" => 8,
                "Filter" => "DCTDecode",
            },
            jpeg_bytes,
        );
        let img_id = doc.add_object(img_stream);

        let pt_w = (img_w as f32) * (72.0 / EXPORT_DPI);
        let pt_h = (img_h as f32) * (72.0 / EXPORT_DPI);

        let content_ops = format!("q\n{pt_w:.2} 0 0 {pt_h:.2} 0 0 cm\n/Im0 Do\nQ\n");
        let content_id = doc.add_object(Stream::new(dictionary! {}, content_ops.into_bytes()));

        let resources_id = doc.add_object(dictionary! {
            "XObject" => dictionary! {
                "Im0" => img_id,
            },
            "ProcSet" => vec!["PDF".into(), "ImageC".into()],
        });

        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), Object::Real(pt_w), Object::Real(pt_h)],
            "Resources" => resources_id,
            "Contents" => content_id,
        });
        kid_refs.push(page_id.into());
    }

    let page_count = kid_refs.len();
    let pages_dict = dictionary! {
        "Type" => "Pages",
        "Kids" => kid_refs,
        "Count" => page_count as i64,
    };
    doc.objects.insert(pages_id, Object::Dictionary(pages_dict));

    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);

    let output_path = unique_sibling_path(input, "_redacted", "pdf");
    doc.save(&output_path)?;

    let undo_id = undo.record(&UndoEntry {
        action: format!("Redact PDF ({} region(s))", redactions.len()),
        created_outputs: vec![output_path.clone()],
        moved_pairs: vec![],
    })?;

    Ok(JobOutcome {
        summary: format!(
            "Redacted PDF ({} region(s), {} page(s))",
            redactions.len(),
            page_count
        ),
        primary_output: Some(output_path),
        undo_id: Some(undo_id),
    })
}
