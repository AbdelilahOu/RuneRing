use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use fast_image_resize::images::Image as FirImage;
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageEncoder, ImageFormat, ImageReader, RgbaImage};

use crate::error::WorkerError;
use crate::runner::JobOutcome;
use crate::save::unique_sibling_path;
use crate::undo::{UndoEntry, UndoStore};

static TEMP_DECODE_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Decodes any image file into a [`DynamicImage`], supporting standard formats natively
/// via the `image` crate (including magic-byte sniffing for misnamed extensions) and
/// transparently falling back to system decoders (`sips` on macOS, `heif-convert`,
/// `magick`, or `ffmpeg`) for container formats such as `.heic`, `.heif`, `.hif`,
/// `.avif`, and `.jxl`.
pub fn open_image(input: &Path) -> Result<DynamicImage, WorkerError> {
    let first_err = match image::open(input) {
        Ok(img) => return Ok(img),
        Err(err) => err,
    };

    // Retry with magic-byte format sniffing in case the extension doesn't match the payload.
    if let Ok(reader) = ImageReader::open(input).and_then(|r| r.with_guessed_format()) {
        if let Ok(img) = reader.decode() {
            return Ok(img);
        }
    }

    // External decoder fallback into a unique temporary PNG (cleaned up on drop).
    let seq = TEMP_DECODE_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_png =
        std::env::temp_dir().join(format!("runering-decode-{}-{seq}.png", std::process::id()));
    let _guard = TempFileGuard(tmp_png.clone());

    let ext = input
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let is_heif = matches!(ext.as_str(), "heic" | "heif" | "hif");

    let mut attempts: Vec<(&str, Vec<String>)> = Vec::new();
    let input_str = input.to_string_lossy().into_owned();
    let out_str = tmp_png.to_string_lossy().into_owned();

    #[cfg(target_os = "macos")]
    attempts.push((
        "sips",
        vec![
            "-s".into(),
            "format".into(),
            "png".into(),
            input_str.clone(),
            "--out".into(),
            out_str.clone(),
        ],
    ));

    // ImageMagick 7 (`magick`) selects primary frame `[0]` cleanly for multi-image HEIC/HEIF/AVIF.
    attempts.push(("magick", vec![format!("{input_str}[0]"), out_str.clone()]));

    if is_heif {
        attempts.push((
            "heif-convert",
            vec![
                "-q".into(),
                "100".into(),
                input_str.clone(),
                out_str.clone(),
            ],
        ));
    }

    attempts.push((
        "ffmpeg",
        vec![
            "-y".into(),
            "-v".into(),
            "error".into(),
            "-i".into(),
            input_str,
            "-frames:v".into(),
            "1".into(),
            out_str,
        ],
    ));

    for (bin, args) in attempts {
        let Ok(output) = Command::new(bin).args(&args).output() else {
            continue;
        };
        if output.status.success() && tmp_png.exists() {
            if let Ok(img) = image::open(&tmp_png) {
                return Ok(img);
            }
        }
        let _ = fs::remove_file(&tmp_png);
    }

    Err(WorkerError::Image(format!(
        "failed to decode {}: {first_err}",
        input
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image")
    )))
}

/// Decodes `input` (supporting native formats plus `.heic`/`.heif`/`.avif` via [`open_image`])
/// and produces a crisp downscaled RGBA8 preview fitting within `max_w x max_h` without upscaling.
///
/// Returns `(orig_w, orig_h, preview_w, preview_h, rgba_bytes)`.
pub fn decode_image_preview_rgba(
    input: &Path,
    max_w: u32,
    max_h: u32,
) -> Result<(u32, u32, u32, u32, Vec<u8>), WorkerError> {
    if max_w == 0 || max_h == 0 {
        return Err(WorkerError::InvalidInput(format!(
            "preview bounds must be non-zero (got {max_w}x{max_h})"
        )));
    }
    let img = open_image(input)?;
    let (orig_w, orig_h) = (img.width(), img.height());
    if orig_w == 0 || orig_h == 0 {
        return Err(WorkerError::Image(
            "decoded image has zero dimensions".into(),
        ));
    }

    let scale = (max_w as f64 / orig_w as f64)
        .min(max_h as f64 / orig_h as f64)
        .min(1.0);
    let preview_w = ((orig_w as f64 * scale).round() as u32).clamp(1, max_w);
    let preview_h = ((orig_h as f64 * scale).round() as u32).clamp(1, max_h);

    let rgba = img.to_rgba8();
    if preview_w == orig_w && preview_h == orig_h {
        return Ok((orig_w, orig_h, preview_w, preview_h, rgba.into_raw()));
    }

    let src_image = FirImage::from_vec_u8(orig_w, orig_h, rgba.into_raw(), PixelType::U8x4)
        .map_err(|e| WorkerError::Image(e.to_string()))?;
    let mut dst_image = FirImage::new(preview_w, preview_h, PixelType::U8x4);
    let mut resizer = Resizer::new();
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
    resizer
        .resize(&src_image, &mut dst_image, Some(&options))
        .map_err(|e| WorkerError::Image(e.to_string()))?;

    Ok((orig_w, orig_h, preview_w, preview_h, dst_image.into_vec()))
}

