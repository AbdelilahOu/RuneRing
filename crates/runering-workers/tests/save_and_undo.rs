use std::fs;
use std::sync::mpsc;
use std::time::Duration;

use runering_workers::{
    unique_sibling_path, JobOutcome, JobStatus, UndoEntry, UndoStore, WorkerError, WorkerPool,
};
use tempfile::tempdir;

#[test]
fn unique_sibling_path_no_collision() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("photo.png");
    fs::write(&input, b"fake png").unwrap();

    let out = unique_sibling_path(&input, "_compressed", "jpg");
    assert_eq!(out, dir.path().join("photo_compressed.jpg"));
}

#[test]
fn unique_sibling_path_auto_increments_on_collision() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("photo.png");
    fs::write(&input, b"orig").unwrap();

    let first = dir.path().join("photo_compressed.jpg");
    let second = dir.path().join("photo_compressed_2.jpg");
    fs::write(&first, b"existing 1").unwrap();
    fs::write(&second, b"existing 2").unwrap();

    let out = unique_sibling_path(&input, "_compressed", "jpg");
    assert_eq!(out, dir.path().join("photo_compressed_3.jpg"));
    assert_eq!(fs::read(&first).unwrap(), b"existing 1");
    assert_eq!(fs::read(&second).unwrap(), b"existing 2");
}

#[test]
fn unique_sibling_path_handles_leading_dot_and_empty_ext() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("Makefile");
    fs::write(&input, b"all:").unwrap();

    let with_dot = unique_sibling_path(&input, "_copy", ".txt");
    assert_eq!(with_dot, dir.path().join("Makefile_copy.txt"));

    let no_ext = unique_sibling_path(&input, "", "");
    assert_eq!(no_ext, dir.path().join("Makefile_2"));
}

#[test]
fn undo_store_record_get_and_revert_created_outputs() {
    let dir = tempdir().unwrap();
    let created = dir.path().join("output.jpg");
    fs::write(&created, b"compressed").unwrap();

    let store = UndoStore::open_in_memory().unwrap();
    let entry = UndoEntry {
        action: "Compress image".into(),
        created_outputs: vec![created.clone()],
        moved_pairs: vec![],
    };

    let id = store.record(&entry).unwrap();
    assert_eq!(store.get(id).unwrap(), Some(entry));
    assert!(!store.is_reverted(id).unwrap());

    let report = store.revert(id).unwrap();
    assert_eq!(report.undo_id, id);
    assert_eq!(report.deleted_outputs, vec![created.clone()]);
    assert!(report.already_missing.is_empty());
    assert!(!created.exists());
    assert!(store.is_reverted(id).unwrap());

    let second = store.revert(id);
    assert!(matches!(second, Err(WorkerError::AlreadyReverted(got)) if got == id));
}

#[test]
fn undo_store_revert_moved_pairs_restores_original_path() {
    let dir = tempdir().unwrap();
    let from = dir.path().join("original.txt");
    let dest_dir = dir.path().join("sub");
    fs::create_dir_all(&dest_dir).unwrap();
    let to = dest_dir.join("moved.txt");
    fs::write(&to, b"hello world").unwrap();

    let store = UndoStore::open_in_memory().unwrap();
    let id = store
        .record(&UndoEntry {
            action: "Move file".into(),
            created_outputs: vec![],
            moved_pairs: vec![(from.clone(), to.clone())],
        })
        .unwrap();

    let report = store.revert(id).unwrap();
    assert_eq!(report.restored_moves, vec![(to.clone(), from.clone())]);
    assert!(report.already_missing.is_empty());
    assert!(from.exists());
    assert!(!to.exists());
    assert_eq!(fs::read(&from).unwrap(), b"hello world");
}

#[test]
fn undo_store_revert_handles_already_missing_gracefully() {
    let dir = tempdir().unwrap();
    let missing_created = dir.path().join("deleted_by_user.jpg");
    let missing_from = dir.path().join("src.txt");
    let missing_to = dir.path().join("moved_then_deleted.txt");

    let store = UndoStore::open_in_memory().unwrap();
    let id = store
        .record(&UndoEntry {
            action: "Mixed op".into(),
            created_outputs: vec![missing_created.clone()],
            moved_pairs: vec![(missing_from, missing_to.clone())],
        })
        .unwrap();

    let report = store.revert(id).unwrap();
    assert!(report.deleted_outputs.is_empty());
    assert!(report.restored_moves.is_empty());
    assert_eq!(report.already_missing, vec![missing_created, missing_to]);
    assert!(store.is_reverted(id).unwrap());
}

#[test]
fn undo_store_persists_to_sqlite_file() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("nested").join("undo.sqlite");
    let created = dir.path().join("out.png");

    let entry = UndoEntry {
        action: "Convert PNG".into(),
        created_outputs: vec![created],
        moved_pairs: vec![],
    };

    let id = {
        let store = UndoStore::open(&db_path).unwrap();
        store.record(&entry).unwrap()
    };

    let reopened = UndoStore::open(&db_path).unwrap();
    assert_eq!(reopened.get(id).unwrap(), Some(entry));
}

#[test]
fn worker_pool_executes_off_caller_thread_and_reports_status() {
    let pool = WorkerPool::new(2);
    let caller_tid = std::thread::current().id();
    let (tx, rx) = mpsc::channel();

    let submitted_id = pool.submit(
        move || {
            let worker_tid = std::thread::current().id();
            assert_ne!(worker_tid, caller_tid, "work must not run on caller thread");
            Ok(JobOutcome {
                summary: "Done".into(),
                primary_output: None,
                undo_id: Some(42),
            })
        },
        move |job_id, status| {
            tx.send((job_id, status)).unwrap();
        },
    );

    let (completed_id, status) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(completed_id, submitted_id);
    assert_eq!(
        status,
        JobStatus::Completed {
            summary: "Done".into(),
            primary_output: None,
            undo_id: Some(42),
        }
    );

    let (err_tx, err_rx) = mpsc::channel();
    let err_id = pool.submit(
        || Err(WorkerError::InvalidInput("bad input".into())),
        move |job_id, status| {
            err_tx.send((job_id, status)).unwrap();
        },
    );

    let (got_id, err_status) = err_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(got_id, err_id);
    assert!(matches!(err_status, JobStatus::Failed(msg) if msg.contains("bad input")));
}
