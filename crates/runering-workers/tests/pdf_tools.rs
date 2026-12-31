use std::path::Path;
use std::process::Command;

use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, Stream};
use tempfile::tempdir;

use runering_workers::tools::pdf::{
    compress_pdf, extract_pdf_text, merge_pdfs, pdf_pages_to_images,
    pdf_pages_to_images_with_binary, protect_pdf, protect_pdf_with_binary, save_redacted_pdf,
    save_redacted_pdf_with_binary, split_pdf, PageRedaction, RedactionStyle,
};
use runering_workers::{UndoStore, WorkerError};

/// Generates a real multi-page synthetic PDF using `lopdf` where each page renders
/// the corresponding string in `page_texts`.
fn create_synthetic_pdf(path: &Path, page_texts: &[&str]) {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();

    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });

    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! {
            "F1" => font_id,
        },
    });

    let mut kid_refs = Vec::with_capacity(page_texts.len());
    for text in page_texts {
        let content = Content {
            operations: vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 12.into()]),
                Operation::new("Td", vec![72.into(), 720.into()]),
                Operation::new("Tj", vec![Object::string_literal(*text)]),
                Operation::new("ET", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Contents" => content_id,
            "Resources" => resources_id,
        });
        kid_refs.push(page_id.into());
    }

    // Add an unreferenced object so compress_pdf has something to prune.
    doc.add_object(dictionary! {
        "UnusedMetadata" => Object::string_literal("dead-object-for-prune-test"),
    });

    let pages = dictionary! {
        "Type" => "Pages",
        "Kids" => kid_refs,
        "Count" => page_texts.len() as i64,
    };
    doc.objects.insert(pages_id, Object::Dictionary(pages));

    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);

    doc.save(path).expect("save synthetic PDF");
}

#[test]
fn merge_pdfs_rejects_fewer_than_two_inputs() {
    let dir = tempdir().unwrap();
    let undo = UndoStore::open_in_memory().unwrap();
    let single = dir.path().join("only.pdf");
    create_synthetic_pdf(&single, &["Only Page"]);

    let err_empty = merge_pdfs(&[], &undo).unwrap_err();
    assert!(matches!(err_empty, WorkerError::InvalidInput(_)));

    let err_single = merge_pdfs(&[single], &undo).unwrap_err();
    assert!(matches!(err_single, WorkerError::InvalidInput(_)));
}

#[test]
fn merge_pdfs_combines_pages_in_order_and_supports_undo() {
    let dir = tempdir().unwrap();
    let undo = UndoStore::open_in_memory().unwrap();

    let pdf_a = dir.path().join("first.pdf");
    let pdf_b = dir.path().join("second.pdf");
    create_synthetic_pdf(&pdf_a, &["Alpha One", "Alpha Two"]);
    create_synthetic_pdf(&pdf_b, &["Beta One", "Beta Two", "Beta Three"]);

    let outcome = merge_pdfs(&[pdf_a.clone(), pdf_b.clone()], &undo).unwrap();
    let merged_path = outcome.primary_output.expect("primary_output");
    assert!(merged_path.exists());
    assert!(merged_path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .contains("_merged"));

    let merged_doc = Document::load(&merged_path).unwrap();
    assert_eq!(merged_doc.get_pages().len(), 5);

    let extracted = extract_pdf_text(&merged_path).unwrap();
    assert!(extracted.contains("Alpha One"));
    assert!(extracted.contains("Alpha Two"));
    assert!(extracted.contains("Beta One"));
    assert!(extracted.contains("Beta Three"));

    let undo_id = outcome.undo_id.expect("undo_id");
    let report = undo.revert(undo_id).unwrap();
    assert_eq!(report.deleted_outputs, vec![merged_path.clone()]);
    assert!(!merged_path.exists());
    assert!(pdf_a.exists());
    assert!(pdf_b.exists());
}