/// Target output format for [`convert_image`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormatTarget {
    Png,
    Jpg,
    Webp,
}

impl ImageFormatTarget {
    /// Canonical lowercase file extension without a leading dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpg => "jpg",
            Self::Webp => "webp",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpg => "JPG",
            Self::Webp => "WebP",
        }
    }
}

/// Converts `input` to `target` format, writing to a non-overwriting sibling path
/// and recording an undo entry.
pub fn convert_image(
    input: &Path,
    target: ImageFormatTarget,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    let img = open_image(input)?;
    let bytes = encode_target(&img, target, 90)?;
    let out_path = unique_sibling_path(input, "", target.extension());
    fs::write(&out_path, &bytes)?;

    let undo_id = undo.record(&UndoEntry {
        action: format!("Convert image to {}", target.label()),
        created_outputs: vec![out_path.clone()],
        moved_pairs: vec![],
    })?;

    Ok(JobOutcome {
        summary: format!("Converted to {} ({} bytes)", target.label(), bytes.len()),
        primary_output: Some(out_path),
        undo_id: Some(undo_id),
    })
}

/// Estimates the exact compressed output byte length in memory before writing to disk.
pub fn estimate_compressed_size(input: &Path, quality: u8) -> Result<u64, WorkerError> {
    let (bytes, _ext) = encode_compressed_bytes(input, quality)?;
    Ok(bytes.len() as u64)
}

/// Compresses `input` non-destructively to a sibling `*_compressed.*` path and records undo.
pub fn compress_image(
    input: &Path,
    quality: u8,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    let (bytes, ext) = encode_compressed_bytes(input, quality)?;
    let out_path = unique_sibling_path(input, "_compressed", ext);
    fs::write(&out_path, &bytes)?;

    let undo_id = undo.record(&UndoEntry {
        action: format!("Compress image (q={})", quality.clamp(1, 100)),
        created_outputs: vec![out_path.clone()],
        moved_pairs: vec![],
    })?;

    Ok(JobOutcome {
        summary: format!("Compressed to {} bytes", bytes.len()),
        primary_output: Some(out_path),
        undo_id: Some(undo_id),
    })
}

/// High-quality Lanczos3 resize via `fast_image_resize`, writing to a non-overwriting sibling path.
pub fn resize_image(
    input: &Path,
    width: u32,
    height: u32,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    if width == 0 || height == 0 {
        return Err(WorkerError::InvalidInput(format!(
            "resize dimensions must be non-zero (got {width}x{height})"
        )));
    }

    let img = open_image(input)?;
    let rgba = img.to_rgba8();
    let src_image = FirImage::from_vec_u8(
        rgba.width(),
        rgba.height(),
        rgba.into_raw(),
        PixelType::U8x4,
    )
    .map_err(|e| WorkerError::Image(e.to_string()))?;

    let mut dst_image = FirImage::new(width, height, PixelType::U8x4);
    let mut resizer = Resizer::new();
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
    resizer
        .resize(&src_image, &mut dst_image, Some(&options))
        .map_err(|e| WorkerError::Image(e.to_string()))?;

    let resized_rgba = RgbaImage::from_raw(width, height, dst_image.into_vec())
        .ok_or_else(|| WorkerError::Image("failed to reconstruct resized RGBA buffer".into()))?;
    let resized = DynamicImage::ImageRgba8(resized_rgba);

    let target = target_from_path(input);
    let bytes = encode_target(&resized, target, 90)?;
    let suffix = format!("_{width}x{height}");
    let out_path = unique_sibling_path(input, &suffix, target.extension());
    fs::write(&out_path, &bytes)?;

    let undo_id = undo.record(&UndoEntry {
        action: format!("Resize image to {width}x{height}"),
        created_outputs: vec![out_path.clone()],
        moved_pairs: vec![],
    })?;

    Ok(JobOutcome {
        summary: format!("Resized to {width}x{height}"),
        primary_output: Some(out_path),
        undo_id: Some(undo_id),
    })
}

