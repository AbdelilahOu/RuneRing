use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;

use image::{Rgba, RgbaImage};
use runering_workers::tools::files::{
    copy_with_undo, expand_shell_template, file_info, format_copy_paths, move_with_undo,
    organize_folder, rename_file, run_shell_slice, zip_files,
};
use runering_workers::{UndoStore, WorkerError};
use tempfile::tempdir;
use zip::ZipArchive;

#[test]
fn move_with_undo_handles_collisions_and_reverts() {
    let dir = tempdir().unwrap();
    let src_dir = dir.path().join("src");
    let dst_dir = dir.path().join("dst");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&dst_dir).unwrap();

    let file_a = src_dir.join("note.txt");
    let file_b = src_dir.join("other.txt");
    let existing = dst_dir.join("note.txt");
    fs::write(&file_a, b"new note").unwrap();
    fs::write(&file_b, b"other body").unwrap();
    fs::write(&existing, b"keep me").unwrap();

    let undo = UndoStore::open_in_memory().unwrap();
    let outcome = move_with_undo(&[file_a.clone(), file_b.clone()], &dst_dir, &undo).unwrap();

    let moved_a = dst_dir.join("note_2.txt");
    let moved_b = dst_dir.join("other.txt");
    assert!(!file_a.exists());
    assert!(!file_b.exists());
    assert_eq!(fs::read(&existing).unwrap(), b"keep me");
    assert_eq!(fs::read(&moved_a).unwrap(), b"new note");
    assert_eq!(fs::read(&moved_b).unwrap(), b"other body");

    undo.revert(outcome.undo_id.unwrap()).unwrap();
    assert_eq!(fs::read(&file_a).unwrap(), b"new note");
    assert_eq!(fs::read(&file_b).unwrap(), b"other body");
    assert!(!moved_a.exists());
    assert!(!moved_b.exists());
    assert_eq!(fs::read(&existing).unwrap(), b"keep me");
}

#[test]
fn copy_with_undo_handles_collisions_and_reverts() {
    let dir = tempdir().unwrap();
    let src_dir = dir.path().join("src");
    let dst_dir = dir.path().join("dst");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&dst_dir).unwrap();

    let file = src_dir.join("doc.md");
    let existing = dst_dir.join("doc.md");
    fs::write(&file, b"source doc").unwrap();
    fs::write(&existing, b"existing doc").unwrap();

    let undo = UndoStore::open_in_memory().unwrap();
    let outcome = copy_with_undo(std::slice::from_ref(&file), &dst_dir, &undo).unwrap();

    let copied = dst_dir.join("doc_2.md");
    assert_eq!(outcome.primary_output.as_ref(), Some(&copied));
    assert!(file.exists());
    assert_eq!(fs::read(&copied).unwrap(), b"source doc");
    assert_eq!(fs::read(&existing).unwrap(), b"existing doc");

    undo.revert(outcome.undo_id.unwrap()).unwrap();
    assert!(!copied.exists());
    assert!(file.exists());
    assert_eq!(fs::read(&existing).unwrap(), b"existing doc");
}

#[test]
fn zip_files_creates_valid_archive_and_reverts() {
    let dir = tempdir().unwrap();
    let f1 = dir.path().join("alpha.txt");
    let sub = dir.path().join("folder");
    let f2 = sub.join("beta.txt");
    fs::create_dir_all(&sub).unwrap();
    fs::write(&f1, b"alpha data").unwrap();
    fs::write(&f2, b"beta data").unwrap();

    let undo = UndoStore::open_in_memory().unwrap();
    let outcome = zip_files(&[f1.clone(), sub.clone()], Some("bundle"), &undo).unwrap();
    let archive_path = outcome.primary_output.unwrap();
    assert_eq!(archive_path, dir.path().join("bundle.zip"));
    assert!(archive_path.exists());

    let file = fs::File::open(&archive_path).unwrap();
    let mut archive = ZipArchive::new(file).unwrap();
    let mut contents = BTreeMap::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).unwrap();
        if entry.is_file() {
            let mut buf = String::new();
            entry.read_to_string(&mut buf).unwrap();
            contents.insert(entry.name().to_string(), buf);
        }
    }

    assert_eq!(
        contents.get("alpha.txt").map(String::as_str),
        Some("alpha data")
    );
    assert_eq!(
        contents.get("folder/beta.txt").map(String::as_str),
        Some("beta data")
    );

    undo.revert(outcome.undo_id.unwrap()).unwrap();
    assert!(!archive_path.exists());
}

