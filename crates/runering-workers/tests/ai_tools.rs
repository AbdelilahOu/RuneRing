use image::{Rgba, RgbaImage};
use runering_workers::{
    PiiKind, UndoStore, WorkerError, detect_pii_patterns, ocr_document_with_binary,
    remove_background, share_safely,
};
use tempfile::tempdir;

#[test]
fn remove_background_makes_corners_transparent_preserves_subject_and_supports_undo() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("product.png");

    // 64x64 solid white background with a centered 24x24 vibrant cobalt subject.
    let mut img = RgbaImage::from_pixel(64, 64, Rgba([245, 245, 245, 255]));
    for y in 20..44 {
        for x in 20..44 {
            img.put_pixel(x, y, Rgba([24, 96, 220, 255]));
        }
    }
    img.save(&input).unwrap();

    let undo = UndoStore::open_in_memory().unwrap();
    let outcome = remove_background(&input, &undo).unwrap();

    let out_path = outcome.primary_output.expect("primary _nobg.png output");
    assert!(out_path.exists());
    assert!(
        out_path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with("_nobg.png"))
    );

    let result = image::open(&out_path).unwrap().to_rgba8();
    // Corners must be completely transparent.
    assert_eq!(result.get_pixel(0, 0).0[3], 0);
    assert_eq!(result.get_pixel(63, 0).0[3], 0);
    assert_eq!(result.get_pixel(0, 63).0[3], 0);
    assert_eq!(result.get_pixel(63, 63).0[3], 0);
    // Center of subject must remain fully opaque.
    assert_eq!(result.get_pixel(32, 32).0[3], 255);

    // Undo deletes _nobg.png cleanly.
    let undo_id = outcome.undo_id.expect("undo id recorded");
    undo.revert(undo_id).unwrap();
    assert!(!out_path.exists(), "undo should delete _nobg.png");
}

#[test]
fn detect_pii_patterns_catches_emails_phones_luhn_cards_ipv4_and_tokens() {
    let text = "\
        Contact: alice.smith@example.com or +1-555-123-4567 and (555) 987-6543. \
        Card: 4532-0151-1283-0366 (valid Luhn) vs 4532-0151-1283-0367 (invalid Luhn). \
        Server: 192.168.1.42 and invalid 999.10.2.1. \
        Tokens: ghp_1234567890abcdef1234567890abcdef sk-live_abc1234567890xyz Bearer eyJhbGciOiJIUzI1NiJ9.payload";

    let found = detect_pii_patterns(text);

    assert!(found
        .iter()
        .any(|m| m.kind == PiiKind::Email && m.value == "alice.smith@example.com"));
    assert!(found
        .iter()
        .any(|m| m.kind == PiiKind::Phone && m.value == "+1-555-123-4567"));
    assert!(found
        .iter()
        .any(|m| m.kind == PiiKind::Phone && m.value == "(555) 987-6543"));

    // Valid Luhn card detected; invalid Luhn rejected.
    assert!(found
        .iter()
        .any(|m| m.kind == PiiKind::CreditCard && m.value == "4532-0151-1283-0366"));
    assert!(!found
        .iter()
        .any(|m| m.kind == PiiKind::CreditCard && m.value == "4532-0151-1283-0367"));

    // Valid IPv4 detected; invalid octet rejected.
    assert!(found
        .iter()
        .any(|m| m.kind == PiiKind::Ipv4 && m.value == "192.168.1.42"));
    assert!(!found
        .iter()
        .any(|m| m.kind == PiiKind::Ipv4 && m.value == "999.10.2.1"));

    // API secret tokens detected.
    assert!(found
        .iter()
        .any(|m| m.kind == PiiKind::SecretToken && m.value.starts_with("ghp_")));
    assert!(found
        .iter()
        .any(|m| m.kind == PiiKind::SecretToken && m.value.starts_with("sk-")));
    assert!(found
        .iter()
        .any(|m| m.kind == PiiKind::SecretToken && m.value.starts_with("Bearer ")));
}

#[test]
fn share_safely_blurs_skin_tone_region_creates_safe_png_and_supports_undo() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("portrait.png");

    // 96x96 dark blue backdrop with a centered 36x42 skin-tone patch containing a sharp dark stripe
    // so we can verify Gaussian blur visibly softens pixel contrast inside the region.
    let mut img = RgbaImage::from_pixel(96, 96, Rgba([20, 32, 64, 255]));
    for y in 26..68 {
        for x in 30..66 {
            let color = if (44..=47).contains(&x) && (42..=45).contains(&y) {
                // Small high-contrast feature inside the skin patch
                Rgba([160, 110, 88, 255])
            } else {
                Rgba([224, 172, 138, 255])
            };
            img.put_pixel(x, y, color);
        }
    }
    img.save(&input).unwrap();

    let undo = UndoStore::open_in_memory().unwrap();
    let outcome = share_safely(&input, &undo).unwrap();

    let out_path = outcome.primary_output.expect("primary _safe.png output");
    assert!(out_path.exists());
    assert!(
        out_path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with("_safe.png"))
    );

    let blurred = image::open(&out_path).unwrap().to_rgba8();
    let before_px = img.get_pixel(45, 43).0;
    let after_px = blurred.get_pixel(45, 43).0;
    assert_ne!(
        before_px, after_px,
        "expected skin-tone region to be blurred"
    );

    // Undo deletes _safe.png cleanly.
    let undo_id = outcome.undo_id.expect("undo id recorded");
    undo.revert(undo_id).unwrap();
    assert!(!out_path.exists(), "undo should delete _safe.png");
}

#[test]
fn ocr_document_with_missing_binary_returns_command_failed() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("scan.png");
    let img = RgbaImage::from_pixel(16, 16, Rgba([255, 255, 255, 255]));
    img.save(&input).unwrap();

    let undo = UndoStore::open_in_memory().unwrap();
    let err = ocr_document_with_binary("nonexistent-tesseract-bin", &input, &undo).unwrap_err();
    match err {
        WorkerError::CommandFailed { cmd, status, stderr } => {
            assert_eq!(cmd, "nonexistent-tesseract-bin");
            assert_eq!(status, None);
            assert!(
                stderr.to_ascii_lowercase().contains("tesseract"),
                "expected helpful guidance in stderr: {stderr}"
            );
        }
        other => panic!("expected CommandFailed, got {other:?}"),
    }
}