/// Crops `input` to the rectangle `(x, y, width, height)`, validating bounds cleanly.
pub fn crop_image(
    input: &Path,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    if width == 0 || height == 0 {
        return Err(WorkerError::InvalidInput(format!(
            "crop dimensions must be non-zero (got {width}x{height})"
        )));
    }

    let img = open_image(input)?;
    let (img_w, img_h) = (img.width(), img.height());
    let right = x.saturating_add(width);
    let bottom = y.saturating_add(height);

    if x >= img_w || y >= img_h || right > img_w || bottom > img_h {
        return Err(WorkerError::InvalidInput(format!(
            "crop rectangle ({x}, {y}, {width}x{height}) exceeds image bounds {img_w}x{img_h}"
        )));
    }

    let cropped = img.crop_imm(x, y, width, height);
    let target = target_from_path(input);
    let bytes = encode_target(&cropped, target, 90)?;
    let out_path = unique_sibling_path(input, "_cropped", target.extension());
    fs::write(&out_path, &bytes)?;

    let undo_id = undo.record(&UndoEntry {
        action: format!("Crop image to {width}x{height}"),
        created_outputs: vec![out_path.clone()],
        moved_pairs: vec![],
    })?;

    Ok(JobOutcome {
        summary: format!("Cropped to {width}x{height}"),
        primary_output: Some(out_path),
        undo_id: Some(undo_id),
    })
}

/// Returns the `(width, height)` in pixels of `input`, falling back to full decode
/// for container formats like HEIC/HEIF/AVIF.
pub fn image_dimensions(input: &Path) -> Result<(u32, u32), WorkerError> {
    if let Ok(dims) = image::image_dimensions(input) {
        return Ok(dims);
    }
    let img = open_image(input)?;
    Ok((img.width(), img.height()))
}

/// Blurs a rectangular region `(x, y, width, height)` in `input` with Gaussian `blur_sigma`,
/// writing a non-destructive `_redacted.<ext>` sibling and recording an undo entry.
pub fn redact_image(
    input: &Path,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    blur_sigma: f32,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    if width == 0 || height == 0 {
        return Err(WorkerError::InvalidInput(format!(
            "redaction dimensions must be non-zero (got {width}x{height})"
        )));
    }
    if !blur_sigma.is_finite() || blur_sigma <= 0.0 {
        return Err(WorkerError::InvalidInput(format!(
            "blur_sigma must be finite and > 0.0 (got {blur_sigma})"
        )));
    }

    let img = open_image(input)?;
    let (img_w, img_h) = (img.width(), img.height());
    let right = x.saturating_add(width);
    let bottom = y.saturating_add(height);

    if x >= img_w || y >= img_h || right > img_w || bottom > img_h {
        return Err(WorkerError::InvalidInput(format!(
            "redaction rectangle ({x}, {y}, {width}x{height}) exceeds image bounds {img_w}x{img_h}"
        )));
    }

    let mut rgba = img.to_rgba8();
    let region = image::imageops::crop_imm(&rgba, x, y, width, height).to_image();
    let blurred = image::imageops::blur(&region, blur_sigma);
    image::imageops::replace(&mut rgba, &blurred, i64::from(x), i64::from(y));

    let redacted = DynamicImage::ImageRgba8(rgba);
    let target = target_from_path(input);
    let bytes = encode_target(&redacted, target, 90)?;
    let out_path = unique_sibling_path(input, "_redacted", target.extension());
    fs::write(&out_path, &bytes)?;

    let undo_id = undo.record(&UndoEntry {
        action: format!("Redact image region ({width}x{height})"),
        created_outputs: vec![out_path.clone()],
        moved_pairs: vec![],
    })?;

    Ok(JobOutcome {
        summary: format!("Redacted {width}x{height} region"),
        primary_output: Some(out_path),
        undo_id: Some(undo_id),
    })
}

