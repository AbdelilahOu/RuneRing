use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::Path;

use runering_workers::tools::files::{
    copy_with_undo, expand_shell_template, format_copy_paths, move_with_undo, rename_file,
    run_shell_slice, zip_files,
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

    assert_eq!(contents.get("alpha.txt").map(String::as_str), Some("alpha data"));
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
            matches!(rename_file(&src, bad, &undo), Err(WorkerError::InvalidInput(_))),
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
    assert_eq!(
        expand_shell_template("{stem}|{ext}", &p2),
        "readme|"
    );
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

    let err = run_shell_slice(
        "sh",
        &["-c".into(), "echo boom >&2; exit 3".into()],
        &file,
    );
    assert!(matches!(
        err,
        Err(WorkerError::CommandFailed {
            status: Some(3),
            ref stderr,
            ..
        }) if stderr.contains("boom")
    ));
}
