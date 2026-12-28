use std::fs;
use std::path::Path;

use image::{GrayImage, Luma, Rgb, RgbImage, Rgba, RgbaImage};
use qrcode::QrCode;
use runering_workers::tools::images::{
    add_background, compress_image, convert_image, create_collage, crop_image, decode_qr,
    estimate_compressed_size, redact_image, resize_image, ImageFormatTarget,
};
use runering_workers::{UndoStore, WorkerError};
use tempfile::tempdir;

fn create_test_png(path: &Path, width: u32, height: u32) {
    let img = RgbaImage::from_fn(width, height, |x, y| {
        Rgba([
            ((x * 255) / width.max(1)) as u8,
            ((y * 255) / height.max(1)) as u8,
            (((x + y) * 127) / (width + height).max(1)) as u8,
            255,
        ])
    });
    img.save(path).unwrap();
}

fn create_test_jpg(path: &Path, width: u32, height: u32) {
    let img = RgbImage::from_fn(width, height, |x, y| {
        Rgb([
            ((x * 255) / width.max(1)) as u8,
            ((y * 255) / height.max(1)) as u8,
            ((x ^ y) & 0xff) as u8,
        ])
    });
    img.save(path).unwrap();
}

fn create_qr_png(path: &Path, payload: &str) {
    let code = QrCode::new(payload.as_bytes()).unwrap();
    let modules = code.width();
    let scale = 8usize;
    let quiet = 4usize;
    let size = (modules + quiet * 2) * scale;
    let mut img = GrayImage::from_pixel(size as u32, size as u32, Luma([255u8]));

    for y in 0..modules {
        for x in 0..modules {
            if code[(x, y)] == qrcode::Color::Dark {
                for dy in 0..scale {
                    for dx in 0..scale {
                        let px = ((x + quiet) * scale + dx) as u32;
                        let py = ((y + quiet) * scale + dy) as u32;
                        img.put_pixel(px, py, Luma([0u8]));
                    }
                }
            }
        }
    }

    img.save(path).unwrap();
}

#[test]
fn convert_png_to_jpg_and_webp_records_undo() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("sample.png");
    create_test_png(&input, 64, 48);
    let undo = UndoStore::open_in_memory().unwrap();

    let jpg_outcome = convert_image(&input, ImageFormatTarget::Jpg, &undo).unwrap();
    let jpg_path = jpg_outcome.primary_output.expect("jpg output path");
    assert_eq!(jpg_path.extension().and_then(|e| e.to_str()), Some("jpg"));
    let decoded_jpg = image::open(&jpg_path).unwrap();
    assert_eq!((decoded_jpg.width(), decoded_jpg.height()), (64, 48));

    let webp_outcome = convert_image(&input, ImageFormatTarget::Webp, &undo).unwrap();
    let webp_path = webp_outcome.primary_output.expect("webp output path");
    assert_eq!(webp_path.extension().and_then(|e| e.to_str()), Some("webp"));
    let decoded_webp = image::open(&webp_path).unwrap();
    assert_eq!((decoded_webp.width(), decoded_webp.height()), (64, 48));

    undo.revert(jpg_outcome.undo_id.unwrap()).unwrap();
    assert!(!jpg_path.exists());
    assert!(input.exists());

    undo.revert(webp_outcome.undo_id.unwrap()).unwrap();
    assert!(!webp_path.exists());
}

#[test]
fn compress_image_and_estimate_size_match_exactly() {
    let dir = tempdir().unwrap();
    let png_input = dir.path().join("graphic.png");
    let jpg_input = dir.path().join("photo.jpg");
    create_test_png(&png_input, 96, 96);
    create_test_jpg(&jpg_input, 96, 96);
    let undo = UndoStore::open_in_memory().unwrap();

    // PNG compression via oxipng
    let est_png = estimate_compressed_size(&png_input, 80).unwrap();
    let png_outcome = compress_image(&png_input, 80, &undo).unwrap();
    let png_out = png_outcome.primary_output.unwrap();
    assert!(png_out.exists());
    assert_ne!(png_out, png_input);
    assert_eq!(fs::metadata(&png_out).unwrap().len(), est_png);
    undo.revert(png_outcome.undo_id.unwrap()).unwrap();
    assert!(!png_out.exists());

    // JPEG compression via JpegEncoder
    let est_jpg = estimate_compressed_size(&jpg_input, 65).unwrap();
    let jpg_outcome = compress_image(&jpg_input, 65, &undo).unwrap();
    let jpg_out = jpg_outcome.primary_output.unwrap();
    assert!(jpg_out.exists());
    assert_ne!(jpg_out, jpg_input);
    assert_eq!(fs::metadata(&jpg_out).unwrap().len(), est_jpg);
    undo.revert(jpg_outcome.undo_id.unwrap()).unwrap();
    assert!(!jpg_out.exists());
}