/// Composites `input` centered over a solid `bg_rgba` canvas with `padding` px on each side,
/// writing a non-destructive `_framed.png` sibling and recording an undo entry.
pub fn add_background(
    input: &Path,
    bg_rgba: [u8; 4],
    padding: u32,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    let img = open_image(input)?;
    let fg = img.to_rgba8();
    let pad2 = padding.checked_mul(2).ok_or_else(|| {
        WorkerError::InvalidInput(format!("padding {padding} overflows image dimensions"))
    })?;
    let out_w = fg.width().checked_add(pad2).ok_or_else(|| {
        WorkerError::InvalidInput(format!("padded width overflows u32 (padding={padding})"))
    })?;
    let out_h = fg.height().checked_add(pad2).ok_or_else(|| {
        WorkerError::InvalidInput(format!("padded height overflows u32 (padding={padding})"))
    })?;

    let mut canvas = RgbaImage::from_pixel(out_w, out_h, image::Rgba(bg_rgba));
    image::imageops::overlay(&mut canvas, &fg, i64::from(padding), i64::from(padding));

    let framed = DynamicImage::ImageRgba8(canvas);
    let bytes = encode_target(&framed, ImageFormatTarget::Png, 90)?;
    let out_path = unique_sibling_path(input, "_framed", "png");
    fs::write(&out_path, &bytes)?;

    let undo_id = undo.record(&UndoEntry {
        action: format!("Add background ({padding}px padding)"),
        created_outputs: vec![out_path.clone()],
        moved_pairs: vec![],
    })?;

    Ok(JobOutcome {
        summary: format!("Added background ({out_w}x{out_h})"),
        primary_output: Some(out_path),
        undo_id: Some(undo_id),
    })
}

/// Decodes all QR code payloads found in `input` using `rqrr`.
pub fn decode_qr(input: &Path) -> Result<Vec<String>, WorkerError> {
    let img = open_image(input)?;
    let luma = img.to_luma8();
    let mut prepared = rqrr::PreparedImage::prepare(luma);
    let grids = prepared.detect_grids();

    let mut payloads = Vec::new();
    for grid in grids {
        if let Ok((_meta, content)) = grid.decode() {
            payloads.push(content);
        }
    }

    Ok(payloads)
}

/// Arranges `inputs` (at least 2 images) into a `columns`-wide grid collage with `gap` px
/// dark background spacing, cover-fitting each tile cleanly into uniform cells, and saves a
/// non-destructive sibling `_collage.png` with an undo entry.
pub fn create_collage(
    inputs: &[PathBuf],
    columns: u32,
    gap: u32,
    undo: &UndoStore,
) -> Result<JobOutcome, WorkerError> {
    if inputs.len() < 2 {
        return Err(WorkerError::InvalidInput(format!(
            "create_collage requires at least 2 input images (got {})",
            inputs.len()
        )));
    }
    if columns == 0 {
        return Err(WorkerError::InvalidInput("columns must be > 0".into()));
    }

    let mut images = Vec::with_capacity(inputs.len());
    for path in inputs {
        images.push(open_image(path)?);
    }

    let cell_w = images
        .iter()
        .map(DynamicImage::width)
        .min()
        .unwrap_or(1)
        .max(1);
    let cell_h = images
        .iter()
        .map(DynamicImage::height)
        .min()
        .unwrap_or(1)
        .max(1);

    let count = u32::try_from(images.len())
        .map_err(|_| WorkerError::InvalidInput("too many input images for collage".into()))?;
    let eff_cols = columns.min(count);
    let rows = count.div_ceil(eff_cols);

    let canvas_w = eff_cols
        .checked_mul(cell_w)
        .and_then(|w| {
            eff_cols
                .checked_add(1)
                .and_then(|g| g.checked_mul(gap))
                .and_then(|gp| w.checked_add(gp))
        })
        .ok_or_else(|| WorkerError::InvalidInput("collage canvas width overflows u32".into()))?;
    let canvas_h = rows
        .checked_mul(cell_h)
        .and_then(|h| {
            rows.checked_add(1)
                .and_then(|g| g.checked_mul(gap))
                .and_then(|gp| h.checked_add(gp))
        })
        .ok_or_else(|| WorkerError::InvalidInput("collage canvas height overflows u32".into()))?;

    let mut canvas = RgbaImage::from_pixel(canvas_w, canvas_h, image::Rgba([18, 18, 22, 255]));

    for (idx, img) in images.iter().enumerate() {
        let tile = cover_fit_rgba(img, cell_w, cell_h)?;
        let idx_u32 = idx as u32;
        let col = idx_u32 % eff_cols;
        let row = idx_u32 / eff_cols;
        let x = i64::from(gap) + i64::from(col) * i64::from(cell_w + gap);
        let y = i64::from(gap) + i64::from(row) * i64::from(cell_h + gap);
        image::imageops::overlay(&mut canvas, &tile, x, y);
    }

    let collage = DynamicImage::ImageRgba8(canvas);
    let bytes = encode_target(&collage, ImageFormatTarget::Png, 90)?;
    let out_path = unique_sibling_path(&inputs[0], "_collage", "png");
    fs::write(&out_path, &bytes)?;

    let undo_id = undo.record(&UndoEntry {
        action: format!("Create collage ({} images)", inputs.len()),
        created_outputs: vec![out_path.clone()],
        moved_pairs: vec![],
    })?;

    Ok(JobOutcome {
        summary: format!(
            "Created {}x{} collage from {} images",
            canvas_w,
            canvas_h,
            inputs.len()
        ),
        primary_output: Some(out_path),
        undo_id: Some(undo_id),
    })
}

