use std::fs;
use std::io::Cursor;
use std::path::Path;

use fast_image_resize::images::Image as FirImage;
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageEncoder, ImageFormat, RgbaImage};

use crate::error::WorkerError;
use crate::runner::JobOutcome;
use crate::save::unique_sibling_path;
use crate::undo::{UndoEntry, UndoStore};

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
    let img = image::open(input)?;
    let bytes = encode_target(&img, target, 90)?;
    let out_path = unique_sibling_path(input, "", target.extension());
    fs::write(&out_path, &bytes)?;

    let undo_id = undo.record(&UndoEntry {
        action: format!("Convert image to {}", target.label()),
        created_outputs: vec![out_path.clone()],
        moved_pairs: vec![],
    })?;

    Ok(JobOutcome {
        summary: format!(
            "Converted to {} ({} bytes)",
            target.label(),
            bytes.len()
        ),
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

    let img = image::open(input)?;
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

    let img = image::open(input)?;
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

/// Decodes all QR code payloads found in `input` using `rqrr`.
pub fn decode_qr(input: &Path) -> Result<Vec<String>, WorkerError> {
    let img = image::open(input)?;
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
        let img = image::open(input)?;
        let raw_png = encode_target(&img, ImageFormatTarget::Png, quality)?;
        let preset = if quality <= 50 { 3 } else { 2 };
        let opts = oxipng::Options::from_preset(preset);
        let optimized = oxipng::optimize_from_memory(&raw_png, &opts)
            .map_err(|e| WorkerError::Image(e.to_string()))?;
        Ok((optimized, "png"))
    } else {
        let img = image::open(input)?;
        let bytes = encode_target(&img, ImageFormatTarget::Jpg, quality)?;
        Ok((bytes, "jpg"))
    }
}