#[test]
fn rename_file_validates_and_reverts() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("draft.txt");
    let existing = dir.path().join("taken.txt");
    fs::write(&src, b"draft content").unwrap();
    fs::write(&existing, b"already here").unwrap();

    let undo = UndoStore::open_in_memory().unwrap();

    for bad in ["", "   ", ".", "..", "a/b.txt", "a\\b.txt", "taken.txt"] {
        assert!(
            matches!(
                rename_file(&src, bad, &undo),
                Err(WorkerError::InvalidInput(_))
            ),
            "expected InvalidInput for `{bad}`"
        );
    }

    let outcome = rename_file(&src, "final.txt", &undo).unwrap();
    let renamed = dir.path().join("final.txt");
    assert_eq!(outcome.primary_output.as_ref(), Some(&renamed));
    assert!(!src.exists());
    assert_eq!(fs::read(&renamed).unwrap(), b"draft content");

    undo.revert(outcome.undo_id.unwrap()).unwrap();
    assert!(src.exists());
    assert!(!renamed.exists());
    assert_eq!(fs::read(&src).unwrap(), b"draft content");
}

#[test]
fn format_copy_paths_and_expand_shell_template() {
    let p1 = Path::new("/tmp/work/photo.png").to_path_buf();
    let p2 = Path::new("/tmp/work/readme").to_path_buf();
    assert_eq!(
        format_copy_paths(&[p1.clone(), p2.clone()]),
        "/tmp/work/photo.png\n/tmp/work/readme"
    );

    assert_eq!(
        expand_shell_template("{dir}/{stem}_out.{ext} ({path})", &p1),
        "/tmp/work/photo_out.png (/tmp/work/photo.png)"
    );
    assert_eq!(expand_shell_template("{stem}|{ext}", &p2), "readme|");
}

#[test]
fn run_shell_slice_expands_args_and_handles_exit_status() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("hello.txt");
    fs::write(&file, b"hi").unwrap();

    let outcome = run_shell_slice(
        "printf",
        &["%s:%s".into(), "{stem}".into(), "{ext}".into()],
        &file,
    )
    .unwrap();
    assert_eq!(outcome.summary, "hello:txt");

    let err = run_shell_slice("sh", &["-c".into(), "echo boom >&2; exit 3".into()], &file);
    assert!(matches!(
        err,
        Err(WorkerError::CommandFailed {
            status: Some(3),
            ref stderr,
            ..
        }) if stderr.contains("boom")
    ));
}

#[test]
fn file_info_reports_metadata_for_image_text_and_directory() {
    let dir = tempdir().unwrap();

    let img_path = dir.path().join("banner.PNG");
    RgbaImage::from_pixel(32, 16, Rgba([10, 20, 30, 255]))
        .save(&img_path)
        .unwrap();
    let img_report = file_info(&img_path).unwrap();
    assert_eq!(img_report.name, "banner.PNG");
    assert_eq!(img_report.extension, "png");
    assert!(!img_report.is_dir);
    assert!(img_report.size_bytes > 0);
    assert_eq!(img_report.image_dimensions, Some((32, 16)));
    assert!(img_report.summary.contains("32x16"));

    let txt_path = dir.path().join("notes.txt");
    fs::write(&txt_path, vec![b'a'; 2048]).unwrap();
    let txt_report = file_info(&txt_path).unwrap();
    assert_eq!(txt_report.name, "notes.txt");
    assert_eq!(txt_report.extension, "txt");
    assert!(!txt_report.is_dir);
    assert_eq!(txt_report.size_bytes, 2048);
    assert_eq!(txt_report.image_dimensions, None);
    assert!(txt_report.summary.contains("2.0 KB"));

    let dir_report = file_info(dir.path()).unwrap();
    assert!(dir_report.is_dir);
    assert_eq!(dir_report.extension, "");
    assert_eq!(dir_report.image_dimensions, None);
    assert!(dir_report.summary.contains("Directory"));

    let missing = dir.path().join("does_not_exist.bin");
    assert!(matches!(
        file_info(&missing),
        Err(WorkerError::InvalidInput(_))
    ));
}