fn cover_fit_rgba(
    img: &DynamicImage,
    target_w: u32,
    target_h: u32,
) -> Result<RgbaImage, WorkerError> {
    let rgba = img.to_rgba8();
    let (src_w, src_h) = (rgba.width(), rgba.height());
    if src_w == target_w && src_h == target_h {
        return Ok(rgba);
    }

    let scale =
        (f64::from(target_w) / f64::from(src_w)).max(f64::from(target_h) / f64::from(src_h));
    let scaled_w = ((f64::from(src_w) * scale).round() as u32).max(target_w);
    let scaled_h = ((f64::from(src_h) * scale).round() as u32).max(target_h);

    let src_fir = FirImage::from_vec_u8(src_w, src_h, rgba.into_raw(), PixelType::U8x4)
        .map_err(|e| WorkerError::Image(e.to_string()))?;
    let mut dst_fir = FirImage::new(scaled_w, scaled_h, PixelType::U8x4);
    let mut resizer = Resizer::new();
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
    resizer
        .resize(&src_fir, &mut dst_fir, Some(&options))
        .map_err(|e| WorkerError::Image(e.to_string()))?;

    let scaled = RgbaImage::from_raw(scaled_w, scaled_h, dst_fir.into_vec())
        .ok_or_else(|| WorkerError::Image("failed to reconstruct scaled RGBA buffer".into()))?;
    let crop_x = (scaled_w - target_w) / 2;
    let crop_y = (scaled_h - target_h) / 2;
    Ok(image::imageops::crop_imm(&scaled, crop_x, crop_y, target_w, target_h).to_image())
}

fn target_from_path(path: &Path) -> ImageFormatTarget {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg" | "jpeg") => ImageFormatTarget::Jpg,
        Some("webp") => ImageFormatTarget::Webp,
        _ => ImageFormatTarget::Png,
    }
}

fn encode_target(
    img: &DynamicImage,
    target: ImageFormatTarget,
    jpeg_quality: u8,
) -> Result<Vec<u8>, WorkerError> {
    let mut buf = Vec::new();
    match target {
        ImageFormatTarget::Png => {
            img.write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)?;
        }
        ImageFormatTarget::Jpg => {
            let rgb = img.to_rgb8();
            let encoder = JpegEncoder::new_with_quality(&mut buf, jpeg_quality.clamp(1, 100));
            encoder.write_image(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                image::ExtendedColorType::Rgb8,
            )?;
        }
        ImageFormatTarget::Webp => {
            img.write_to(&mut Cursor::new(&mut buf), ImageFormat::WebP)?;
        }
    }
    Ok(buf)
}

fn encode_compressed_bytes(
    input: &Path,
    quality: u8,
) -> Result<(Vec<u8>, &'static str), WorkerError> {
    let quality = quality.clamp(1, 100);
    let is_png = input
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.eq_ignore_ascii_case("png"))
        .unwrap_or(false);

    if is_png {
        let img = open_image(input)?;
        let raw_png = encode_target(&img, ImageFormatTarget::Png, quality)?;
        let preset = if quality <= 50 { 3 } else { 2 };
        let opts = oxipng::Options::from_preset(preset);
        let optimized = oxipng::optimize_from_memory(&raw_png, &opts)
            .map_err(|e| WorkerError::Image(e.to_string()))?;
        Ok((optimized, "png"))
    } else {
        let img = open_image(input)?;
        let bytes = encode_target(&img, ImageFormatTarget::Jpg, quality)?;
        Ok((bytes, "jpg"))
    }
}