#[test]
fn split_pdf_extracts_inclusive_range_and_supports_undo() {
    let dir = tempdir().unwrap();
    let undo = UndoStore::open_in_memory().unwrap();

    let input = dir.path().join("report.pdf");
    create_synthetic_pdf(&input, &["PageOne", "PageTwo", "PageThree", "PageFour"]);

    let outcome = split_pdf(&input, 2, 3, &undo).unwrap();
    let out_path = outcome.primary_output.expect("primary_output");
    assert!(out_path.exists());
    assert!(out_path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .contains("_pages_2-3.pdf"));

    let split_doc = Document::load(&out_path).unwrap();
    assert_eq!(split_doc.get_pages().len(), 2);

    let text = extract_pdf_text(&out_path).unwrap();
    assert!(text.contains("PageTwo"));
    assert!(text.contains("PageThree"));
    assert!(!text.contains("PageOne"));
    assert!(!text.contains("PageFour"));

    let undo_id = outcome.undo_id.expect("undo_id");
    undo.revert(undo_id).unwrap();
    assert!(!out_path.exists());
    assert!(input.exists());
}

#[test]
fn split_pdf_rejects_invalid_ranges() {
    let dir = tempdir().unwrap();
    let undo = UndoStore::open_in_memory().unwrap();

    let input = dir.path().join("short.pdf");
    create_synthetic_pdf(&input, &["P1", "P2"]);

    assert!(matches!(
        split_pdf(&input, 0, 1, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        split_pdf(&input, 2, 1, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
    assert!(matches!(
        split_pdf(&input, 1, 3, &undo),
        Err(WorkerError::InvalidInput(_))
    ));
}

#[test]
fn compress_pdf_saves_valid_sibling_and_supports_undo() {
    let dir = tempdir().unwrap();
    let undo = UndoStore::open_in_memory().unwrap();

    let input = dir.path().join("deck.pdf");
    create_synthetic_pdf(
        &input,
        &[
            "Slide 1 with repeated content repeated content repeated content",
            "Slide 2 with repeated content repeated content repeated content",
        ],
    );

    let outcome = compress_pdf(&input, &undo).unwrap();
    let out_path = outcome.primary_output.expect("primary_output");
    assert!(out_path.exists());
    assert!(out_path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .contains("_compressed.pdf"));

    let doc = Document::load(&out_path).unwrap();
    assert_eq!(doc.get_pages().len(), 2);
    let text = extract_pdf_text(&out_path).unwrap();
    assert!(text.contains("Slide 1"));
    assert!(text.contains("Slide 2"));

    let undo_id = outcome.undo_id.expect("undo_id");
    undo.revert(undo_id).unwrap();
    assert!(!out_path.exists());
    assert!(input.exists());
}

#[test]
fn extract_pdf_text_reads_all_pages() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("notes.pdf");
    create_synthetic_pdf(&input, &["Hello RuneRing", "Second Page Text"]);

    let text = extract_pdf_text(&input).unwrap();
    assert!(text.contains("Hello RuneRing"));
    assert!(text.contains("Second Page Text"));
}

#[test]
fn pdf_pages_to_images_missing_binary_returns_command_failed() {
    let dir = tempdir().unwrap();
    let undo = UndoStore::open_in_memory().unwrap();
    let input = dir.path().join("doc.pdf");
    create_synthetic_pdf(&input, &["Page 1"]);

    let err =
        pdf_pages_to_images_with_binary("nonexistent-pdftoppm-bin", &input, &undo).unwrap_err();
    match err {
        WorkerError::CommandFailed {
            cmd,
            status,
            stderr,
        } => {
            assert_eq!(cmd, "nonexistent-pdftoppm-bin");
            assert_eq!(status, None);
            assert!(stderr.contains("not found"));
        }
        other => panic!("expected CommandFailed, got {other:?}"),
    }
    // Verify no leftover empty directory was left behind.
    assert!(!dir.path().join("doc_pages").exists());
}

#[test]
fn pdf_pages_to_images_renders_pngs_and_supports_undo() {
    if Command::new("pdftoppm").arg("-v").output().is_err() {
        return;
    }

    let dir = tempdir().unwrap();
    let undo = UndoStore::open_in_memory().unwrap();
    let input = dir.path().join("render.pdf");
    create_synthetic_pdf(&input, &["Render Page 1", "Render Page 2"]);

    let outcome = pdf_pages_to_images(&input, &undo).unwrap();
    let first_png = outcome.primary_output.expect("primary_output");
    assert!(first_png.exists());
    assert_eq!(first_png.extension().and_then(|e| e.to_str()), Some("png"));

    let undo_id = outcome.undo_id.expect("undo_id");
    let entry = undo.get(undo_id).unwrap().unwrap();
    let png_count = entry
        .created_outputs
        .iter()
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("png"))
        .count();
    assert_eq!(png_count, 2);

    undo.revert(undo_id).unwrap();
    assert!(!first_png.exists());
    assert!(!dir.path().join("render_pages").exists());
    assert!(input.exists());
}

#[test]
fn protect_pdf_rejects_empty_password_and_handles_missing_qpdf() {
    let dir = tempdir().unwrap();
    let undo = UndoStore::open_in_memory().unwrap();
    let input = dir.path().join("secret.pdf");
    create_synthetic_pdf(&input, &["Confidential"]);

    let err_empty = protect_pdf(&input, "", &undo).unwrap_err();
    assert!(matches!(err_empty, WorkerError::InvalidInput(_)));

    let err_ws = protect_pdf(&input, "   ", &undo).unwrap_err();
    assert!(matches!(err_ws, WorkerError::InvalidInput(_)));

    let err_missing =
        protect_pdf_with_binary("nonexistent-qpdf-bin", &input, "hunter2", &undo).unwrap_err();
    match err_missing {
        WorkerError::CommandFailed {
            cmd,
            status,
            stderr,
        } => {
            assert_eq!(cmd, "nonexistent-qpdf-bin");
            assert_eq!(status, None);
            assert!(stderr.contains("not found"));
        }
        other => panic!("expected CommandFailed, got {other:?}"),
    }
    assert!(!dir.path().join("secret_protected.pdf").exists());
}

#[test]
fn save_redacted_pdf_missing_binary_returns_command_failed() {
    let dir = tempdir().unwrap();
    let undo = UndoStore::open_in_memory().unwrap();
    let input = dir.path().join("doc.pdf");
    create_synthetic_pdf(&input, &["Top Secret SSN 123-45-6789"]);

    let err = save_redacted_pdf_with_binary(
        "nonexistent-pdftoppm-bin",
        &input,
        &[PageRedaction {
            page_index: 0,
            x: 0.1,
            y: 0.1,
            w: 0.4,
            h: 0.1,
        }],
        RedactionStyle::SolidBlack,
        &undo,
    )
    .unwrap_err();

    match err {
        WorkerError::CommandFailed {
            cmd,
            status,
            stderr,
        } => {
            assert_eq!(cmd, "nonexistent-pdftoppm-bin");
            assert_eq!(status, None);
            assert!(stderr.contains("not found"));
        }
        other => panic!("expected CommandFailed, got {other:?}"),
    }
    assert!(!dir.path().join("doc_redacted.pdf").exists());
}

#[test]
fn save_redacted_pdf_creates_image_only_multipage_sibling_and_supports_undo() {
    if Command::new("pdftoppm").arg("-v").output().is_err() {
        return;
    }

    let dir = tempdir().unwrap();
    let undo = UndoStore::open_in_memory().unwrap();
    let input = dir.path().join("confidential.pdf");
    create_synthetic_pdf(
        &input,
        &["Email: alice@example.com", "Phone: +1-555-867-5309"],
    );

    let redactions = vec![
        PageRedaction {
            page_index: 0,
            x: 0.1,
            y: 0.1,
            w: 0.5,
            h: 0.15,
        },
        PageRedaction {
            page_index: 1,
            x: 0.1,
            y: 0.1,
            w: 0.5,
            h: 0.15,
        },
    ];

    for style in [RedactionStyle::SolidBlack, RedactionStyle::Blur] {
        let outcome = save_redacted_pdf(&input, &redactions, style, &undo).unwrap();
        let out_path = outcome.primary_output.expect("primary_output");
        assert!(out_path.exists());
        assert!(out_path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .contains("_redacted"));

        let doc = Document::load(&out_path).unwrap();
        assert_eq!(doc.get_pages().len(), 2);

        // Redacted output must have no selectable text layer (100% rasterized XObjects).
        let extracted = extract_pdf_text(&out_path).unwrap_or_default();
        assert!(
            !extracted.contains("alice@example.com"),
            "original text must not survive in redacted PDF"
        );
        assert!(
            !extracted.contains("555-867-5309"),
            "original text must not survive in redacted PDF"
        );

        let undo_id = outcome.undo_id.expect("undo_id");
        undo.revert(undo_id).unwrap();
        assert!(!out_path.exists());
        assert!(input.exists());
    }
}