#[test]
fn organize_folder_sorts_files_into_categories_and_full_undo_restores_root() {
    let dir = tempdir().unwrap();
    let root = dir.path();

    let f_img = root.join("photo.jpg");
    let f_vid = root.join("clip.mp4");
    let f_aud = root.join("track.mp3");
    let f_doc = root.join("report.pdf");
    let f_arc = root.join("backup.zip");
    let f_oth = root.join("mystery.xyz");
    let nested_dir = root.join("KeepMe");
    fs::create_dir_all(&nested_dir).unwrap();
    let nested_file = nested_dir.join("inside.txt");

    fs::write(&f_img, b"img").unwrap();
    fs::write(&f_vid, b"vid").unwrap();
    fs::write(&f_aud, b"aud").unwrap();
    fs::write(&f_doc, b"doc").unwrap();
    fs::write(&f_arc, b"arc").unwrap();
    fs::write(&f_oth, b"oth").unwrap();
    fs::write(&nested_file, b"nested").unwrap();

    let undo = UndoStore::open_in_memory().unwrap();

    // Non-directory must be rejected.
    assert!(matches!(
        organize_folder(&f_img, &undo),
        Err(WorkerError::InvalidInput(_))
    ));

    let outcome = organize_folder(root, &undo).unwrap();
    assert!(outcome.undo_id.is_some());

    // All 6 files moved to their respective category subfolders.
    assert!(!f_img.exists());
    assert!(!f_vid.exists());
    assert!(!f_aud.exists());
    assert!(!f_doc.exists());
    assert!(!f_arc.exists());
    assert!(!f_oth.exists());

    assert_eq!(fs::read(root.join("Images/photo.jpg")).unwrap(), b"img");
    assert_eq!(fs::read(root.join("Videos/clip.mp4")).unwrap(), b"vid");
    assert_eq!(fs::read(root.join("Audio/track.mp3")).unwrap(), b"aud");
    assert_eq!(fs::read(root.join("Documents/report.pdf")).unwrap(), b"doc");
    assert_eq!(fs::read(root.join("Archives/backup.zip")).unwrap(), b"arc");
    assert_eq!(fs::read(root.join("Other/mystery.xyz")).unwrap(), b"oth");
    // Existing subdirectory and its contents untouched.
    assert_eq!(fs::read(&nested_file).unwrap(), b"nested");

    // Full Undo restores every single file back to root.
    undo.revert(outcome.undo_id.unwrap()).unwrap();
    assert_eq!(fs::read(&f_img).unwrap(), b"img");
    assert_eq!(fs::read(&f_vid).unwrap(), b"vid");
    assert_eq!(fs::read(&f_aud).unwrap(), b"aud");
    assert_eq!(fs::read(&f_doc).unwrap(), b"doc");
    assert_eq!(fs::read(&f_arc).unwrap(), b"arc");
    assert_eq!(fs::read(&f_oth).unwrap(), b"oth");

    assert!(!root.join("Images/photo.jpg").exists());
    assert!(!root.join("Videos/clip.mp4").exists());
    assert!(!root.join("Audio/track.mp3").exists());
    assert!(!root.join("Documents/report.pdf").exists());
    assert!(!root.join("Archives/backup.zip").exists());
    assert!(!root.join("Other/mystery.xyz").exists());
}