#[test]
fn resize_image_produces_exact_dimensions() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("banner.png");
    create_test_png(&input, 120, 80);
    let undo = UndoStore::open_in_memory().unwrap();

    let outcome = resize_image(&input, 60, 40, &undo).unwrap();
    let out = outcome.primary_output.unwrap();
    let resized = image::open(&out).unwrap();
    assert_eq!((resized.width(), resized.height()), (60, 40));

    let err = resize_image(&input, 0, 40, &undo);
    assert!(matches!(err, Err(WorkerError::InvalidInput(_))));

    undo.revert(outcome.undo_id.unwrap()).unwrap();
    assert!(!out.exists());
}

#[test]
fn crop_image_exact_dimensions_and_bounds_validation() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("scene.png");
    create_test_png(&input, 100, 80);
    let undo = UndoStore::open_in_memory().unwrap();

    let outcome = crop_image(&input, 10, 15, 40, 30, &undo).unwrap();
    let out = outcome.primary_output.unwrap();
    let cropped = image::open(&out).unwrap();
    assert_eq!((cropped.width(), cropped.height()), (40, 30));

    // Zero-dimension crop rejected
    assert!(matches!(
        crop_image(&input, 0, 0, 0, 10, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    // Out-of-bounds crop rejected
    assert!(matches!(
        crop_image(&input, 90, 10, 20, 20, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        crop_image(&input, 10, 70, 20, 20, &undo),
        Err(WorkerError::InvalidInput(_))
    ));

    undo.revert(outcome.undo_id.unwrap()).unwrap();
    assert!(!out.exists());
}

#[test]
fn decode_qr_reads_generated_qr_png() {
    let dir = tempdir().unwrap();
    let qr_path = dir.path().join("code.png");
    let expected = "https://runering.app/test?id=121";
    create_qr_png(&qr_path, expected);

    let payloads = decode_qr(&qr_path).unwrap();
    assert_eq!(payloads, vec![expected.to_string()]);
}

#[test]
fn redact_image_blurs_target_region_preserves_rest_and_supports_undo() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("secret.png");

    // High-contrast checkerboard inside the image so Gaussian blur unmistakably changes pixels.
    let img = RgbaImage::from_fn(64, 64, |x, y| {
        if (x + y) % 2 == 0 {
            Rgba([255, 0, 0, 255])
        } else {
            Rgba([0, 0, 255, 255])
        }
    });
    img.save(&input).unwrap();
    let undo = UndoStore::open_in_memory().unwrap();

    // Invalid bounds & invalid sigma rejected
    assert!(matches!(
        redact_image(&input, 0, 0, 0, 10, 4.0, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        redact_image(&input, 50, 50, 20, 20, 4.0, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        redact_image(&input, 10, 10, 20, 20, 0.0, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        redact_image(&input, 10, 10, 20, 20, -2.0, &undo),
        Err(WorkerError::InvalidInput(_))
    ));

    let outcome = redact_image(&input, 16, 16, 24, 24, 4.0, &undo).unwrap();
    let out = outcome.primary_output.expect("redacted output path");
    assert!(out.exists());
    assert!(out
        .file_name()
        .unwrap()
        .to_string_lossy()
        .contains("_redacted"));

    let redacted = image::open(&out).unwrap().to_rgba8();
    assert_eq!((redacted.width(), redacted.height()), (64, 64));

    // Unredacted corner pixels must stay identical to the original image.
    assert_eq!(*redacted.get_pixel(0, 0), *img.get_pixel(0, 0));
    assert_eq!(*redacted.get_pixel(5, 5), *img.get_pixel(5, 5));
    assert_eq!(*redacted.get_pixel(63, 63), *img.get_pixel(63, 63));

    // Pixels inside the redacted region must have been blurred (mixed red + blue).
    let center_before = *img.get_pixel(28, 28);
    let center_after = *redacted.get_pixel(28, 28);
    assert_ne!(center_before, center_after);

    undo.revert(outcome.undo_id.unwrap()).unwrap();
    assert!(!out.exists());
    assert!(input.exists());
}

#[test]
fn add_background_pads_dimensions_colors_corners_and_supports_undo() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("sticker.png");
    let fg = RgbaImage::from_pixel(40, 24, Rgba([20, 200, 100, 255]));
    fg.save(&input).unwrap();
    let undo = UndoStore::open_in_memory().unwrap();

    let bg = [18, 24, 38, 255];
    let outcome = add_background(&input, bg, 12, &undo).unwrap();
    let out = outcome.primary_output.expect("framed output path");
    assert!(out.exists());
    assert!(out
        .file_name()
        .unwrap()
        .to_string_lossy()
        .contains("_framed.png"));

    let framed = image::open(&out).unwrap().to_rgba8();
    assert_eq!((framed.width(), framed.height()), (64, 48));
    // Corners must have the exact background color.
    assert_eq!(*framed.get_pixel(0, 0), Rgba(bg));
    assert_eq!(*framed.get_pixel(63, 47), Rgba(bg));
    // Centered foreground pixel must remain intact.
    assert_eq!(*framed.get_pixel(12, 12), Rgba([20, 200, 100, 255]));

    undo.revert(outcome.undo_id.unwrap()).unwrap();
    assert!(!out.exists());
    assert!(input.exists());
}

#[test]
fn create_collage_validates_inputs_computes_grid_dimensions_and_supports_undo() {
    let dir = tempdir().unwrap();
    let img1 = dir.path().join("a.png");
    let img2 = dir.path().join("b.png");
    let img3 = dir.path().join("c.png");
    let img4 = dir.path().join("d.png");

    RgbaImage::from_pixel(40, 30, Rgba([220, 40, 40, 255]))
        .save(&img1)
        .unwrap();
    RgbaImage::from_pixel(40, 30, Rgba([40, 220, 40, 255]))
        .save(&img2)
        .unwrap();
    RgbaImage::from_pixel(80, 60, Rgba([40, 40, 220, 255]))
        .save(&img3)
        .unwrap();
    RgbaImage::from_pixel(40, 30, Rgba([220, 220, 40, 255]))
        .save(&img4)
        .unwrap();

    let undo = UndoStore::open_in_memory().unwrap();

    // Rejects < 2 inputs and columns == 0.
    assert!(matches!(
        create_collage(&[], 2, 8, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        create_collage(std::slice::from_ref(&img1), 2, 8, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        create_collage(&[img1.clone(), img2.clone()], 0, 8, &undo),
        Err(WorkerError::InvalidInput(_))
    ));

    // 4 images in 2 columns with 8px gap -> cell size 40x30:
    // width = 2*40 + 3*8 = 104, height = 2*30 + 3*8 = 84.
    let inputs = vec![img1.clone(), img2.clone(), img3.clone(), img4.clone()];
    let outcome = create_collage(&inputs, 2, 8, &undo).unwrap();
    let out = outcome.primary_output.expect("collage output path");
    assert!(out.exists());
    assert!(out
        .file_name()
        .unwrap()
        .to_string_lossy()
        .ends_with("_collage.png"));

    let collage = image::open(&out).unwrap().to_rgba8();
    assert_eq!((collage.width(), collage.height()), (104, 84));
    // Outer margin should be dark background.
    assert_eq!(*collage.get_pixel(0, 0), Rgba([18, 18, 22, 255]));
    // Top-left tile starts at (8, 8).
    assert_eq!(*collage.get_pixel(12, 12), Rgba([220, 40, 40, 255]));
    // Top-right tile starts at (8 + 40 + 8 = 56, 8).
    assert_eq!(*collage.get_pixel(60, 12), Rgba([40, 220, 40, 255]));
    // Bottom-right tile starts at (56, 8 + 30 + 8 = 46).
    assert_eq!(*collage.get_pixel(60, 50), Rgba([220, 220, 40, 255]));

    undo.revert(outcome.undo_id.unwrap()).unwrap();
    assert!(!out.exists());
    assert!(img1.exists());
}
